use serde_json::{Map, Value, json};

use crate::alerts;
use crate::commands;
use crate::fault::{Res, wrong};
use crate::kit;
use crate::monitors::{self, Spot};
use crate::puzzles;
use crate::py::{cut, trim};
use crate::re::{Re, escape};
use crate::reflex;
use crate::rx;
use crate::switches;
use crate::tables::monitors::{NAMED, SHOWN};
use crate::tables::pc::*;

pub type Step = Map<String, Value>;

pub fn parse_keys(combo: &str) -> Res<Vec<u16>> {
    combo
        .to_lowercase()
        .replace(' ', "")
        .split('+')
        .map(|part| {
            let mut letters = part.chars();
            match (KEYS.iter().find(|(name, _)| *name == part), letters.next(), letters.next()) {
                (Some((_, code)), ..) => Ok(*code as u16),
                (None, Some(letter), None) if letter.is_ascii_alphanumeric() => Ok(letter.to_ascii_uppercase() as u16),
                _ => wrong(format!("Unknown key: {part}")),
            }
        })
        .collect()
}

pub fn normal_combo(combo: &str) -> String {
    let low = combo.to_lowercase().replace(' ', "").replace("control", "ctrl").replace("escape", "esc");
    let (parts, order) = (low.split('+').collect::<Vec<_>>(), ["ctrl", "alt", "shift", "win"]);
    let first = order.iter().filter(|name| parts.contains(name)).copied();
    first.chain(parts.iter().filter(|part| !order.contains(part)).copied()).collect::<Vec<_>>().join("+")
}

pub fn last_key(combo: &str) -> &str {
    combo.rsplit('+').next().unwrap_or("")
}

pub fn risk_of_click(name: &str, exe: &str, kind: &str, typed: bool) -> bool {
    let words = name.split_whitespace().count();
    if ROWS.contains(&kind) && words > 4 || !typed && OPENS_A_BOX.is(name) {
        return false;
    }
    let talks = SENDS_ON_ENTER.contains(&exe) && !["slack.exe", "discord.exe", "outlook.exe", "olk.exe"].contains(&exe) || exe.starts_with("t3");
    if talks && !ROWS.contains(&kind) && AGENTS.found(name) && words < 5 {
        return true;
    }
    if UNDOABLE.contains(&exe) { RISKY.found(&EDITS.sub("", name)) } else { RISKY.found(name) }
}

pub fn risk_of_keys(combo: &str, exe: &str, title: &str) -> bool {
    let combo = normal_combo(combo);
    if UNDOABLE_KEYS.contains(&exe) && matches!(combo.as_str(), "delete" | "shift+delete") {
        return false;
    }
    RISKY_KEYS.contains(&combo.as_str()) || last_key(&combo) == "enter" && (SENDS_ON_ENTER.contains(&exe) || exe.starts_with("t3") || CHAT_TITLES.found(title))
}

fn step(does: &str, more: Value) -> Step {
    let mut made = Map::from_iter([("do".to_string(), json!(does))]);
    if let Value::Object(more) = more {
        made.extend(more);
    }
    made
}

pub fn parse_spot(word: &str) -> Res<Step> {
    let far = || crate::fault::Fault::Wrong(format!("{word} is too large"));
    if let Some(pair) = rx!(r"\(?(-?\d+),(-?\d+)\)?").full(word) {
        let (x, y): (i32, i32) = (pair.at(1).parse().map_err(|_| far())?, pair.at(2).parse().map_err(|_| far())?);
        return Ok(Map::from_iter([("x".to_string(), json!(x)), ("y".to_string(), json!(y))]));
    }
    if rx!(r"\[?\d+\]?").is(word) {
        let id: u32 = trim(word, "[]").parse().map_err(|_| far())?;
        return Ok(Map::from_iter([("id".to_string(), json!(id))]));
    }
    wrong(format!("{word} is not an element number or x,y"))
}

fn joined(spot: Step, more: Value) -> Value {
    let mut spot = spot;
    if let Value::Object(more) = more {
        spot.extend(more);
    }
    Value::Object(spot)
}

pub fn towards(spot: Step) -> Step {
    spot.into_iter().map(|(key, value)| (format!("to_{key}"), value)).collect()
}

