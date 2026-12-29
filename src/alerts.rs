use std::path::PathBuf;
use std::sync::Mutex;

use chrono::{Datelike, Duration, Local, NaiveDateTime, NaiveTime, Timelike};
use serde_json::{Value, json};

use crate::py::{capital, cut, squish, trim, trim_end};
use crate::re::{Re, escape};
use crate::rx;
use crate::store;
pub use crate::tables::alerts::*;

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Alert {
    pub id: String,
    pub at: NaiveDateTime,
    pub days: Vec<u32>,
    pub kind: String,
    pub text: String,
    pub sort: String,
}

pub fn iso(at: NaiveDateTime) -> String {
    let micros = at.nanosecond() / 1000;
    at.format("%Y-%m-%dT%H:%M:%S").to_string() + &if micros > 0 { format!(".{micros:06}") } else { String::new() }
}

pub fn from_iso(text: &str) -> Option<NaiveDateTime> {
    text.parse().ok().or_else(|| NaiveDateTime::parse_from_str(&format!("{text} 00:00"), "%Y-%m-%d %H:%M").ok())
}

pub fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

pub fn short_id() -> String {
    static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let more = LAST.fetch_add(0x9E37_79B1, std::sync::atomic::Ordering::Relaxed);
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |gone| gone.as_nanos() as u64);
    format!("{:08x}", ((clock ^ (clock >> 32)) as u32).wrapping_mul(0x85EB_CA6B) ^ more ^ std::process::id())
}

impl Alert {
    pub fn from_json(item: &Value) -> Option<Self> {
        let word = |key: &str, usual: &str| item[key].as_str().unwrap_or(usual).to_string();
        Some(Self {
            id: word("id", ""),
            at: from_iso(item["at"].as_str()?)?,
            days: item["days"].as_array().into_iter().flatten().filter_map(|day| day.as_u64()).map(|day| day as u32).collect(),
            kind: word("kind", "tell"),
            text: word("text", ""),
            sort: word("sort", ""),
        })
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "at": iso(self.at), "days": self.days, "kind": self.kind, "text": self.text, "sort": self.sort })
    }
}

fn listed(among: &[(&str, i64)], word: &str) -> Option<f64> {
    among.iter().find(|(name, _)| *name == word).map(|(_, value)| *value as f64)
}

pub fn number(words: &str) -> f64 {
    let low = words.to_lowercase().replace('-', " ");
    let words: Vec<&str> = low.split_whitespace().collect();
    match words.first() {
        Some(first) if first.parse::<f64>().is_ok() => first.parse().unwrap_or(0.0),
        Some(&"half") => 0.5,
        Some(&("a" | "an")) => 1.0,
        _ => words.iter().map(|word| listed(TENS, word).or_else(|| listed(ONES, word)).unwrap_or(0.0)).sum(),
    }
}

pub fn seconds(length: &str) -> f64 {
    static PART: std::sync::LazyLock<Re> = std::sync::LazyLock::new(|| Re::of(format!("({NUMBER})[ -]({UNIT})"), "i"));
    let (mut total, mut last) = (0.0, 0.0);
    for found in PART.each(length) {
        let unit = found.at(2).to_lowercase();
        last = listed(UNITS, unit.strip_suffix('s').unwrap_or(&unit)).unwrap_or(0.0);
        total += number(found.at(1)) * last;
    }
    total + if length.to_lowercase().contains("and a half") { last / 2.0 } else { 0.0 }
}

fn later(now: NaiveDateTime, seconds: f64) -> NaiveDateTime {
    now.checked_add_signed(Duration::microseconds((seconds * 1e6).round() as i64)).unwrap_or(now)
}

