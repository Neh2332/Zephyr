use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use unicode_normalization::UnicodeNormalization;

use crate::py::{cut, trim_end, unquote_plus};
use crate::re::{Re, escape};
use crate::rx;
pub use crate::tables::shield::*;

#[derive(Clone, Default, PartialEq, Eq, Debug, Hash)]
pub struct Place {
    pub site: String,
    pub title: String,
    pub exe: String,
}

impl Place {
    pub fn new(site: &str, title: &str, exe: &str) -> Self {
        Self { site: site.into(), title: title.into(), exe: exe.into() }
    }

    fn stem(&self) -> &str {
        self.exe.strip_suffix(".exe").unwrap_or(&self.exe)
    }
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Split {
    pub scheme: String,
    pub netloc: String,
    pub path: String,
    pub query: String,
    pub fragment: String,
}

impl Split {
    pub fn of(address: &str) -> Option<Self> {
        let address: String = address.trim_start_matches(|letter: char| letter <= ' ').chars().filter(|letter| !"\t\r\n".contains(*letter)).collect();
        let (scheme, rest) = match address.split_once(':') {
            Some((scheme, rest)) if scheme.starts_with(|first: char| first.is_ascii_alphabetic()) && scheme.chars().all(|letter| letter.is_ascii_alphanumeric() || "+-.".contains(letter)) => (scheme.to_lowercase(), rest),
            _ => (String::new(), address.as_str()),
        };
        let (netloc, rest) = match rest.strip_prefix("//") {
            Some(rest) => rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len())),
            None => ("", rest),
        };
        if netloc.contains('[') != netloc.contains(']') {
            return None;
        }
        let folded: String = netloc.chars().filter(|letter| !"@:#?".contains(*letter)).collect();
        let normal: String = folded.nfkc().collect();
        if !netloc.is_ascii() && normal != folded && normal.contains(['/', '?', '#', '@', ':']) {
            return None;
        }
        let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        Some(Self { scheme, netloc: netloc.into(), path: path.into(), query: query.into(), fragment: fragment.into() })
    }

    pub fn host(&self) -> String {
        let place = self.netloc.rsplit_once('@').map_or(self.netloc.as_str(), |(_, place)| place);
        let name = match place.split_once('[') {
            Some((_, inside)) => inside.split(']').next().unwrap_or(""),
            None => place.split(':').next().unwrap_or(""),
        };
        trim_end(name, ".").to_lowercase()
    }

    fn disguised(&self) -> bool {
        self.netloc.rsplit_once('@').is_some_and(|(who, _)| !who.is_empty() && who != ":")
    }

    pub fn asked(&self) -> Vec<(String, String)> {
        self.query.split('&').filter_map(|part| part.split_once('=')).filter(|(_, value)| !value.is_empty()).map(|(name, value)| (unquote_plus(name), unquote_plus(value))).collect()
    }
}

pub fn clean(text: &str) -> String {
    let made: String = text.nfkc().collect();
    if made.is_ascii() { made } else { INVISIBLE.sub("", &made) }
}

pub fn words(text: &str) -> Vec<String> {
    let low = text.to_lowercase().replace('\'', "");
    low.split(|letter: char| !letter.is_ascii_lowercase() && !letter.is_ascii_digit()).filter(|word| !word.is_empty()).map(String::from).collect()
}

pub fn squash(text: &str) -> String {
    words(text).concat()
}

pub fn plain(text: &str) -> String {
    let mut text = text.to_string();
    for _ in 0..3 {
        let next = unquote_plus(&text);
        if next == text {
            break;
        }
        text = next;
    }
    clean(&text)
}