pub fn landing(action: &Step) -> Step {
    action.iter().filter_map(|(key, value)| key.strip_prefix("to_").map(|key| (key.to_string(), value.clone()))).collect()
}

fn whole(words: &[&str], at: usize) -> Option<u64> {
    words.get(at).filter(|word| word.bytes().all(|byte| byte.is_ascii_digit())).and_then(|word| word.parse().ok())
}

fn holds_in(words: &[&str]) -> Vec<&'static str> {
    HOLDS.iter().map(|(name, _)| *name).filter(|name| words.iter().any(|word| word.eq_ignore_ascii_case(name))).collect()
}

fn amount(word: &str) -> Res<f64> {
    word.parse().ok().filter(|value: &f64| value.is_finite()).map_or_else(|| wrong(format!("could not convert string to float: '{word}'")), Ok)
}

fn parse_move(rest: &str) -> Res<Step> {
    if let Some(away) = rx!(r"(?:the |your )?(.+?) (?:in)?to (?:the |my )?(.+)").full(&rest.to_lowercase()).filter(|away| commands::ME.contains(&away.at(1))) {
        static PLACE: std::sync::LazyLock<Re> = std::sync::LazyLock::new(|| Re::of(format!("({NAMED})( {SHOWN})?"), ""));
        let named = PLACE.full(away.at(2)).filter(|named| named.get(2).is_some() || !matches!(named.at(1), "left" | "right")).map(|named| named.at(1).to_string());
        let place = match named {
            Some(name) => json!(name),
            None => match monitors::spot_of(away.at(2)) {
                Some(Spot::Screen(name)) => json!(name),
                Some(Spot::At(words, of)) => json!([words, of]),
                _ => return wrong("Say where, such as move Zephyr to middle, to left, or to left monitor"),
            },
        };
        return Ok(step("bar", json!({ "to": place })));
    }
    static TILE: std::sync::LazyLock<Re> = std::sync::LazyLock::new(|| Re::of(format!("(.+?) to ((?:left|right|top|bottom) half|(?:left|right|center) third|(?:top|bottom) (?:left|right)|center|full)(?: on ({NAMED})(?: monitor)?)?"), "i"));
    if let Some(found) = TILE.full(rest) {
        return Ok(step("move", json!({ "text": found.at(1), "tile": found.at(2).to_lowercase(), "to": found.at(3) })));
    }
    static WINDOW: std::sync::LazyLock<Re> = std::sync::LazyLock::new(|| Re::of(format!("(.+?)(?: from ({NAMED})(?: monitor)?)? to ({NAMED})(?: monitor)?"), "i"));
    match WINDOW.full(rest) {
        Some(found) => Ok(step("move", json!({ "text": found.at(1), "from": found.get(2), "to": found.at(3) }))),
        None => wrong("Say which window and which monitor, such as move Notepad to left"),
    }
}

fn parse_drag(words: &[&str]) -> Res<Step> {
    let (extra, spots): (Vec<&str>, Vec<&str>) = words.iter().partition(|word| word.chars().all(char::is_alphabetic));
    let extra: Vec<String> = extra.iter().map(|word| word.to_lowercase()).collect();
    let mut odd: Vec<&String> = extra.iter().filter(|word| !matches!(word.as_str(), "slow" | "right" | "to") && !HOLDS.iter().any(|(name, _)| name == word)).collect();
    odd.sort();
    if let Some(odd) = odd.first() {
        return wrong(format!("A drag can't be {odd}"));
    }
    let mut spots = spots.into_iter().map(parse_spot).collect::<Res<Vec<_>>>()?;
    if spots.len() < 2 {
        return wrong("A drag needs a start and an end");
    }
    let (end, start) = (spots.pop().unwrap_or_default(), spots.remove(0));
    let mut made = step("drag", Value::Object(start));
    made.extend(towards(end));
    if !spots.is_empty() {
        made.insert("path".into(), json!(spots));
    }
    if extra.iter().any(|word| word == "slow") {
        made.insert("slow".into(), json!(true));
    }
    if extra.iter().any(|word| word == "right") {
        made.insert("button".into(), json!("right"));
    }
    let hold = holds_in(words);
    if !hold.is_empty() {
        made.insert("hold".into(), json!(hold));
    }
    Ok(made)
}

