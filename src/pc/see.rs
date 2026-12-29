use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::Duration;

use crate::eyes;
use crate::fault::{Res, refused, wrong};
use crate::history::Kind;
use crate::files;
use crate::frame::Frame;
use crate::marks::{Element, Pair, Spot, beside, dot, echoed, inside, listing, meet, middle_of, ranges};
use crate::memory::SECRET;
use crate::monitors::{self, Rect};
use crate::os::{Cell, Raw, Role, Window};
use crate::py::{cut, squish};
use crate::rx;
use crate::shield;
use crate::steps::{Step, parse_spot, useful_words};

use super::*;

const TASKBAR: [&str; 12] = ["taskbar", "tray", "bottom", "icon", "corner", "clock", "wifi", "volume", "battery", "start", "bluetooth", "notifications"];
const HIDDEN: &str = "This is a password manager, so its contents are hidden.";

type Seen = Vec<(String, Element)>;

fn long(text: &str, most: usize) -> String {
    cut(&squish(&shield::clean(text)), most).to_string()
}

fn state_of(raw: &Raw) -> &'static str {
    if matches!(raw.kind, "edit" | "document") && raw.focused {
        return " (focused)";
    }
    match raw.kind {
        kind if kind == "checkbox" || raw.toggled == Some(true) => raw.toggled.map_or("", |on| if on { " (on)" } else { " (off)" }),
        "button" if raw.pressed => " (on)",
        "item" | "tab" | "radio" | "treeitem" | "row" if raw.selected => " (selected)",
        _ => "",
    }
}

fn told_of(one: &Element) -> Told {
    (one.kind, one.name.clone(), one.value.clone(), one.state)
}

impl Pc {
    fn locked(&self) -> bool {
        self.is_vault(self.window)
    }

    pub fn scan(&mut self) -> Seen {
        let window = self.here();
        self.scan_of(window)
    }

    pub fn scan_of(&self, window: Window) -> Seen {
        let mut sources = vec![window];
        sources.extend(self.os.popups(self.window));
        if TASKBAR.iter().any(|word| self.wanted.contains(*word)) {
            sources.extend(self.os.taskbars().into_iter().filter(|bar| *bar != window));
        }
        let (mut found, mut seen, mut spots): (Seen, HashSet<(&str, String, Rect)>, HashMap<String, usize>) = Default::default();
        for source in sources {
            let Some(edge) = self.os.rect(source) else { continue };
            for raw in self.os.read(source) {
                let Some(one) = self.take_in(&raw, edge) else { continue };
                if !seen.insert((one.kind, one.name.clone(), one.rect)) {
                    continue;
                }
                let key = if raw.key.is_empty() { format!("{source}:{}:{}:{:?}", one.kind, one.name, one.rect) } else { format!("{source}:{}", raw.key) };
                match spots.get(&key) {
                    Some(at) => found[*at].1 = one,
                    None => {
                        spots.insert(key.clone(), found.len());
                        found.push((key, one));
                    }
                }
            }
        }
        let echoes = echoed(&found.iter().map(|one| one.1.clone()).collect::<Vec<_>>());
        found.into_iter().zip(echoes).filter(|one| !one.1).map(|one| one.0).collect()
    }

    fn take_in(&self, raw: &Raw, edge: Rect) -> Option<Element> {
        let rect = raw.rect;
        if raw.kind.is_empty() || rect.2 - rect.0 < 3 || rect.3 - rect.1 < 3 || !inside(rect, edge) {
            return None;
        }
        let mut name = long(&raw.name, 300);
        if name.is_empty() && matches!(raw.kind, "button" | "menuitem" | "link" | "image") {
            name = self.name_for(raw);
        }
        if name.is_empty() && !matches!(raw.kind, "edit" | "document" | "combobox") {
            return None;
        }
        let value = if raw.password { String::new() } else { long(&raw.value, 2000) };
        Some(Element { kind: raw.kind, name, value, state: state_of(raw), rect, node: raw.node.clone() })
    }

