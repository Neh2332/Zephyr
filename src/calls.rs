use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use chrono::{Datelike, NaiveDateTime};

use crate::alerts;
use crate::fault::Res;
use crate::py::Matcher;
use crate::rx;
use crate::safe::{name_of, stem_of};
use crate::store;
use crate::tables::calls::{SPOKEN, STARTED, WORDS};

pub fn recent(folder: &Path, name: &str, most: usize) -> Vec<PathBuf> {
    let fits = |path: &PathBuf| name_of(path).strip_prefix(name).is_some_and(|rest| rest.starts_with(' ') && rest.ends_with(".md"));
    let mut found: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|one| one.path()).filter(fits).collect();
    found.sort_by(|one, other| other.cmp(one));
    found.truncate(most);
    found
}

pub fn recent_calls(most: usize) -> Vec<PathBuf> {
    recent(&store::at("calls"), "Call", most)
}

pub fn plain_clock(at: NaiveDateTime) -> String {
    at.format("%-I:%M %p").to_string()
}

pub fn spell_start(path: &Path) -> String {
    let stem = stem_of(path);
    let Some(began) = STARTED.search(&stem).and_then(|found| NaiveDateTime::parse_from_str(found.at(0), "%Y-%m-%d %H.%M.%S").ok()) else { return stem };
    let now = alerts::now();
    let day = match (now.date() - began.date()).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ if began.year() == now.year() => began.format("%A, %B %-d").to_string(),
        _ => began.format("%A, %B %-d, %Y").to_string(),
    };
    format!("{day} at {}", plain_clock(began))
}

#[derive(Default, Debug, PartialEq)]
pub struct Notes {
    pub length: String,
    pub parts: Vec<(String, Vec<(bool, String)>)>,
    pub said: Vec<(String, String, String)>,
}

pub fn read_notes(path: &Path) -> Res<Notes> {
    let text = fs::read_to_string(path)?.replace("\r\n", "\n");
    let (top, spoken) = text.split_once("\n## Transcript\n").unwrap_or((&text, ""));
    let mut notes = Notes::default();
    for line in top.lines().skip(1).map(str::trim).filter(|line| !line.is_empty()) {
        if line.starts_with('#') {
            notes.parts.push((line.trim_start_matches(['#', ' ']).into(), Vec::new()));
        } else if notes.parts.is_empty() && rx!(r"\d+ minutes?").is(line) {
            notes.length = line.into();
        } else {
            if notes.parts.is_empty() {
                notes.parts.push(("Summary".into(), Vec::new()));
            }
            let bullet = rx!(r"(?:[-*•]|\d+[.)])\s+(.*)").front(line);
            let held = (bullet.is_some(), bullet.map_or(line, |found| found.at(1)).to_string());
            if let Some(last) = notes.parts.last_mut() {
                last.1.push(held);
            }
        }
    }
    notes.parts.retain(|part| !part.1.is_empty());
    for found in SPOKEN.each(spoken) {
        let (at, who, text) = (found.at(1), found.at(2), found.at(3));
        match notes.said.last_mut() {
            Some(last) if last.1 == who => last.2 = format!("{} {text}", last.2),
            _ => notes.said.push((at.strip_prefix("0:").unwrap_or(at).into(), who.into(), text.into())),
        }
    }
    Ok(notes)
}

pub fn same_words(mine: &str, theirs: &str) -> bool {
    let (mine, theirs) = (mine.to_lowercase(), theirs.to_lowercase());
    let (said, heard) = (WORDS.all(&mine), WORDS.all(&theirs));
    if said.is_empty() || heard.is_empty() {
        return false;
    }
    let shared = Matcher::new(&said, &heard, false).blocks().iter().map(|one| one.2).sum::<usize>() as f64 / said.len() as f64;
    let (flat, other): (Vec<char>, Vec<char>) = (said.concat().chars().collect(), heard.concat().chars().collect());
    let close = Matcher::new(&flat, &other, false).blocks().iter().map(|one| one.2).filter(|size| *size > 2).sum::<usize>() as f64 / flat.len() as f64;
    shared >= 0.6 || close >= 0.75
}

pub struct Call {
    pub path: PathBuf,
    pub title: Mutex<String>,
    began: Instant,
    spoke: Mutex<Instant>,
    lines: Mutex<Vec<(String, String, String)>>,
}

fn written(line: &(String, String, String)) -> String {
    format!("[{}] {}: {}", line.0, line.1, line.2)
}

