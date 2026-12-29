use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::json;

use crate::py::{capital, cut, squish, trim};
use crate::re::{Re, escape};
use crate::rx;
use crate::store;
pub use crate::tables::memory::SECRET;
use crate::tables::memory::{COMMON, DROP, FACT, KEEP, LONGEST, MOST, START, STORY};

pub fn words_of(text: &str) -> BTreeSet<String> {
    let low = text.to_lowercase().replace("'s", "");
    rx!("[a-z0-9]+")
        .all(&low)
        .into_iter()
        .filter(|word| word.len() > 2)
        .map(|word| match word.strip_suffix("ies") {
            Some(stem) => format!("{stem}y"),
            None => word.strip_suffix('s').unwrap_or(word).to_string(),
        })
        .filter(|word| !COMMON.contains(&word.as_str()))
        .collect()
}

pub fn spoken(text: &str) -> Option<(&'static str, String)> {
    let said = START.sub("", &squish(text)).trim().to_string();
    if said.ends_with('?') {
        return None;
    }
    let said = said.trim_end_matches(['.', '!']);
    if let Some(kept) = KEEP.full(said) {
        let fact = kept.name("fact");
        if FACT.found(fact) && !STORY.found(fact) {
            return Some(("keep", fact.to_string()));
        }
    }
    DROP.full(said).map(|dropped| ("drop", dropped.name("words").to_string()))
}

pub struct Memory {
    facts: Mutex<Vec<String>>,
    place: PathBuf,
}

impl Memory {
    pub fn new(place: PathBuf) -> Self {
        let mut facts: Vec<String> = store::read_json(&place)["facts"].as_array().into_iter().flatten().filter_map(|fact| fact.as_str()).map(|fact| cut(fact, LONGEST as usize).to_string()).collect();
        facts.drain(..facts.len().saturating_sub(MOST as usize));
        Self { facts: Mutex::new(facts), place }
    }

    pub fn facts(&self) -> Vec<String> {
        self.facts.lock().unwrap().clone()
    }

    fn save(&self, facts: &[String]) {
        store::write_json(&self.place, &json!({ "facts": facts }));
    }

    pub fn keep(&self, fact: &str) -> Result<(), String> {
        let joined = squish(fact);
        let fact = cut(trim(&joined, " ."), LONGEST as usize);
        if SECRET.found(fact) {
            return Err("I don't keep passwords, codes or card numbers".into());
        }
        if fact.is_empty() {
            return Err("There was nothing to remember".into());
        }
        let fact = capital(fact);
        let about = rx!(r"(my .+?) (?:is|are)\b", "i").front(&fact).map(|found| Re::of(format!(r"{} (?:is|are)\b", escape(found.at(1))), "i"));
        let mut facts = self.facts.lock().unwrap();
        facts.retain(|held| held.to_lowercase() != fact.to_lowercase() && !about.as_ref().is_some_and(|about| about.starts(held)));
        facts.push(fact);
        let extra = facts.len().saturating_sub(MOST as usize);
        facts.drain(..extra);
        self.save(&facts);
        Ok(())
    }

    pub fn drop(&self, words: &str) -> Option<String> {
        let wanted = words_of(words);
        let mut facts = self.facts.lock().unwrap();
        let scores: Vec<usize> = facts.iter().map(|fact| wanted.intersection(&words_of(fact)).count()).collect();
        let at = clear_best(&scores, wanted.len())?;
        let gone = facts.remove(at);
        self.save(&facts);
        Some(gone)
    }

    pub fn remove(&self, fact: &str) {
        let mut facts = self.facts.lock().unwrap();
        if let Some(at) = facts.iter().position(|held| held == fact) {
            facts.remove(at);
            self.save(&facts);
        }
    }

    pub fn swap(&self, out: &[String], back: &[String]) {
        let mut facts = self.facts.lock().unwrap();
        facts.retain(|fact| !out.contains(fact));
        facts.extend_from_slice(back);
        let extra = facts.len().saturating_sub(MOST as usize);
        facts.drain(..extra);
        self.save(&facts);
    }

    pub fn matching(&self, request: &str, most: usize) -> Vec<String> {
        let wanted = words_of(request);
        let mut scored: Vec<(usize, usize, String)> = self.facts().into_iter().enumerate().map(|(place, fact)| (wanted.intersection(&words_of(&fact)).count(), place, fact)).filter(|one| one.0 > 0).collect();
        scored.sort_by(|one, other| other.cmp(one));
        scored.into_iter().take(most).map(|one| one.2).collect()
    }

    pub fn listed(&self) -> String {
        let facts = self.facts();
        if facts.is_empty() {
            return "I haven't been asked to remember anything yet".into();
        }
        let mut lines = facts[facts.len().saturating_sub(8)..].to_vec();
        if facts.len() > 8 {
            lines.push(format!("And {} more in settings", facts.len() - 8));
        }
        lines.join("\n")
    }
}

pub fn clear_best(scores: &[usize], wanted: usize) -> Option<usize> {
    let best = scores.iter().copied().max().filter(|best| *best > 0 && *best as f64 >= wanted as f64 * 0.6)?;
    (scores.iter().filter(|score| **score == best).count() == 1).then(|| scores.iter().position(|score| *score == best)).flatten()
}
