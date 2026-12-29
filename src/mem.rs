use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::time::Instant;

use chrono::Days;
use serde_json::{Map, Value, json};

use crate::alerts;
use crate::commands;
use crate::memory::{SECRET, words_of};
use crate::py::{cut, squish, trim, unique};
use crate::re::{Re, escape};
use crate::rx;
use crate::store;
pub use crate::tables::mem::*;

pub type Contact = Map<String, Value>;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: String,
    pub kind: String,
    pub cue: String,
    pub text: String,
    pub count: i64,
    pub at: String,
}

impl Note {
    fn from_json(value: &Value) -> Option<Self> {
        let word = |key: &str| value[key].as_str().map(String::from);
        let kind = word("kind")?;
        WORTH.iter().any(|(name, _)| *name == kind).then_some(())?;
        Some(Self { id: word("id")?, kind, cue: word("cue")?, text: word("text")?, count: value["count"].as_i64()?, at: word("at")? })
    }

    fn json(&self) -> Value {
        json!({ "id": self.id, "kind": self.kind, "cue": self.cue, "text": self.text, "count": self.count, "at": self.at })
    }

    pub fn worth(&self) -> f64 {
        let age = alerts::from_iso(&self.at).map_or(DAYS, |at| (alerts::now() - at).num_days().max(0));
        let base = WORTH.iter().find(|(name, _)| *name == self.kind).map_or(0, |(_, worth)| *worth);
        base as f64 * (1.0 + (self.count.max(1) as f64).ln()) * 0.5f64.powf(age as f64 / 60.0)
    }

    pub fn spell(&self) -> (String, String) {
        let times = if self.count > 1 { format!("{} times", self.count) } else { String::new() };
        let words = match self.kind.as_str() {
            "rule" => format!("From now on: {}", self.text),
            "like" => format!("You said: {}", self.text),
            "fix" => format!("\"{}\" means: {}", self.cue, self.text),
            "way" => format!("\"{}\" worked like this: {}", self.cue, self.text),
            _ => format!("You undid \"{}\"", self.cue),
        };
        (words, times)
    }
}

fn name_words(text: &str) -> BTreeSet<String> {
    rx!("[a-z0-9-]+").all(&text.to_lowercase()).into_iter().map(String::from).collect()
}

fn topic(name: &str) -> &'static [&'static [&'static str]] {
    TOPICS.iter().find(|(known, _)| *known == name).map_or(&[&[], &[]], |(_, held)| held)
}

pub fn topics_of(text: &str) -> BTreeSet<String> {
    let words: BTreeSet<String> = name_words(text).iter().map(|word| word.strip_suffix('s').unwrap_or(word).to_string()).collect();
    TOPICS.iter().filter(|(_, held)| held.iter().any(|group| group.iter().any(|word| words.contains(*word)))).map(|(name, _)| format!("#{name}")).collect()
}

pub fn gist(text: &str) -> BTreeSet<String> {
    let mut kept: BTreeSet<String> = words_of(text).into_iter().filter(|word| !VAGUE.contains(&word.as_str())).collect();
    kept.extend(topics_of(text));
    kept
}

pub fn same(one: &str, two: &str) -> f64 {
    let (first, second) = (words_of(one), words_of(two));
    if first.is_empty() || second.is_empty() { 0.0 } else { first.intersection(&second).count() as f64 / first.union(&second).count() as f64 }
}

pub fn subject(text: &str) -> (&'static str, String) {
    let low = text.to_lowercase();
    let said = trim(&low, " .");
    match rx!(r" for (.+)$").search(said) {
        Some(about) => ("for", words_of(about.at(1)).into_iter().collect::<Vec<_>>().join(" ")),
        None => ("what", rx!(" (?:in|on|with|using|to|at) ").split(said)[0].to_string()),
    }
}

pub fn alike(said: &str) -> &str {
    ALIKE.full(said).map_or("", |found| found.at(1))
}

pub fn tidy(text: &str) -> String {
    let short = squish(&CUT.sub("", &squish(text)));
    trim(&short, " .,").to_string()
}

