use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use super::bus::{Props, ask, session, tell, text};
use crate::child::quiet;
use crate::fault::{Fault, Res};
use crate::os::known::{exe_name, known};
use crate::os::unix::said;
use crate::py::unquote;
use crate::safe;
use crate::store::home;
use crate::switches::Session;

const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PLAYERS: &str = "/org/mpris/MediaPlayer2";

fn started(program: &Path, given: &[&str]) -> bool {
    let Ok(mut held) = quiet(program).args(given).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
    std::thread::spawn(move || held.wait());
    true
}

fn folders() -> Vec<PathBuf> {
    let own = std::env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from);
    let all = std::env::var("XDG_DATA_DIRS").ok().filter(|held| !held.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut found = vec![own.clone(), own.join("flatpak/exports/share")];
    found.extend(all.split(':').map(PathBuf::from));
    found.extend(["/var/lib/flatpak/exports/share", "/var/lib/snapd/desktop"].map(PathBuf::from));
    crate::py::unique(found.into_iter().map(|one| one.join("applications")))
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub path: PathBuf,
    held: HashMap<String, String>,
}

impl Entry {
    pub fn parse(path: &Path, text: &str) -> Option<Self> {
        let lines = text.lines().skip_while(|line| line.trim() != "[Desktop Entry]").skip(1).take_while(|line| !line.starts_with('['));
        let held: HashMap<String, String> = lines.filter_map(|line| line.split_once('=')).map(|(key, value)| (key.trim().into(), value.trim().into())).collect();
        (held.get("Type").is_none_or(|kind| kind == "Application") && held.contains_key("Name")).then(|| Self { path: path.into(), held })
    }

    fn of(path: &Path) -> Option<Self> {
        Self::parse(path, &std::fs::read_to_string(path).ok()?)
    }

    pub fn get(&self, key: &str) -> &str {
        self.held.get(key).map_or("", String::as_str)
    }

    fn shown(&self) -> bool {
        self.get("NoDisplay") != "true" && self.get("Hidden") != "true" && self.get("OnlyShowIn").is_empty()
    }

    fn browser(&self) -> bool {
        self.get("Categories").split(';').any(|kind| kind == "WebBrowser")
    }

    pub fn exe(&self) -> String {
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let program = self.get("Exec").split_whitespace().map(|part| part.trim_matches('"')).find(|part| *part != "env" && !part.contains('=')).map(|part| part.rsplit('/').next().unwrap_or(part)).unwrap_or("").to_string();
        let names = [self.get("StartupWMClass").to_string(), program.clone(), stem.clone(), stem.rsplit(['.', '_']).next().unwrap_or("").to_string()];
        names.iter().find_map(|name| known(name)).map_or_else(|| exe_name(if ["flatpak", "snap", ""].contains(&program.as_str()) { &names[3] } else { &program }), String::from)
    }
}

fn entries() -> Vec<Entry> {
    let (mut found, mut seen) = (Vec::new(), Vec::new());
    for folder in folders() {
        for path in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|one| one.path()).filter(|path| path.extension().is_some_and(|end| end == "desktop")) {
            let name = path.file_name().map(|name| name.to_os_string());
            if !seen.contains(&name) {
                seen.push(name);
                found.extend(Entry::of(&path));
            }
        }
    }
    found
}

pub fn apps() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = entries().into_iter().filter(Entry::shown).map(|one| (one.get("Name").to_string(), one.path.to_string_lossy().into_owned())).collect();
    found.sort_by_key(|one| one.0.to_lowercase());
    found.dedup_by(|one, other| one.0 == other.0);
    found
}

pub fn launch(name: &str, id: &str) -> bool {
    let entry = if id.is_empty() { entries().into_iter().find(|one| one.shown() && one.get("Name") == name) } else { Entry::of(Path::new(id)) };
    let Some(entry) = entry else { return false };
    let (path, stem) = (entry.path.to_string_lossy(), entry.path.file_stem().unwrap_or_default().to_string_lossy());
    if said("gio", &["launch", &path]).is_some() || said("gtk-launch", &[&stem]).is_some() {
        return true;
    }
    let line = crate::rx!("%[a-zA-Z]").sub("", entry.get("Exec"));
    let held = if entry.get("Terminal") == "true" { format!("x-terminal-emulator -e {line}") } else { line };
    started(Path::new("/bin/sh"), &["-c", &format!("exec {held}")])
}

pub fn default_browser() -> String {
    let named = said("xdg-settings", &["get", "default-web-browser"]).filter(|name| !name.is_empty()).or_else(|| said("xdg-mime", &["query", "default", "x-scheme-handler/https"])).unwrap_or_default();
    let path = folders().into_iter().map(|folder| folder.join(&named)).find(|path| path.is_file());
    path.and_then(|path| Entry::of(&path)).or_else(|| entries().into_iter().find(|one| one.shown() && one.browser())).map_or(String::new(), |one| one.exe())
}

pub fn browser_named(name: &str) -> Option<String> {
    let wanted = name.trim().to_lowercase();
    entries().into_iter().find(|one| one.browser() && !wanted.is_empty() && one.get("Name").to_lowercase().contains(&wanted)).map(|one| one.exe())
}

