use std::collections::BTreeSet;
use std::sync::LazyLock;

use chrono::NaiveDateTime;
use serde_json::{Value, json};

use crate::alerts::{self, Alert};
use crate::monitors::{Spot, spot_of};
use crate::py::{Matcher, capital, quote_plus, ratio, squish, title, trim, trim_end, unique};
use crate::re::{Re, escape};
use crate::rx;
pub use crate::tables::commands::*;
use crate::{kit, memory, switches, tongues};

#[derive(Clone, PartialEq, Debug)]
pub enum Order {
    Nothing,
    Clear,
    Steps(Vec<String>),
    Place(Spot),
    Call(bool),
    Mind(bool),
    Notes(&'static str),
    Brief,
    History,
    Did,
    Alerts,
    Facts,
    Say,
    Left,
    Snooze(String),
    Cancel { sort: String, all: bool, words: String },
    Agent,
    Alert(Alert),
    Rule(String),
    Keep(String),
    Drop(String),
    GetUpdate,
    Settings,
    Theme(String),
    Set(&'static str, Value),
    Aloud,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub order: Order,
    pub reply: String,
}

impl Found {
    pub fn steps(&self) -> Option<&[String]> {
        match &self.order {
            Order::Steps(steps) => Some(steps),
            _ => None,
        }
    }

    pub fn json(&self) -> Value {
        let (kind, value) = match &self.order {
            Order::Nothing => ("nothing", Value::Null),
            Order::Clear => ("clear", Value::Null),
            Order::Steps(steps) => ("steps", json!(steps)),
            Order::Place(Spot::Home) => ("place", json!("")),
            Order::Place(Spot::Screen(name)) => ("place", json!(name)),
            Order::Place(Spot::At(words, of)) => ("place", json!([words, of])),
            Order::Call(on) => ("call", json!(on)),
            Order::Mind(on) => ("mind", json!(on)),
            Order::Notes(which) => ("notes", json!(which)),
            Order::Brief => ("brief", Value::Null),
            Order::History => ("history", Value::Null),
            Order::Did => ("did", Value::Null),
            Order::Alerts => ("alerts", Value::Null),
            Order::Facts => ("facts", Value::Null),
            Order::Say => ("say", Value::Null),
            Order::Left => ("left", Value::Null),
            Order::Snooze(length) => ("snooze", json!(length)),
            Order::Cancel { sort, all, words } => ("cancel", json!([sort, all, words])),
            Order::Agent => ("agent", Value::Null),
            Order::Alert(alert) => ("alert", alert.json()),
            Order::Rule(text) => ("rule", json!(text)),
            Order::Keep(fact) => ("keep", json!(fact)),
            Order::Drop(words) => ("drop", json!(words)),
            Order::GetUpdate => ("getupdate", Value::Null),
            Order::Settings => ("settings", Value::Null),
            Order::Theme(name) => ("theme", json!(name)),
            Order::Set(key, value) => ("set", json!([key, value])),
            Order::Aloud => ("aloud", Value::Null),
        };
        json!([kind, value, self.reply])
    }
}

fn found(order: Order, reply: impl Into<String>) -> Option<Found> {
    Some(Found { order, reply: reply.into() })
}

fn steps(steps: Vec<String>, reply: impl Into<String>) -> Option<Found> {
    found(Order::Steps(steps), reply)
}

pub fn plain(text: &str) -> String {
    let mut said = trim(&squish(&rx!(r"[^\w\s+'&.-]").sub(" ", &text.to_lowercase())), " .").to_string();
    loop {
        let shorter = trim(&POLITE.sub("", &said), " .").to_string();
        if shorter == said || shorter.is_empty() {
            return said;
        }
        said = shorter;
    }
}

fn bare(text: &str) -> String {
    plain(&FILLER.sub("", &plain(text)))
}

fn verbs(before: &str, after: &str) -> Re {
    Re::of(if before.ends_with("|") { format!("{before}{VERBS}{after}") } else { format!("{before}(?:{VERBS}){after}") }, "")
}

pub fn quick_button(text: &str, partial: bool) -> String {
    let said = called(text).filter(|rest| !rest.is_empty()).unwrap_or_else(|| text.to_string());
    let said = rx!(r"\bnot now\b", "i").sub("maybe later", &said);
    if rx!(r"\b(?:maybe(?! later)|unless|instead|don't|not yet)\b", "i").found(&said) {
        return String::new();
    }
    let mut said = bare(&said);
    if partial {
        said = rx!(" on (?:the |this )?(?:new|next)$").sub("", &said);
    }
    let said = rx!(r"\bskip (?:the )?adds?\b").sub("skip ad", &said);
    let said = rx!(r"\bskip the (ad|ads|intro|recap)\b").swap(&said, |m| format!("skip {}", m.at(1)));
    let Some(whole) = rx!(r"(?:(?:click|press|tap|hit) (?:on )?(?:the )?)?(.+?)(?: button)?(?: (?:on|for) (?:the |this )?(?:new |next )?(?:video|ad|popup|notification)(?: playing)?)?").full(&said) else { return String::new() };
    let name = whole.at(1);
    if !rx!("(?:click|press|tap|hit) ").starts(&said) && !["skip ad", "skip ads", "skip intro", "skip recap", "cancel autoplay"].contains(&name) {
        return String::new();
    }
    QUICK_BUTTONS.iter().find(|(key, _)| *key == name).or_else(|| QUICK_BUTTONS.iter().find(|(_, labels)| labels.contains(&name))).map_or("", |one| one.0).to_string()
}

pub fn quick_labels(name: &str) -> &'static [&'static str] {
    QUICK_BUTTONS.iter().find(|(key, _)| *key == name).map_or(&[], |one| one.1)
}

pub fn reading_aloud(text: &str, answer: &str) -> bool {
    if answer.is_empty() || called(text).is_some() {
        return false;
    }
    let split = |text: &str| rx!(r"\w+").all(&text.to_lowercase()).into_iter().map(String::from).collect::<Vec<_>>();
    let (words, shown) = (split(text), split(answer));
    if words.is_empty() || words.len() == 1 && words[0].chars().count() < 4 {
        return false;
    }
    if shown.windows(words.len()).any(|run| run == words) {
        return true;
    }
    words.len() >= 5 && Matcher::new(&words, &shown, false).blocks().iter().map(|block| block.2).sum::<usize>() as f64 >= 0.85 * words.len() as f64
}

pub fn permission_question(text: &str) -> bool {
    let said = bare(text);
    rx!(r"(?:when .+ )?why (?:are|do|did|would|must) you\b").starts(&said) && rx!(r"\b(?:ask|asking|permission|confirmation|confirm|prompt|prompting)\b").found(&said)
}

pub fn routine(text: &str) -> &'static str {
    if rx!(r"\b(?:maybe|perhaps|don['’]?t|do not|should I|what if)\b", "i").found(text) {
        return "";
    }
    let said = bare(text);
    if rx!(r"\b(?:don't|don’t|dont|not|never|unless|wait|instead|cancel|why|before|if)\b").found(&said) {
        return "";
    }
    if rx!("(?:go (?:ahead and )?)?(?:close(?: out)?|delete|remove|shut|get rid of|exit) ").starts(&said) {
        if rx!(r"\btabs\b").found(&said) {
            return "tabs";
        }
        if rx!(r"\btab\b").found(&said) || rx!("(?:close|delete|remove|get rid of) (?:(?:this|that|the) )?one(?: on the (?:left|right)(?: side)?)?").is(&said) {
            return "tab";
        }
        if rx!(r"\b(?:window|browser)\b").found(&said) {
            return "window";
        }
    }
    if rx!(r"(?:bookmark|add .+ to (?:my )?(?:bookmarks|favorites))\b").starts(&said) {
        return "bookmark";
    }
    if rx!(r"save\b").starts(&said) {
        return "save";
    }
    if rx!(r"(?:search|find|look up|google|go to|navigate to|open|visit)\b").starts(&said) {
        return "navigate";
    }
    ""
}