fn dictated(text: &str, start: usize) -> bool {
    let before = &text[..start];
    WRITING.found(before) || SEEKING.found(rx!(r"[,.;!?\n]").split(before).last().unwrap_or(&""))
}

pub fn preferences(text: &str) -> Vec<(&'static str, String)> {
    let text = text.replace('\u{2019}', "'");
    if SECRET.found(&text) {
        return Vec::new();
    }
    let rules = RULES.iter().flat_map(|pattern| pattern.each(&text)).filter(|found| !dictated(&text, found.start())).map(|found| rx!("^please ", "i").sub("", &tidy(found.name("what"))));
    let rules: Vec<String> = unique(rules).into_iter().filter(|rule| LASTING.starts(rule) && !WRITING.starts(rule)).collect();
    let likes = LIKES.each(&text).into_iter().filter(|found| !dictated(&text, found.start()) && !rules.iter().any(|rule| found.at(0).contains(rule.as_str()))).map(|found| tidy(found.at(0)));
    let likes = unique(likes);
    let fits = |kind: &str, words: &str| !gist(words).is_empty() && !POINTING.found(words) && (3..25).contains(&(words.split_whitespace().count() + usize::from(kind == "rule")));
    let found = rules.into_iter().map(|rule| ("rule", rule)).chain(likes.into_iter().map(|like| ("like", like)));
    found.filter(|(kind, words)| fits(kind, words)).map(|(kind, words)| (kind, cut(&words, LONGEST as usize).to_string())).collect()
}

fn total(held: &Value) -> f64 {
    held.as_object().into_iter().flatten().filter_map(|(_, spent)| spent.as_f64()).sum()
}

