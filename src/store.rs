use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use chrono::{Duration, Local, NaiveDate};
use serde_json::{Map, Value, json};

use crate::py::{cut, squish, unique};
pub use crate::tables::store::*;
use crate::tables::tongues::NAMES;

static WRITING: Mutex<()> = Mutex::new(());
pub static DATA: LazyLock<PathBuf> = LazyLock::new(|| std::env::var_os("ZEPHYR_DATA").map_or_else(usual_place, PathBuf::from));

#[derive(Clone, Debug, Default)]
pub struct Settings(pub Map<String, Value>);

impl Settings {
    pub fn on(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn word(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or("")
    }

    pub fn place(&self) -> Option<(i32, i32)> {
        let place = self.0.get("place")?.as_array()?;
        Some((place.first()?.as_f64()? as i32, place.get(1)?.as_f64()? as i32))
    }

    pub fn set(&mut self, key: &str, value: Value) {
        self.0.insert(key.into(), value);
    }
}

pub fn home() -> PathBuf {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(name).map_or_else(std::env::temp_dir, PathBuf::from)
}

fn usual_place() -> PathBuf {
    if cfg!(test) {
        std::env::temp_dir().join(format!("zephyr-test-{}", std::process::id()))
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map_or_else(|| home().join("AppData/Local"), PathBuf::from).join("Zephyr")
    } else if cfg!(target_os = "macos") {
        home().join("Library/Application Support/Zephyr")
    } else {
        std::env::var_os("XDG_DATA_HOME").filter(|held| Path::new(held).is_absolute()).map_or_else(|| home().join(".local/share"), PathBuf::from).join("Zephyr")
    }
}

pub fn at(name: &str) -> PathBuf {
    DATA.join(name)
}

pub fn read_json(path: &Path) -> Value {
    fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

pub fn write_json(path: &Path, value: &Value) {
    let _writing = WRITING.lock().unwrap_or_else(|held| held.into_inner());
    let fresh = path.with_extension("tmp");
    let saved = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&fresh, serde_json::to_string_pretty(value).unwrap_or_default())).and_then(|()| fs::rename(&fresh, path));
    if let Err(error) = saved {
        eprintln!("{} couldn't be saved: {error}", path.display());
    }
}

pub fn defaults() -> Value {
    json!({
        "speed": "Balanced", "theme": "Dark", "shortcut": "Ctrl+Shift+Space", "talk_key": if cfg!(target_os = "macos") { "Right Alt" } else { "Right Ctrl" },
        "instructions": "", "place": null, "microphone": "", "silence": "Normal", "tidy_speech": true, "instant": true, "flow": true, "live_context": true,
        "screenshots": "When needed", "chime": true, "hearing": "Best", "learn": true, "only_mine": true, "claude": "plan", "language": "English", "words": "",
        "mail": "Gmail", "careful": false, "speak": false, "speaker": "Easton", "ask_first": true, "direct_sends": false, "log": true,
    })
}

pub fn choices(key: &str) -> Vec<&'static str> {
    match key {
        "speed" => SPEEDS.to_vec(),
        "theme" => vec!["Dark", "Light"],
        "shortcut" => SHORTCUTS.iter().map(|one| one.0).collect(),
        "talk_key" => TALK_KEYS.iter().map(|one| one.0).collect(),
        "silence" => SILENCE.iter().map(|one| one.0).collect(),
        "screenshots" => SCREENSHOTS.to_vec(),
        "hearing" => HEARING.to_vec(),
        "speaker" => crate::speak::VOICES.to_vec(),
        "claude" => vec!["plan", "key"],
        "language" => NAMES.iter().map(|one| one.0).collect(),
        "mail" => vec!["Gmail", "Outlook", "Outlook for work"],
        _ => Vec::new(),
    }
}

pub fn load_settings_from(path: &Path) -> Map<String, Value> {
    let saved = read_json(path);
    let mut settings = Map::new();
    for (key, usual) in defaults().as_object().unwrap() {
        let allowed = choices(key);
        let good = |held: &&Value| {
            (allowed.is_empty() || held.as_str().is_some_and(|held| allowed.contains(&held))) && (usual.is_null() || std::mem::discriminant(*held) == std::mem::discriminant(usual))
        };
        settings.insert(key.clone(), saved.get(key).filter(good).unwrap_or(usual).clone());
    }
    settings
}

pub fn load_settings() -> Map<String, Value> {
    load_settings_from(&at("settings.json"))
}

pub fn save_settings(settings: &Map<String, Value>) {
    write_json(&at("settings.json"), &Value::Object(settings.clone()));
}

pub fn own_words(words: &str) -> Vec<String> {
    unique(words.replace('\n', ",").split(',').map(|part| cut(&squish(part), 40).to_string()).filter(|word| !word.is_empty())).into_iter().take(60).collect()
}

pub fn add_usage(path: &Path, spent: &[(&str, f64)]) {
    let mut days = read_json(path);
    let today = Local::now().date_naive().to_string();
    for (key, value) in [("tasks", 1.0)].iter().chain(spent) {
        let held = days[&today][*key].as_f64().unwrap_or(0.0) + value;
        days[&today][*key] = if held.fract() == 0.0 { json!(held as i64) } else { json!(held) };
    }
    let mut kept: Vec<(String, Value)> = days.as_object().cloned().unwrap_or_default().into_iter().collect();
    kept.sort_by(|one, other| one.0.cmp(&other.0));
    let extra = kept.len().saturating_sub(60);
    write_json(path, &Value::Object(kept.into_iter().skip(extra).collect()));
}

pub fn usage_since(path: &Path, days_back: i64) -> Map<String, Value> {
    let first: NaiveDate = Local::now().date_naive() - Duration::days(days_back);
    let mut total = Map::new();
    for (day, spent) in read_json(path).as_object().into_iter().flatten().filter(|(day, _)| **day >= first.to_string()) {
        let _ = day;
        for (key, value) in spent.as_object().into_iter().flatten() {
            let sum = total.get(key).and_then(Value::as_f64).unwrap_or(0.0) + value.as_f64().unwrap_or(0.0);
            total.insert(key.clone(), json!(sum));
        }
    }
    total
}