    fn name_for(&self, raw: &Raw) -> String {
        let told = long(&raw.help, 60);
        let name = if told.is_empty() {
            let made = files::words_of(&rx!(r"[_\W]+").sub(" ", &raw.made)).join(" ");
            let made = if rx!(r"\d{2}|[a-f\d]{8}").found(&made) { String::new() } else { rx!(r"\b(?:btn|button|icon|img|image|id|ctl|control|part|radix|react|view)\b").sub(" ", &made) };
            cut(&squish(&made), 40).to_string()
        } else {
            told
        };
        if self.wanted.is_disjoint(&useful_words(&name)) { String::new() } else { name }
    }

    pub fn scan_changes(&mut self) -> usize {
        if self.here() != self.told_window {
            return 1;
        }
        self.scan().iter().filter(|(key, one)| self.told.get(key) != Some(&told_of(one))).count()
    }

    pub fn glimpse(&mut self) -> Option<Frame> {
        let window = self.here();
        self.portrait(window).map(|picture| picture.shrink(256, 144))
    }

    pub fn portrait(&self, window: Window) -> Option<Frame> {
        let (left, top, right, bottom) = self.os.rect(window)?;
        let size = (right - left) as i64 * (bottom - top) as i64;
        if self.locked() || self.is_vault(window) || size <= 0 || size >= 40_000_000 { None } else { self.os.portrait(window) }
    }

    pub fn look(&mut self, shot: &str, find: &str, note: &str) -> Res<Reply> {
        self.check()?;
        self.here();
        let mut lines: Vec<String> = Some(note).filter(|note| !note.is_empty()).map(String::from).into_iter().collect();
        lines.extend(self.read_elements(find));
        let mut picture = None;
        if !shot.is_empty() {
            let (told, data) = self.picture(shot)?;
            lines.extend(told);
            picture = data;
        }
        Ok(Reply { text: lines.join("\n"), picture })
    }

    pub fn glance(&mut self) -> Res<Reply> {
        self.check()?;
        self.here();
        let others = self.others();
        let listed = if others.is_empty() { "none".into() } else { others.join("; ") };
        self.told.clear();
        self.elements.clear();
        (self.told_window, self.told_others) = (self.window, Some(others));
        Ok(Reply::text(format!("{}\nOther windows: {listed}\nContents not listed, because the request seems to be about something else.", self.headline())))
    }

    pub fn read_page(&mut self) -> Res<Reply> {
        let window = self.here();
        if self.locked() {
            return Ok(Reply::text(HIDDEN));
        }
        self.place(window, true);
        let mut lines: Vec<String> = Vec::new();
        for words in self.words_whole() {
            if !lines.iter().rev().take(3).any(|line| *line == words) {
                lines.push(words);
            }
        }
        let text = shield::clean(&lines.join("\n"));
        let place = self.place(window, false);
        self.shield.saw(&place, &text);
        let (most, count) = (LONGEST_READ as usize, text.chars().count());
        let more = if count > most { format!("\n{} more characters not shown. Use find to search them.", count - most) } else { String::new() };
        let shown = if text.is_empty() { "None that can be read. Ask for a shot." } else { cut(&text, most) };
        Ok(Reply::text(format!("{}\nText of the window:\n{shown}{more}", self.headline())))
    }

    fn words_whole(&mut self) -> Vec<String> {
        let words = self.words_on_page();
        if !words.is_empty() {
            return words;
        }
        self.scan().into_iter().map(|one| one.1).filter(|one| matches!(one.kind, "document" | "edit") && !one.value.is_empty()).map(|one| one.value).collect()
    }

    pub fn do_copy(&mut self, action: &Step) -> Res<()> {
        let place = self.open_place()?;
        let flat = |text: &str| squish(text).to_lowercase();
        let (first, last) = (flat(action["first"].as_str().unwrap_or("")), flat(action["last"].as_str().unwrap_or("")));
        let whole = self.words_whole().join("\n");
        let lines: Vec<&str> = whole.lines().collect();
        let Some(from) = lines.iter().position(|line| flat(line).contains(&first)) else {
            return wrong(format!("\"{}\" isn't in this window. Use read to see its words", cut(&first, 60)));
        };
        let Some(upto) = lines.iter().rposition(|line| flat(line).contains(&last)).filter(|upto| *upto >= from) else {
            return wrong(format!("\"{}\" doesn't come after that. Use read to see its words", cut(&last, 60)));
        };
        let text = lines[from..=upto].join("\n");
        let count = self.take_text(place, &text)?;
        self.remarks.push(format!("Copied {count} lines. key ctrl+v pastes them."));
        Ok(())
    }

