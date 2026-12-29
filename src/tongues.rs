use std::sync::RwLock;

use unicode_normalization::UnicodeNormalization;

use crate::py::squish;
use crate::rx;
use crate::tables::tongues::{ANSWERS, NAMES};

static NOW: RwLock<&str> = RwLock::new("English");

pub fn now() -> &'static str {
    *NOW.read().unwrap()
}

pub fn speak(name: &str) {
    if let Some((known, _)) = NAMES.iter().find(|(known, _)| *known == name) {
        *NOW.write().unwrap() = known;
    }
}

pub fn code(name: &str) -> &'static str {
    NAMES.iter().find(|(known, _)| *known == name).map_or("en", |(_, code)| code)
}

pub fn bare(text: &str) -> String {
    let said = text.nfkc().collect::<String>().to_lowercase().replace('ß', "ss").replace('ς', "σ").replace('\u{2019}', "'");
    squish(&rx!(r"[^\w' \-]").sub(" ", &said))
}

fn among(text: &str, place: usize) -> bool {
    let Some((_, held)) = ANSWERS.iter().find(|(name, _)| *name == now()) else { return false };
    let said = bare(text);
    held[place].split('|').any(|one| bare(one) == said)
}

pub fn verdict(text: &str) -> &'static str {
    if among(text, 1) { "no" } else if among(text, 0) { "yes" } else { "" }
}

pub fn stops(text: &str) -> bool {
    among(text, 2)
}