pub fn open_file(path: &Path) -> Res<()> {
    let held = path.to_string_lossy();
    let done = said("xdg-open", &[&held]).or_else(|| said("gio", &["open", &held]));
    done.map(drop).ok_or_else(|| Fault::Wrong(format!("Nothing here opens {}", path.file_name().unwrap_or(path.as_os_str()).to_string_lossy())))
}

pub fn recycle(paths: &[PathBuf]) -> Res<()> {
    let checked: Vec<PathBuf> = paths.iter().map(|path| safe::check(path)).collect::<Res<_>>()?;
    trash::delete_all(&checked).map_err(|_| Fault::Wrong("That couldn't be moved to the Trash".into()))
}

pub fn folder_of(uri: &str) -> Option<PathBuf> {
    Some(PathBuf::from(unquote(uri.strip_prefix("file://")?)))
}

pub fn selected_files(title: &str, chosen: &[String]) -> Vec<PathBuf> {
    let open = session().and_then(|bus| {
        let held: zbus::OwnedVariant = ask(bus, "org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.DBus.Properties", "Get", &("org.freedesktop.FileManager1", "OpenLocations"))?;
        Vec::<String>::try_from(held).ok()
    });
    let mut places: Vec<PathBuf> = open.unwrap_or_default().iter().filter_map(|one| folder_of(one)).collect();
    places.sort_by_key(|one| !one.file_name().is_some_and(|name| title.contains(name.to_string_lossy().as_ref())));
    let fits = |place: &PathBuf| chosen.iter().map(|name| place.join(name)).filter(|path| path.is_file()).collect::<Vec<_>>();
    places.iter().map(fits).find(|found| !found.is_empty()).unwrap_or_default()
}

fn players() -> Vec<String> {
    let bus = session();
    let names: Vec<String> = bus.and_then(|bus| ask(bus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames", &())).unwrap_or_default();
    let mut found: Vec<String> = names.into_iter().filter(|name| name.starts_with("org.mpris.MediaPlayer2.")).collect();
    found.sort();
    found
}

fn song(facts: &Props) -> String {
    let held = facts.get("Metadata").and_then(|held| held.try_clone().ok()).and_then(|held| Props::try_from(held).ok());
    held.map_or(String::new(), |held| text(&held, "xesam:title"))
}

pub fn sessions() -> Vec<Session> {
    let Some(bus) = session() else { return Vec::new() };
    let listed: Vec<Session> = players().into_iter().enumerate().filter_map(|(place, name)| {
        let facts: Props = ask(bus, &name, PLAYERS, "org.freedesktop.DBus.Properties", "GetAll", &(PLAYER,))?;
        let short = name.trim_start_matches("org.mpris.MediaPlayer2.").split('.').next().unwrap_or("").to_string();
        Some(Session { place, app: exe_name(&short), title: song(&facts), playing: text(&facts, "PlaybackStatus") == "Playing", current: false })
    }).collect();
    let now = listed.iter().position(|one| one.playing).unwrap_or(0);
    listed.into_iter().enumerate().map(|(at, one)| Session { current: at == now, ..one }).collect()
}

pub fn steer(chosen: &Session, on: bool) -> bool {
    players().get(chosen.place).zip(session()).is_some_and(|(name, bus)| tell(bus, name, PLAYERS, PLAYER, if on { "Play" } else { "Pause" }, &()))
}

pub fn muted() -> bool {
    match said("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
        Some(held) => held.contains("MUTED"),
        None => said("pactl", &["get-sink-mute", "@DEFAULT_SINK@"]).is_some_and(|held| held.ends_with("yes")),
    }
}

pub fn volume() -> Option<u32> {
    let part = |held: String| held.split_whitespace().nth(1).and_then(|part| part.parse::<f64>().ok()).map(|part| (part * 100.0).round() as u32);
    said("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]).and_then(part).or_else(|| {
        let held = said("pactl", &["get-sink-volume", "@DEFAULT_SINK@"])?;
        held.split_whitespace().find_map(|word| word.strip_suffix('%')).and_then(|part| part.parse().ok())
    })
}

pub fn set_volume(percent: u32) -> bool {
    let to = format!("{percent}%");
    said("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &to]).or_else(|| said("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &to])).is_some()
}

pub fn mute(on: bool) {
    let to = if on { "1" } else { "0" };
    if said("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", to]).is_none() {
        said("pactl", &["set-sink-mute", "@DEFAULT_SINK@", to]);
    }
}

pub fn microphone_shared() -> bool {
    let own = std::process::id().to_string();
    let Some(listed) = said("pactl", &["list", "source-outputs"]) else { return false };
    listed.split("Source Output #").skip(1).any(|one| {
        let fact = |name: &str| one.lines().find_map(|line| line.trim().strip_prefix(name)?.trim_start().strip_prefix('=')).map(|held| held.trim().trim_matches('"').to_string()).unwrap_or_default();
        fact("application.process.id") != own && one.contains("Corked: no") && !fact("media.name").to_lowercase().contains("peak detect") && !one.contains(".monitor") && !crate::tables::app::NOT_A_CALL.found(&fact("application.process.binary"))
    })
}
