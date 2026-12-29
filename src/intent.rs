use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;

use chrono::NaiveDateTime;
use serde_json::json;

use crate::addressee::{self, Before};
use crate::py::{ratio, squish, unique};
use crate::rx;
use crate::store;
pub use crate::tables::intent::*;

pub fn flat(text: &str) -> String {
    let text = squish(&rx!(r"[^\w\s']").sub(" ", &text.to_lowercase().replace('\u{2019}', "'")));
    OPENERS.sub("", &STUTTER.swap(&text, |found| found.at(1).into()))
}

pub fn parts(text: &str) -> Vec<String> {
    let mut found = vec![flat(text)];
    found.extend(rx!(r"[.?!;:]+(?:\s+|$)").split(text).into_iter().map(flat));
    unique(found.into_iter().filter(|part| !part.is_empty()))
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

#[derive(Default)]
pub struct Around {
    pub company: bool,
    pub friend: String,
    pub newest: bool,
}

pub struct Ear {
    pub on: bool,
    pub skipped: VecDeque<Skipped>,
    used: Option<(Instant, String)>,
    rated: Option<(String, f64)>,
    yes: Vec<String>,
    place: PathBuf,
}

impl Ear {
    pub fn new(place: PathBuf) -> Self {
        let yes = store::read_json(&place)["yes"].as_array().into_iter().flatten().filter_map(|said| said.as_str()).map(String::from).collect();
        Self { on: true, skipped: VecDeque::new(), used: None, rated: None, yes, place }
    }

    pub fn used(&mut self) {
        self.used_for("");
    }

    pub fn used_for(&mut self, request: &str) {
        self.used = Some((Instant::now(), flat(request)));
    }

    pub fn used_within(&self, seconds: u64) -> bool {
        self.used.as_ref().is_some_and(|(at, _)| at.elapsed().as_secs() < seconds)
    }

    pub fn used_after(&self, moment: Instant) -> bool {
        self.used.as_ref().is_some_and(|(at, _)| *at > moment)
    }

    pub fn unsure(&self, text: &str) -> bool {
        self.on && self.rated.as_ref().is_some_and(|(said, rate)| said == text && *rate < SURE)
    }

    pub fn score(&self, text: &str, around: &Around) -> f64 {
        let friend = flat(&around.friend);
        let last = self.used.as_ref().filter(|(at, request)| around.newest && !request.is_empty() && at.elapsed().as_secs() < ZEPHYRS_TURN as u64);
        let before = match last {
            Some((_, request)) => Before::Zephyr(request),
            None if friend.is_empty() => Before::Nothing,
            None => Before::Friend(&friend),
        };
        if around.company {
            return addressee::rate(before, &flat(text));
        }
        let phrases = rx!(r"[.?!;:]+(?:\s+|$)|,").split(text).into_iter().map(flat).filter(|part| part.split(' ').count() > 2);
        unique(parts(text).into_iter().chain(phrases)).iter().map(|part| addressee::rate(before, part)).fold(f64::MIN, f64::max)
    }

    pub fn for_me(&mut self, text: &str, around: &Around) -> bool {
        if !self.on {
            return true;
        }
        let score = self.score(text, around);
        self.rated = Some((text.into(), score));
        let cut = if around.company { IN_COMPANY } else if self.used_within(WARM as u64) { IN_USE } else { ALONE };
        let mine = score > cut
            || self.skipped.iter().any(|line| line.heard.elapsed().as_secs() < SAID_AGAIN as u64 && alike(text, &line.text))
            || self.yes.iter().any(|said| alike(text, said))
            || !around.company && parts(text).iter().any(|part| PLAINLY.starts(part));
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
        self.used_for(text);
    }

    pub fn forget(&mut self) {
        self.yes.clear();
        self.skipped.clear();
        store::write_json(&self.place, &json!({ "yes": [] }));
    }
}