pub fn clock(words: &str) -> Option<(u32, u32, bool)> {
    let words = words.to_lowercase().replace('.', "").replace("o'clock", "").replace("oclock", "").trim().to_string();
    match words.as_str() {
        "noon" => return Some((12, 0, true)),
        "midnight" => return Some((0, 0, true)),
        _ => {}
    }
    let half = if words.ends_with("am") { "am" } else if words.ends_with("pm") { "pm" } else { "" };
    let words = words.strip_suffix(half).unwrap_or(&words);
    let words = if half.is_empty() { words } else { words.strip_suffix(' ').unwrap_or(words) };
    let (hour, minute) = match words.split_once(':') {
        Some((hour, minute)) => (hour.parse().ok()?, minute.parse().ok()?),
        None => {
            let pieces: Vec<&str> = words.split_whitespace().collect();
            (number(pieces.first()?), if pieces.len() > 1 { number(&pieces[1..].join(" ")) } else { 0.0 })
        }
    };
    if hour > 23.0 || minute > 59.0 || hour.fract() != 0.0 || !half.is_empty() && !(1.0..=12.0).contains(&hour) {
        return None;
    }
    let mut hour = hour as u32;
    if !half.is_empty() {
        hour = hour % 12 + if half == "pm" { 12 } else { 0 };
    }
    Some((hour, minute as u32, !half.is_empty() || hour > 12 || hour == 0))
}

pub fn which_days(words: &str) -> Vec<u32> {
    let words = words.to_lowercase();
    match words.as_str() {
        "weekday" | "weekdays" => return vec![0, 1, 2, 3, 4],
        "weekend" | "weekends" => return vec![5, 6],
        _ => {}
    }
    let named: Vec<u32> = (0..7).filter(|day| rx!("[a-z]+").all(&words).iter().any(|word| *word == DAYS[*day as usize] || *word == &DAYS[*day as usize][..3])).collect();
    if named.is_empty() { (0..7).collect() } else { named }
}

fn set(now: NaiveDateTime, hour: u32, minute: u32) -> NaiveDateTime {
    now.date().and_time(NaiveTime::from_hms_opt(hour, minute, 0).unwrap_or_default())
}

pub fn next_time(now: NaiveDateTime, hour: u32, minute: u32, days: &[u32]) -> NaiveDateTime {
    let mut spot = set(now, hour, minute);
    while spot <= now || !days.contains(&spot.weekday().num_days_from_monday()) {
        spot += Duration::days(1);
    }
    spot
}

pub fn find_time(text: &str, now: NaiveDateTime, waking: bool) -> Option<(NaiveDateTime, Vec<u32>, String)> {
    let without = |text: &str, start: usize, end: usize| format!("{}{}", &text[..start], &text[end..]);
    if let Some(after) = AFTER.search(text) {
        return Some((later(now, seconds(after.name("length"))), Vec::new(), without(text, after.start(), after.end())));
    }
    let (every, spot) = (EVERY.search(text), AT.search(text));
    let mut cuts: Vec<(usize, usize)> = [&every, &spot].into_iter().flatten().map(|found| (found.start(), found.end())).collect();
    cuts.sort_by_key(|cut| std::cmp::Reverse(cut.0));
    let mut left = text.to_string();
    for (start, end) in cuts {
        left = format!("{}{}", &left[..start], left.get(end..).unwrap_or(""));
    }
    let day = if every.is_some() { None } else { DAY.search(&left).map(|found| (found.name("day").to_lowercase(), found.start(), found.end())) };
    if let Some((_, start, end)) = &day {
        left = without(&left, *start, *end);
    }
    if every.is_none() && spot.is_none() && day.is_none() {
        return None;
    }
    let named = every.as_ref().map(|found| found.name("every").to_lowercase()).or(day.as_ref().map(|day| day.0.clone())).unwrap_or_default();
    let part = PARTS.iter().find(|(word, _)| named.contains(word)).map(|(_, hour)| *hour as u32);
    let (hour, minute) = if let Some(spot) = &spot {
        let (mut hour, minute, sure) = clock(spot.first_of(&["clock", "sure"]))?;
        if !(waking && !sure && part.is_none()) && !sure && hour < 12
            && (part.map_or(hour < 7, |part| part >= 12) || part.is_none() && named.is_empty() && at_second(now, hour, minute) <= now && at_second(now, hour + 12, minute) > now) {
                hour += 12;
            }
        (hour, minute)
    } else if part.is_some() || every.is_some() || day.is_some() && named != "today" {
        (part.unwrap_or(9), 0)
    } else {
        return None;
    };
    if every.is_some() {
        let days = if PARTS.iter().any(|(word, _)| *word == named) { (0..7).collect() } else { which_days(&named) };
        return Some((next_time(now, hour, minute, &days), days, left));
    }
    if named.contains("tomorrow") {
        return Some((set(now, hour, minute) + Duration::days(1), Vec::new(), left));
    }
    let weekday: Vec<u32> = (0..7).filter(|day| named.contains(DAYS[*day as usize])).collect();
    let any = weekday.is_empty();
    let found = next_time(now, hour, minute, &if any { (0..7).collect::<Vec<_>>() } else { weekday });
    (named.is_empty() || !any || found.date() == now.date()).then_some((found, Vec::new(), left))
}