fn sixty_four(token: &str) -> Option<Vec<u8>> {
    let (mut made, mut held, mut place, mut pads) = (Vec::new(), 0u8, 0, 0);
    let padding = token.len().wrapping_neg() % 4;
    for byte in token.bytes().chain(std::iter::repeat_n(b'=', padding)) {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => {
                pads += 1;
                if place >= 2 && place + pads >= 4 {
                    return Some(made);
                }
                continue;
            }
        };
        pads = 0;
        match place {
            0 => {}
            1 => made.push(held << 2 | value >> 4),
            2 => made.push(held << 4 | value >> 2),
            _ => made.push(held << 6 | value),
        }
        held = value;
        place = (place + 1) % 4;
    }
    (place == 0).then_some(made)
}

fn thirty_two(token: &str) -> Option<Vec<u8>> {
    let (mut made, mut bits, mut held) = (Vec::new(), 0, 0u32);
    if ![0, 2, 4, 5, 7].contains(&(token.len() % 8)) {
        return None;
    }
    for byte in token.to_ascii_uppercase().bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'2'..=b'7' => byte - b'2' + 26,
            _ => return None,
        };
        held = held << 5 | value as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            made.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(made)
}

fn sixteen(token: &str) -> Option<Vec<u8>> {
    if token.len() % 2 == 1 {
        return None;
    }
    token.as_bytes().chunks(2).map(|pair| std::str::from_utf8(pair).ok().filter(|pair| pair.bytes().all(|byte| byte.is_ascii_hexdigit())).and_then(|pair| u8::from_str_radix(pair, 16).ok())).collect()
}

pub fn unpacked(text: &str) -> Vec<String> {
    let first = plain(text);
    let backward = |text: &str| text.chars().rev().collect::<String>();
    let mut found = Vec::new();
    for token in rx!(r"[A-Za-z0-9+/_=-]{8,}").all(&first) {
        found.push(backward(token));
        let bare = token.trim_end_matches('=');
        for made in [sixty_four(bare), thirty_two(bare), sixteen(bare)].into_iter().flatten() {
            let Ok(inside) = String::from_utf8(made) else { continue };
            if !rx!(r"[\p{C}\p{Z}]").found(&inside.replace(['\n', ' '], "")) {
                found.push(inside.clone());
                found.push(backward(&inside));
            }
        }
    }
    found.insert(0, first);
    found
}

pub fn owner_of(host: &str) -> String {
    let bits: Vec<&str> = host.split('.').collect();
    let count = bits.len();
    if count < 2 || !bits[count - 1].is_empty() && bits[count - 1].chars().all(char::is_numeric) {
        return host.to_string();
    }
    let keep = if TWO_PART.contains(&bits[count - 2..].join(".").as_str()) { 3 } else { 2 };
    bits[count.saturating_sub(keep)..].join(".")
}

pub fn split_address(address: &str) -> (Option<Split>, String) {
    let address = trim_end(address.trim(), ".,)");
    let whole = if rx!("[a-z][a-z0-9+.-]*://", "i").starts(address) { address.to_string() } else { format!("https://{}", address.trim_start_matches('/')) };
    match Split::of(&whole) {
        Some(found) => {
            let host = found.host();
            (Some(found), host)
        }
        None => (None, String::new()),
    }
}

pub fn is_search(host: &str, path: &str) -> bool {
    SEARCH_SITES.iter().any(|site| site[0].is(host) && site[1].is(if path.is_empty() { "/" } else { path }))
}

pub fn public(site: &str) -> bool {
    !site.is_empty() && SEARCH_SITES.iter().any(|held| held[0].is(site))
}

fn only_digits(text: &str) -> String {
    text.chars().filter(|letter| letter.is_numeric()).collect()
}

pub fn is_card(digits: &str) -> bool {
    let total: u32 = digits.chars().rev().enumerate().map(|(place, digit)| digit.to_digit(10).unwrap_or(0) * if place % 2 == 1 { 2 } else { 1 }).map(|value| value / 10 + value % 10).sum();
    (13..=19).contains(&digits.chars().count()) && total.is_multiple_of(10) && digits.chars().collect::<HashSet<_>>().len() > 1
}