fn thousandths(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

pub struct Mem {
    pub on: bool,
    pub notes: Vec<Note>,
    pub apps: Map<String, Value>,
    pub contacts: Vec<Contact>,
    pub version: u64,
    told: HashSet<String>,
    saved_at: Instant,
    place: PathBuf,
}

impl Mem {
    pub fn new(place: PathBuf) -> Self {
        let kept = store::read_json(&place);
        let list = |key: &str| kept[key].as_array().cloned().unwrap_or_default();
        let word = |held: &Value, key: &str| held[key].as_str().map(String::from);
        let sound = |held: &Value| Some(Self::valid_contact(&word(held, "app")?, &word(held, "name")?, &word(held, "thread")?));
        Self {
            on: true,
            notes: list("notes").iter().filter_map(Note::from_json).collect(),
            apps: kept["apps"].as_object().into_iter().flatten().filter(|(_, app)| app["days"].is_object() && app["screens"].is_object()).map(|(name, app)| (name.clone(), app.clone())).collect(),
            contacts: list("contacts").into_iter().filter(|held| sound(held) == Some(true)).filter_map(|held| held.as_object().cloned()).take(100).collect(),
            version: 0,
            told: HashSet::new(),
            saved_at: Instant::now(),
            place,
        }
    }

    pub fn save(&mut self) {
        self.store();
        self.version += 1;
    }

    fn store(&mut self) {
        if self.notes.len() > MOST as usize {
            let mut order: Vec<usize> = (0..self.notes.len()).collect();
            order.sort_by(|a, b| self.notes[*a].worth().total_cmp(&self.notes[*b].worth()));
            let weakest: HashSet<usize> = order.into_iter().take(self.notes.len() - MOST as usize).collect();
            let mut at = 0;
            self.notes.retain(|_| {
                at += 1;
                !weakest.contains(&(at - 1))
            });
        }
        let oldest = (alerts::now().date() - Days::new(DAYS as u64)).to_string();
        for app in self.apps.values_mut() {
            if let Some(days) = app["days"].as_object_mut() {
                days.retain(|day, _| *day > oldest);
            }
        }
        let busiest: Vec<String> = self.busiest().into_iter().filter(|name| self.apps[name]["days"].as_object().is_some_and(|days| !days.is_empty())).take(APPS as usize).collect();
        self.apps = busiest.into_iter().map(|name| (name.clone(), self.apps[&name].clone())).collect();
        store::write_json(&self.place, &json!({ "notes": self.notes.iter().map(Note::json).collect::<Vec<_>>(), "apps": self.apps, "contacts": self.contacts }));
        self.saved_at = Instant::now();
    }

    pub fn valid_contact(app: &str, name: &str, thread: &str) -> bool {
        ["discord", "instagram", "messenger", "signal", "whatsapp", "telegram", "slack", "teams"].contains(&app)
            && rx!(r"[\w.'-]+(?: [\w.'-]+){0,3}").is(name)
            && name.chars().count() <= 64
            && !SECRET.found(name)
            && rx!(r"[\w.-]{0,80}").is(thread)
    }

    pub fn contact(&self, app: &str, name: &str) -> Option<Contact> {
        let wanted = name.to_lowercase();
        self.contacts.iter().find(|held| self.on && held["app"] == app && held["name"].as_str().is_some_and(|known| known.to_lowercase() == wanted)).cloned()
    }

    pub fn remember_contact(&mut self, app: &str, name: &str, thread: &str) -> Option<Contact> {
        if !self.on || !Self::valid_contact(app, name, thread) {
            return None;
        }
        let old = self.contact(app, name);
        if let Some(old) = &old {
            if old["thread"] != "" {
                return (old["thread"] == thread).then(|| old.clone());
            }
            if thread.is_empty() {
                return Some(old.clone());
            }
        }
        let person: Contact = [("app", app), ("name", name), ("thread", thread)].into_iter().map(|(key, held)| (key.to_string(), json!(held))).collect();
        self.contacts.retain(|held| Some(held) != old.as_ref());
        self.contacts.truncate(99);
        self.contacts.insert(0, person.clone());
        self.save();
        Some(person)
    }

    pub fn remove_contact(&mut self, person: &Contact) {
        self.contacts.retain(|held| held != person);
        self.save();
    }

    pub fn keep(&mut self, kind: &str, text: &str, cue: &str) -> bool {
        let cue = trim(cut(&squish(cue), LONGEST as usize), " .").to_string();
        let text = trim(cut(text, LONGEST as usize), " .,").to_string();
        if !self.on || text.is_empty() || SECRET.found(&format!("{cue} {text}")) {
            return false;
        }
        let old = |note: &Note| if cue.is_empty() { matches!(note.kind.as_str(), "rule" | "like") && subject(&note.text) == subject(&text) } else { note.kind == kind && same(&note.cue, &cue) >= 0.8 };
        let again = self.notes.iter().find(|note| old(note) && note.text.to_lowercase() == text.to_lowercase()).map(|note| (note.id.clone(), note.count));
        self.notes.retain(|note| !old(note));
        let known = again.is_some();
        let (id, count) = again.map_or_else(|| (alerts::short_id(), 1), |(id, count)| (id, count + 1));
        self.notes.push(Note { id, kind: kind.into(), cue: cue.clone(), text: text.clone(), count, at: alerts::now().format("%Y-%m-%dT%H:%M:%S").to_string() });
        self.save();
        !known
    }

    pub fn listen(&mut self, request: &str) -> Vec<String> {
        preferences(request).into_iter().filter(|(kind, text)| self.keep(kind, text, "")).map(|(_, text)| text).collect()
    }

    pub fn corrected(&mut self, before: &str, said: &str) -> bool {
        let said = squish(&said.replace('\u{2019}', "'"));
        let lead = commands::LEAD.front(&said).map_or(0, |lead| lead.end());
        let said = rx!(r"^(?:i (?:said|meant|wanted|want)|not that,?)\s+", "i").sub("", &said[lead..]);
        let said = trim(&said, " .,!");
        self.forget_way(before);
        if POINTING.found(said) || POINTING.found(before) || gist(said).difference(&gist(before)).next().is_none() {
            return false;
        }
        self.keep("fix", said, before)
    }

    pub fn forget_way(&mut self, request: &str) {
        let held = self.notes.len();
        self.notes.retain(|note| note.kind != "way" || same(&note.cue, request) < 0.7);
        if self.notes.len() != held {
            self.save();
        }
    }

    pub fn worked(&mut self, request: &str, steps: &[String]) {
        let mut lines: Vec<&str> = Vec::new();
        for step in steps {
            let step = if step.starts_with("Typed ") { "Typed the text" } else { step };
            if !matches!(step.split_whitespace().next(), Some("Waited" | "Scrolled" | "Remembered" | "Forgot") | None) && lines.last() != Some(&step) {
                lines.push(step);
            }
        }
        let text = lines.join(", ");
        let fixed = self.notes.iter().any(|note| note.kind == "fix" && same(&note.cue, request) >= 0.8);
        if (2..=6).contains(&lines.len()) && text.chars().count() <= LONGEST as usize && words_of(request).len() > 1 && !POINTING.found(request) && !fixed {
            self.keep("way", &text, request);
        }
    }

    pub fn undone(&mut self, request: &str, steps: &[String]) {
        self.forget_way(request);
        let quiet = ["Remembered", "Forgot", "Set a", "Cancelled", "Kept", "Changed", "Waited"];
        let steps: Vec<&str> = steps.iter().filter(|step| !quiet.iter().any(|start| step.starts_with(start))).map(|step| if step.starts_with("Typed ") { "Typed the text" } else { step.as_str() }).take(3).collect();
        if !steps.is_empty() && !POINTING.found(request) {
            self.keep("undone", &steps.join(", "), request);
        }
    }

    pub fn recall(&mut self, request: &str, facts: &[String], fresh: bool) -> String {
        if fresh {
            self.told.clear();
        }
        if !self.on {
            let facts: Vec<&String> = facts.iter().filter(|fact| self.told.insert((*fact).clone())).collect();
            return if facts.is_empty() { String::new() } else { format!("You remember: {}.", facts.iter().map(|fact| fact.as_str()).collect::<Vec<_>>().join("; ")) };
        }
        let about = gist(request);
        let mut ranked: Vec<&Note> = self.notes.iter().collect();
        ranked.sort_by(|a, b| b.worth().total_cmp(&a.worth()));
        let fits = |note: &Note| {
            let close = if note.cue.is_empty() { 0.0 } else { same(&note.cue, request) };
            match note.kind.as_str() {
                "rule" => true,
                "like" => about.intersection(&gist(&note.text)).next().is_some(),
                "fix" => close >= 0.6,
                "way" => close >= 0.7,
                _ => close >= 0.7 && note.count > 1,
            }
        };
        let groups = [
            ("rule", "Rules they gave you", 5),
            ("fact", "You remember", 5),
            ("fix", "When they asked this before, they corrected it to", 1),
            ("like", "They told you", 5),
            ("way", "What worked last time", 1),
            ("undone", "They undid this before", 1),
        ];
        let groups: Vec<(&str, &str, Vec<(String, String)>)> = groups
            .into_iter()
            .map(|(kind, lead, most)| {
                let found = if kind == "fact" { facts.iter().map(|fact| (fact.clone(), fact.clone())).take(most).collect() } else { ranked.iter().filter(|note| note.kind == kind && fits(note)).map(|note| (note.id.clone(), note.text.clone())).take(most).collect() };
                (kind, lead, found)
            })
            .collect();
        let usual = self.usual(request);
        let (mut said, mut left, mut rules_left) = (Vec::new(), BUDGET, RULE_ROOM);
        for (kind, lead, found) in groups {
            let mut chosen = Vec::new();
            for (key, text) in found {
                let room = if kind == "rule" { left.min(rules_left) } else { left };
                let cost = text.chars().count() as i64 + 2 + if chosen.is_empty() { lead.len() as i64 + 3 } else { 0 };
                if self.told.contains(&key) || cost > room {
                    continue;
                }
                chosen.push(text);
                self.told.insert(key);
                left -= cost;
                rules_left -= if kind == "rule" { cost } else { 0 };
            }
            if !chosen.is_empty() {
                said.push(format!("{lead}: {}.", chosen.join("; ")));
            }
        }
        if !usual.is_empty() && (usual.chars().count() as i64) < left && self.told.insert(usual.clone()) {
            said.push(usual);
        }
        said.join(" ")
    }

    pub fn saw(&mut self, app: &str, screen: &str, minutes: f64) {
        if !self.on || SKIPPED.contains(&app.to_lowercase().as_str()) {
            return;
        }
        let seen = self.apps.entry(app).or_insert_with(|| json!({ "days": {}, "screens": {} }));
        let today = alerts::now().date().to_string();
        seen["days"][&today] = json!(thousandths(seen["days"][&today].as_f64().unwrap_or(0.0) + minutes));
        if !screen.is_empty() {
            for spent in seen["screens"].as_object_mut().into_iter().flatten() {
                *spent.1 = json!(thousandths(spent.1.as_f64().unwrap_or(0.0) * 0.999));
            }
            seen["screens"][screen] = json!(thousandths(seen["screens"][screen].as_f64().unwrap_or(0.0) + minutes));
        }
        if self.saved_at.elapsed().as_secs() > 300 {
            self.store();
        }
    }

    pub fn minutes(&self, app: &str) -> f64 {
        total(&self.apps[app]["days"])
    }

    fn busiest(&self) -> Vec<String> {
        let mut names: Vec<String> = self.apps.keys().cloned().collect();
        names.sort_by(|a, b| self.minutes(b).total_cmp(&self.minutes(a)));
        names
    }

    pub fn screen(&self, app: &str) -> String {
        let held = &self.apps[app]["screens"];
        let mut best = ("", 0.0);
        for (name, spent) in held.as_object().into_iter().flatten() {
            let spent = spent.as_f64().unwrap_or(0.0);
            if spent > best.1 {
                best = (name, spent);
            }
        }
        if best.1 >= 30.0 && best.1 >= 0.8 * total(held) { best.0.to_string() } else { String::new() }
    }

    pub fn usage(&self, most: usize) -> Vec<(String, String)> {
        self.busiest()
            .into_iter()
            .take(most)
            .filter(|name| self.minutes(name) >= 1.0)
            .map(|name| {
                let (spent, screen) = (self.minutes(&name), self.screen(&name));
                let long = if spent >= 60.0 { format!("{:.0} h", spent / 60.0) } else { format!("{spent:.0} min") };
                (name, if screen.is_empty() { long } else { format!("{long}, {screen} screen") })
            })
            .collect()
    }

    pub fn favorite(&self, about: &str) -> String {
        let apps = topic(about)[1];
        let ranked: Vec<String> = self.busiest().into_iter().filter(|name| name_words(name).iter().any(|word| apps.contains(&word.as_str()))).collect();
        match ranked.as_slice() {
            [first, rest @ ..] if self.minutes(first) >= 30.0 && rest.first().is_none_or(|next| self.minutes(first) >= 2.0 * self.minutes(next)) => first.clone(),
            _ => String::new(),
        }
    }

    pub fn usual(&self, request: &str) -> String {
        let said = request.to_lowercase();
        if rx!(r"\b(?:put|move|back|usual|usually|normal|normally|belongs?|place)\b").found(&said) {
            for app in self.apps.keys() {
                let screen = self.screen(app);
                if !screen.is_empty() && Re::of(format!(r"\b{}\b", escape(&app.to_lowercase())), "").found(&said) {
                    return format!("They keep {app} on the {screen} monitor.");
                }
            }
        }
        for about in topics_of(request) {
            let about = &about[1..];
            let named = name_words(&said).iter().any(|word| topic(about)[1].contains(&word.as_str()));
            let app = if named { String::new() } else { self.favorite(about) };
            if !app.is_empty() && matches!(about, "web" | "music" | "mail") {
                return format!("For {about} they mostly use {app}.");
            }
        }
        String::new()
    }

    fn stated(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.notes.iter().filter(|note| matches!(note.kind.as_str(), "rule" | "like")).map(|note| note.text.as_str())
    }

    pub fn app_for(&self, said: &str, facts: &[String]) -> String {
        let Some((_, about)) = GENERIC.iter().find(|(name, _)| *name == alike(said)) else { return String::new() };
        let known = format!("#{about}");
        if !self.on || facts.iter().map(String::as_str).chain(self.stated()).any(|text| topics_of(text).contains(&known)) {
            return String::new();
        }
        self.favorite(about)
    }

    pub fn browser(&self, facts: &[String]) -> String {
        if !self.on {
            return String::new();
        }
        for text in self.stated().rev().chain(facts.iter().rev().map(String::as_str)) {
            let named = BROWSER.all(text);
            if named.len() == 1 && !AGAINST.found(text) && rx!(r"\b(?:links?|websites?|sites?|web|browser|browse|browsing|internet)\b", "i").found(text) && !rx!(r"\b(?:for|when|if|except|work|school|only)\b", "i").found(text) {
                return named[0].to_string();
            }
        }
        String::new()
    }

    pub fn lines(&self, most: usize) -> Vec<(Note, String, String)> {
        let mut notes = self.notes.clone();
        notes.sort_by(|a, b| b.worth().total_cmp(&a.worth()));
        notes.truncate(most);
        notes.into_iter().map(|note| (note.clone(), note.spell().0, note.spell().1)).collect()
    }

    pub fn drop(&mut self, words: &str) -> String {
        let wanted = words_of(words);
        let scores: Vec<usize> = self.notes.iter().map(|note| if matches!(note.kind.as_str(), "rule" | "like" | "fix") { wanted.intersection(&words_of(&note.text)).count() } else { 0 }).collect();
        let Some(best) = crate::memory::clear_best(&scores, wanted.len()) else { return String::new() };
        let gone = self.notes.remove(best);
        self.save();
        gone.text
    }

    pub fn remove(&mut self, chosen: &str) {
        self.notes.retain(|note| note.id != chosen);
        self.save();
    }

    pub fn remove_app(&mut self, name: &str) {
        self.apps.shift_remove(name);
        self.save();
    }

    pub fn swap(&mut self, out: &[Note], back: &[Note]) {
        self.notes.retain(|note| !out.contains(note));
        self.notes.extend_from_slice(back);
        self.save();
    }

    pub fn clear(&mut self) {
        self.contacts.clear();
        self.notes.clear();
        self.apps.clear();
        self.told.clear();
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank(name: &str) -> Mem {
        let place = std::env::temp_dir().join(format!("zephyr-mem-{name}-{}.json", alerts::short_id()));
        Mem::new(place)
    }

    #[test]
    fn contacts_keep_their_first_thread() {
        let mut mem = blank("contacts");
        assert!(mem.remember_contact("discord", "Dana", "").is_some());
        assert!(mem.remember_contact("discord", "dana", "123").is_some());
        assert_eq!(mem.contacts.len(), 1);
        assert!(mem.remember_contact("discord", "Dana", "456").is_none());
        assert!(mem.remember_contact("pager", "Dana", "").is_none());
        let again = Mem::new(mem.place.clone());
        assert_eq!(again.contacts, mem.contacts);
    }

    #[test]
    fn rules_are_told_once_and_corrections_replace_ways() {
        let mut mem = blank("rules");
        assert_eq!(mem.listen("From now on open links in Firefox"), ["open links in Firefox"]);
        assert_eq!(mem.recall("open the news", &[], true), "Rules they gave you: open links in Firefox.");
        assert_eq!(mem.recall("open the news", &[], false), "");
        assert_eq!(mem.browser(&[]), "Firefox");
        mem.worked("open the school portal", &["Opened Firefox".into(), "Clicked Portal".into()]);
        assert!(mem.notes.iter().any(|note| note.kind == "way"));
        assert!(mem.corrected("open the school portal", "no, I meant the grades site"));
        assert!(!mem.notes.iter().any(|note| note.kind == "way"));
        assert!(mem.notes.iter().any(|note| note.kind == "fix" && note.text == "the grades site"));
    }

    #[test]
    fn a_favorite_needs_clear_use() {
        let mut mem = blank("favorite");
        mem.saw("Spotify", "left", 40.0);
        mem.saw("explorer", "left", 40.0);
        assert_eq!(mem.app_for("open music", &[]), "Spotify");
        assert_eq!(mem.usual("put Spotify back"), "They keep Spotify on the left monitor.");
        mem.saw("Tidal", "", 30.0);
        assert_eq!(mem.app_for("open music", &[]), "");
        assert_eq!(mem.apps.len(), 2);
    }
}