    pub fn take_text(&mut self, place: Place, text: &str) -> Res<usize> {
        if text.is_empty() {
            return wrong("There's no text there that can be copied");
        }
        self.shield.saw(&place, &shield::clean(text));
        if !self.os.set_clipboard(text) {
            return wrong("The clipboard is busy");
        }
        self.shield.copied = Some((place, "copy".into()));
        self.note_kind(Kind::Safe);
        Ok(text.lines().count())
    }

    fn open_place(&mut self) -> Res<Place> {
        let window = self.guard()?;
        if self.locked() { refused(HIDDEN) } else { Ok(self.place(window, true)) }
    }

    pub fn text_here(&mut self) -> Res<(Place, String)> {
        let place = self.open_place()?;
        let text = self.words_whole().join("\n");
        if text.trim().is_empty() { self.text_pictured() } else { Ok((place, text)) }
    }

    pub fn text_pictured(&mut self) -> Res<(Place, String)> {
        let place = self.open_place()?;
        let Some(shown) = self.portrait(self.window) else { return wrong("I can't see that window") };
        let lines: Vec<String> = self.os.read_words(&shown).iter().map(|line| line.iter().map(|word| word.0.as_str()).collect::<Vec<_>>().join(" ")).collect();
        Ok((place, lines.join("\n")))
    }

    pub fn words_on_page(&mut self) -> Vec<String> {
        let window = self.here();
        self.os.names(window, true).unwrap_or_default()
    }

    pub fn table_here(&mut self) -> Vec<Cell> {
        let window = self.here();
        self.os.table(window).into_iter().map(|(row, column, text)| (row, column, squish(&shield::clean(&text)))).collect()
    }

    pub fn headline(&self) -> String {
        format!("Window: {} ({}){}", cut(&self.os.title(self.window), 80), self.exe(self.window), self.place_said(self.window))
    }

    fn place_said(&self, window: Window) -> String {
        let spot = monitors::label(&self.monitor_of(window));
        if spot.is_empty() { spot } else { format!(" [{spot} monitor]") }
    }

    fn others(&self) -> Vec<String> {
        let among = self.os.monitors();
        let side = |window: Window| if among.len() > 1 { monitor_among(self.os.rect(window), &among).side } else { "" };
        let shown = self.os.windows().into_iter().filter(|window| *window != self.window && !matches!(self.os.role(*window), Role::Desktop | Role::Taskbar));
        let named = shown.map(|window| (self.called(window), side(window)));
        named.map(|(name, side)| if side.is_empty() { name } else { format!("{name} [{side}]") }).take(10).collect()
    }

    pub fn number(&mut self, key: &str) -> u32 {
        let next = self.numbers.len() as u32 + 1;
        *self.numbers.entry(key.into()).or_insert(next)
    }

    fn scene(&mut self, pairs: &[Pair], title: &str) -> String {
        if self.careful() {
            self.last_scene = None;
            return String::new();
        }
        let mut hints: Vec<String> = Vec::new();
        for state in ["focused", "selected"] {
            let labels: Vec<String> = pairs.iter().map(|one| &one.1).filter(|one| one.state.contains(state) && !one.name.is_empty() && !SECRET.found(&one.name)).take(3).map(|one| format!("{} {}", one.kind, cut(&one.name, 55))).collect();
            if !labels.is_empty() {
                hints.push(format!("{state}: {}", labels.join(", ")));
            }
        }
        if let Some((_, window, caption, point)) = self.speech_start.take().filter(|start| clock() - start.0 < 30.0) {
            if window == self.window && caption == cut(&self.os.title(window), 80) {
                let under = pairs.iter().filter(|(_, one)| !one.name.is_empty() && one.kind != "document" && inside(dot(point), one.rect));
                let under = under.min_by_key(|(_, one)| (one.rect.2 - one.rect.0) as i64 * (one.rect.3 - one.rect.1) as i64);
                if let Some((number, one)) = under.filter(|(_, one)| !SECRET.found(&one.name)) {
                    hints.push(format!("pointer at speech start: {number} {}", cut(&one.name, 55)));
                }
            } else if !caption.is_empty() && !SECRET.found(&caption) {
                hints.push(format!("window at speech start: {caption}"));
            }
        }
        let summary = hints.join("; ");
        if !SECRET.found(title) && !self.shield.tricky {
            self.last_scene = Some((clock(), cut(format!("{title} {summary}").trim(), 260).to_string()));
        }
        summary
    }

