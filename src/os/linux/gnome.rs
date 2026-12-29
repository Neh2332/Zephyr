use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use super::bus::{ask, session};
use super::{Desk, Fake, keysym, letter_sym};
use crate::child::{on_path, quiet};
use crate::fault::{Res, wrong};
use crate::frame::Frame;
use crate::images;
use crate::marks::{Spot, dot, inside, meet};
use crate::monitors::{Monitor, Rect, arranged, new_rect};
use crate::os::{Kept, Key, Placement, Role, Window};
use crate::store::{at, home};

const NAME: &str = "org.zephyr.Shell";
const PATH: &str = "/org/zephyr/Shell";
const SCRIPT: &str = include_str!("../../../linux/gnome/extension.js");
const ABOUT: &str = include_str!("../../../linux/gnome/metadata.json");
const FRESH: Duration = Duration::from_millis(12);

pub struct Gnome {
    held: Mutex<Option<(Instant, Value)>>,
}

fn key() -> Option<String> {
    let path = at("shell.key");
    if let Some(held) = std::fs::read_to_string(&path).ok().filter(|held| held.len() >= 32) {
        return Some(held);
    }
    let mut bytes = [0u8; 24];
    std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom").ok()?, &mut bytes).ok()?;
    let made: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    std::fs::create_dir_all(path.parent()?).ok()?;
    let mut file = std::os::unix::fs::OpenOptionsExt::mode(std::fs::OpenOptions::new().write(true).create(true).truncate(true), 0o600).open(&path).ok()?;
    std::io::Write::write_all(&mut file, made.as_bytes()).ok()?;
    Some(made)
}

fn uuid() -> String {
    serde_json::from_str::<Value>(ABOUT).ok().and_then(|held| held["uuid"].as_str().map(String::from)).unwrap_or_default()
}

pub fn wanted() -> bool {
    let is = |name: &str, held: &str| std::env::var(name).is_ok_and(|now| now.to_lowercase().contains(held));
    is("XDG_CURRENT_DESKTOP", "gnome") && (is("XDG_SESSION_TYPE", "wayland") || std::env::var_os("WAYLAND_DISPLAY").is_some())
}

pub fn here() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|held| held.to_uppercase().contains("GNOME")) && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

pub fn install() -> std::io::Result<bool> {
    let data = std::env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from);
    let folder = data.join("gnome-shell/extensions").join(uuid());
    let same = |name: &str, text: &str| std::fs::read_to_string(folder.join(name)).is_ok_and(|held| held == text);
    let fresh = !same("extension.js", SCRIPT) || !same("metadata.json", ABOUT);
    if fresh {
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("extension.js"), SCRIPT)?;
        std::fs::write(folder.join("metadata.json"), ABOUT)?;
    }
    if let Some(program) = on_path("gnome-extensions") {
        let _ = quiet(program).args(["enable", &uuid()]).output();
    }
    Ok(fresh)
}

fn rect_of(held: &Value) -> Rect {
    let side = |at: usize| held[at].as_f64().unwrap_or(0.0) as i32;
    (side(0), side(1), side(2), side(3))
}

fn say(what: Value) -> Value {
    let told: Option<String> = session().and_then(|bus| ask(bus, NAME, PATH, NAME, "Ask", &(what.to_string(),)));
    told.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null)
}

impl Gnome {
    pub fn open() -> Option<Self> {
        if !wanted() {
            return None;
        }
        let known: bool = ask(session()?, NAME, PATH, NAME, "Hello", &(key()?,)).unwrap_or(false);
        if !known {
            let _ = install();
            return None;
        }
        Some(Self { held: Mutex::new(None) })
    }

    fn change(&self, what: Value) -> Value {
        let told = say(what);
        *self.held.lock().unwrap_or_else(|held| held.into_inner()) = None;
        told
    }

    fn state<T>(&self, look: impl FnOnce(&Value) -> T) -> T {
        let mut held = self.held.lock().unwrap_or_else(|held| held.into_inner());
        if held.as_ref().is_none_or(|held| held.0.elapsed() > FRESH) {
            *held = Some((Instant::now(), say(json!({"what": "state"}))));
        }
        look(&held.as_ref().unwrap().1)
    }

    fn about<T>(&self, window: Window, look: impl FnOnce(&Value) -> T) -> Option<T> {
        self.state(|held| held["windows"].as_array()?.iter().find(|one| one["id"] == window).map(look))
    }

    fn list(&self, fits: impl Fn(&Value) -> bool) -> Vec<Window> {
        self.state(|held| held["windows"].as_array().into_iter().flatten().filter(|one| fits(one)).filter_map(|one| one["id"].as_u64()).collect())
    }