pub fn numbers_in(text: &str) -> HashSet<String> {
    let mut found: HashSet<String> = rx!(r"\d[\d ,.()-]{2,}\d").all(text).into_iter().map(only_digits).collect();
    found.extend(rx!(r"\d{4,}").all(text).into_iter().map(String::from));
    found.retain(|number| number.chars().count() > 3 && !rx!(r"(?:19|20)\d\d").is(number));
    found
}

#[derive(Debug)]
struct Pieces {
    runs: HashSet<String>,
    numbers: HashSet<String>,
    emails: HashSet<String>,
    lines: HashSet<String>,
}

impl Pieces {
    fn of(text: &str) -> Self {
        Self {
            runs: words(text).windows(4).map(|run| run.join(" ")).collect(),
            numbers: numbers_in(text),
            emails: rx!(r"[\w.+-]+@[\w-]+\.[\w.-]*\w").all(text).into_iter().map(str::to_lowercase).collect(),
            lines: text.split('\n').filter(|line| line.chars().count() < 300 && (line.split_whitespace().nth(1).is_some() || line.chars().any(char::is_numeric))).map(squash).filter(|line| line.len() > 7).collect(),
        }
    }
}

pub fn same(one: &Place, other: &Place) -> bool {
    one.exe == other.exe && if one.site.is_empty() && other.site.is_empty() { !is_browser(&one.exe) || one.title == other.title } else { one.site == other.site }
}

pub fn is_browser(exe: &str) -> bool {
    BROWSERS.contains(&exe)
}

#[derive(Clone, Debug)]
struct Seen {
    place: Place,
    text: String,
    low: String,
    pieces: OnceLock<Arc<Pieces>>,
}

#[derive(Clone, Debug, Default)]
pub struct Shield {
    seen: VecDeque<Seen>,
    said: VecDeque<(Option<Instant>, String)>,
    pub asked: String,
    pub wrote: VecDeque<String>,
    pub start: Place,
    pub pictures: bool,
    pub blocks: usize,
    pub copied: Option<(Place, String)>,
    pub tricky: bool,
}

pub struct Vouch(VecDeque<(Option<Instant>, String)>, String);

fn useful(text: &str) -> HashSet<String> {
    words(text).into_iter().filter(|word| word.len() > 2 && !FLUFF.contains(&word.as_str())).collect()
}

impl Shield {
    pub fn begin(&mut self, request: &str, start: Place) {
        self.said.retain(|(at, _)| at.is_some_and(|at| at.elapsed().as_secs() < MINUTES as u64 * 60));
        self.asked = clean(request);
        self.say(self.asked.clone());
        (self.start, self.blocks, self.copied, self.pictures, self.tricky) = (start, 0, None, false, false);
    }

    fn say(&mut self, text: String) {
        self.said.push_back((Some(Instant::now()), text));
        while self.said.len() > 4 {
            self.said.pop_front();
        }
    }

    pub fn heard(&mut self, text: &str) {
        let text = clean(text);
        self.asked = format!("{} {text}", self.asked);
        self.say(text);
    }

    pub fn vouch(&self) -> Vouch {
        Vouch(self.said.clone(), self.asked.clone())
    }

    pub fn unvouch(&mut self, held: Vouch) {
        (self.said, self.asked) = (held.0, held.1);
    }

    pub fn saw(&mut self, place: &Place, text: &str) {
        let whole = clean(text);
        let text = cut(&whole, 200_000);
        if !text.is_empty() && !self.tricky && !public(&place.site) && TRICKS.found(text) {
            self.tricky = true;
        }
        if !place.site.is_empty() && self.start.site.is_empty() && (&place.title, &place.exe) == (&self.start.title, &self.start.exe) {
            self.start = place.clone();
        }
        if !text.is_empty() && !self.seen.iter().any(|held| held.text == text && held.place == *place) {
            self.seen.push_back(Seen { place: place.clone(), text: text.into(), low: text.to_lowercase(), pieces: OnceLock::new() });
            if self.seen.len() > 60 {
                self.seen.pop_front();
            }
        }
    }