    fn read_elements(&mut self, find: &str) -> Vec<String> {
        self.elements.clear();
        self.pressed.clear();
        let (others, mut lines) = (self.others(), vec![self.headline()]);
        if self.locked() {
            (self.last_scene, self.speech_start) = (None, None);
            self.previous_scene.clear();
            self.forget();
            lines.push(HIDDEN.into());
            return lines;
        }
        let mut found = self.scan();
        self.listed = found.len();
        self.seen = self.unlabelled(&found);
        found.extend(self.seen.iter().cloned());
        self.saw(&found);
        let same = self.told_window == self.window && !self.told.is_empty();
        let (mut pairs, mut fresh): (Vec<Pair>, Vec<Pair>) = (Vec::new(), Vec::new());
        for (key, one) in &found {
            let number = self.number(key);
            self.elements.insert(number, one.clone());
            pairs.push((number, one.clone()));
            if self.told.get(key) != Some(&told_of(one)) {
                fresh.push((number, one.clone()));
            }
        }
        let hints = self.scene(&pairs, &lines[0].clone());
        if !hints.is_empty() {
            lines.push(format!("Current context: {hints}"));
        }
        let mut gone: Vec<u32> = Vec::new();
        if same {
            let now: HashSet<&str> = found.iter().map(|one| one.0.as_str()).collect();
            gone = self.told.keys().filter(|key| !now.contains(key.as_str())).filter_map(|key| self.numbers.get(key)).copied().collect();
            gone.sort_unstable();
            for (_, one) in fresh.iter_mut().filter(|(_, one)| SAYING.contains(&one.kind) && one.state.is_empty() && self.past.contains(&one.name)) {
                one.state = " (shown before)";
            }
            let names: HashSet<&str> = found.iter().map(|one| one.1.name.as_str()).collect();
            let earlier: Vec<String> = self.told.values().filter(|old| SAYING.contains(&old.0) && !old.1.is_empty() && !names.contains(old.1.as_str())).map(|old| old.1.clone()).collect();
            self.past.extend(earlier);
        }
        self.moved = !same || !fresh.is_empty() || !gone.is_empty();
        if !same || self.moved {
            self.extra.clear();
        }
        for (key, one) in self.extra.clone() {
            let number = self.number(&key);
            self.elements.insert(number, one);
        }
        self.told = found.iter().map(|(key, one)| (key.clone(), told_of(one))).collect();
        self.told_window = self.window;
        if self.told_others.as_ref() != Some(&others) {
            lines.push(format!("Other windows: {}", if others.is_empty() { "none".into() } else { others.join("; ") }));
            self.told_others = Some(others);
        }
        lines.extend(self.report(&pairs, &fresh, &gone, same));
        if !find.is_empty() {
            lines.extend(self.find_in(find, pairs, &found));
        }
        lines
    }

    fn find_in(&mut self, find: &str, mut pairs: Vec<Pair>, found: &[(String, Element)]) -> Vec<String> {
        let mut words = useful_words(find);
        if words.is_empty() {
            words.insert(find.to_lowercase().trim().into());
        }
        let score = |text: &str| {
            let (many, low) = (words.intersection(&useful_words(text)).count(), text.to_lowercase());
            if many > 0 { many * 2 } else { words.iter().any(|word| low.contains(word.as_str())) as usize }
        };
        let mut scores: Vec<usize> = pairs.iter().map(|(_, one)| score(&format!("{} {}", one.name, one.value))).collect();
        let nothing = scores.iter().all(|score| *score == 0);
        if nothing && self.seen.is_empty() {
            let picture = self.portrait(self.window);
            let corner = self.corner();
            let seen = picture.map_or(Vec::new(), |picture| self.eye(&picture, found.iter().map(|one| &one.1), eyes::BROAD, corner));
            if !seen.is_empty() {
                self.saw(&seen.iter().map(|one| (String::new(), one.clone())).collect::<Vec<_>>());
                pairs = self.keep_seen(seen).into_iter().filter(|one| one.1.kind == "word").collect();
                scores = pairs.iter().map(|(_, one)| score(&one.name)).collect();
            }
        }
        let best = scores.iter().copied().max().unwrap_or(0);
        let spots: Vec<usize> = scores.iter().enumerate().filter(|(_, score)| **score > 0 && **score >= best).map(|one| one.0).take(FOUND as usize).collect();
        let hits = beside(&pairs, &spots);
        if hits.is_empty() { vec![format!("Nothing matches {find}.")] } else { std::iter::once("Found:".to_string()).chain(listing(&hits, 300, false)).collect() }
    }