    fn picture(&self, what: Value) -> Option<Frame> {
        let bytes: Vec<u8> = ask(session()?, NAME, PATH, NAME, "Shot", &(what.to_string(),))?;
        Some(images::frame_of(&image::load_from_memory(&bytes).ok()?))
    }

    fn all(&self) -> Rect {
        self.monitors().iter().map(|one| one.rect).reduce(|one, other| (one.0.min(other.0), one.1.min(other.1), one.2.max(other.2), one.3.max(other.3))).unwrap_or_default()
    }
}

impl Desk for Gnome {
    fn wayland(&self) -> bool {
        true
    }

    fn windows(&self) -> Vec<Window> {
        let own = std::process::id();
        self.list(|one| one["here"] == true && matches!(one["kind"].as_str(), Some("normal" | "dialog")) && one["title"] != "" && one["pid"] != own)
    }

    fn front(&self) -> Window {
        self.state(|held| held["front"].as_u64().unwrap_or(0))
    }

    fn title(&self, window: Window) -> String {
        self.about(window, |one| one["title"].as_str().unwrap_or("").to_string()).unwrap_or_default()
    }

    fn class(&self, window: Window) -> String {
        self.about(window, |one| one["class"].as_str().unwrap_or("").to_string()).unwrap_or_default()
    }

    fn pid(&self, window: Window) -> u32 {
        self.about(window, |one| one["pid"].as_u64().unwrap_or(0) as u32).unwrap_or(0)
    }

    fn role(&self, window: Window) -> Role {
        self.about(window, |one| match one["kind"].as_str() {
            Some("desktop") => Role::Desktop,
            Some("dock") => Role::Taskbar,
            Some("dialog") => Role::Dialog,
            _ => Role::Normal,
        }).unwrap_or(Role::Normal)
    }

    fn rect(&self, window: Window) -> Option<Rect> {
        self.about(window, |one| rect_of(&one["rect"]))
    }

    fn origin(&self, window: Window) -> Spot {
        self.about(window, |one| rect_of(&one["buffer"])).map_or((0, 0), |held| (held.0, held.1))
    }

    fn exists(&self, window: Window) -> bool {
        self.about(window, |_| ()).is_some()
    }

    fn alive(&self, window: Window) -> bool {
        self.exists(window)
    }

    fn placement(&self, window: Window) -> Option<Placement> {
        self.about(window, |one| Placement { window, rect: rect_of(&one["rect"]), maximized: one["max"] == true, minimized: one["min"] == true })
    }

    fn settle(&self, spot: &Placement) {
        if spot.minimized {
            self.change(json!({"what": "minimize", "id": spot.window}));
            return;
        }
        self.reveal(spot.window);
        self.change(json!({"what": "maximize", "id": spot.window, "on": false}));
        self.place(spot.window, spot.rect);
        if spot.maximized {
            self.change(json!({"what": "maximize", "id": spot.window, "on": true}));
        }
    }

    fn reveal(&self, window: Window) {
        self.change(json!({"what": "reveal", "id": window}));
    }

    fn raise(&self, window: Window) {
        self.change(json!({"what": "raise", "id": window}));
    }

    fn close(&self, window: Window) {
        self.change(json!({"what": "close", "id": window}));
    }

    fn place(&self, window: Window, rect: Rect) {
        self.change(json!({"what": "place", "id": window, "rect": [rect.0, rect.1, rect.2, rect.3]}));
    }

    fn move_maximized(&self, window: Window, start: &Monitor, end: &Monitor) {
        self.change(json!({"what": "maximize", "id": window, "on": false}));
        std::thread::sleep(Duration::from_millis(80));
        self.place(window, new_rect(self.rect(window).unwrap_or(start.work), start, end));
        self.change(json!({"what": "maximize", "id": window, "on": true}));
    }

    fn covers_screen(&self, window: Window) -> bool {
        self.about(window, |one| one["full"] == true).unwrap_or(false)
    }

    fn popups(&self, window: Window) -> Vec<Window> {
        self.list(|one| one["parent"] == window && one["id"] != window)
    }

    fn special(&self, role: Role) -> Vec<Window> {
        self.list(|one| one["kind"] == if role == Role::Desktop { "desktop" } else { "dock" })
    }

    fn monitors(&self) -> Vec<Monitor> {
        let found = self.state(|held| held["screens"].as_array().into_iter().flatten().map(|one| (rect_of(&one["rect"]), rect_of(&one["work"]), one["main"] == true)).collect::<Vec<_>>());
        if found.is_empty() { arranged(vec![((0, 0, 1920, 1080), (0, 0, 1920, 1080), true)]) } else { arranged(found) }
    }

    fn under(&self, spot: Spot) -> Window {
        let own = std::process::id();
        self.list(|one| one["here"] == true && one["min"] != true && one["pid"] != own && inside(dot(spot), rect_of(&one["rect"]))).first().copied().unwrap_or(0)
    }

