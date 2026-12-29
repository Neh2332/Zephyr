use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::desk::{filled_rows, sheet_named, step, without};
use crate::fault::{Fault, Res, wrong};
use crate::files::words_of;
use crate::history::Kind;
use crate::marks::{Element, Handle};
use crate::memory::SECRET;
use crate::monitors::Rect;
use crate::os::{Machine, Window};
use crate::papers;
use crate::pc::{Pc, Stop};
use crate::py::{cut, ratio, squish, trim, unique};
use crate::re::{Re, escape};
use crate::rx;
use crate::safe::name_of;
use crate::shield;
use crate::steps::risk_of_click;
use crate::store;
use crate::tables::pc::{FLAT, KNOWN_AS, VAULTS};
use crate::tables::routines::*;

pub type Values = Vec<(String, String)>;

fn place() -> std::path::PathBuf {
    store::at("routines.json")
}

pub fn saved() -> Map<String, Value> {
    store::read_json(&place()).as_object().cloned().unwrap_or_default()
}

pub fn matching(name: &str) -> Option<String> {
    let wanted = words_of(name);
    if wanted.is_empty() {
        return None;
    }
    let known: Vec<String> = saved().keys().cloned().collect();
    known.iter().find(|one| words_of(one) == wanted).cloned().or_else(|| papers::closest(name, &known))
}

pub fn private(name: &str, value: &str) -> bool {
    SECRET.found(&format!("{name} {value}")) || shield::SECRET_ASKED.found(name) || shield::SECRET_VALUE.found(value)
}

#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub exe: String,
    pub site: String,
    pub kind: &'static str,
    pub name: String,
    pub value: String,
    pub secret: bool,
    pub rect: Rect,
}

#[derive(Default)]
pub struct Lesson {
    pub steps: Vec<Value>,
    pub skipped: usize,
    field: Option<Seen>,
    place: Option<(String, String)>,
}

impl Lesson {
    fn moved(&mut self, seen: &Seen) {
        let here = (seen.exe.clone(), seen.site.clone());
        if self.place.as_ref() != Some(&here) {
            self.steps.push(json!({"do": "app", "exe": seen.exe, "site": seen.site}));
            self.place = Some(here);
        }
    }

    pub fn settle(&mut self, now: &str) {
        let Some(old) = self.field.take().filter(|old| old.value != now) else { return };
        if old.secret || private(&old.name, now) {
            self.skipped += 1;
            return;
        }
        self.moved(&old);
        match self.steps.last_mut().filter(|last| last["do"] == "fill" && last["name"] == old.name.as_str()) {
            Some(last) => last["value"] = json!(now),
            None => self.steps.push(json!({"do": "fill", "name": old.name, "value": now})),
        }
    }

    pub fn focused(&mut self, seen: Seen) {
        self.skipped += seen.secret as usize;
        self.field = Some(seen).filter(|seen| !seen.secret);
    }

    pub fn clicked(&mut self, seen: &Seen) {
        if seen.secret || seen.name.is_empty() || self.steps.len() >= MOST as usize {
            return;
        }
        self.moved(seen);
        if seen.kind != "edit" {
            self.steps.push(json!({"do": "click", "kind": seen.kind, "name": cut(&seen.name, 120)}));
        }
    }

    pub fn finish(mut self) -> Option<Value> {
        let (mut names, mut blanks): (Vec<String>, Vec<String>) = Default::default();
        for one in self.steps.iter_mut().filter(|one| one["do"] == "fill") {
            let name = one["name"].as_str().filter(|name| !name.is_empty()).unwrap_or("Field").to_string();
            names.push(name.clone());
            let blank = match names.iter().filter(|other| **other == name).count() {
                1 => name,
                more => format!("{name} {more}"),
            };
            one["blank"] = json!(blank);
            blanks.push(blank);
        }
        self.steps.iter().any(|one| one["do"] != "app").then(|| json!({"steps": self.steps, "blanks": blanks}))
    }
}

