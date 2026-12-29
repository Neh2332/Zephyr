use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use chrono::{Duration, Local, NaiveDateTime};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::fault::{Fault, Res, refused, wrong};
use crate::memory::SECRET;
use crate::py::{cut, squish, trim, unique};
use crate::rx;
use crate::store;
pub use crate::tables::safe::*;

static WRITING: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub at: f64,
}

pub fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

pub fn stem_of(path: &Path) -> String {
    path.file_stem().map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

pub fn suffix_of(path: &Path) -> String {
    path.extension().map_or_else(String::new, |end| format!(".{}", end.to_string_lossy()))
}

pub fn ending(path: &Path) -> String {
    suffix_of(path).to_lowercase()
}

pub fn parent_of(path: &Path) -> PathBuf {
    path.parent().unwrap_or(path).to_path_buf()
}

pub fn changed_at(path: &Path) -> f64 {
    fs::metadata(path).and_then(|held| held.modified()).ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |gone| gone.as_secs_f64())
}

pub fn local_time(at: f64) -> NaiveDateTime {
    chrono::DateTime::from_timestamp(at as i64, 0).unwrap_or_default().with_timezone(&Local).naive_local()
}

pub fn is_program(path: &Path) -> bool {
    PROGRAMS.contains(&ending(path).as_str())
}

fn only() -> Option<Vec<PathBuf>> {
    let named = std::env::var_os("ZEPHYR_ROOTS").map(|only| std::env::split_paths(&only).map(|path| resolve(&path)).collect());
    named.or_else(|| cfg!(test).then(|| FOLDERS.iter().map(|(name, _)| store::at("home").join(crate::py::capital(name))).inspect(|path| drop(fs::create_dir_all(path))).map(|path| resolve(&path)).collect()))
}

pub fn known(name: &str) -> PathBuf {
    if let Some(found) = only().and_then(|roots| roots.into_iter().find(|root| name_of(root).to_lowercase() == name)) {
        return found;
    }
    let found = match name {
        "desktop" => dirs::desktop_dir(),
        "documents" => dirs::document_dir(),
        "downloads" => dirs::download_dir(),
        "pictures" => dirs::picture_dir(),
        "videos" => dirs::video_dir(),
        "music" => dirs::audio_dir(),
        _ => None,
    };
    found.unwrap_or_else(|| store::home().join(if name == "videos" && cfg!(target_os = "macos") { "Movies".into() } else { crate::py::capital(name) }))
}

pub fn resolve(path: &Path) -> PathBuf {
    let whole = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut flat = PathBuf::new();
    for part in whole.components() {
        match part {
            Component::ParentDir => {
                flat.pop();
            }
            Component::CurDir => {}
            _ => flat.push(part),
        }
    }
    let mut missing = Vec::new();
    let mut there = flat.as_path();
    loop {
        if let Ok(real) = dunce::canonicalize(there) {
            return missing.iter().rev().fold(real, |path, part| path.join(part));
        }
        match (there.parent(), there.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_os_string());
                there = parent;
            }
            _ => return flat.clone(),
        }
    }
}

pub fn roots() -> Vec<PathBuf> {
    if let Some(only) = only() {
        return only;
    }
    let clouds = ["OneDrive", "OneDriveCommercial"].into_iter().filter_map(std::env::var_os).map(PathBuf::from);
    let found = unique(FOLDERS.iter().map(|(name, _)| known(name)).chain(clouds).filter(|path| path.is_dir()).map(|path| resolve(&path)).filter(|path| path.parent().is_some() && *path != resolve(&store::home())));
    found.iter().filter(|path| !found.iter().any(|other| *path != other && path.starts_with(other))).cloned().collect()
}

pub fn why_not(path: &Path) -> &'static str {
    let real = resolve(path);
    if real.to_string_lossy().starts_with(r"\\") {
        return "I don't open files on other computers";
    }
    let Some(inside) = roots().into_iter().find_map(|root| real.strip_prefix(&root).map(Path::to_path_buf).ok()) else {
        return "I only work in your Desktop, Documents, Downloads, Pictures, Videos, Music and OneDrive folders";
    };
    if inside.components().any(|part| HIDDEN.found(&part.as_os_str().to_string_lossy())) {
        return "I leave hidden folders alone";
    }
    if SIGN_INS.found(&name_of(&real)) {
        return "That file looks like it holds sign-ins or keys, so I leave it alone";
    }
    ""
}

