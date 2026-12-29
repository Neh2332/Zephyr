use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Instant;

use chrono::NaiveDateTime;
use serde_json::json;

use crate::py::{ratio, squish, unique};
use crate::rx;
use crate::store;
pub use crate::tables::intent::*;

static WEIGHTS: LazyLock<(Vec<f32>, f32)> = LazyLock::new(|| {
    let held = include_bytes!("intent.bin");
    (held[4..].as_chunks::<2>().0.iter().map(|pair| half(u16::from_le_bytes([pair[0], pair[1]]))).collect(), f32::from_le_bytes([held[0], held[1], held[2], held[3]]))
});

fn half(bits: u16) -> f32 {
    let (sign, power, rest) = (if bits >> 15 == 1 { -1.0 } else { 1.0 }, (bits >> 10 & 31) as i32, (bits & 1023) as f32);
    sign * if power == 0 { rest * 2f32.powi(-24) } else { (1.0 + rest / 1024.0) * 2f32.powi(power - 15) }
}

pub fn flat(text: &str) -> String {
    let text = squish(&rx!(r"[^\w\s']").sub(" ", &text.to_lowercase().replace('\u{2019}', "'")));
    OPENERS.sub("", &STUTTER.swap(&text, |found| found.at(1).into()))
}

pub fn parts(text: &str) -> Vec<String> {
    let mut found = if text.split_whitespace().count() < 14 { vec![flat(text)] } else { Vec::new() };
    for sentence in rx!(r"[.?!;:]+(?:\s+|$)").split(text) {
        found.push(flat(sentence));
        if sentence.contains(',') {
            found.extend(sentence.split(',').map(flat).filter(|piece| piece.split_whitespace().count() > 2));
        }
    }
    let found = unique(found.into_iter().filter(|part| !part.is_empty()));
    if found.is_empty() { vec![String::new()] } else { found }
}

fn traits(part: &str) -> Vec<usize> {
    let words: Vec<&str> = std::iter::once("<").chain(part.split_whitespace().take(40)).chain([">"]).collect();
    let mut found: Vec<String> = (1..=3).flat_map(|count| words.windows(count).map(|run| run.join("_")).collect::<Vec<_>>()).collect();
    found.push(format!("s:{}", words[1..words.len().min(3)].join("_")));
    found.push(format!("s:{}", words[1..words.len().min(4)].join("_")));
    found.push(format!("n:{}", (words.len() - 2).min(12)));
    for word in &words[1..words.len() - 1] {
        let word: Vec<char> = format!("^{word}$").chars().collect();
        found.extend((0..word.len().saturating_sub(3).max(1)).map(|at| format!("c:{}", word[at..word.len().min(at + 4)].iter().collect::<String>())));
    }
    let mut spots: Vec<usize> = found.iter().map(|name| crc32fast::hash(name.as_bytes()) as usize % SIZE as usize).collect();
    spots.sort_unstable();
    spots.dedup();
    spots
}

pub fn rate(part: &str) -> f64 {
    let spots = traits(part);
    let (weights, bias) = &*WEIGHTS;
    spots.iter().map(|spot| weights[*spot] as f64).sum::<f64>() / (spots.len() as f64).sqrt() + *bias as f64
}

pub fn score(text: &str) -> f64 {
    parts(text).iter().map(|part| rate(part)).fold(f64::MIN, f64::max)
}

pub fn alike(one: &str, other: &str) -> bool {
    ratio(&flat(one), &flat(other)) > 0.8
}

#[derive(Clone, Debug)]
pub struct Skipped {
    pub text: String,
    pub heard: Instant,
    pub at: NaiveDateTime,
}

pub struct Ear {
    pub on: bool,
    pub skipped: VecDeque<Skipped>,
    lines: VecDeque<(Instant, f64)>,
    used_at: Option<Instant>,
    yes: Vec<String>,
    place: PathBuf,
}

impl Ear {
    pub fn new(place: PathBuf) -> Self {
        let yes = store::read_json(&place)["yes"].as_array().into_iter().flatten().filter_map(|said| said.as_str()).map(String::from).collect();
        Self { on: true, skipped: VecDeque::new(), lines: VecDeque::new(), used_at: None, yes, place }
    }

    pub fn used(&mut self) {
        self.used_at = Some(Instant::now());
        self.lines.clear();
    }

    pub fn used_within(&self, seconds: u64) -> bool {
        self.used_at.is_some_and(|at| at.elapsed().as_secs() < seconds)
    }

    pub fn for_me(&mut self, text: &str) -> bool {
        if !self.on {
            return true;
        }
        let score = score(text);
        let chatty = self.lines.iter().filter(|(at, rated)| *rated < -1.0 && at.elapsed().as_secs() < CHAT_MEMORY as u64).count();
        let warm = self.used_at.is_some_and(|at| at.elapsed().as_secs() < WARM as u64);
        let cut = if warm && chatty < 3 { IN_USE } else if chatty > 1 { IN_CHAT } else { ALONE };
        let mine = score > cut
            || self.skipped.iter().any(|line| line.heard.elapsed().as_secs() < SAID_AGAIN as u64 && alike(text, &line.text))
            || parts(text).iter().any(|part| PLAINLY.starts(part))
            || self.yes.iter().any(|said| alike(text, said));
        self.lines.push_back((Instant::now(), score));
        if self.lines.len() > 3 {
            self.lines.pop_front();
        }
        if !mine {
            self.skipped.push_back(Skipped { text: text.into(), heard: Instant::now(), at: crate::alerts::now() });
            if self.skipped.len() > 20 {
                self.skipped.pop_front();
            }
        }
        mine
    }

    pub fn mine(&mut self, text: &str) {
        self.skipped.retain(|line| line.text != text);
        self.yes.retain(|said| said != text);
        self.yes.push(text.into());
        let extra = self.yes.len().saturating_sub(KEPT as usize);
        self.yes.drain(..extra);
        store::write_json(&self.place, &json!({ "yes": self.yes }));
        self.used();
    }

    pub fn forget(&mut self) {
        self.yes.clear();
        self.skipped.clear();
        store::write_json(&self.place, &json!({ "yes": [] }));
    }
}