pub struct Teacher {
    pub name: String,
    over: Arc<Stop>,
    done: Receiver<Lesson>,
}

struct Watcher {
    os: Machine,
    lesson: Lesson,
    item: Option<Handle>,
    latest: String,
    site: (Window, String, String),
}

fn value_of(item: &Handle) -> String {
    cut(&squish(&item.value()), 500).to_string()
}

impl Watcher {
    fn site_of(&mut self, window: Window) -> String {
        let title = self.os.title(window);
        if (self.site.0, &self.site.1) != (window, &title) {
            let page = if shield::is_browser(&self.os.exe(window)) { self.os.read(window).into_iter().find(|raw| raw.kind == "document" && crate::pc::is_address(&raw.value)) } else { None };
            self.site = (window, title, page.map_or(String::new(), |raw| shield::split_address(&raw.value).1));
        }
        self.site.2.clone()
    }

    fn look(&mut self, item: Handle, window: Window) -> Option<(Seen, Handle)> {
        let mut item = item;
        for _ in 0..3 {
            if !item.kind().is_empty() && !FLAT.contains(&item.kind()) {
                break;
            }
            item = item.parent()?;
        }
        let (kind, exe) = (item.kind(), self.os.exe(window));
        if kind.is_empty() || VAULTS.contains(&exe.as_str()) || self.os.pid(window) == std::process::id() {
            return None;
        }
        let name = squish(&item.name()?);
        let secret = item.password() || private(&name, "");
        let value = if secret || !["edit", "combobox"].contains(&kind) { String::new() } else { value_of(&item) };
        let site = self.site_of(window);
        Some((Seen { exe, site, kind, name, value, secret, rect: item.rect().unwrap_or_default() }, item))
    }

    fn settle(&mut self) {
        let now = self.item.as_ref().filter(|item| item.name().is_some()).map_or(self.latest.clone(), value_of);
        self.lesson.settle(&now);
    }

    fn click(&mut self) {
        self.settle();
        let spot = self.os.cursor();
        let window = self.os.at(spot).1;
        if let Some((seen, _)) = self.os.node_at(spot).and_then(|item| self.look(item, window)) {
            self.lesson.clicked(&seen);
        }
    }

    fn follow(&mut self) {
        if let Some(item) = self.item.as_ref().filter(|item| self.lesson.field.is_some() && item.focused()) {
            self.latest = value_of(item);
            return;
        }
        self.settle();
        let Some(item) = self.os.focus().filter(|item| ["edit", "combobox"].contains(&item.kind())) else { return };
        let window = self.os.front();
        if let Some((seen, found)) = self.look(item, window) {
            (self.item, self.latest) = (Some(found), seen.value.clone());
            self.lesson.focused(seen);
        }
    }

    fn watch(mut self, over: &Stop) -> Lesson {
        let (mut down, mut looked, until) = (false, None::<Instant>, Instant::now() + Duration::from_secs(LONGEST as u64));
        while !over.wait(0.008) && Instant::now() < until {
            let pressed = self.os.left_down();
            if pressed && !down {
                self.click();
                looked = None;
            } else if looked.is_none_or(|at| at.elapsed().as_secs_f64() > 0.25) {
                self.follow();
                looked = Some(Instant::now());
            }
            down = pressed;
        }
        self.lesson.settle(&self.latest);
        self.lesson
    }
}

impl Teacher {
    pub fn new(os: Machine, name: &str) -> Self {
        let (over, (told, done)) = (Arc::new(Stop::new()), channel());
        let ends = over.clone();
        std::thread::spawn(move || {
            let watcher = Watcher { os, lesson: Lesson::default(), item: None, latest: String::new(), site: Default::default() };
            let _ = told.send(watcher.watch(&ends));
        });
        Self { name: name.into(), over, done }
    }

    fn finish(self) -> Res<Lesson> {
        self.over.set();
        self.done.recv_timeout(Duration::from_secs(5)).map_err(|_| Fault::Wrong("I lost track of what you showed me. Show me once more".into()))
    }
}