impl Call {
    pub fn new() -> Res<Self> {
        let now = alerts::now();
        Self::begin(&store::at("calls"), "Call", format!("# Call on {} at {}", now.format("%A, %B %-d"), plain_clock(now)))
    }

    pub fn begin(folder: &Path, name: &str, title: String) -> Res<Self> {
        fs::create_dir_all(folder)?;
        let path = folder.join(format!("{name} {}.md", alerts::now().format("%Y-%m-%d %H.%M.%S")));
        fs::write(&path, format!("{title}\n\n## Transcript\n\n"))?;
        Ok(Self { path, title: Mutex::new(title), began: Instant::now(), spoke: Mutex::new(Instant::now()), lines: Mutex::default() })
    }

    pub fn length(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }

    pub fn add(&self, who: &str, text: &str) {
        let spent = self.length() as u64;
        let line = (format!("{}:{:02}:{:02}", spent / 3600, spent % 3600 / 60, spent % 60), who.to_string(), text.to_string());
        let mut lines = self.lines.lock().unwrap();
        if let Err(error) = fs::OpenOptions::new().append(true).open(&self.path).and_then(|mut notes| write!(notes, "{}\n\n", written(&line))) {
            eprintln!("The call notes couldn't be written: {error}");
        }
        lines.push(line);
        if who != "Zephyr" {
            *self.spoke.lock().unwrap() = Instant::now();
        }
    }

    pub fn spoke_at(&self) -> Instant {
        *self.spoke.lock().unwrap()
    }

    pub fn spoken(&self) -> usize {
        self.lines.lock().unwrap().len()
    }

    pub fn since(&self, place: usize) -> (Vec<(String, String)>, usize) {
        let lines = self.lines.lock().unwrap();
        (lines.iter().skip(place).map(|line| (line.1.clone(), line.2.clone())).collect(), lines.len())
    }

    pub fn recent(&self, letters: usize) -> String {
        let lines = self.lines.lock().unwrap();
        let text = lines[lines.len().saturating_sub(30)..].iter().map(|line| format!("{}: {}", line.1, line.2)).collect::<Vec<_>>().join("\n");
        text.chars().skip(text.chars().count().saturating_sub(letters)).collect()
    }

    pub fn transcript(&self) -> String {
        let mut joined: Vec<(String, String)> = Vec::new();
        for (_, who, text) in self.lines.lock().unwrap().iter() {
            match joined.last_mut() {
                Some(last) if last.0 == *who => last.1 = format!("{} {text}", last.1),
                _ => joined.push((who.clone(), text.clone())),
            }
        }
        joined.into_iter().map(|(who, text)| format!("{who}: {text}")).collect::<Vec<_>>().join("\n")
    }

    pub fn finish(&self, notes: &str) -> Res<()> {
        let minutes = ((self.length() / 60.0).round_ties_even() as u64).max(1);
        let lines = self.lines.lock().unwrap();
        let spoken = lines.iter().map(written).collect::<Vec<_>>().join("\n\n");
        let text = format!("{}\n\n{minutes} minute{}\n\n{}\n\n## Transcript\n\n{spoken}\n", self.title.lock().unwrap(), if minutes > 1 { "s" } else { "" }, notes.trim());
        let fresh = self.path.with_extension("tmp");
        fs::write(&fresh, text)?;
        Ok(fs::rename(&fresh, &self.path)?)
    }

    pub fn discard(&self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_survive_being_written_and_read() {
        let home = std::env::temp_dir().join(format!("zephyr-calls-{}", std::process::id()));
        let call = Call::begin(&home, "Call", "# Call".into()).unwrap();
        for (who, text) in [("Me", "hello"), ("Me", "there"), ("Them", "hi")] {
            call.add(who, text);
        }
        assert_eq!((call.transcript(), call.recent(8)), ("Me: hello there\nThem: hi".into(), "Them: hi".into()));
        call.finish("## Summary\nTalked.\n\n## To do\n- Me: send it\n").unwrap();
        let notes = read_notes(&recent(&home, "Call", 5)[0]).unwrap();
        assert_eq!(notes.length, "1 minute");
        assert_eq!(notes.parts, [("Summary".into(), vec![(false, "Talked.".into())]), ("To do".into(), vec![(true, "Me: send it".into())])]);
        assert_eq!(notes.said, [("00:00".into(), "Me".into(), "hello there".into()), ("00:00".into(), "Them".into(), "hi".into())]);
        assert!(spell_start(&call.path).starts_with("Today at "));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn an_echo_is_noticed() {
        assert!(same_words("we should ship it", "we should ship it on friday") && !same_words("open notepad", "the weather is nice today"));
    }
}