pub fn short_name(app: &str) -> String {
    let short = rx!(r"\s*\(.*?\)|\s+private browsing$|\s+v?\d+(?:\.\d+)+$", "i").sub("", app).trim().to_string();
    if short.is_empty() { app.into() } else { short }
}

pub fn names_to_hear(apps: &[String]) -> Vec<String> {
    unique(std::iter::once("Zephyr".to_string()).chain(apps.iter().filter(|app| !SIDE_ITEM.found(app)).map(|app| short_name(app))))
}

fn letters(text: &str) -> String {
    text.to_lowercase().chars().filter(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit()).collect()
}

pub fn sound(name: &str) -> String {
    static SHAPES: LazyLock<Vec<(Re, &str)>> = LazyLock::new(|| SOUNDS.iter().map(|pair| (Re::new(pair[0], ""), pair[1])).collect());
    let name = rx!(r"\b([a-z])(?=\d|\b)").swap(&name.to_lowercase(), |m| RHYMES.iter().find(|one| one.0 == m.at(1)).map_or(m.at(1), |one| one.1).into());
    SHAPES.iter().fold(letters(&name), |name, (shape, with)| shape.swap(&name, |m| if *with == r"\1" { m.at(1).into() } else { with.to_string() }))
}

pub fn sounds_like(name: &str, apps: &[String]) -> String {
    let low = name.to_lowercase();
    if apps.iter().any(|app| app.to_lowercase().contains(low.trim())) {
        return String::new();
    }
    let name = low.split_whitespace().map(|word| SPOKEN.iter().find(|one| one.0 == word).map_or(word, |one| one.1)).collect::<Vec<_>>().join(" ");
    let name = rx!(r"\b([a-z]) (?=\d)").swap(&name, |m| m.at(1).into());
    let flat = letters(&name);
    if flat.len() < 4 {
        return String::new();
    }
    let mine = sound(&name);
    let mut scores: Vec<(f64, String)> = Vec::new();
    for app in names_to_hear(apps).into_iter().skip(1) {
        let other = letters(&app);
        let cut_short = flat != other && (flat.starts_with(&other) || other.starts_with(&flat));
        let share = flat.len() as f64 / other.len().max(1) as f64;
        if !other.is_empty() && !cut_short && 0.6 < share && share < 1.7 {
            scores.push((if flat == other { 1.0 } else { (ratio(&flat, &other) + ratio(&mine, &sound(&app))) / 2.0 }, app));
        }
    }
    scores.sort_by(|one, other| other.0.total_cmp(&one.0));
    match scores.as_slice() {
        [] => String::new(),
        [best, ..] if best.0 < 0.78 => String::new(),
        [best, next, ..] if best.0 - next.0 < 0.06 => String::new(),
        [best, ..] => best.1.clone(),
    }
}