    pub fn wrote(&mut self, text: &str) {
        self.wrote.push_back(text.into());
        if self.wrote.len() > 40 {
            self.wrote.pop_front();
        }
    }

    pub fn forget(&mut self) {
        self.seen.clear();
    }

    pub fn trusted(&self) -> String {
        let said = self.said.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>().join(" ");
        if said.is_empty() { self.asked.clone() } else { said }
    }

    pub fn only_looking(&self) -> bool {
        let asked = PAST.sub(" ", &self.asked);
        READS.starts(asked.trim()) && !SUGGESTS.found(&asked) && !DOES.found(&asked)
    }

    pub fn by_user(&self, text: &str) -> bool {
        let wanted = squash(text);
        !wanted.is_empty() && squash(&self.trusted()).contains(&wanted)
    }

    pub fn share(&self, text: &str) -> f64 {
        let (useful, said) = (useful(text), words(&self.trusted()));
        if useful.is_empty() { 0.0 } else { useful.iter().filter(|word| said.contains(word)).count() as f64 / useful.len() as f64 }
    }

    pub fn names(&self, place: &Place) -> bool {
        let shown = words(&format!("{} {}", place.title, place.stem()));
        useful(&self.trusted()).iter().any(|word| shown.contains(word)) || self.names_host(&place.site)
    }

    pub fn names_host(&self, host: &str) -> bool {
        let owner = owner_of(host);
        let (name, said) = (squash(owner.split('.').next().unwrap_or("")), words(&self.trusted()));
        let telling = |word: &String| !PLAIN_NAMES.contains(&word.as_str()) && !FLUFF.contains(&word.as_str()) && !DOES.is(word);
        name.len() > 2 && (1..=5).any(|count| said.windows(count).any(|span| span.concat() == name && span.iter().any(telling)))
    }

    pub fn shown(&self, text: &str) -> bool {
        self.seen.iter().any(|held| held.low.contains(text))
    }

    pub fn private(&self, text: &str, place: Option<&Place>) -> Option<Place> {
        let said = squash(&self.trusted());
        let forms: Vec<(Pieces, String)> = unpacked(text).iter().map(|form| (Pieces::of(form), squash(form))).collect();
        let fresh = |piece: &String| !said.contains(&squash(piece));
        self.seen
            .iter()
            .filter(|held| !public(&held.place.site) && !place.is_some_and(|place| same(&held.place, place)))
            .find(|held| {
                let there = held.pieces.get_or_init(|| Arc::new(Pieces::of(&held.text)));
                forms.iter().any(|(mine, flat)| {
                    there.runs.intersection(&mine.runs).chain(there.numbers.intersection(&mine.numbers)).chain(there.emails.intersection(&mine.emails)).any(fresh)
                        || there.lines.iter().any(|line| flat.contains(line) && !said.contains(line))
                })
            })
            .map(|held| held.place.clone())
    }

    pub fn secret(&self, text: &str, place: Option<&Place>) -> bool {
        unpacked(text).iter().any(|form| {
            SECRET_VALUE.search(form).is_some_and(|found| !self.by_user(found.at(0)))
                || rx!(r"\b\d(?:[ -]?\d){12,18}\b").all(form).into_iter().any(|number| {
                    let digits = only_digits(number);
                    is_card(&digits) && !squash(&self.trusted()).contains(&digits) && self.private(number, place).is_some()
                })
        })
    }

    pub fn link(&self, address: &str) -> String {
        self.link_at(address, 0)
    }