    fn report(&self, pairs: &[Pair], fresh: &[Pair], gone: &[u32], same: bool) -> Vec<String> {
        if pairs.is_empty() {
            return vec!["No readable elements here. Ask for a shot.".into()];
        }
        let mut lines = Vec::new();
        if same && fresh.len() as f64 <= (pairs.len() as f64 * 0.6).max(8.0) {
            if fresh.is_empty() && gone.is_empty() {
                return vec!["No visible change.".into()];
            }
            if !fresh.is_empty() {
                lines.push("Changed:".into());
                lines.extend(listing(&fresh[..fresh.len().min(CHANGES as usize)], 60, false));
            }
            if fresh.len() > CHANGES as usize {
                lines.push(format!("{} more changes. Use find to search them.", fresh.len() - CHANGES as usize));
            }
            if !gone.is_empty() {
                lines.push(format!("Gone: {}", ranges(gone)));
            }
            return lines;
        }
        let chosen = self.choose(pairs);
        lines.extend(listing(&chosen, 60, true));
        if chosen.len() < pairs.len() {
            lines.push(format!("{} more not listed. Use find to search them.", pairs.len() - chosen.len()));
        }
        lines
    }

    pub fn choose(&self, pairs: &[Pair]) -> Vec<Pair> {
        if pairs.len() <= LISTED as usize {
            return pairs.to_vec();
        }
        let hits: Vec<usize> = pairs.iter().map(|(_, one)| self.wanted.intersection(&useful_words(&one.name)).count()).collect();
        let worth = |at: usize| {
            hits[at] * 4
                + match pairs[at].1.kind {
                    "edit" => 5,
                    "text" | "image" => 0,
                    "word" | "shape" => 1,
                    _ => 2,
                }
        };
        let top = (0..pairs.len()).filter(|at| hits[*at] > 0).map(worth).max().unwrap_or(0);
        let named: Vec<usize> = (0..pairs.len()).filter(|at| hits[*at] > 0 && worth(*at) == top).take(10).collect();
        let near: BTreeSet<u32> = beside(pairs, &named).into_iter().map(|one| one.0).collect();
        let mut order: Vec<usize> = (0..pairs.len()).collect();
        order.sort_by_key(|at| (!near.contains(&pairs[*at].0), std::cmp::Reverse(worth(*at))));
        order.truncate(LISTED as usize);
        order.sort_unstable();
        order.into_iter().map(|at| pairs[at].clone()).collect()
    }

    fn area(&self, whole: &str) -> Res<Rect> {
        let (among, here) = (self.os.monitors(), self.monitor_of(self.window));
        let around = |rects: &[Rect]| rects.iter().copied().reduce(|one, other| (one.0.min(other.0), one.1.min(other.1), one.2.max(other.2), one.3.max(other.3)));
        if whole == "all" {
            return Ok(around(&among.iter().map(|one| one.rect).collect::<Vec<_>>()).unwrap_or(here.rect));
        }
        if !whole.is_empty() && whole != "screen" && among.len() > 1 {
            return Ok(monitors::pick(whole, Some(here), &among)?.rect);
        }
        if !whole.is_empty() {
            return Ok(here.rect);
        }
        let boxes: Vec<Rect> = std::iter::once(self.window).chain(self.os.popups(self.window)).filter_map(|window| self.os.rect(window)).collect();
        let shown = around(&boxes).map(|rect| meet(rect, here.rect));
        Ok(shown.filter(|rect| rect.2 - rect.0 > 40 && rect.3 - rect.1 > 40).unwrap_or(here.rect))
    }