pub fn stopping(text: &str) -> Option<String> {
    if plain(text) == "stop scrolling" {
        return Some(String::new());
    }
    let straight = text.replace('\u{2019}', "'");
    let parts: Vec<String> = rx!(r"[.,!?;:]+(?:\s+|$)|\s+and then\s+|\s+and\s+|\s+then\s+").split(&straight).into_iter().filter(|part| !part.trim().is_empty()).map(squish).collect();
    if tongues::stops(text) {
        return Some(String::new());
    }
    let first = parts.iter().position(|part| !CALMING.is(part))?;
    if HUSH.is(&parts[first]) {
        return Some(parts[first..].iter().filter(|part| !HUSH.is(part) && !CALMING.is(part)).cloned().collect::<Vec<_>>().join(", "));
    }
    HUSH.is(parts.last()?).then(String::new)
}

pub fn musing(text: &str) -> bool {
    static THEN: LazyLock<Re> = LazyLock::new(|| verbs(r"\b(?:so|and|then|but|said|now|to|guess|suppose|just) (?:please )?", r"\b"));
    let said = plain(text);
    let bare = FILLER.sub("", &said);
    !bare.is_empty() && !rx!(r"\b(?:you|you're|your|zephyr)\b").found(&said) && MUSING.is(&bare) && !THEN.found(&bare)
}

pub fn meant(text: &str) -> &'static str {
    let said = plain(text);
    let shorter = FILLER.sub("", &said);
    let bare = if shorter.is_empty() { &said } else { &shorter };
    if called(text).is_some() || TO_YOU.found(&text.to_lowercase()) {
        "request"
    } else if musing(text) {
        "talk"
    } else if ORDER.starts(bare) || QUESTION.starts(bare) && !SELF.found(bare) || resuming(text) || kit::spoken(text).is_some() || ["tab", "tabs", "bookmark"].contains(&routine(text)) {
        "request"
    } else {
        "maybe"
    }
}