fn parse_react(words: &[&str]) -> Res<Step> {
    let (cue, how) = (words[1].to_lowercase(), words[2].to_lowercase());
    let cue = reflex::ALSO.iter().find(|(name, _)| *name == cue).map_or(cue.clone(), |(_, same)| same.to_string());
    if !reflex::CUES.contains(&cue.as_str()) || !matches!(how.as_str(), "click" | "key") || how == "key" && words.len() < 4 {
        return wrong(format!("Write it like: react 12 green click 5, or react any change key space. It can watch for {}", reflex::CUES.join(", ")));
    }
    let by_key = how == "key";
    let spot = if words[0].eq_ignore_ascii_case("any") { Map::new() } else { parse_spot(words[0])? };
    Ok(step("react", joined(spot, json!({ "cue": cue, "text": if by_key { words[3] } else { "" }, "count": whole(words, if by_key { 4 } else { 3 }).unwrap_or(1) }))))
}

fn parse_track(words: &[&str]) -> Res<Step> {
    let how = || wrong("Write it like: track any 400,560 left right, or track 300,200 400,560 mouse. First what to follow (any is whatever moves), then what you steer, then mouse or its two keys, then the seconds");
    let low: Vec<String> = words.iter().map(|word| word.to_lowercase()).collect();
    let is_spot = |word: &String| word.bytes().any(|byte| byte.is_ascii_digit());
    let mut made = step("track", if low[0] == "any" { json!({}) } else { Value::Object(parse_spot(words[0])?) });
    let mut at = 1;
    if low.get(at).is_some_and(is_spot) {
        made.extend(towards(parse_spot(words[at])?));
        at += 1;
    }
    match low.get(at).map(String::as_str) {
        Some("mouse") => at += 1,
        Some(first) if PAIRS.iter().any(|pair| pair[0] == first && low.get(at + 1).is_some_and(|next| next == pair[1])) => {
            if made.keys().all(|key| !key.starts_with("to_")) {
                return how();
            }
            made.insert("keys".into(), json!([low[at], low[at + 1]]));
            at += 2;
        }
        _ => return how(),
    }
    if let Some(seconds) = low.get(at) {
        made.insert("amount".into(), json!(amount(seconds)?));
    }
    Ok(made)
}