fn at_second(now: NaiveDateTime, hour: u32, minute: u32) -> NaiveDateTime {
    set(now, hour, minute).with_nanosecond(now.nanosecond()).unwrap_or(now)
}

pub fn spoken(text: &str, now: NaiveDateTime) -> Option<Alert> {
    let said = START.sub("", &squish(text));
    let said = rx!(",? (?:please|thanks|thank you)$", "i").sub("", trim_end(said.trim(), ".!?"));
    let alert = |at, days, text: String, sort: &str| Some(Alert { id: String::new(), at, days, kind: "tell".into(), text, sort: sort.into() });
    if let Some(timer) = TIMER.full(&said) {
        let (length, name) = (timer.first_of(&["a", "b", "c"]), timer.first_of(&["name", "name_b"]));
        let words = if name.is_empty() { format!("Your {} timer is done", rx!("(?<=[a-z])s$").sub("", length)) } else { format!("Timer done: {name}") };
        return alert(later(now, seconds(length)), Vec::new(), words, "timer");
    }
    let (alarm, remind) = (ALARM.full(&said), REMIND.full(&said));
    if alarm.is_none() && remind.is_none() || UNSURE.found(&said) {
        return None;
    }
    let mut rest = format!(" {} ", alarm.as_ref().map(|found| found.first_of(&["rest", "wake"])).or(remind.as_ref().map(|found| found.first_of(&["rest", "set"]))).unwrap_or(""));
    if alarm.is_some() || remind.as_ref().is_some_and(|found| found.has("set")) {
        rest = rx!("^ for ").sub(" at ", &rest);
    }
    let (at, days, left) = find_time(rx!(r"\bat (?=(?:half an?|an?|every|tomorrow)\b)").sub("", &rest).trim(), now, alarm.is_some())?;
    let what = rx!(r"^(?:(?:to|that|about|for|saying|called)\b[ ,]*)+", "i").sub("", trim(&squish(&left), " ,"));
    let what = rx!("[ ,]+(?:to|at|on|for|and)$", "i").sub("", trim(&what, " ,"));
    static HANGING: std::sync::LazyLock<Re> = std::sync::LazyLock::new(|| Re::of(format!(r"\b(?:in|at|every) {NUMBER}\b"), "i"));
    if remind.is_some() && what.is_empty() || rx!(r"\b(?:is|are|starts?|begins?)$").found(&what) || HANGING.found(&what) {
        return None;
    }
    let what = rx!(r"\bmy\b").sub("your", &rx!(r"\bI'm\b").sub("you're", &what));
    alert(at, days, if what.is_empty() { "Your alarm".into() } else { capital(&what) }, if alarm.is_some() { "alarm" } else { "reminder" })
}

pub fn written(text: &str, now: NaiveDateTime) -> Result<Alert, String> {
    let shape = || "Write it like: at 17:30 tell Call mom".to_string();
    let found = WRITTEN.full(text.trim()).ok_or_else(shape)?;
    let mut days = Vec::new();
    let at = if found.has("plus") {
        let unit = match found.name("unit").to_lowercase().as_str() { "s" => 1.0, "m" => 60.0, "h" => 3600.0, _ => 86400.0 };
        later(now, found.name("plus").parse::<f64>().map_err(|_| shape())? * unit)
    } else {
        let (hour, minute) = (found.name("hour").parse::<u32>().map_err(|_| shape())?, found.name("minute").parse::<u32>().map_err(|_| shape())?);
        if hour > 23 || minute > 59 {
            return Err(shape());
        }
        if found.has("date") {
            let at = set(from_iso(found.name("date")).ok_or_else(shape)?, hour, minute);
            if at <= now {
                return Err(format!("{} has already passed. It is {}", at.format("%A %d %B %H:%M"), now.format("%A %d %B %H:%M")));
            }
            at
        } else {
            let repeat = found.name("repeat").to_lowercase();
            if !repeat.is_empty() {
                days = which_days(if repeat == "daily" { "" } else { &repeat });
            }
            next_time(now, hour, minute, &if days.is_empty() { (0..7).collect() } else { days.clone() })
        }
    };
    Ok(Alert { id: String::new(), at, days, kind: found.name("kind").to_lowercase(), text: cut(found.name("text").trim(), 500).to_string(), sort: "reminder".into() })
}