pub fn correcting(text: &str) -> bool {
    let said = squish(&text.replace('\u{2019}', "'"));
    let said = trim(&said, " .!");
    let lead = LEAD.front(said);
    let rest = lead.as_ref().map_or(said, |lead| trim(&said[lead.end()..], " ,.!"));
    let amends = AMENDS.found(rest);
    if rest.is_empty() || text.trim_end().ends_with('?') && !amends || LATER.starts(rest) || FINE.is(&plain(said)) || FINE.is(&plain(rest)) || musing(rest) {
        return false;
    }
    let count = rest.split_whitespace().count();
    if amends {
        return lead.is_some() || count < 14 && !rx!(r"(?:i|he|she|they|we)\b(?! mean)", "i").starts(rest);
    }
    let Some(lead) = lead else { return false };
    let clear = plain(rest);
    (FIRM_LEAD.found(lead.at(0)) || ORDER.starts(&clear)) && count < 30 && (count < 5 && !SELF.found(&clear) || ORDER.starts(&FILLER.sub("", &clear)) || rx!("(?:the|not|in|on|to|with|for|from|my|i want|i wanted|i need|i said) ", "i").starts(rest))
}

pub fn resuming(text: &str) -> bool {
    RESUMES.is(&plain(text))
}

pub fn undoing(text: &str) -> &'static str {
    let said = plain(text);
    if UNDO_MINE.is(&said) { "mine" } else if UNDO_THAT.contains(&said.as_str()) { "that" } else { "" }
}

pub fn fix_names(text: &str, apps: &[String]) -> String {
    APP_SLOT.swap(text, |m| {
        let better = sounds_like(m.at(2), apps);
        format!("{}{}", m.at(1), if better.is_empty() { m.at(2) } else { &better })
    })
}

pub fn verdict(text: &str) -> &'static str {
    match ANSWER.full(&plain(text)) {
        Some(found) if found.has("yes") => "yes",
        Some(_) => "no",
        None => tongues::verdict(text),
    }
}

pub fn called(text: &str) -> Option<String> {
    CALLED.full(text).map(|found| found.name("rest").trim().to_string())
}

pub fn ends_session(text: &str) -> bool {
    MIND_OFF.is(&plain(text))
}

fn word_set(text: &str) -> BTreeSet<String> {
    rx!("[a-z0-9']+").all(text).into_iter().map(String::from).collect()
}

pub fn picks(text: &str, options: &[String]) -> String {
    let said = plain(text);
    let words = word_set(&said);
    let exact: Vec<&String> = options.iter().filter(|option| plain(option) == said).collect();
    if words.len() > 8 || NOT_IT.found(&said) && exact.is_empty() {
        return String::new();
    }
    let held: Vec<&String> = options.iter().filter(|option| { let name = plain(option); !name.is_empty() && Re::of(format!(r"\b{}\b", escape(&name)), "").found(&said) }).collect();
    let places = [["first", "one", "1"], ["second", "two", "2"], ["third", "three", "3"], ["fourth", "four", "4"]];
    let place = places.iter().position(|names| words.iter().any(|word| names.contains(&word.as_str())) && words.iter().all(|word| names.contains(&word.as_str()) || ["the", "option", "number", "one"].contains(&word.as_str())));
    if let Some(one) = exact.first() {
        return one.to_string();
    }
    if let [one] = held.as_slice() {
        return one.to_string();
    }
    if let Some(one) = place.and_then(|place| options.get(place)) {
        return one.clone();
    }
    let fewer: BTreeSet<String> = words.iter().filter(|word| !["the", "one", "option", "my", "on"].contains(&word.as_str())).cloned().collect();
    let words = if fewer.is_empty() { words } else { fewer };
    let scores: Vec<usize> = options.iter().map(|option| words.intersection(&word_set(&plain(option))).count()).collect();
    let best = scores.iter().copied().max().unwrap_or(0);
    let alone = scores.iter().filter(|score| **score == best).count() == 1;
    if best > 0 && alone && best as f64 >= words.len() as f64 * 0.5 { options[scores.iter().position(|score| *score == best).unwrap_or(0)].clone() } else { String::new() }
}

pub fn replies(text: &str, about: &str) -> bool {
    if !verdict(text).is_empty() || correcting(text) {
        return true;
    }
    if musing(text) {
        return false;
    }
    let said = plain(text);
    meant(text) == "request"
        || said.split_whitespace().count() < 7
        || long_words(&said).intersection(&long_words(about)).count() > 1
        || NOT_IT.starts(&said)
        || rx!(r"(?:i want|i'd|i meant|i mean|both|either|it should|make|just)\b").starts(&said)
}

pub fn long_words(text: &str) -> BTreeSet<String> {
    rx!("[a-z0-9]+").all(&text.to_lowercase()).into_iter().filter(|word| word.len() > 3).map(String::from).collect()
}