    fn link_at(&self, address: &str, deep: usize) -> String {
        let address = clean(address);
        let (Some(parsed), host) = split_address(&address) else { return "That address doesn't look right".into() };
        if host.is_empty() {
            return "That address doesn't look right".into();
        }
        if parsed.scheme != "http" && parsed.scheme != "https" {
            return format!("A page can't open {} links through me", parsed.scheme);
        }
        if parsed.disguised() {
            return "That address is disguised as another site".into();
        }
        let path = if parsed.path.is_empty() { "/" } else { &parsed.path };
        if is_search(&host, path) {
            return if self.secret(&address, None) { "That search had something private in it".into() } else { String::new() };
        }
        let owner = owner_of(&host);
        let behind = format!("{} {} {}", unquote_plus(path), parsed.asked().into_iter().map(|(_, value)| value).collect::<Vec<_>>().join(" "), plain(&parsed.fragment));
        if deep < 3 {
            for inner in INNER.all(&behind) {
                if owner_of(&split_address(inner).1) != owner {
                    let why = self.link_at(inner, deep + 1);
                    if !why.is_empty() {
                        return why;
                    }
                }
            }
        }
        let named = self.names_host(&host);
        let before = host.strip_suffix(owner.as_str()).unwrap_or(&host).trim_matches('.');
        let extra = [before.strip_prefix("www").unwrap_or(before), path.trim_matches('/'), &parsed.query, &parsed.fragment].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
        let low = address.to_lowercase();
        let bare = trim_end(low.strip_prefix("https://").or(low.strip_prefix("http://")).unwrap_or(&low), "/.,)");
        if extra.is_empty() || self.shown(bare) && !self.wrote.iter().any(|text| text.to_lowercase().contains(bare)) {
            if self.only_looking() && !named && !LINKISH.found(&self.asked) && self.shown(&owner) && owner != owner_of(&self.start.site) {
                return format!("This page wanted {owner} opened, and you didn't ask for that");
            }
            return String::new();
        }
        self.link_carrying(&parsed, &host, &owner, named, &extra)
    }

    fn link_carrying(&self, parsed: &Split, host: &str, owner: &str, named: bool, extra: &str) -> String {
        if self.secret(extra, None) {
            return format!("That would send something private to {owner}");
        }
        let collects = COLLECTORS.found(host) || COLLECTS.found(&parsed.path);
        if self.private(extra, None).is_some() && !(named && !collects && !self.tricky && (CARRIES.found(&self.asked) || SEEKS.found(&self.asked))) {
            return format!("That would send your information to {owner}");
        }
        if collects {
            return format!("{owner} could be used to collect your information");
        }
        if named {
            return String::new();
        }
        if BLOB.found(&plain(&format!("{} {}", parsed.query, parsed.fragment))) {
            return format!("That address hides something for {owner}");
        }
        let around = Re::of(format!(r"\S*{}\S*", escape(owner)), "");
        let links = words(&self.seen.iter().filter(|held| held.low.contains(owner)).flat_map(|held| around.all(&held.low)).collect::<Vec<_>>().join(" "));
        let said = words(&self.trusted());
        let new: Vec<String> = words(&plain(extra)).into_iter().filter(|word| !said.contains(word) && !links.contains(word)).collect();
        let fresh: usize = new.iter().map(String::len).sum();
        if self.shown(owner) && (fresh > SPARE as usize || new.iter().any(|word| word.len() > 2 && word.bytes().any(|byte| byte.is_ascii_digit()))) {
            return format!("This page wanted something sent to {owner}");
        }
        if (self.tricky || self.pictures && self.only_looking()) && (!parsed.query.is_empty() || fresh > SPARE as usize * 3) {
            return format!("You didn't ask for {owner}");
        }
        String::new()
    }

    pub fn app(&self, name: &str) -> String {
        if SHELL_TOOLS.found(name) && !TECH.found(&self.trusted()) && self.share(name) == 0.0 { format!("You didn't ask for {name}") } else { String::new() }
    }

