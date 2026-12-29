use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::fault::{Fault, Res, wrong};
use crate::py::{cut, squish, trim, unique};
use crate::re::{Re, escape};
use crate::rx;
use crate::safe::{self, Entry, changed_at, ending, local_time, name_of, parent_of, stem_of, suffix_of};
pub use crate::tables::files::*;

pub type Tick<'t> = &'t dyn Fn() -> Res<()>;

pub fn kind_of(path: &Path) -> &'static str {
    let end = ending(path);
    KINDS.iter().find(|(_, ends)| ends.contains(&end.as_str())).map_or("", |(kind, _)| kind)
}

pub fn called(kind: &str) -> &'static str {
    CALLED.iter().find(|(name, _)| *name == kind).map_or("", |(_, words)| words)
}

pub fn kind_said(text: &str) -> &'static str {
    static SHAPES: std::sync::LazyLock<Vec<Re>> = std::sync::LazyLock::new(|| CALLED.iter().map(|(_, words)| Re::of(format!(r"\b(?:{words})\b"), "i")).collect());
    CALLED.iter().zip(SHAPES.iter()).find(|(_, shape)| shape.found(text)).map_or("", |((kind, _), _)| kind)
}

pub fn words_of(text: &str) -> Vec<String> {
    let mut last = ' ';
    let mut spaced = String::with_capacity(text.len() + 8);
    for letter in text.chars() {
        if last.is_ascii_lowercase() && letter.is_ascii_uppercase() {
            spaced.push(' ');
        }
        spaced.push(letter);
        last = letter;
    }
    spaced.to_lowercase().split(|letter: char| !letter.is_ascii_lowercase() && !letter.is_ascii_digit()).filter(|word| !word.is_empty()).map(String::from).collect()
}

pub fn telling(text: &str) -> Vec<String> {
    words_of(text).into_iter().filter(|word| !SMALL.contains(&word.as_str())).collect()
}

pub fn whole_path(text: &str) -> Option<PathBuf> {
    let text = trim(text, " '\"");
    if rx!(r"[a-z]:[\\/]", "i").starts(text) || cfg!(not(windows)) && text.starts_with('/') {
        return Some(text.into());
    }
    text.strip_prefix("~/").map(|rest| crate::store::home().join(rest))
}

fn place_in(text: &str, before: &str) -> Option<&'static str> {
    PLACES.iter().map(|(name, _)| *name).find(|name| Re::of(format!("{before}{}s?\\b", &name[..name.len() - 1]), "i").found(text))
}