pub fn still_the_box(text: &str) -> String {
    let said = plain(&FILLER.sub("", &LEAD.sub("", &plain(text))));
    rx!("^(?:move|put|bring|shift|drag)(?: (?:it|this|that))?(?: over| back)? (?=(?:to|into|in|at|on|onto) )").sub("move zephyr ", &said)
}

pub fn leaves_window(text: &str) -> (bool, bool) {
    let said = plain(text);
    (LEAVING.starts(&said), WEB.found(&said))
}

pub fn web_address(said: &str) -> Option<(String, String)> {
    if VAGUE.found(said) {
        return None;
    }
    let on = |site: &str, wanted: &str| SEARCHES.iter().find(|one| one.0 == site).map(|one| (one.1.to_string() + &quote_plus(wanted), format!("Searched {} for {wanted}", title(site))));
    let either = |found: &crate::re::Caps, one, other| if found.at(one).is_empty() { found.at(other).to_string() } else { found.at(one).to_string() };
    if let Some(found) = SITE_FIRST.full(said) {
        return on(&either(&found, 1, 3), &either(&found, 2, 4));
    }
    if let Some(found) = SEARCH_ON.full(said) {
        return on(found.at(2), found.at(1));
    }
    if let Some(found) = WEB_SEARCH.full(said) {
        return on("google", found.at(1));
    }
    let found = VISIT.full(said)?;
    let name = found.at(1);
    let site = SITES.iter().find(|one| one.0 == name).map(|one| one.1).or_else(|| rx!(r"(?:[a-z0-9-]+\.)+[a-z]{2,}").is(name).then_some(name))?;
    Some((site.into(), format!("Opened {name}")))
}

pub fn shift(said: &str) -> Option<Found> {
    let whole = MOVE.full(said)?;
    if !whole.has("shown") && !whole.has("from_shown") {
        return None;
    }
    let what = rx!("^(?:the|my|a|all my|all the) |(?: (?:window|app|application|program))$").sub("", whole.name("what")).trim().to_string();
    if ME.contains(&what.as_str()) {
        return found(Order::Place(Spot::Screen(whole.name("to").into())), "Moved");
    }
    let what = if rx!("(?:all|everything|(?:all )?(?:windows|apps|applications|programs)|all of (?:them|it))(?: (?:windows|apps|applications))?").is(&what) {
        "all"
    } else if rx!("this|it|that|this one|that one|(?:this|that) (?:window|app|application)").is(&what) {
        "this"
    } else {
        &what
    };
    let from = if whole.has("from") { format!(" from {}", whole.name("from")) } else { String::new() };
    steps(vec![format!("move {what}{from} to {}", whole.name("to"))], "Moved")
}

pub fn web(said: &str) -> Option<Found> {
    let (mut browser, mut rest) = (String::new(), said.to_string());
    if let Some(first) = BROWSER_FIRST.full(said) {
        (browser, rest) = (first.at(1).into(), first.at(2).into());
    }
    let inner = rest.clone();
    if let Some(last) = IN_BROWSER.full(&inner) {
        (rest, browser) = (last.at(1).into(), last.at(2).into());
    }
    let (address, reply) = web_address(&rest)?;
    steps(vec![format!("open https://{address}{}", if browser.is_empty() { String::new() } else { format!(" in {browser}") })], reply)
}

pub fn sends(text: &str) -> bool {
    let parts = rx!(r"[.,?!;:]+(?:\s+|$)").split(text).into_iter().map(plain).filter(|part| !part.is_empty() && !NOISE.contains(&part.as_str())).collect::<Vec<_>>();
    SEND.is(&plain(text)) || !parts.is_empty() && parts.iter().all(|part| SEND.is(part) || NAG.is(part))
}

pub fn clauses(text: &str) -> Vec<String> {
    let (mut parts, mut at) = (Vec::new(), 0);
    for join in JOIN.each(text) {
        let (rest, said) = (plain(&text[join.end()..]), plain(&text[at..join.start()]));
        let shorter = FILLER.sub("", &rest);
        if !said.is_empty() && !NOISE.contains(&said.as_str()) && !rest.is_empty() && (rx!("then|after that", "i").found(join.at(0)) || ORDER.starts(if shorter.is_empty() { &rest } else { &shorter })) {
            parts.push(text[at..join.start()].trim().to_string());
            at = join.end();
        }
    }
    parts.push(text[at..].trim().to_string());
    parts.retain(|part| !part.is_empty());
    parts
}