    pub fn unlabelled(&self, found: &[(String, Element)]) -> Seen {
        let is_page = |one: &&Element| one.kind == "document" && is_address(&one.value);
        let all = || found.iter().map(|one| &one.1);
        let real: Vec<&Element> = all().filter(|one| one.kind != "document" && !CAPTIONS.contains(&one.name.as_str())).collect();
        if self.is_terminal(self.window) || all().any(|one| one.value.chars().count() > 200 && !is_address(&one.value)) {
            return Vec::new();
        }
        let sparse = SPARSE as usize;
        let empty_page = all().find(is_page).is_some_and(|page| real.iter().filter(|one| inside(one.rect, page.rect)).count() < sparse - 2);
        if real.len() >= sparse && !empty_page {
            return Vec::new();
        }
        let Some(picture) = self.portrait(self.window) else { return Vec::new() };
        self.eye(&picture, all(), 0.0, self.corner()).into_iter().map(|one| (self.seen_key(&one), one)).collect()
    }

    fn eye<'e>(&self, image: &Frame, found: impl Iterator<Item = &'e Element>, most: f64, corner: Spot) -> Vec<Element> {
        if self.locked() {
            return Vec::new();
        }
        let (wide, tall, (left, top)) = (image.wide as i32, image.tall as i32, corner);
        let mut room = if most > 0.0 { most } else { eyes::usual((wide, tall)) as f64 * 0.4 };
        let quarter = wide as i64 * tall as i64 / 4;
        let solid = found.filter(|one| one.kind != "document").map(|one| one.rect).filter(|rect| ((rect.2 - rect.0) as i64 * (rect.3 - rect.1) as i64) < quarter);
        let local: Vec<Rect> = solid.map(|rect| (rect.0 - left, rect.1 - top, rect.2 - left, rect.3 - top)).filter(|rect| rect.2 > 0 && rect.3 > 0 && rect.0 < wide && rect.1 < tall).collect();
        let mut seen = Vec::new();
        for (kind, name, rect) in eyes::look(image, &local, &self.os.read_words(image)) {
            let one = Element::new(kind, cut(&shield::clean(&name), 200), (rect.0 + left, rect.1 + top, rect.2 + left, rect.3 + top));
            room -= eyes::tokens(&one.name) as f64 + 3.0;
            if room < 0.0 {
                break;
            }
            seen.push(one);
        }
        seen
    }

    fn corner(&self) -> Spot {
        self.os.rect(self.window).map_or((0, 0), |rect| (rect.0, rect.1))
    }

    fn seen_key(&self, one: &Element) -> String {
        let (x, y) = (one.rect.0 + one.rect.2, one.rect.1 + one.rect.3);
        let near = |old: &Element| old.kind == one.kind && old.name == one.name && (old.rect.0 + old.rect.2 - x).abs() < 24 && (old.rect.1 + old.rect.3 - y).abs() < 24;
        let known = self.seen.iter().chain(&self.extra).find(|old| near(&old.1));
        known.map_or_else(|| format!("seen:{}:{}:{}:{:?}", self.window, one.kind, one.name, one.rect), |old| old.0.clone())
    }

    fn keep_seen(&mut self, found: Vec<Element>) -> Vec<Pair> {
        self.extra = found.into_iter().map(|one| (self.seen_key(&one), one)).collect();
        let numbered: Vec<Pair> = self.extra.clone().into_iter().map(|(key, one)| (self.number(&key), one)).collect();
        self.elements.extend(numbered.iter().cloned());
        numbered
    }

    fn close_to(&mut self, kind: &str) -> Res<Option<Spot>> {
        let Some(place) = kind.strip_prefix("near ") else { return Ok(None) };
        let action = parse_spot(&rx!(r"\s").sub("", place))?;
        match id_of(&action) {
            Some(id) => Ok(Some(middle_of(self.element(id)?.rect))),
            None => self.point(&action).map(Some),
        }
    }

    pub fn picture(&mut self, kind: &str) -> Res<(Vec<String>, Option<String>)> {
        self.picture_about(kind, "")
    }

    pub fn picture_about(&mut self, kind: &str, about: &str) -> Res<(Vec<String>, Option<String>)> {
        let close = self.close_to(kind)?;
        let whole = if close.is_some() || kind == "window" { "" } else { kind };
        let (image, corner) = self.capture(whole)?;
        let size = |image: &Frame| (image.wide as i32, image.tall as i32);
        let (wide, tall) = size(&image);
        let edge = (corner.0, corner.1, corner.0 + wide, corner.1 + tall);
        let usual = eyes::usual((wide, tall));
        let named = if whole.is_empty() || whole == "all" { None } else { eyes::place_named(about) };
        let (mut part, mut what) = match (close, named) {
            (Some(spot), _) => (eyes::around(spot, edge), format!("a close-up around {}", &kind[5..])),
            (_, Some((name, piece))) => (eyes::cut(edge, piece), format!("the {name} of the {whole}")),
            _ if whole.is_empty() => (edge, "the active window".into()),
            _ => (edge, format!("the whole {whole}")),
        };
        let mut image = image.crop((part.0 - corner.0, part.1 - corner.1, part.2 - corner.0, part.3 - corner.1));
        let cost = |one: &Element| eyes::tokens(&one.name) + 3;
        let (mut lines, mut spent): (Vec<String>, i32) = (Vec::new(), self.seen.iter().map(|one| cost(&one.1)).sum());
        let last = self.pictured.replace((what.clone(), part, image.clone()));
        if let Some((_, _, before)) = last.filter(|last| last.0 == what && last.1 == part) {
            let Some(changed) = eyes::changed_part(&before, &image) else { return Ok((vec!["The picture is the same as the last shot.".into()], None)) };
            if changed != (0, 0, image.wide as i32, image.tall as i32) {
                part = (part.0 + changed.0, part.1 + changed.1, part.0 + changed.2, part.1 + changed.3);
                what = format!("only the part of {what} that changed");
                image = image.crop(changed);
            }
        }
        if whole.is_empty() && self.seen.is_empty() {
            let known: HashSet<u32> = self.elements.keys().copied().collect();
            let real: Vec<Element> = self.elements.values().filter(|one| !matches!(one.kind, "word" | "shape")).cloned().collect();
            let found = self.eye(&image, real.iter(), eyes::usual(size(&image)) as f64 * 0.3, (part.0, part.1));
            let fresh: Vec<Pair> = self.keep_seen(found).into_iter().filter(|one| !known.contains(&one.0)).collect();
            if !fresh.is_empty() {
                spent = fresh.iter().map(|one| cost(&one.1)).sum();
                self.saw(&fresh.iter().map(|one| (String::new(), one.1.clone())).collect::<Vec<_>>());
                lines.push("Also in the picture:".into());
                lines.extend(listing(&fresh, 60, false));
            }
        }
        let room = usual.min(eyes::CLEAR).max(usual - spent);
        let shot = eyes::fit(size(&image), room);
        (self.view, self.shot) = (Some((part.0, part.1, image.wide as i32, image.tall as i32)), shot);
        lines.push(format!("Shot is {}x{}, {what}.", shot.0, shot.1));
        Ok((lines, Some(eyes::packed(&image, shot))))
    }

    fn capture(&mut self, whole: &str) -> Res<(Frame, Spot)> {
        self.shield.pictures = true;
        self.whole = whole.into();
        if whole.is_empty() && self.front() != self.window
            && let Some(picture) = self.portrait(self.window) {
                return Ok((picture, self.corner()));
            }
        let area = self.area(whole)?;
        let (hidden, told) = std::sync::mpsc::sync_channel(1);
        self.show(Show::Hide(hidden));
        let _ = told.recv_timeout(Duration::from_millis(300));
        std::thread::sleep(Duration::from_millis(34));
        let image = self.grab(area);
        self.show(Show::Unhide);
        let mut image = image?;
        for window in self.os.windows().into_iter().filter(|window| self.is_vault(*window) && !self.minimized(*window)) {
            if let Some(rect) = self.os.rect(window) {
                image.paint((rect.0 - area.0, rect.1 - area.1, rect.2 - area.0, rect.3 - area.1), [0, 0, 0]);
            }
        }
        Ok((image, (area.0, area.1)))
    }

    pub fn numbered(&mut self, window: Window) -> BTreeMap<u32, Element> {
        self.scan_of(window).into_iter().map(|(key, one)| (self.number(&key), one)).collect()
    }
}