pub fn time_of_day(at: NaiveDateTime) -> String {
    at.format("%-I:%M %p").to_string()
}

pub fn spell(at: NaiveDateTime, now: NaiveDateTime) -> String {
    let when = time_of_day(at);
    match (at.date() - now.date()).num_days() {
        0 => format!("at {when}"),
        1 => format!("tomorrow at {when}"),
        2..=6 => format!("{} at {when}", at.format("%A")),
        _ => format!("{} at {when}", at.format("%B %-d")),
    }
}

pub fn spell_days(days: &[u32]) -> String {
    match days {
        [_, _, _, _, _, _, _] => "every day".into(),
        [0, 1, 2, 3, 4] => "every weekday".into(),
        [5, 6] => "every weekend".into(),
        _ => format!("every {}", days.iter().filter_map(|day| DAYS.get(*day as usize)).map(|day| capital(day)).collect::<Vec<_>>().join(" and ")),
    }
}

pub fn left_over(at: NaiveDateTime, now: NaiveDateTime) -> String {
    let left = ((at - now).num_microseconds().unwrap_or(0) as f64 / 1e6).round_ties_even().max(0.0);
    if left < 90.0 {
        format!("{left} seconds")
    } else if left < 5400.0 {
        format!("{} minutes", (left / 60.0).round_ties_even())
    } else {
        format!("{} hours and {} minutes", (left / 3600.0).floor(), ((left % 3600.0) / 60.0).floor())
    }
}

fn when(alert: &Alert, now: NaiveDateTime) -> String {
    if alert.days.is_empty() { spell(alert.at, now) } else { format!("{} at {}", spell_days(&alert.days), time_of_day(alert.at)) }
}

pub fn confirm(alert: &Alert, now: NaiveDateTime) -> String {
    match alert.sort.as_str() {
        "timer" => format!("Timer set, {}", left_over(alert.at, now)),
        "alarm" => format!("Alarm set {}", when(alert, now)),
        _ => format!("I'll {} {}", if alert.kind == "do" { "do that" } else { "remind you" }, when(alert, now)),
    }
}