fn said<'t>(one: &'t Value, key: &str) -> &'t str {
    one[key].as_str().unwrap_or("")
}

fn find(pc: &mut Pc, wanted: &Value) -> Res<u32> {
    let until = Instant::now() + Duration::from_secs_f64(if cfg!(test) { 0.0 } else { WAITS });
    let (does, name) = (said(wanted, "do"), said(wanted, "name"));
    loop {
        pc.check()?;
        let mut best: Option<(String, Element, f64)> = None;
        for (key, element) in pc.scan() {
            if does == "fill" && !["edit", "combobox"].contains(&element.kind) || does == "click" && element.kind != said(wanted, "kind") {
                continue;
            }
            let like = if element.name == name { 1.0 } else { ratio(&element.name.to_lowercase(), &name.to_lowercase()) };
            if like > best.as_ref().map_or(0.0, |one| one.2) {
                best = Some((key, element, like));
            }
        }
        if let Some((key, element, _)) = best.filter(|one| one.2 >= 0.86) {
            let number = pc.number(&key);
            pc.elements.insert(number, element);
            return Ok(number);
        }
        if Instant::now() >= until {
            return wrong(format!("I can't find {}. The page may have changed since you showed me", if name.is_empty() { "the field" } else { name }));
        }
        pc.pause(0.25)?;
    }
}

fn go_to(pc: &mut Pc, one: &Value) -> Res<()> {
    let (exe, site) = (said(one, "exe"), said(one, "site"));
    let same: Vec<Window> = pc.os.windows().into_iter().filter(|window| pc.os.exe(*window) == exe).collect();
    for window in same {
        if site.is_empty() || pc.place(window, true).site == site {
            pc.aim(window);
            if pc.front() != window {
                pc.glide_to(window);
                pc.reach(window);
            }
            return pc.pause(0.2);
        }
    }
    let stem = exe.strip_suffix(".exe").unwrap_or(exe);
    let text = if site.is_empty() { KNOWN_AS.iter().find(|one| one.0 == stem).map_or(stem.to_string(), |one| one.1.to_string()) } else { format!("https://{site}") };
    pc.perform(&step(json!({"do": "open", "text": text})))
}

fn steps_of(routine: &Value) -> &[Value] {
    routine["steps"].as_array().map_or(&[], Vec::as_slice)
}