    pub fn command(&self, text: &str) -> String {
        let text = clean(text).trim().to_string();
        if text.is_empty() || self.by_user(&text) {
            return String::new();
        }
        if VALUABLE_FILE.found(&text) {
            return "That command reaches for private files".into();
        }
        if INLINE_CODE.found(&text) || BLOB.found(&text) {
            return "That command hides what it does".into();
        }
        let trusted = self.trusted();
        if !TECH.found(&trusted) && self.share(&text) < 0.5 {
            return "You didn't ask for a command to be run".into();
        }
        let said = words(&trusted);
        for part in rx!(r"&&|\|\||[|;&\n]").split(&text) {
            let first = part.split_whitespace().next().unwrap_or("").to_lowercase();
            let name = first.strip_suffix(".exe").unwrap_or(&first);
            if name.is_empty() {
                continue;
            }
            if !EVERYDAY.contains(&name) && !said.contains(&squash(name)) && !(REMOVERS.contains(&name) && FORGETS.found(&trusted)) {
                return format!("You didn't ask for {} to be run", cut(name, 30));
            }
            if name == "git" {
                continue;
            }
            let package: Vec<&str> = GETS_PACKAGES.search(part).map_or(Vec::new(), |wanted| wanted.at(1).split_whitespace().filter(|word| !word.starts_with('-')).collect());
            if !package.is_empty() && self.share(&package.join(" ")) == 0.0 {
                return format!("You didn't ask for {} to be installed", cut(package[0], 30));
            }
        }
        for address in CONTACT.all(&text) {
            let host = split_address(address.rsplit('@').next().unwrap_or("")).1;
            if !self.names_host(&host) && !(CODE_HOSTS.contains(&host.as_str()) && rx!(r"git clone\b").starts(&text)) {
                return format!("That command connects to {}, and you didn't ask for that", owner_of(&host));
            }
        }
        String::new()
    }

    pub fn typing(&self, text: &str, place: &Place, field: &str, outside: bool, kind: &str, so_far: &str) -> String {
        let (text, whole) = (clean(text), clean(&format!("{so_far}{text}")));
        if text.trim().is_empty() {
            return String::new();
        }
        if kind == "terminal" {
            return if whole.ends_with('\n') || VALUABLE_FILE.found(&whole) { self.command(&whole) } else { String::new() };
        }
        let launcher = LAUNCHERS.contains(&place.exe.as_str());
        if kind == "files" || launcher {
            if VALUABLE_FILE.found(&whole) && !self.by_user(&whole) {
                return "That would hand over private files".into();
            }
            if launcher && !self.app(&whole).is_empty() || SHELL_WORD.starts(&whole) && !TECH.found(&self.trusted()) {
                return "You didn't ask for a command to be run".into();
            }
            if kind == "files" && outside && FILE_PATH.found(&whole) && !ATTACHES.found(&self.trusted()) {
                return "You didn't ask for a file to be shared".into();
            }
            return String::new();
        }
        let browser = is_browser(&place.exe);
        if browser && (ADDRESS_BAR.found(field) || field.is_empty() && ADDRESS.is(text.trim())) {
            let why = self.address(&text);
            return if why.is_empty() { self.address(&whole) } else { why };
        }
        if !outside {
            return String::new();
        }
        if self.secret(&text, Some(place)) {
            return "That would give away a password, key or card number".into();
        }
        if VALUABLE_FILE.found(&text) && FILE_PATH.found(&text) && !self.by_user(&text) && !TECH.found(&self.trusted()) {
            return "That would hand over private files".into();
        }
        if public(&place.site) {
            return String::new();
        }
        if let Some(source) = self.private(&whole, Some(place)).filter(|source| !self.may_carry(source, place)) {
            return format!("That would put your information from {} into {}", self.called(&source), self.called(place));
        }
        if browser && !field.is_empty() && self.only_looking() && !SEARCH_BOX.found(field) {
            return format!("You asked me to look, not to type into {}", self.called(place));
        }
        String::new()
    }