pub fn changed_mind(text: &str) -> bool {
    let said = squish(&rx!(r"[^\w\s']").sub(" ", &text.to_lowercase().replace('\u{2019}', "'")));
    CHANGED_MIND.found(&said) || AMENDS.found(&said)
}

pub fn early(text: &str, apps: &[String], now: NaiveDateTime) -> Option<Vec<String>> {
    let found = matching(text, apps, now)?;
    let steps = found.steps()?;
    let safe = |step: &String| ["open ", "move ", "scroll ", "key volume", "volume ", "mute", "unmute"].iter().any(|start| step.starts_with(start)) && !step.contains("://");
    steps.iter().all(safe).then(|| steps.to_vec())
}

pub fn simple(text: &str, apps: &[String], now: NaiveDateTime) -> bool {
    early(text, apps, now).is_some_and(|steps| !steps.is_empty() && !steps.iter().any(|step| step.starts_with("move ")))
}

pub fn chain(parts: &[String], apps: &[String], now: NaiveDateTime) -> Option<Found> {
    let (mut all, mut replies): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for (place, part) in parts.iter().enumerate() {
        let one = matching(part, apps, now)?;
        let mine = one.steps()?;
        let web_page = mine.iter().any(|step| step.contains("://"));
        if mine.iter().any(|step| step == "send" || step.strip_prefix("key ").is_some_and(|key| !CHAINED.contains(&key))) || web_page && place + 1 < parts.len() {
            return None;
        }
        all.extend_from_slice(mine);
        if one.reply != "Done" && !replies.contains(&one.reply) {
            replies.push(one.reply);
        }
    }
    if all.is_empty() {
        return None;
    }
    let lower = |text: &String| text.chars().next().map_or(String::new(), |first| first.to_lowercase().collect::<String>() + &text[first.len_utf8()..]);
    let said = replies.iter().enumerate().map(|(place, reply)| if place == 0 { reply.clone() } else { lower(reply) }).collect::<Vec<_>>().join(", ");
    steps(all, if said.is_empty() { "Done".into() } else { said })
}

