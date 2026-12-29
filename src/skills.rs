use std::collections::HashSet;

use crate::re::Re;
pub use crate::tables::skills::*;

pub fn tip(request: &str, headline: &str, told: &mut HashSet<String>) -> String {
    let line = headline.split('\n').next().unwrap_or("");
    let both = format!("{request} {line}");
    let mut found = Vec::new();
    for (name, shape, text, words) in [("mouse", &MOUSE, request, MOVES), ("react", &REACT, &both, SIGNAL), ("recall", &RECALL, &both, MEMORY), ("flash", &FLASH, &both, ROUNDS), ("puzzle", &PUZZLE, &both, WAYS), ("film", &MOVING, request, FILM), ("steer", &STEER, &both, KEEP_UP)] {
        if !told.contains(name) && shape.found(text) {
            told.insert(name.into());
            found.push(words.to_string());
        }
    }
    if SKETCH.found(request) && !told.contains("puzzle") && !line.contains(crate::tables::pc::PAINT) && told.insert("sketch".into()) {
        found.push(BY_HAND.into());
    }
    if let Some((name, held)) = APPS.iter().find(|(_, held)| Re::of(held[0].into(), "i").found(line))
        && told.insert(name.to_string()) {
            found.push(format!("Keys here: {}", held[1]));
        }
    found.join(" ")
}