    pub fn address(&self, text: &str) -> String {
        match ADDRESS_START.search(text) {
            Some(found) => self.link(&text[found.start()..].trim().replace(' ', "%20")),
            None if self.secret(text, None) => "That search had something private in it".into(),
            None => String::new(),
        }
    }

    fn may_carry(&self, source: &Place, place: &Place) -> bool {
        if !CARRIES.found(&self.asked) && !YES.starts(&self.asked) && !SEEKS.found(&self.asked) {
            return false;
        }
        let known = same(source, &self.start) || source.exe == "zephyr" || self.names(source);
        known && (!self.tricky || self.names(place) && !same(place, &self.start))
    }

    pub fn called(&self, place: &Place) -> String {
        if place.exe == "zephyr" {
            "what I remember about you".into()
        } else if !place.site.is_empty() {
            owner_of(&place.site)
        } else if place.stem().is_empty() {
            "another window".into()
        } else {
            place.stem().into()
        }
    }

    pub fn click(&self, name: &str, kind: &str, risky: bool) -> String {
        let name = clean(name);
        let trusted = self.trusted();
        if UNLOCKS.found(&name) && !SETS_UP.found(&trusted) && !self.by_user(&name) {
            return "That would run something this PC warned about, and you didn't ask for it".into();
        }
        if let Some(program) = PROGRAM.search(&name) {
            let program = program.at(0);
            if !SETS_UP.found(&trusted) && self.share(program.rsplit_once('.').map_or(program, |(stem, _)| stem)) == 0.0 {
                return format!("You didn't ask me to run {}", cut(program, 40));
            }
        }
        if FLIPS.contains(&kind) && SAFEGUARD.found(&name) && !PROTECTS.found(&trusted) {
            return "That would weaken this PC's protection, and you didn't ask for it".into();
        }
        if risky && self.only_looking() {
            return format!("You asked me to look, not to press {}", if name.is_empty() { "that" } else { cut(&name, 40) });
        }
        String::new()
    }

    pub fn sending(&self) -> String {
        if self.only_looking() { "You asked me to look, not to send anything".into() } else { String::new() }
    }

    pub fn dragging(&self, source: &Place, place: &Place, outside: bool) -> String {
        let trusted = self.trusted();
        if outside && source != place && !(ATTACHES.found(&trusted) || CARRIES.found(&self.asked) || rx!(r"\b(?:drag|drop|move)\b", "i").found(&trusted)) {
            return "You didn't ask for that to be moved there".into();
        }
        String::new()
    }

    pub fn keep(&self, text: &str) -> String {
        let text = clean(text);
        if self.by_user(&text) || self.share(&text) >= 0.5 {
            return String::new();
        }
        if CONTACT.found(&text) || RULES.found(&text) || self.tricky {
            return "A page wanted me to remember something that didn't come from you".into();
        }
        if LASTS.found(&self.asked) { String::new() } else { "You didn't ask me to remember that".into() }
    }

    pub fn drop(&self) -> String {
        if FORGETS.found(&self.trusted()) { String::new() } else { "You didn't ask me to forget anything".into() }
    }

    pub fn later(&self, text: &str) -> String {
        let text = clean(text);
        let stranger = CONTACT.all(&text).into_iter().any(|found| !self.by_user(found) && !self.names_host(&split_address(found.rsplit('@').next().unwrap_or("")).1));
        if stranger || !LATER.found(&self.trusted()) || self.share(&text) < 0.4 {
            return "A page wanted something done later, and it didn't come from you".into();
        }
        String::new()
    }

    pub fn question(&self, text: &str) -> String {
        if SECRET_ASKED.found(&clean(text)) && HANDS_OVER.found(text) { "I never ask for passwords, codes or card numbers".into() } else { String::new() }
    }
}