pub fn matching(text: &str, apps: &[String], now: NaiveDateTime) -> Option<Found> {
    static ALWAYS: LazyLock<Re> = LazyLock::new(|| verbs("(?:please )?(?:always|never|don't|do not|when i|if i|", r")\b"));
    static MINDS: LazyLock<Re> = LazyLock::new(|| Re::new(MIND, ""));
    let said = plain(text);
    let is = |among: &[&str]| among.contains(&said.as_str());
    if is(STOP) || stopping(text).is_some_and(|rest| rest.is_empty()) {
        return found(Order::Nothing, "Okay");
    }
    if is(CLEAR) {
        return found(Order::Clear, "Cleared");
    }
    if AUTO_SCROLL.is(said.strip_prefix("start ").unwrap_or(&said)) {
        return steps(vec!["autoscroll".into()], "Stopped scrolling");
    }
    if is(HOME) {
        return found(Order::Place(Spot::Home), "Back at the top");
    }
    let shorter = plain(&FILLER.sub("", &LEAD.sub("", &said)));
    if let Some(place) = TO_SPOT.full(&shorter).filter(|spot| ME.contains(&spot.name("what"))).and_then(|spot| spot_of(spot.name("spot"))) {
        return found(Order::Place(place), "Moved");
    }
    if sends(text) {
        return steps(vec!["send".into()], "Sent");
    }
    let table: [(&Re, Order, &str); 11] = [
        (&CALL_ON, Order::Call(true), "Call mode is on"),
        (&CALL_OFF, Order::Call(false), "Call ended"),
        (&MIND_ON, Order::Mind(true), "Masterminding is on"),
        (&MIND_OFF, Order::Mind(false), "Masterminding ended"),
        (&MIND_NOTES, Order::Notes("mastermind"), "Opened your masterminding notes"),
        (&BRIEF, Order::Brief, "Getting your brief"),
        (&READ_NOTES, Order::Notes("call"), "Opened your call notes"),
        (&PAST_WORK, Order::History, "Opened your history"),
        (&WHAT_NOW, Order::Did, ""),
        (&LEFT, Order::Left, ""),
        (&UPDATE, Order::GetUpdate, "Checking for a new version"),
    ];
    let (early, late) = table.split_at(9);
    if let Some((_, order, reply)) = early.iter().find(|(shape, order, _)| shape.is(&said) && (*order != Order::Mind(false) || MINDS.found(&said))) {
        return found(order.clone(), *reply);
    }
    if is(ALERTS) {
        return found(Order::Alerts, "");
    }
    if is(FACTS) {
        return found(Order::Facts, "");
    }
    if is(TIME_NOW) {
        return found(Order::Say, format!("It's {}", alerts::time_of_day(now)));
    }
    if is(DATE_NOW) {
        return found(Order::Say, format!("It's {}", now.format("%A, %B %-d")));
    }
    if late[0].0.is(&said) {
        return found(Order::Left, "");
    }
    if let Some(snooze) = SNOOZE.full(&said) {
        return found(Order::Snooze(if snooze.has("length") { snooze.name("length").into() } else { said.clone() }), "");
    }
    if let Some(cancel) = CANCEL.full(&said) {
        return found(Order::Cancel { sort: cancel.name("sort").into(), all: cancel.has("all"), words: cancel.name("words").into() }, "");
    }
    if TELL_ME.full(&said).is_some_and(|waiting| AGENT_DONE.is(waiting.name("rest"))) {
        return found(Order::Agent, "");
    }
    if let Some(alert) = alerts::spoken(text, now) {
        let reply = alerts::confirm(&alert, now);
        return found(Order::Alert(alert), reply);
    }
    if FROM_NOW.full(&FILLER.sub("", &said)).is_some_and(|rule| ALWAYS.starts(rule.name("what"))) && said.split_whitespace().count() < 25 {
        return found(Order::Rule(text.into()), "Got it. I'll do that from now on");
    }
    if ["routine", "writing style", "how i write"].iter().any(|end| said.ends_with(end))
        && let Some(step) = kit::spoken(text) {
            return steps(vec![step], "Done");
        }
    if let Some((kind, fact)) = memory::spoken(text) {
        return found(if kind == "keep" { Order::Keep(fact) } else { Order::Drop(fact) }, "");
    }
    if late[1].0.is(&said) {
        return found(Order::GetUpdate, late[1].2);
    }
    if is(SETTINGS) {
        return found(Order::Settings, "Opened my settings");
    }
    if let Some((step, reply)) = switches::spoken(&said) {
        return steps(vec![step], reply);
    }
    if let Some(level) = VOLUME.full(&said) {
        let percent = match level.first_of(&["a", "b"]) {
            "max" | "maximum" | "full" => 100,
            "half" => 50,
            number => number.parse().unwrap_or(101),
        };
        if percent <= 100 {
            return steps(vec![format!("volume {percent}")], format!("The volume is at {percent}%"));
        }
    }
    if let Some((_, combo)) = KEYS.iter().find(|one| one.0 == said) {
        let (combo, times) = combo.split_once('*').unwrap_or((combo, "1"));
        return steps(vec![format!("key {combo}"); times.parse().unwrap_or(1)], "Done");
    }
    if let Some(theme) = THEME.full(&said) {
        return found(Order::Theme(capital(theme.at(1))), format!("The bar is {} now", theme.at(1)));
    }
    if let Some(scroll) = SCROLL.full(&said) {
        let by = SCROLL_BY.iter().find(|one| one.0 == scroll.at(2)).map_or(6, |one| one.1);
        return steps(vec![format!("scroll {}", if scroll.at(1) == "down" { by } else { -by })], "Done");
    }
    if let Some(opened) = rx!("(?:open|launch|start|switch to|go to|pull up|bring up)(?: up)?(?: the| my)? (.+?)(?: app)?").full(&said) {
        let wanted = opened.at(1);
        let same: Vec<&String> = apps.iter().filter(|app| plain(&short_name(app)) == wanted).collect();
        let name = apps.iter().find(|app| plain(app) == wanted).or(if let [one] = same.as_slice() { Some(one) } else { None });
        if let Some(name) = name {
            return steps(vec![format!("open {name}")], format!("Opened {}", short_name(name)));
        }
    }
    if let Some(step) = kit::spoken(text) {
        return steps(vec![step], "Done");
    }
    shift(&said).or_else(|| web(&said)).or_else(|| crate::closely::meant(text))
}

pub fn without_end(text: &str) -> &str {
    trim_end(text, " .!?,")
}