pub fn check(path: &Path) -> Res<PathBuf> {
    match why_not(path) {
        "" => Ok(resolve(path)),
        why => refused(why),
    }
}

#[cfg(windows)]
fn left_alone(held: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    held.file_attributes() & 0x406 != 0
}

#[cfg(not(windows))]
fn left_alone(held: &fs::Metadata) -> bool {
    held.file_type().is_symlink()
}

pub fn walk(folder: &Path) -> Vec<Entry> {
    let (mut found, mut waiting) = (Vec::new(), vec![folder.to_path_buf()]);
    while let Some(next) = waiting.pop().filter(|_| found.len() < 150_000) {
        for entry in fs::read_dir(next).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(held) = entry.metadata() else { continue };
            if name.starts_with(['.', '~', '$']) || left_alone(&held) {
                continue;
            }
            if held.is_dir() {
                if !HIDDEN.found(&name) {
                    waiting.push(entry.path());
                }
            } else {
                let at = held.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |gone| gone.as_secs_f64());
                found.push(Entry { path: entry.path(), name, size: held.len(), at });
            }
        }
    }
    found
}

pub fn listing(folders: &[PathBuf]) -> Vec<Entry> {
    std::thread::scope(|scope| {
        let jobs: Vec<_> = folders.iter().map(|folder| scope.spawn(|| walk(folder))).collect();
        jobs.into_iter().flat_map(|job| job.join().unwrap_or_default()).collect()
    })
}

pub fn fresh(path: &Path) -> Res<PathBuf> {
    if is_program(path) {
        return refused("I don't make programs");
    }
    let why = why_not(path);
    if !why.is_empty() {
        return refused(why);
    }
    let (stem, suffix) = (stem_of(path), suffix_of(path));
    Ok(std::iter::once(path.to_path_buf()).chain((2..).map(|count| path.with_file_name(format!("{stem} ({count}){suffix}")))).find(|made| !made.exists()).unwrap_or_else(|| path.to_path_buf()))
}

pub fn beside(path: &Path, tag: &str, suffix: &str) -> Res<PathBuf> {
    let space = if tag.is_empty() { "" } else { " " };
    let own = suffix_of(path);
    fresh(&path.with_file_name(format!("{}{space}{tag}{}", stem_of(path), if suffix.is_empty() { &own } else { suffix })))
}