    fn cursor(&self) -> Spot {
        self.state(|held| (held["cursor"][0].as_f64().unwrap_or(0.0) as i32, held["cursor"][1].as_f64().unwrap_or(0.0) as i32))
    }

    fn idle(&self) -> f64 {
        self.state(|held| held["idle"].as_f64().unwrap_or(0.0) / 1000.0)
    }

    fn typing(&self) -> bool {
        self.state(|held| held["held"].as_u64().unwrap_or(0) & 0x1F0D != 0)
    }

    fn taps(&self) -> bool {
        true
    }

    fn tapped(&self, keys: &[&str]) -> Option<String> {
        let told = say(json!({"what": "taps", "list": keys}));
        if told.is_null() {
            std::thread::sleep(Duration::from_secs(1));
        }
        Some(told.as_str().unwrap_or("").into())
    }

    fn left_down(&self) -> bool {
        self.state(|held| held["held"].as_u64().unwrap_or(0) & 0x100 != 0)
    }

    fn fake(&self, list: &[Fake]) {
        let list: Vec<Value> = list.iter().map(|one| match one {
            Fake::Move(spot) => json!(["move", spot.0, spot.1]),
            Fake::Button(button, down) => json!(["button", button, down]),
        }).collect();
        self.change(json!({"what": "play", "list": list}));
    }

    fn keys(&self, keys: &[Key]) {
        let writes = self.state(|held| held["writes"] == true);
        let mut list: Vec<Value> = Vec::new();
        let mut run = String::new();
        let flush = |run: &mut String, list: &mut Vec<Value>| {
            if !run.is_empty() {
                list.push(json!(["text", std::mem::take(run)]));
            }
        };
        for key in keys {
            match key {
                Key::Letter(letter) if writes && !letter.is_control() => run.push(*letter),
                Key::Letter(letter) => {
                    flush(&mut run, &mut list);
                    list.extend([true, false].map(|down| json!(["key", letter_sym(*letter), down])));
                }
                Key::Down(code) | Key::Up(code) => {
                    flush(&mut run, &mut list);
                    list.extend(keysym(*code).map(|sym| json!(["key", sym, matches!(key, Key::Down(_))])));
                }
            }
        }
        flush(&mut run, &mut list);
        self.change(json!({"what": "play", "list": list}));
    }

    fn portrait(&self, window: Window) -> Option<Frame> {
        let (rect, buffer) = self.about(window, |one| (rect_of(&one["rect"]), rect_of(&one["buffer"])))?;
        let made = self.picture(json!({"id": window}))?;
        let (wide, tall) = ((buffer.2 - buffer.0) as usize, (buffer.3 - buffer.1) as usize);
        let made = if made.wide == wide && made.tall == tall { made } else { made.shrink(wide.max(1), tall.max(1)) };
        Some(made.crop((rect.0 - buffer.0, rect.1 - buffer.1, rect.2 - buffer.0, rect.3 - buffer.1)))
    }

    fn grab(&self, area: Rect) -> Option<Frame> {
        let seen = meet(area, self.all());
        let (wide, tall) = (seen.2 - seen.0, seen.3 - seen.1);
        if wide <= 0 || tall <= 0 {
            return None;
        }
        let made = self.picture(json!({"area": [seen.0, seen.1, seen.2, seen.3]}))?;
        let made = if made.wide == wide as usize { made } else { made.shrink(wide as usize, tall as usize) };
        Some(made.within(seen, area))
    }

    fn own_boxes(&self) -> Vec<Rect> {
        let own = std::process::id();
        self.state(|held| held["windows"].as_array().into_iter().flatten().filter(|one| one["pid"] == own).map(|one| rect_of(&one["rect"])).collect())
    }

    fn clipboard(&self) -> String {
        say(json!({"what": "copied"})).as_str().unwrap_or("").to_string()
    }

    fn set_clipboard(&self, text: &str) -> bool {
        say(json!({"what": "copy", "text": text})) == true
    }

    fn lend(&self, picture: &Frame) -> Res<Kept> {
        let mut png = std::io::Cursor::new(Vec::new());
        let made = images::image_of(picture).to_rgb8().write_to(&mut png, image::ImageFormat::Png).is_ok();
        if !made || say(json!({"what": "lend", "png": STANDARD.encode(png.into_inner())})) != true {
            return wrong("The picture couldn't be copied");
        }
        Ok(Kept::new(|| {
            say(json!({"what": "back"}));
        }))
    }

    fn launch(&self, id: &str) -> bool {
        let name = std::path::Path::new(id).file_name().unwrap_or_default().to_string_lossy();
        self.change(json!({"what": "launch", "id": name})) == true
    }
}