pub struct Alerts {
    items: Mutex<Vec<Alert>>,
    place: PathBuf,
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Alerts {
    pub fn new(place: PathBuf, changed: Box<dyn Fn() + Send + Sync>) -> Self {
        let items = store::read_json(&place)["items"].as_array().into_iter().flatten().filter_map(Alert::from_json).collect();
        Self { items: Mutex::new(items), place, changed }
    }

    pub fn items(&self) -> Vec<Alert> {
        self.items.lock().unwrap().clone()
    }

    fn change<T>(&self, work: impl FnOnce(&mut Vec<Alert>) -> (bool, T)) -> T {
        let mut items = self.items.lock().unwrap();
        let (changed, made) = work(&mut items);
        if changed {
            items.sort_by_key(|item| item.at);
            store::write_json(&self.place, &json!({ "items": items.iter().map(Alert::json).collect::<Vec<_>>() }));
        }
        drop(items);
        if changed {
            (self.changed)();
        }
        made
    }

    pub fn add(&self, mut alert: Alert) -> String {
        if alert.id.is_empty() {
            alert.id = short_id();
        }
        let said = confirm(&alert, now());
        self.change(|items| {
            items.push(alert);
            (true, said)
        })
    }

    pub fn remove(&self, chosen: impl Fn(&Alert) -> bool) -> Vec<Alert> {
        self.change(|items| {
            let gone: Vec<Alert> = items.extract_if(.., |item| chosen(item)).collect();
            (!gone.is_empty(), gone)
        })
    }

    pub fn swap(&self, out: &[Alert], back: &[Alert]) {
        self.change(|items| {
            items.retain(|item| !out.iter().chain(back).any(|gone| gone.id == item.id));
            items.extend_from_slice(back);
            (true, ())
        });
    }

    pub fn due(&self, now: NaiveDateTime) -> Vec<(Alert, bool)> {
        self.change(|items| {
            let ready: Vec<Alert> = items.extract_if(.., |item| item.at <= now).collect();
            for item in ready.iter().filter(|item| !item.days.is_empty()) {
                items.push(Alert { at: next_time(now, item.at.hour(), item.at.minute(), &item.days), ..item.clone() });
            }
            (!ready.is_empty(), ready.into_iter().map(|item| { let late = (now - item.at).num_milliseconds() > LATE * 1000; (item, late) }).collect())
        })
    }

    pub fn listed(&self, now: NaiveDateTime) -> String {
        let items = self.items();
        if items.is_empty() {
            return "You have no reminders".into();
        }
        let mut lines: Vec<String> = items.iter().take(8).map(|item| format!("{}, {}", item.text, when(item, now))).collect();
        if items.len() > 8 {
            lines.push(format!("And {} more in settings", items.len() - 8));
        }
        lines.join("\n")
    }
}

#[derive(Clone, Debug)]
pub struct Watch {
    pub hwnd: isize,
    pub kind: String,
    pub target: String,
    pub action: String,
    pub text: String,
    pub title: String,
    pub id: String,
    start: Option<usize>,
    hits: usize,
    blank: usize,
    last: Option<Vec<String>>,
    same_since: f64,
}

impl Watch {
    pub fn new(hwnd: isize, kind: &str, target: &str, action: &str, text: &str, title: &str) -> Self {
        let own = str::to_string;
        Self { hwnd, kind: own(kind), target: own(target), action: own(action), text: own(text), title: own(title), id: short_id(), start: None, hits: 0, blank: 0, last: None, same_since: 0.0 }
    }

    pub fn check(&mut self, names: Option<Vec<String>>, now: f64) -> String {
        let place = |usual: &str| if self.title.is_empty() { usual.to_string() } else { self.title.clone() };
        let Some(names) = names else { return format!("{} was closed, so I stopped watching it", place("That window")) };
        if names.is_empty() {
            self.blank += 1;
            return if self.blank > 20 { format!("I can't read {} any more, so I stopped watching it", place("that window")) } else { String::new() };
        }
        let gone = format!("{} isn't showing in {} any more", self.target, place("that window"));
        self.blank = 0;
        if self.kind == "still" {
            if self.last.as_ref() != Some(&names) {
                (self.last, self.same_since) = (Some(names), now);
            }
            return if now - self.same_since >= 20.0 { self.text.clone() } else { String::new() };
        }
        let (finished, words) = if self.kind == "thread" {
            let shape = Re::of(format!("{}, ([^,]+),", escape(&self.target)), "");
            let states: Vec<&str> = names.iter().filter_map(|name| shape.front(name)).map(|found| found.at(1)).collect();
            let finished = !states.contains(&"Working");
            (finished, match states.first() {
                Some(state) if finished => format!("{}: {}", self.target, state.to_lowercase()),
                _ => format!("{} is done", self.target),
            })
        } else {
            let wanted = self.target.to_lowercase();
            let count = names.iter().filter(|name| if self.kind == "gone" { name.to_lowercase() == wanted } else { name.to_lowercase().contains(&wanted) }).count();
            if self.start.is_none() {
                self.start = Some(count);
                if self.kind == "gone" && count == 0 {
                    return gone;
                }
            }
            (if self.kind == "gone" { count == 0 } else { Some(count) > self.start }, self.text.clone())
        };
        self.hits = if finished { self.hits + 1 } else { 0 };
        if self.hits >= if self.kind == "shows" { 1 } else { 2 } { words } else { String::new() }
    }
}