fn blanks_of(routine: &Value) -> Vec<String> {
    routine["blanks"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
}

fn play(pc: &mut Pc, routine: &Value, values: &Values) -> Res<()> {
    for one in steps_of(routine) {
        pc.check()?;
        match said(one, "do") {
            "app" => go_to(pc, one)?,
            "fill" => {
                let text = values.iter().find(|held| held.0 == said(one, "blank")).map_or(said(one, "value"), |held| &held.1);
                let id = find(pc, one)?;
                pc.perform(&step(json!({"do": "fill", "id": id, "text": text})))?;
            }
            _ => {
                let id = find(pc, one)?;
                pc.perform(&step(json!({"do": "click", "id": id, "button": "left", "count": 1})))?;
            }
        }
        pc.pause(0.1)?;
    }
    Ok(())
}

pub fn values_in(text: &str, blanks: &[String]) -> Res<Values> {
    let text = text.trim();
    if text.is_empty() || blanks.is_empty() {
        return Ok(Vec::new());
    }
    if text.contains('=') {
        let mut found: Values = Vec::new();
        for (name, value) in papers::pairs_in(text)? {
            let Some(blank) = papers::closest(&name, blanks) else { return wrong(format!("That routine has no blank called {name}. It has {}", blanks.join(", "))) };
            found.retain(|one| one.0 != blank);
            found.push((blank, value));
        }
        return Ok(found);
    }
    let mut left = text.to_ascii_lowercase();
    let mut marks: Vec<(usize, usize, &String)> = Vec::new();
    let mut longest: Vec<&String> = blanks.iter().collect();
    longest.sort_by_key(|blank| std::cmp::Reverse(blank.chars().count()));
    for blank in longest {
        let place = Re::of(format!(r"\b{}\b(?: (?:is|as|of)\b)?", escape(&blank.to_ascii_lowercase())), "").search(&left).map(|found| (found.start(), found.end()));
        if let Some((start, end)) = place {
            marks.push((start, end, blank));
            left.replace_range(start..end, &"\0".repeat(end - start));
        }
    }
    marks.sort_by_key(|mark| mark.0);
    if !marks.is_empty() {
        let ends: Vec<usize> = marks[1..].iter().map(|mark| mark.0).chain([text.len()]).collect();
        let part = |end: usize, stop: usize| trim(&rx!(r"[\s,]*(?:and)?[\s,]*$").sub("", &text[end..stop]), " ,:").to_string();
        return Ok(marks.iter().zip(ends).map(|(mark, stop)| (mark.2.clone(), part(mark.1, stop))).collect());
    }
    let parts: Vec<&str> = if blanks.len() > 1 { rx!(r"\s*,\s*(?:and )?").split(text).into_iter().map(str::trim).collect() } else { vec![text] };
    if parts.len() > blanks.len() {
        return wrong(format!("That's more than its blanks: {}", blanks.join(", ")));
    }
    Ok(blanks.iter().cloned().zip(parts.into_iter().map(String::from)).collect())
}

fn known(name: &str) -> Res<(String, Value)> {
    let mut have = saved();
    if let Some(found) = matching(name) {
        let routine = have.remove(&found).unwrap_or_default();
        return Ok((found, routine));
    }
    let names: Vec<&str> = have.keys().map(String::as_str).collect();
    let more = if names.is_empty() { "Say \"teach you how to\" and a name to show me one".into() } else { format!("I know {}", names.join(", ")) };
    wrong(format!("I don't know a routine called {name}. {more}"))
}

fn as_the_user(pc: &mut Pc, sure: bool, routine: &Value, given: &Values) -> Res<()> {
    let (held, vouch) = (std::mem::replace(&mut pc.sure, sure), pc.shield.vouch());
    let fills = steps_of(routine).iter().filter(|one| one["do"] == "fill").map(|one| said(one, "value"));
    let told: Vec<&str> = ["fill enter type submit"].into_iter().chain(given.iter().map(|one| one.1.as_str())).chain(fills).collect();
    pc.shield.heard(&told.join(" "));
    let played = play(pc, routine, given);
    pc.shield.unvouch(vouch);
    pc.sure = held;
    played
}

pub fn teach(pc: &mut Pc, name: &str) -> Res<String> {
    if let Some(teacher) = &pc.kit.teacher {
        return wrong(format!("I'm already watching {}. Say \"done showing you\" first", teacher.name));
    }
    let name = cut(name.trim(), 60).to_string();
    pc.kit.teacher = Some(Teacher::new(pc.os.clone(), &name));
    pc.note_kind(Kind::Safe);
    Ok(format!("Watching how you {name}. Click buttons rather than pressing Enter. I skip passwords. Say \"done showing you\" at the end"))
}

fn save(pc: &Pc, before: Map<String, Value>, after: Map<String, Value>) {
    store::write_json(&place(), &after.into());
    pc.note_sure(true, move |_| {
        store::write_json(&place(), &before.clone().into());
        Ok(())
    });
}

pub fn taught(pc: &mut Pc) -> Res<String> {
    let Some(teacher) = pc.kit.teacher.take() else { return wrong("I wasn't watching anything") };
    let name = teacher.name.clone();
    keep_lesson(pc, &name, teacher.finish()?)
}

fn keep_lesson(pc: &Pc, name: &str, lesson: Lesson) -> Res<String> {
    let left = if lesson.skipped > 0 { " I left out something private." } else { "" };
    let Some(routine) = lesson.finish() else { return Ok("I didn't see any steps I could repeat, so I saved nothing".into()) };
    let (count, blanks) = (steps_of(&routine).iter().filter(|one| one["do"] != "app").count(), blanks_of(&routine));
    let before = saved();
    let mut after = before.clone();
    after.insert(name.into(), routine);
    save(pc, before, after);
    let change = if blanks.is_empty() { String::new() } else { format!(" You can change {} each time.", blanks.join(", ")) };
    Ok(format!("Learned {name}, {count} step{}.{change}{left}", if count == 1 { "" } else { "s" }))
}

pub fn list(pc: &mut Pc) -> Res<String> {
    pc.note_kind(Kind::Safe);
    let spell = |(name, one): (&String, &Value)| {
        let blanks = blanks_of(one);
        if blanks.is_empty() { name.clone() } else { format!("{name} (blanks: {})", blanks.join(", ")) }
    };
    let lines: Vec<String> = saved().iter().map(spell).collect();
    Ok(if lines.is_empty() { "I don't know any routines yet. Say \"teach you how to\" and a name to show me one".into() } else { lines.join("\n") })
}

pub fn forget(pc: &mut Pc, name: &str) -> Res<String> {
    let (before, (found, _)) = (saved(), known(name)?);
    let after = without(&before, &found);
    save(pc, before, after);
    Ok(format!("Forgot the {found} routine"))
}

pub fn run(pc: &mut Pc, name: &str, values: &str) -> Res<String> {
    let (found, routine) = known(name)?;
    let given = values_in(values, &blanks_of(&routine))?;
    let odd = given.iter().find(|one| !one.1.is_empty() && !pc.shield.by_user(&one.1)).map(|one| one.1.clone());
    if let Some(odd) = odd.filter(|_| !pc.sure) {
        pc.ask(&format!("Run {found}"), &format!("With {odd}"))?;
    }
    as_the_user(pc, false, &routine, &given)?;
    Ok(format!("Did {found}"))
}

pub fn run_rows(pc: &mut Pc, name: &str, which: &str) -> Res<String> {
    let (found, routine) = known(name)?;
    let path = sheet_named(pc, which)?;
    let (mut rows, file, blanks) = (filled_rows(&path, pc)?, name_of(&path), blanks_of(&routine));
    let heads: Vec<String> = rows.remove(0).iter().map(papers::Cell::worded).collect();
    let of = rows.len();
    if of > ROWS as usize {
        return wrong(format!("{file} has {of} rows. I do up to {ROWS} at once"));
    }
    let usable: Vec<String> = heads.iter().filter(|head| !head.is_empty()).cloned().collect();
    let fits: Vec<(String, usize)> = blanks.iter().filter_map(|blank| Some((blank.clone(), papers::closest(blank, &usable).and_then(|head| heads.iter().position(|one| *one == head))?))).collect();
    if fits.is_empty() {
        let its = if blanks.is_empty() { "it has none".into() } else { blanks.join(", ") };
        return wrong(format!("None of the columns ({}) match its blanks ({its})", heads.join(", ")));
    }
    let ends = unique(steps_of(&routine).iter().filter(|one| one["do"] == "click" && risk_of_click(said(one, "name"), "", said(one, "kind"), false)).map(|one| said(one, "name").to_string()));
    let left: Vec<String> = blanks.iter().filter(|blank| !fits.iter().any(|one| one.0 == **blank)).cloned().collect();
    let mut detail = Vec::new();
    if !ends.is_empty() {
        detail.push(format!("It presses {} each time.", ends.join(", ")));
    }
    if !left.is_empty() {
        detail.push(format!("The same {} is used every time.", left.join(", ")));
    }
    pc.ask(&format!("Run {found} for {of} rows of {file}"), &detail.join(" "))?;
    let job = format!("{found} for {file}");
    let done = progress(&job, of);
    for (at, row) in rows.iter().enumerate().skip(done) {
        let given: Values = fits.iter().map(|(blank, column)| (blank.clone(), row.get(*column).map_or(String::new(), papers::Cell::worded))).collect();
        pc.act(format!("{found}, row {} of {of}", at + 1));
        if let Err(error) = as_the_user(pc, true, &routine, &given) {
            pc.final_step();
            return if error.is_stop() { Err(error) } else { wrong(format!("Stopped at row {} of {of}: {error}. Say it again to carry on from there", at + 1)) };
        }
        keep_progress(&job, of, at + 1);
    }
    pc.final_step();
    Ok(format!("Did {found} for {} rows of {file}", of - done))
}

fn progress(name: &str, of: usize) -> usize {
    let held = &store::read_json(&store::at("progress.json"))[name];
    let fresh = held["at"].as_f64().is_some_and(|at| chrono::Utc::now().timestamp() as f64 - at < 86400.0);
    if fresh && held["of"] == of { held["done"].as_u64().unwrap_or(0) as usize } else { 0 }
}

fn keep_progress(name: &str, of: usize, done: usize) {
    let file = store::at("progress.json");
    let mut kept = without(store::read_json(&file).as_object().unwrap_or(&Map::new()), name);
    if done < of {
        kept.insert(name.into(), json!({"done": done, "of": of, "at": chrono::Utc::now().timestamp()}));
    }
    store::write_json(&file, &kept.into());
}

pub fn called(name: &str) -> String {
    let name = rx!("^(?:the|a|my|how to|how i) ", "i").sub("", name.trim());
    let first = name.split_whitespace().next().unwrap_or("");
    if EMPTY.is(first) || name.split_whitespace().count() > 8 { String::new() } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(kind: &'static str, name: &str, value: &str) -> Seen {
        Seen { exe: "app.exe".into(), kind, name: name.into(), value: value.into(), ..Default::default() }
    }

    #[test]
    fn a_lesson_keeps_clicks_and_final_values_as_blanks() {
        let mut made = Lesson::default();
        made.clicked(&seen("button", "New", ""));
        for (name, value) in [("Name", "Sa"), ("Name", "Sam"), ("City", "Rome")] {
            made.focused(seen("edit", name, ""));
            made.settle(value);
        }
        made.focused(Seen { exe: "shop.exe".into(), ..seen("edit", "Name", "") });
        made.settle("Al");
        made.clicked(&Seen { exe: "shop.exe".into(), ..seen("button", "Save", "") });
        let made = made.finish().unwrap();
        let does: Vec<&str> = steps_of(&made).iter().map(|one| said(one, "do")).collect();
        assert_eq!(does, ["app", "click", "fill", "fill", "app", "fill", "click"]);
        assert_eq!((blanks_of(&made), said(&made["steps"][2], "value")), (vec!["Name".into(), "City".into(), "Name 2".into()], "Sam"));
    }

    #[test]
    fn nothing_secret_is_ever_saved() {
        for (name, value) in [("Password", "hunter2"), ("Card number", "4111 1111 1111 1111"), ("Notes", "my password is x"), ("PIN", "1234"), ("Key", "sk-aaaaaaaaaaaaaaaaaaaa")] {
            let mut made = Lesson::default();
            made.focused(seen("edit", name, ""));
            made.settle(value);
            assert!(made.skipped == 1 && made.finish().is_none(), "{name}");
        }
        let mut made = Lesson::default();
        made.focused(Seen { secret: true, ..seen("edit", "Box", "") });
        made.settle("secret words");
        assert!(made.skipped == 1 && made.finish().is_none());
    }

    #[test]
    fn blanks_are_filled_from_what_is_said() {
        let blanks = ["Name".to_string(), "City".into()];
        let given = |text| values_in(text, &blanks).unwrap().into_iter().map(|one| format!("{}={}", one.0, one.1)).collect::<Vec<_>>().join(";");
        for (text, wanted) in [("Dana", "Name=Dana"), ("Dana, Paris", "Name=Dana;City=Paris"), ("name Dana and city New York", "Name=Dana;City=New York"), ("City = Paris; Name = Dana", "City=Paris;Name=Dana"), ("", "")] {
            assert_eq!(given(text), wanted);
        }
    }
}