pub fn named_to(text: &str, longest: usize) -> Res<String> {
    let said = squish(&rx!(r#"[<>:"/\\|?*\x00-\x1f]"#).sub(" ", text));
    let said = trim(cut(trim(&said, ". "), longest), ". ");
    if said.is_empty() || rx!(r"(?:con|prn|aux|nul|com\d|lpt\d)(?:\..*)?", "i").is(said) {
        return wrong("That isn't a name Windows allows");
    }
    Ok(said.to_string())
}

pub fn named(text: &str) -> Res<String> {
    named_to(text, 80)
}

#[derive(Clone, Default, Debug)]
pub struct Mask {
    pub on: bool,
    pub held: Vec<(String, String)>,
}

impl Mask {
    pub fn hide(&mut self, text: &str) -> String {
        if !self.on {
            return text.into();
        }
        MASKS.iter().fold(text.to_string(), |text, (kind, shape)| shape.swap(&text, |found| self.stand_in(kind, found.at(0))))
    }

    fn stand_in(&mut self, kind: &str, value: &str) -> String {
        if let Some((name, _)) = self.held.iter().find(|(_, held)| held == value) {
            return name.clone();
        }
        let start = format!("[{kind} ");
        let taken = format!("{start}{}]", self.held.iter().filter(|(name, _)| name.starts_with(&start)).count() + 1);
        self.held.push((taken.clone(), value.into()));
        taken
    }

    pub fn show(&self, text: &str) -> String {
        self.held.iter().fold(text.to_string(), |text, (name, value)| text.replace(name, value))
    }
}

pub fn tidy(text: &str) -> String {
    let text = if SECRET.found(text) { "something private" } else { text };
    let hidden = MASKS.iter().fold(text.to_string(), |text, (kind, shape)| shape.sub(&format!("[{kind}]"), &text));
    cut(&hidden, 300).to_string()
}

fn log_place() -> PathBuf {
    store::at("activity.jsonl")
}

fn spelled(line: &Map<String, Value>) -> String {
    let parts: Vec<String> = line.iter().map(|(key, value)| format!("{}: {value}", Value::from(key.as_str()))).collect();
    format!("{{{}}}", parts.join(", "))
}

pub fn seal(line: &Map<String, Value>) -> String {
    let sorted: BTreeMap<_, _> = line.iter().filter(|(key, _)| *key != "seal").collect();
    let sorted: Map<String, Value> = sorted.into_iter().map(|(key, value)| (key.clone(), value.clone())).collect();
    Sha256::digest(spelled(&sorted)).iter().take(12).map(|byte| format!("{byte:02x}")).collect()
}

fn last_line() -> Map<String, Value> {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut log = fs::File::open(log_place())?;
        let size = log.metadata()?.len();
        log.seek(SeekFrom::Start(size.saturating_sub(4000)))?;
        let mut held = Vec::new();
        log.read_to_end(&mut held)?;
        Ok(held)
    };
    let held = read().unwrap_or_default();
    String::from_utf8_lossy(&held).trim().lines().last().and_then(|line| serde_json::from_str(line).ok()).unwrap_or_default()
}

pub fn log(what: &str, result: &str, request: &str) {
    let _writing = WRITING.lock().unwrap_or_else(|held| held.into_inner());
    let mut line = Map::new();
    let before = last_line().get("seal").and_then(Value::as_str).unwrap_or("").to_string();
    for (key, value) in [("at", Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()), ("asked", tidy(request)), ("did", tidy(what)), ("result", tidy(result)), ("before", before)] {
        line.insert(key.into(), value.into());
    }
    line.insert("seal".into(), seal(&line).into());
    let place = log_place();
    let write = || -> std::io::Result<()> {
        fs::create_dir_all(parent_of(&place))?;
        fs::OpenOptions::new().create(true).append(true).open(&place)?.write_all(format!("{}\n", spelled(&line)).as_bytes())
    };
    if let Err(error) = write() {
        eprintln!("The activity log couldn't be written: {error}");
    }
}

pub fn read_log() -> Vec<Map<String, Value>> {
    fs::read_to_string(log_place()).unwrap_or_default().lines().map(|line| serde_json::from_str(line).unwrap_or_default()).collect()
}

fn part<'t>(line: &'t Map<String, Value>, key: &str) -> &'t str {
    line.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn untouched(lines: &[Map<String, Value>]) -> bool {
    lines.iter().enumerate().all(|(place, line)| part(line, "seal") == seal(line) && (place == 0 || part(line, "before") == part(&lines[place - 1], "seal")))
}

pub fn trim_log() {
    let _writing = WRITING.lock().unwrap_or_else(|held| held.into_inner());
    let (lines, oldest) = (read_log(), (Local::now() - Duration::days(KEPT_DAYS)).format("%Y-%m-%dT%H:%M:%S").to_string());
    let kept: String = lines.iter().filter(|line| part(line, "at") > oldest.as_str()).map(|line| spelled(line) + "\n").collect();
    if lines.iter().any(|line| part(line, "at") <= oldest.as_str()) {
        let fresh = log_place().with_extension("tmp");
        if fs::write(&fresh, kept).and_then(|()| fs::rename(&fresh, log_place())).is_err() {
            eprintln!("The activity log couldn't be shortened");
        }
    }
}

pub fn copy_log() -> Res<PathBuf> {
    let made = fresh(&known("documents").join(format!("Zephyr activity {}.txt", Local::now().format("%Y-%m-%d"))))?;
    let lines: Vec<String> = read_log().iter().map(|line| format!("{}\nAsked: {}\nDid: {}\nResult: {}", part(line, "at").replace('T', " "), part(line, "asked"), part(line, "did"), part(line, "result"))).collect();
    fs::write(&made, lines.join("\n\n")).map_err(Fault::Disk)?;
    Ok(made)
}