pub fn parse_step(line: &str, now: chrono::NaiveDateTime) -> Res<Step> {
    if line.get(..5).is_some_and(|start| start.eq_ignore_ascii_case("type ")) {
        let text = &line[5..];
        return if text.is_empty() { wrong("Nothing to type") } else { Ok(step("type", json!({ "text": text }))) };
    }
    let (verb, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
    let (verb, rest) = (verb.to_lowercase(), rest.trim());
    if verb == "type" {
        return wrong("Nothing to type");
    }
    if let Some(flip) = switches::parse(line) {
        return Ok(step("switch", json!({ "what": flip.what, "on": flip.on, "about": flip.about })));
    }
    let tight = rx!(r"(\d)\s*,\s*(-?\d)").swap(rest, |found| format!("{},{}", found.at(1), found.at(2)));
    let words: Vec<&str> = tight.split_whitespace().collect();
    let unknown = || wrong(format!("Unknown step: {}", cut(line, 60)));
    Ok(match verb.as_str() {
        "open" | "focus" | "key" | "typealong" | "remember" | "forget" if !rest.is_empty() => step(&verb, json!({ "text": rest })),
        "send" | "autoscroll" if rest.is_empty() => step(&verb, json!({})),
        "read" => step("read", json!({})),
        "copy" => {
            let Some((first, last)) = rx!(r"(.+?)\s*(?:\.{3}|\u{2026})\s*(.+)").full(rest).map(|found| (found.at(1).to_string(), found.at(2).to_string())) else {
                return wrong("Write it like: copy FIRST WORDS ... LAST WORDS");
            };
            step("copy", json!({ "first": first, "last": last }))
        }
        "find" | "shot" => step(&verb, json!({ "text": rest })),
        "click" if !words.is_empty() => {
            let extra = |name: &str| words[1..].iter().any(|word| word.eq_ignore_ascii_case(name));
            let button = if extra("right") { "right" } else if extra("middle") { "middle" } else { "left" };
            step("click", joined(parse_spot(words[0])?, json!({ "button": button, "count": if extra("double") { 2 } else { 1 } })))
        }
        "fill" if !rest.is_empty() => {
            let (spot, text) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            step("fill", joined(parse_spot(spot)?, json!({ "text": text.trim_start() })))
        }
        "drag" if words.len() >= 2 => parse_drag(&words)?,
        "scroll" if !words.is_empty() => {
            let hold = holds_in(&words);
            let words: Vec<&str> = words.into_iter().filter(|word| !HOLDS.iter().any(|(name, _)| word.eq_ignore_ascii_case(name))).collect();
            let far = match words.first().map(|word| word.to_lowercase()).as_deref() {
                None | Some("down") => 5.0,
                Some("up") => -5.0,
                Some(word) => amount(word)?,
            };
            let spot = match words.as_slice() {
                [_, .., last] if last.bytes().any(|byte| byte.is_ascii_digit()) => parse_spot(last)?,
                _ => Map::new(),
            };
            let mut made = step("scroll", json!({ "amount": far }));
            made.extend(spot);
            if !hold.is_empty() {
                made.insert("hold".into(), json!(hold));
            }
            made
        }
        "volume" if !words.is_empty() => {
            let Some(percent) = words[0].trim_end_matches('%').parse::<u64>().ok().filter(|percent| *percent <= 100) else { return wrong("Write it like: volume 50") };
            step("volume", json!({ "amount": percent }))
        }
        "move" => parse_move(rest)?,
        "at" => step("at", json!({ "alert": alerts::written(rest, now).map_err(crate::fault::Fault::Wrong)?.json() })),
        "when" => {
            let Some(found) = rx!(r"(?:(?P<still>still)|(?P<target>.+?) (?P<kind>gone|shows)) (?P<action>tell|do) (?P<text>.+)", "is").full(rest) else {
                return wrong("Write it like: when 12 gone tell The download is done");
            };
            step("when", json!({ "kind": found.first_of(&["still", "kind"]).to_lowercase(), "target": trim(found.name("target"), " '\""), "action": found.name("action").to_lowercase(), "text": cut(found.name("text"), 500) }))
        }
        "tool" if !rest.is_empty() => {
            let (name, text) = kit::parse(rest).map_err(crate::fault::Fault::Wrong)?;
            step("tool", json!({ "name": name, "text": text }))
        }
        "trace" if !rest.is_empty() => {
            let strokes = puzzles::shapes(rest)?.into_iter().map(|(kind, spots, size)| Ok(json!([kind, spots.iter().map(|spot| parse_spot(spot)).collect::<Res<Vec<_>>>()?, size]))).collect::<Res<Vec<_>>>()?;
            step("trace", json!({ "strokes": strokes }))
        }
        "maze" if words.len() == 2 => {
            let mut made = step("maze", Value::Object(parse_spot(words[0])?));
            made.extend(towards(parse_spot(words[1])?));
            made
        }
        "watch" => step("watch", json!({ "amount": words.first().map_or(Ok(8.0), |word| amount(word))? })),
        "track" if words.len() > 1 => parse_track(&words)?,
        "hold" if !words.is_empty() => {
            for name in words[0].split('+').filter(|name| !["click", "rightclick"].contains(name)) {
                parse_keys(name)?;
            }
            step("hold", json!({ "text": words[0].to_lowercase(), "amount": words.get(1).map_or(Ok(1.0), |word| amount(word))? }))
        }
        "turn" if words.len() == 1 && words[0].contains(',') => step("turn", Value::Object(parse_spot(words[0])?)),
        "turn" if words.len() == 2 => {
            let (Ok(right), Ok(down)) = (words[0].parse::<i32>(), words[1].parse::<i32>()) else { return wrong("Write it like: turn 600 0, how far right (minus is left) then how far down (minus is up)") };
            step("turn", json!({ "right": right, "down": down }))
        }
        "sketch" if rest.contains('<') => {
            let (spots, svg) = rest.split_at(rest.find('<').unwrap_or(0));
            let spots = rx!(r"(\d)\s*,\s*(-?\d)").swap(spots, |found| format!("{},{}", found.at(1), found.at(2)));
            let [one, other] = spots.split_whitespace().collect::<Vec<_>>()[..] else { return wrong("Write it like: sketch 100,80 600,400 <svg>...</svg>, with two opposite corners of the space") };
            let mut made = step("sketch", joined(parse_spot(one)?, json!({ "text": svg })));
            made.extend(towards(parse_spot(other)?));
            made
        }
        "mash" if !words.is_empty() => {
            let by_key = words[0].eq_ignore_ascii_case("key") && words.len() > 1;
            let count = whole(&words, if by_key { 2 } else { 1 }).map_or(50, |many| many.min(2000));
            if by_key { step("mash", json!({ "text": words[1], "count": count })) } else { step("mash", joined(parse_spot(words[0])?, json!({ "count": count }))) }
        }
        "solve" => {
            let (kind, given) = rest.split_once(' ').unwrap_or((rest, ""));
            let kind = kind.to_lowercase();
            if !puzzles::KINDS.iter().any(|(name, _)| *name == kind) || given.trim().is_empty() {
                return wrong(format!("It can solve {}", puzzles::KINDS.map(|(name, _)| name).join(", ")));
            }
            step("solve", json!({ "kind": kind, "text": if kind == "count" { given } else { given.trim() } }))
        }
        "echo" => {
            let spot = words.first().map_or_else(|| Ok(Map::new()), |word| parse_spot(word))?;
            step("echo", joined(spot, json!({ "count": whole(&words, 1).unwrap_or(0) })))
        }
        "chase" if !words.is_empty() => step("chase", joined(parse_spot(words[0])?, json!({ "count": whole(&words, 1).unwrap_or(0) }))),
        "repeat" | "order" => step(&verb, json!({ "count": whole(&words, 0).unwrap_or(30) })),
        "recall" if words.len() > 2 => {
            let (shown, known, new) = (parse_spot(words[0])?, parse_spot(words[1])?, parse_spot(words[2])?);
            let (Some(known), Some(new)) = (known.get("id"), new.get("id")) else {
                return wrong("Use element numbers for the buttons, such as recall 12 14 15 or recall 400,300 14 15");
            };
            step("recall", joined(shown, json!({ "known": known, "new": new, "count": whole(&words, 3).unwrap_or(500) })))
        }
        "react" if words.len() > 2 => parse_react(&words)?,
        "picture" if rest.starts_with('<') => step("picture", json!({ "text": rest })),
        "wait" => step("wait", json!({ "amount": words.first().map_or(Ok(1.0), |word| amount(word))? })),
        "circle" | "box" | "arrow" | "note" if !words.is_empty() => step("draw", joined(parse_spot(words[0])?, json!({ "kind": verb, "text": words[1..].join(" ") }))),
        _ => return unknown(),
    })
}

pub fn useful_words(text: &str) -> std::collections::BTreeSet<String> {
    rx!("[a-z0-9]+").all(&text.to_lowercase()).into_iter().filter(|word| (word.len() > 2 || word.bytes().all(|byte| byte.is_ascii_digit())) && !SMALL_WORDS.contains(word)).map(String::from).collect()
}

pub fn matches_message(request: &str, recipient: &str, body: &str, original: &str) -> bool {
    if !rx!(r"[\w.'-]+(?: [\w.'-]+){0,3}").is(recipient) || rx!(r"\b(?:and|or|everyone|all|group|here|him|her|them|this|that)\b", "i").found(recipient) {
        return false;
    }
    let who = format!("@?{}", escape(recipient));
    if Re::of(format!("send (?:(?:this|that|the) message|it) to {who}"), "i").is(request) {
        return body == original;
    }
    if rx!("(?:this|that|the) (?:message|reel|file|photo|link)|it", "i").is(body) {
        return false;
    }
    let literal = escape(body.trim_end_matches('.'));
    if literal.is_empty() {
        return false;
    }
    let shape = format!(
        "(?:(?:(?:message|text|dm) {who}|send {who}(?: (?:a|this|the) message)?|send (?:a |this |the )?message to {who})(?:[:,] | (?:saying |that says )?)[\"\u{201c}]?{literal}[\"\u{201d}]?|send [\"\u{201c}]?{literal}[\"\u{201d}]? to {who})"
    );
    Re::of(shape, "i").is(request)
}