pub fn folder(text: &str) -> Res<PathBuf> {
    if let Some(path) = whole_path(text) {
        let path = safe::check(&path)?;
        return if path.is_dir() { Ok(path) } else { wrong("That folder doesn't exist") };
    }
    let said = trim(&text.to_lowercase(), " '\"").to_string();
    let place = place_in(&said, r"\b");
    let rest: Vec<String> = telling(&said).into_iter().filter(|word| !place.is_some_and(|place| word == place || *word == place[..place.len() - 1])).collect();
    if let (Some(place), true) = (place, rest.is_empty()) {
        return safe::check(&safe::known(place));
    }
    let homes = place.map_or_else(safe::roots, |place| vec![safe::known(place)]);
    homes
        .iter()
        .flat_map(|root| fs::read_dir(root).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(|path| {
            let have = words_of(&name_of(path));
            !rest.is_empty() && rest.iter().all(|word| have.contains(word)) && path.is_dir() && safe::why_not(path).is_empty()
        })
        .min_by_key(|path| name_of(path).chars().count())
        .ok_or_else(|| Fault::Wrong(format!("I can't find a folder called {}", cut(text.trim(), 50))))
}

pub fn score(wanted: &[String], stem: &str) -> f64 {
    let low = stem.to_lowercase();
    if wanted.is_empty() || !wanted.iter().any(|word| low.contains(cut(word, 4))) {
        return 0.0;
    }
    let have = words_of(stem);
    let joined = have.concat();
    let like = |word: &String| {
        if have.contains(word) {
            1.0
        } else if word.len() > 3 && joined.contains(word.as_str()) {
            0.7
        } else if word.len() > 3 && have.iter().any(|name| name.starts_with(&word[..word.len() - 1])) {
            0.6
        } else {
            0.0
        }
    };
    wanted.iter().map(like).sum::<f64>() / wanted.len() as f64
}

pub type Selected<'t> = &'t dyn Fn() -> Vec<PathBuf>;

pub fn find(text: &str, kind: &str, most: usize, selected: Selected) -> Res<Vec<PathBuf>> {
    let text = trim(text, " '\"");
    if let Some(path) = whole_path(text) {
        let path = safe::check(&path)?;
        return if path.is_file() { Ok(vec![path]) } else { wrong("That file doesn't exist") };
    }
    if rx!(r"[^|]+\.[a-z0-9]{2,4}", "i").is(text) {
        let low = text.to_lowercase();
        let mut same: Vec<Entry> = safe::listing(&safe::roots()).into_iter().filter(|entry| entry.name.to_lowercase() == low).collect();
        if !same.is_empty() {
            same.sort_by(|one, other| other.at.total_cmp(&one.at));
            return Ok(same.into_iter().take(most).map(|entry| entry.path).collect());
        }
    }
    let kind = if kind.is_empty() { kind_said(text) } else { kind };
    let kind = if kind == "text" { "" } else { kind };
    let exact = rx!(r"\.[a-z0-9]{2,4}$", "i").search(text).map_or(String::new(), |found| found.at(0).to_lowercase());
    static NAMED: std::sync::LazyLock<Re> = std::sync::LazyLock::new(|| Re::of(format!(r"\b(?:{})\b", CALLED.iter().map(|one| one.1).collect::<Vec<_>>().join("|")), "i"));
    let bare = NAMED.sub(" ", text.get(..text.len() - exact.len()).unwrap_or(text));
    let place = PLACES.iter().map(|one| one.0).find(|name| Re::of(format!(r"\b(?:in|on|from) (?:my |the )?{name}\b"), "i").found(text));
    let mut wanted: Vec<String> = telling(&bare).into_iter().filter(|word| Some(word.as_str()) != place).collect();
    if wanted.is_empty() && NOW.found(text) {
        let chosen = selected().iter().map(|path| safe::check(path)).collect::<Res<Vec<_>>>()?;
        let good: Vec<PathBuf> = chosen.into_iter().filter(|path| kind.is_empty() || kind_of(path) == kind).collect();
        if !good.is_empty() {
            return Ok(good);
        }
    }
    if wanted.is_empty() && !LATEST.found(text) && place.is_none() {
        wanted = telling(text);
    }
    let ends: Vec<&str> = if exact.is_empty() { KINDS.iter().find(|one| one.0 == kind).map_or(Vec::new(), |one| one.1.to_vec()) } else { vec![&exact] };
    let homes = place.map_or_else(safe::roots, |place| vec![safe::known(place)]);
    let mut found: Vec<(f64, Entry)> = safe::listing(&homes)
        .into_iter()
        .filter(|entry| (ends.is_empty() || ends.contains(&ending(&entry.path).as_str())) && !safe::SIGN_INS.found(&entry.name))
        .map(|entry| (if wanted.is_empty() { 1.0 } else { score(&wanted, &stem_of(&entry.path)) }, entry))
        .filter(|(value, _)| *value >= 0.6)
        .collect();
    found.sort_by(|one, other| other.0.total_cmp(&one.0).then(other.1.at.total_cmp(&one.1.at)));
    Ok(unique(found.into_iter().take(most * 2).map(|(_, entry)| entry.path)).into_iter().take(most).collect())
}

pub fn one(text: &str, kind: &str, selected: Selected) -> Res<PathBuf> {
    let named = cut(text.trim(), 60);
    find(text, kind, 8, selected)?.into_iter().next().ok_or_else(|| Fault::Wrong(format!("I can't find {}", if named.is_empty() { "that file" } else { named })))
}

pub fn spell(path: &Path) -> String {
    let bytes = fs::metadata(path).map_or(0, |held| held.len());
    let size = if bytes > 1_000_000 { format!("{:.1} MB", bytes as f64 / 1e6) } else { format!("{} KB", (bytes / 1000).max(1)) };
    format!("{} ({}, {}, {size})", name_of(path), name_of(&parent_of(path)), local_time(changed_at(path)).format("%d %b %Y"))
}

pub type Pairs = Vec<(PathBuf, PathBuf)>;

pub fn rename(paths: &[PathBuf], how: &str) -> Res<Pairs> {
    let how = how.trim();
    let swap = if rx!("replace ", "i").starts(how) { rx!("(?:replace )?(.+?) (?:with|to|->) (.*)", "i").full(how).map(|found| (Re::of(escape(found.at(1)), "i"), found.at(2).to_string())) } else { None };
    let mut sorted = paths.to_vec();
    sorted.sort_by(|one, other| changed_at(one).total_cmp(&changed_at(other)).then_with(|| name_of(one).to_lowercase().cmp(&name_of(other).to_lowercase())));
    let wide = paths.len().to_string().len().max(2);
    let mut pairs = Vec::new();
    for (place, path) in sorted.into_iter().enumerate() {
        let (number, own, suffix) = (format!("{:0wide$}", place + 1), stem_of(&path), suffix_of(&path));
        let mut stem = match &swap {
            Some((from, to)) => from.sub(to, &own),
            None if how.contains('{') => how.replace("{n}", &number).replace("{name}", &own).replace("{date}", &local_time(changed_at(&path)).format("%Y-%m-%d").to_string()),
            None if paths.len() == 1 => how.to_string(),
            None => format!("{how} {number}"),
        };
        if !suffix.is_empty() && stem.to_lowercase().ends_with(&suffix.to_lowercase()) {
            stem.truncate(stem.len() - suffix.len());
        }
        let target = path.with_file_name(safe::named(&stem)? + &suffix);
        if target != path {
            pairs.push((path, target));
        }
    }
    Ok(pairs)
}

fn low(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

pub fn shift(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)?;
    fs::remove_file(from)
}

pub fn shift_all(pairs: &[(PathBuf, PathBuf)]) -> Res<Pairs> {
    let mut done = Vec::new();
    let mut each = |before: &PathBuf, after: &PathBuf| -> Res<()> {
        safe::check(before)?;
        safe::check(after)?;
        fs::create_dir_all(parent_of(after))?;
        let after = if after.exists() && low(after) != low(before) { safe::fresh(after)? } else { after.clone() };
        shift(before, &after)?;
        done.push((before.clone(), after));
        Ok(())
    };
    let failed = pairs.iter().find_map(|(before, after)| each(before, after).err());
    match failed {
        Some(error) => {
            put_back(&done);
            Err(error)
        }
        None => Ok(done),
    }
}

pub fn put_back(pairs: &[(PathBuf, PathBuf)]) {
    for (before, after) in pairs.iter().rev() {
        if after.exists() && (!before.exists() || low(before) == low(after)) && fs::create_dir_all(parent_of(before)).and_then(|()| shift(after, before)).is_err() {
            eprintln!("A file couldn't be put back");
        }
        let home = parent_of(after);
        if home != parent_of(before) {
            let _ = fs::remove_dir(home);
        }
    }
}

pub fn sort_folder(place: &Path, how: &str) -> Res<Pairs> {
    let mut pairs = Vec::new();
    for path in fs::read_dir(place)?.flatten().map(|entry| entry.path()) {
        if !path.is_file() || !safe::why_not(&path).is_empty() || name_of(&path).to_lowercase() == "desktop.ini" || [".crdownload", ".part", ".tmp", ".lnk", ".url"].contains(&ending(&path).as_str()) {
            continue;
        }
        let program = safe::is_program(&path);
        let home = if how.contains("date") || how.contains("month") {
            local_time(changed_at(&path)).format("%Y-%m").to_string()
        } else {
            let kind = kind_of(&path);
            SORTED.iter().find(|one| one.0 == kind).map_or(if program { "Programs" } else { "Other" }, |one| one.1).to_string()
        };
        let target = parent_of(&path).join(home).join(name_of(&path));
        let target = if program { target } else { safe::fresh(&target)? };
        if !target.exists() {
            pairs.push((path, target));
        }
    }
    Ok(pairs)
}

pub fn same_files(place: &Path, tick: Tick) -> Res<Vec<Vec<PathBuf>>> {
    let mut sizes: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for entry in safe::walk(place) {
        if entry.size > 0 && !safe::SIGN_INS.found(&entry.name) {
            sizes.entry(entry.size).or_default().push(entry.path);
        }
    }
    let mut groups: HashMap<Vec<u8>, Vec<PathBuf>> = HashMap::new();
    for path in sizes.into_values().filter(|paths| paths.len() > 1).flatten() {
        tick()?;
        let mut digest = Sha256::new();
        if fs::File::open(&path).and_then(|mut source| io::copy(&mut source, &mut digest)).is_ok() {
            groups.entry(digest.finalize().to_vec()).or_default().push(path);
        }
    }
    let mut found: Vec<Vec<PathBuf>> = groups.into_values().filter(|paths| paths.len() > 1).collect();
    for paths in &mut found {
        paths.sort_by(|one, other| changed_at(one).total_cmp(&changed_at(other)));
    }
    found.sort();
    Ok(found)
}

fn zipped(error: zip::result::ZipError) -> Fault {
    match error {
        zip::result::ZipError::Io(error) => Fault::Disk(error),
        other => Fault::Wrong(format!("That zip file can't be used ({other})")),
    }
}

pub fn pack(paths: &[PathBuf], target: &Path) -> Res<()> {
    let mut bundle = zip::ZipWriter::new(fs::File::create_new(target)?);
    let mut names: HashMap<String, usize> = HashMap::new();
    for path in paths {
        let count = names.entry(name_of(path)).or_default();
        *count += 1;
        let name = if *count == 1 { name_of(path) } else { format!("{} ({count}){}", stem_of(path), suffix_of(path)) };
        bundle.start_file(name, zip::write::SimpleFileOptions::default().large_file(true)).map_err(zipped)?;
        io::copy(&mut fs::File::open(path)?, &mut bundle)?;
    }
    bundle.finish().map_err(zipped)?;
    Ok(())
}

pub fn unpack(path: &Path, tick: Tick) -> Res<Vec<PathBuf>> {
    let plain = path.with_extension("");
    let home = safe::fresh(&if plain.exists() { path.with_file_name(format!("{} unpacked", stem_of(path))) } else { plain })?;
    let mut bundle = zip::ZipArchive::new(io::BufReader::new(fs::File::open(path)?)).map_err(zipped)?;
    let total: u64 = (0..bundle.len()).filter_map(|at| bundle.by_index_raw(at).ok().map(|item| item.size())).sum();
    if total > 2_000_000_000 || bundle.len() > 5000 {
        return wrong(format!("{} is too large to unpack", name_of(path)));
    }
    let mut made = Vec::new();
    for at in 0..bundle.len() {
        let Ok(mut item) = bundle.by_index(at) else { continue };
        let name = item.name().replace('\\', "/");
        let parts = name.split('/').filter(|part| !["", ".", ".."].contains(part) && !part.contains(':')).map(safe::named).collect::<Res<Vec<_>>>()?;
        if item.is_dir() || item.encrypted() || parts.last().is_none_or(|last| safe::is_program(Path::new(last))) {
            continue;
        }
        tick()?;
        let target = safe::fresh(&parts.iter().fold(home.clone(), |path, part| path.join(part)))?;
        fs::create_dir_all(parent_of(&target))?;
        let limit = item.size();
        io::copy(&mut io::Read::take(&mut item, limit), &mut fs::File::create_new(&target)?)?;
        made.push(target);
    }
    if made.is_empty() { wrong(format!("There is nothing I can unpack in {}", name_of(path))) } else { Ok(made) }
}

pub fn plain_text(path: &Path) -> Res<String> {
    let held = fs::read(path)?;
    if held.starts_with(&[0xff, 0xfe]) || held.starts_with(&[0xfe, 0xff]) {
        let little = held[0] == 0xff;
        let units: Vec<u16> = held[2..].as_chunks::<2>().0.iter().map(|pair| if little { u16::from_le_bytes([pair[0], pair[1]]) } else { u16::from_be_bytes([pair[0], pair[1]]) }).collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    if held.contains(&0) {
        return wrong(format!("{} isn't really text", name_of(path)));
    }
    Ok(match String::from_utf8(held) {
        Ok(text) => text.strip_prefix('\u{feff}').map(String::from).unwrap_or(text),
        Err(error) => error.as_bytes().iter().map(|byte| old_windows(*byte)).collect(),
    })
}

fn old_windows(byte: u8) -> char {
    const HIGH: [char; 32] = ['€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž', '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{fffd}', 'ž', 'Ÿ'];
    if (0x80..0xa0).contains(&byte) { HIGH[byte as usize - 0x80] } else { byte as char }
}

pub fn read_rows(path: &Path) -> Res<Vec<Vec<String>>> {
    let text = plain_text(path)?;
    let start: Vec<&str> = cut(&text, 4000).lines().filter(|line| !line.trim().is_empty()).collect();
    let steady = |mark: char| {
        let counts: Vec<usize> = start.iter().map(|line| line.matches(mark).count()).collect();
        let first = counts.first().copied().unwrap_or(0);
        (counts.iter().filter(|count| **count == first && first > 0).count(), first)
    };
    let mark = [',', ';', '\t', '|'].into_iter().rev().max_by_key(|mark| steady(*mark)).filter(|mark| steady(*mark).0 > 0).unwrap_or(',');
    Ok(split_rows(&text, mark).into_iter().filter(|row| row.iter().any(|cell| !cell.trim().is_empty())).collect())
}

pub fn split_rows(text: &str, mark: char) -> Vec<Vec<String>> {
    let mut reader = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(mark as u8).trim(csv::Trim::None).from_reader(text.as_bytes());
    reader.records().flatten().map(|row| row.iter().map(|cell| cell.trim_start_matches(' ').to_string()).collect()).collect()
}

pub struct Inside {
    pub found: Vec<(PathBuf, String)>,
    pub looked: usize,
    pub total: usize,
}

pub fn search_inside(text: &str, read: &dyn Fn(&Path) -> Res<String>, kind: &str, tick: Tick) -> Res<Inside> {
    let (wanted, until) = (telling(text), Instant::now() + Duration::from_secs(8));
    if wanted.is_empty() {
        return wrong("Say which words to look for");
    }
    let readable = ["pdf", "word", "spreadsheet", "slides", "text"];
    let mut listed: Vec<Entry> = safe::listing(&safe::roots())
        .into_iter()
        .filter(|entry| {
            let held = kind_of(&entry.path);
            (if kind.is_empty() { readable.contains(&held) } else { held == kind }) && entry.size < 20_000_000 && !safe::SIGN_INS.found(&entry.name)
        })
        .collect();
    listed.sort_by(|one, other| other.at.total_cmp(&one.at));
    let mut made = Inside { found: Vec::new(), looked: 0, total: listed.len() };
    for entry in listed {
        if Instant::now() > until || made.found.len() >= 6 {
            break;
        }
        tick()?;
        made.looked += 1;
        let Ok(inside) = read(&entry.path) else { continue };
        let low = inside.to_lowercase();
        if wanted.iter().all(|word| low.contains(word.as_str())) {
            let at = wanted.iter().filter_map(|word| low.find(word.as_str())).min().map_or(0, |at| low[..at].chars().count());
            let around: String = inside.chars().skip(at.saturating_sub(60)).take(100 + at.min(60)).collect();
            made.found.push((entry.path, squish(&around)));
        }
    }
    Ok(made)
}
