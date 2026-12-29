use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::alerts::{self, Alerts, Watch};
use crate::commands;
use crate::fault::{Fault, Res, refused, wrong};
use crate::frame::Frame;
use crate::history::{self, Held, Kind};
use crate::kit::Kit;
use crate::marks::{Element, Handle, Spot, distance, middle_of};
use crate::mem::{Contact, Mem};
use crate::memory::Memory;
use crate::monitors::{self, Monitor, Rect};
use crate::os::{Hand, Machine, Role, Window};
use crate::py::{cut, squish};
use crate::re::{Re, escape};
use crate::reflex::Faces;
use crate::rx;
use crate::shield::{self, Place, Shield};
use crate::steps::{Step, normal_combo, last_key, parse_step};
use crate::switches;
pub use crate::tables::pc::*;

mod games;
mod live;
mod mouse;
mod open;
mod see;
mod send;
#[cfg(test)]
mod tests;
mod turn;
mod type_;

pub use open::{installed, letters, tap_search_result};
pub use send::{chat_identity, chat_recipient, chat_url};

pub type Note = history::Note<Pc>;

static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

pub fn clock() -> f64 {
    STARTED.elapsed().as_secs_f64() + 1000.0
}

pub struct Stop {
    on: Mutex<bool>,
    told: Condvar,
}

impl Stop {
    pub fn new() -> Self {
        Self { on: Mutex::new(false), told: Condvar::new() }
    }

    pub fn set(&self) {
        *self.on.lock().unwrap() = true;
        self.told.notify_all();
    }

    pub fn clear(&self) {
        *self.on.lock().unwrap() = false;
    }

    pub fn is_set(&self) -> bool {
        *self.on.lock().unwrap()
    }

    pub fn wait(&self, seconds: f64) -> bool {
        let on = self.on.lock().unwrap();
        *self.told.wait_timeout_while(on, Duration::from_secs_f64(seconds.clamp(0.0, 3600.0)), |on| !*on).unwrap().0
    }
}

impl Default for Stop {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub kind: &'static str,
    pub a: Spot,
    pub b: Spot,
    pub size: i32,
    pub text: String,
}

#[derive(Clone, Debug)]
pub enum BoxPlace {
    Home,
    Screen(String),
    At { spot: String, place: String, rects: Vec<Rect> },
}

#[derive(Clone, Debug)]
pub enum Show {
    Act(String),
    Cursor { spot: Spot, seconds: f64, straight: bool },
    Press(Spot),
    Shapes(Vec<Shape>),
    Hide(SyncSender<()>),
    Unhide,
    Blocked(String),
    Place(BoxPlace, SyncSender<Result<String, String>>),
    PutBack(Value),
}

pub type Shower = Arc<dyn Fn(Show) + Send + Sync>;
pub type Asker = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;
pub type Speech = (f64, Window, String, Spot);

#[derive(Default)]
pub struct Shared {
    pub stop: Stop,
    used_at: AtomicU64,
    sent_at: AtomicU64,
    own_esc: AtomicU64,
    drafted_at: AtomicU64,
    held: AtomicBool,
    pub careful: AtomicBool,
    pub free: AtomicBool,
    pub direct_sends: AtomicBool,
    pub apps: Mutex<Vec<(String, String)>>,
    pub pointer: Mutex<Option<Spot>>,
    pub tempo: Mutex<f64>,
}

impl Shared {
    fn at(slot: &AtomicU64) -> f64 {
        f64::from_bits(slot.load(Ordering::Relaxed))
    }

    pub fn own_esc(&self) -> f64 {
        Self::at(&self.own_esc)
    }

    pub fn has_draft(&self) -> bool {
        clock() - Self::at(&self.drafted_at) < 600.0 && self.drafted_at.load(Ordering::Relaxed) != 0
    }

    pub fn drafted(&self, waiting: bool) {
        self.drafted_at.store(if waiting { clock().to_bits() } else { 0 }, Ordering::Relaxed);
    }

    pub fn is_careful(&self) -> bool {
        self.careful.load(Ordering::Relaxed)
    }

    pub fn app_names(&self) -> Vec<String> {
        self.apps.lock().unwrap().iter().map(|one| one.0.clone()).collect()
    }

    pub fn notice_user(&self, typing: bool) {
        let now = clock();
        if now - Self::at(&self.sent_at) < 0.08 {
            return;
        }
        self.held.store(typing, Ordering::Relaxed);
        if typing {
            self.used_at.store(now.to_bits(), Ordering::Relaxed);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub words: String,
    pub found: commands::Found,
    pub at: f64,
    pub tab: Window,
    pub app: String,
}

pub struct Early {
    pub steps: Vec<String>,
    pub error: Option<Fault>,
    pub open: bool,
    before: Option<Frame>,
}

#[derive(Clone, Debug, Default)]
pub struct Reply {
    pub text: String,
    pub picture: Option<String>,
}

impl Reply {
    fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), picture: None }
    }
}

type Told = (&'static str, String, String, &'static str);

pub struct Known(HashMap<String, Told>, Window, Option<Vec<String>>);

pub struct Pc {
    pub os: Machine,
    pub shared: Arc<Shared>,
    pub show: Shower,
    pub confirm: Asker,
    pub elements: HashMap<u32, Element>,
    window: Window,
    pid: u32,
    view: Option<(i32, i32, i32, i32)>,
    pub shot: (i32, i32),
    pub wanted: BTreeSet<String>,
    shapes: Vec<Shape>,
    moved: bool,
    pub sure: bool,
    began_at: f64,
    step_at: f64,
    stepped_from: Window,
    whole: String,
    tool: String,
    early: Option<Early>,
    typed: HashMap<Window, String>,
    agreed: HashSet<(String, String)>,
    pub only_watching: bool,
    wrote: (Window, String, f64),
    pub boxed_at: f64,
    pub alerts: Option<Arc<Alerts>>,
    pub memory: Option<Arc<Memory>>,
    pub mem: Option<Arc<Mutex<Mem>>>,
    pub watch: Arc<dyn Fn(Watch) + Send + Sync>,
    pub unwatch: Arc<dyn Fn(&str) + Send + Sync>,
    pub journal: Vec<Held<Pc>>,
    pub note: Held<Pc>,
    opened: HashMap<Window, String>,
    turned: HashMap<&'static str, bool>,
    pressed: HashSet<u32>,
    pub remarks: Vec<String>,
    past: HashSet<String>,
    faces: Faces,
    pub shield: Shield,
    sites: HashMap<Window, (String, String)>,
    pub kit: Kit,
    request: String,
    reel: String,
    original: String,
    pub speech_start: Option<Speech>,
    last_scene: Option<(f64, String)>,
    pub previous_scene: String,
    destination: String,
    pub routine: String,
    pub explaining: bool,
    pub plan: Option<Plan>,
    pub last_contact: Option<(f64, Contact, String)>,
    pub contact_hint: String,
    follow_contact: Option<Contact>,
    numbers: HashMap<String, u32>,
    told: HashMap<String, Told>,
    told_window: Window,
    told_others: Option<Vec<String>>,
    pub seen: Vec<(String, Element)>,
    extra: Vec<(String, Element)>,
    pub listed: usize,
    pictured: Option<(String, Rect, Frame)>,
    film: Option<Reply>,
}

impl Pc {
    pub fn new(os: Machine, shared: Arc<Shared>, show: Shower, confirm: Asker) -> Self {
        *shared.tempo.lock().unwrap() = 1.0;
        Self {
            os,
            shared,
            show,
            confirm,
            elements: HashMap::new(),
            window: 0,
            pid: 0,
            view: None,
            shot: (SHOT[0] as i32, SHOT[1] as i32),
            wanted: BTreeSet::new(),
            shapes: Vec::new(),
            moved: false,
            sure: false,
            began_at: 0.0,
            step_at: 0.0,
            stepped_from: 0,
            whole: String::new(),
            tool: String::new(),
            early: None,
            typed: HashMap::new(),
            agreed: HashSet::new(),
            only_watching: false,
            wrote: (0, String::new(), 0.0),
            boxed_at: -1e9,
            alerts: None,
            memory: None,
            mem: None,
            watch: Arc::new(|_| {}),
            unwatch: Arc::new(|_| {}),
            journal: Vec::new(),
            note: Note::new("", 0, "").held(),
            opened: HashMap::new(),
            turned: HashMap::new(),
            pressed: HashSet::new(),
            remarks: Vec::new(),
            past: HashSet::new(),
            faces: Faces::default(),
            shield: Shield::default(),
            sites: HashMap::new(),
            kit: Kit::default(),
            request: String::new(),
            reel: String::new(),
            original: String::new(),
            speech_start: None,
            last_scene: None,
            previous_scene: String::new(),
            destination: String::new(),
            routine: String::new(),
            explaining: false,
            plan: None,
            last_contact: None,
            contact_hint: String::new(),
            follow_contact: None,
            numbers: HashMap::new(),
            told: HashMap::new(),
            told_window: 0,
            told_others: None,
            seen: Vec::new(),
            extra: Vec::new(),
            listed: 0,
            pictured: None,
            film: None,
        }
    }

    pub fn forget(&mut self) {
        self.numbers.clear();
        self.told.clear();
        self.seen.clear();
        self.extra.clear();
        (self.told_window, self.told_others, self.listed, self.pictured) = (0, None, 0, None);
    }

    pub fn known(&self) -> Known {
        Known(self.told.clone(), self.told_window, self.told_others.clone())
    }

    pub fn know(&mut self, held: Known) {
        (self.told, self.told_window, self.told_others) = (held.0, held.1, held.2);
    }

    pub fn eyes(&self) -> Eyes {
        Eyes { os: self.os.clone(), shared: self.shared.clone(), show: self.show.clone() }
    }

    pub fn has_message(&self) -> bool {
        !self.request.is_empty()
    }

    pub fn show(&self, what: Show) {
        (self.show)(what);
    }

    pub fn act(&self, words: impl Into<String>) {
        self.show(Show::Act(words.into()));
    }

    pub fn careful(&self) -> bool {
        self.shared.is_careful()
    }

    pub fn window(&self) -> Window {
        self.window
    }

    pub fn aim(&mut self, window: Window) {
        self.pid = if window != 0 && self.os.exists(window) { self.os.pid(window) } else { 0 };
        self.window = window;
    }

    pub fn told_others_known(&self) -> bool {
        self.told_others.is_some()
    }

    pub fn note_kind(&self, kind: Kind) {
        self.note.lock().unwrap().kind = kind;
    }

    pub fn note_sure(&self, loose: bool, back: impl Fn(&mut Pc) -> Res<()> + Send + Sync + 'static) {
        self.note.lock().unwrap().sure(loose, back);
    }

    pub fn refuse(&mut self, why: String) -> Res<()> {
        if why.is_empty() || self.sure {
            return Ok(());
        }
        self.shield.blocks += 1;
        {
            let mut note = self.note.lock().unwrap();
            note.what = format!("Blocked: {}", note.what);
            note.kind = Kind::Safe;
        }
        self.show(Show::Blocked(why.clone()));
        if self.shield.blocks >= shield::MOST_BLOCKS as usize {
            self.shared.stop.set();
        }
        Err(Fault::Blocked(format!("Blocked for the user's safety: {why}. Don't try it another way. Do the rest of what they asked, or say what was blocked.")))
    }

    pub fn exe(&self, window: Window) -> String {
        self.os.exe(window)
    }

    pub fn place(&mut self, window: Window, fresh: bool) -> Place {
        let (title, exe) = (self.os.title(window), self.exe(window));
        if fresh && BROWSERS.contains(&exe.as_str()) && self.os.alive(window) && self.sites.get(&window).is_none_or(|held| held.0 != title) {
            let found = self.scan_of(window);
            self.note_site(window, &title, &found);
        }
        let site = self.sites.get(&window).filter(|held| held.0 == title).map_or(String::new(), |held| held.1.clone());
        Place::new(&site, &title, &exe)
    }

    fn note_site(&mut self, window: Window, title: &str, found: &[(String, Element)]) {
        let address = found.iter().map(|one| &one.1).find(|one| one.kind == "document" && is_address(&one.value)).map_or("", |one| one.value.as_str());
        self.sites.insert(window, (title.into(), if address.is_empty() { String::new() } else { shield::split_address(address).1 }));
    }

    fn saw(&mut self, found: &[(String, Element)]) {
        let window = self.window;
        self.note_site(window, &self.os.title(window), found);
        let mut words: Vec<&str> = Vec::new();
        let mut known = HashSet::new();
        for text in found.iter().flat_map(|one| [one.1.name.as_str(), one.1.value.as_str()]) {
            if !text.is_empty() && known.insert(text) {
                words.push(text);
            }
        }
        let (words, place) = (words.join("\n"), self.place(window, false));
        self.shield.saw(&place, &words);
    }

    fn outside(&self, window: Window) -> bool {
        let exe = self.exe(window);
        let exe = exe.as_str();
        BROWSERS.contains(&exe) || SENDS_ON_ENTER.contains(&exe) && !TERMINALS.contains(&exe) || exe.starts_with("t3") || CHAT_TITLES.found(&self.os.title(window))
    }

    fn is_terminal(&self, window: Window) -> bool {
        TERMINALS.contains(&self.exe(window).as_str())
    }

    fn is_browser(&self, window: Window) -> bool {
        BROWSERS.contains(&self.exe(window).as_str())
    }

    pub fn is_vault(&self, window: Window) -> bool {
        VAULTS.contains(&self.exe(window).as_str())
    }

    pub fn front(&self) -> Window {
        self.os.front()
    }

    pub fn foreign(&self, window: Window) -> bool {
        window != 0 && self.os.pid(window) != std::process::id()
    }

    pub fn alive(&self, window: Window) -> bool {
        window != 0 && self.os.alive(window)
    }

    pub fn app_of(&self, window: Window) -> String {
        app_of(&self.exe(window), &self.shared.app_names())
    }

    pub fn called(&self, window: Window) -> String {
        let title = self.os.title(window);
        let app = if self.is_browser(window) { String::new() } else { self.app_of(window) };
        let whole = if title.to_lowercase().contains(&app.to_lowercase()) { title } else { format!("{app}: {title}") };
        cut(&whole, 40).to_string()
    }

    pub fn here(&mut self) -> Window {
        let now = self.front();
        if !self.in_use() && self.foreign(now) {
            self.aim(now);
        } else if !self.alive(self.window) {
            self.follow();
        }
        self.window
    }

    fn used_at(&self) -> f64 {
        Shared::at(&self.shared.used_at)
    }

    fn sent(&self) {
        self.shared.sent_at.store(clock().to_bits(), Ordering::Relaxed);
    }

    pub fn in_use(&self) -> bool {
        self.used_at() > self.began_at
    }

    fn wait_for_gap(&mut self) -> Res<()> {
        let start = clock();
        let mut told = false;
        while self.shared.held.load(Ordering::Relaxed) || clock() - self.used_at() < if clock() - start < 1.2 { 0.3 } else { 0.04 } {
            if clock() - start > 0.6 && !told {
                told = true;
                self.act("Waiting for a gap in your typing");
            }
            self.pause(0.02)?;
        }
        Ok(())
    }

    pub fn reach(&self, window: Window) -> bool {
        self.os.raise(window);
        let end = clock() + 0.4;
        while self.front() != window && clock() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.front() == window
    }

    pub fn borrow<T>(&mut self, body: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        self.wait_for_gap()?;
        let (target, users) = (self.guard()?, self.front());
        let kept = self.os.hold_back();
        self.sent();
        let result = if users != target && !self.reach(target) { wrong("That window wouldn't come to the front, so I didn't type") } else { body(self) };
        self.sent();
        let now = self.front();
        if users != target && self.alive(users) && (now == target || now == 0) {
            self.reach(users);
        }
        self.sent();
        drop(kept);
        result
    }

    fn hand_back(&mut self, users: Window) {
        let now = self.front();
        if users == self.window || now == users || !self.in_use() || self.used_at() > self.step_at || !self.alive(users) || !self.foreign(now) {
            return;
        }
        self.aim(now);
        self.sent();
        self.reach(users);
    }

    pub fn begin(&mut self, again: bool, gently: bool) -> Res<()> {
        self.routine.clear();
        self.contact_hint.clear();
        self.request.clear();
        self.reel.clear();
        self.original.clear();
        self.destination.clear();
        (self.explaining, self.plan, self.follow_contact, self.speech_start) = (false, None, None, None);
        self.previous_scene = self.last_scene.take().filter(|held| clock() - held.0 < 90.0).map_or(String::new(), |held| held.1);
        self.began_at = clock();
        self.step_at = self.began_at;
        self.shared.held.store(false, Ordering::Relaxed);
        self.agreed.clear();
        self.journal = Vec::new();
        self.pictured = None;
        self.turned.clear();
        self.remarks.clear();
        if again && self.alive(self.window) {
            return Ok(());
        }
        self.typed.clear();
        self.past.clear();
        let now = self.front();
        self.aim(now);
        if self.foreign(now) {
            return Ok(());
        }
        let all = self.os.windows();
        let usable = |window: &&Window| self.os.role(**window) == Role::Normal && !self.minimized(**window);
        let target = all.iter().find(usable).copied().unwrap_or_else(|| self.os.desktop());
        if !gently && target != 0 {
            self.os.raise(target);
            self.pause(0.1)?;
        }
        self.aim(target);
        Ok(())
    }

    fn minimized(&self, window: Window) -> bool {
        self.os.placement(window).is_some_and(|held| held.minimized)
    }

    pub fn check(&self) -> Res<()> {
        if self.shared.stop.is_set() { Err(Fault::Stopped) } else { Ok(()) }
    }

    pub fn pause(&self, seconds: f64) -> Res<()> {
        if self.shared.stop.wait(seconds) { Err(Fault::Stopped) } else { Ok(()) }
    }

    pub fn travel(&self, spot: Spot, straight: bool, urgent: bool) -> f64 {
        travel(&self.shared, &self.show, spot, straight, urgent)
    }

    pub fn glide(&self, spot: Spot, straight: bool) -> Res<()> {
        self.pause(self.travel(spot, straight, false))
    }

    pub fn jump(&self, spot: Spot, seconds: f64) {
        *self.shared.pointer.lock().unwrap() = Some(spot);
        self.show(Show::Cursor { spot, seconds, straight: true });
    }

    fn point_control(&self, item: &Handle, window: Window) -> Res<Option<Spot>> {
        let Some(rect) = item.rect().filter(|rect| item.ready() && rect.2 > rect.0 && rect.3 > rect.1) else { return Ok(None) };
        let point = middle_of(rect);
        self.glide(point, false)?;
        let still = item.rect().is_some_and(|now| now.0 <= point.0 && point.0 < now.2 && now.1 <= point.1 && point.1 < now.3);
        Ok((still && self.front() == window && item.ready()).then_some(point))
    }

    fn tap_control(&self, item: &Handle, window: Window, kind: &str, check: impl Fn(&Self) -> bool) -> Res<bool> {
        let Some(point) = self.point_control(item, window)? else { return Ok(false) };
        if !check(self) {
            return Ok(false);
        }
        self.check()?;
        self.show(Show::Press(point));
        Ok(use_node(item, kind, 1))
    }

    pub fn glide_to(&self, window: Window) {
        if self.alive(window) && !self.minimized(window)
            && let Some(rect) = self.os.rect(window) {
                self.travel(middle_of(rect), false, false);
            }
    }

    fn frames(&self, length: usize, holding: bool) -> Vec<usize> {
        let longest: f64 = if holding && self.in_use() { 0.4 } else { 2.0 };
        let wanted = longest.min(length as f64 * 0.022) * *self.shared.tempo.lock().unwrap() / FRAME;
        let count = (wanted.round() as usize).min(length).max(1);
        (0..count).map(|at| length * (at + 1) / count).collect()
    }

    pub fn approve(&mut self, what: &str, detail: &str) -> Res<()> {
        self.request.clear();
        let asked = (what.to_string(), detail.to_string());
        if self.agreed.contains(&asked) {
            self.commit(what);
            return Ok(());
        }
        if (!self.sure || self.careful()) && !self.unasked() && !(self.confirm)(what, detail) {
            self.check()?;
            return refused(format!("The user said no to: {what}. Do not retry it another way."));
        }
        self.check()?;
        self.commit(what);
        if !detail.is_empty() {
            self.agreed.insert(asked);
        }
        Ok(())
    }

    pub fn unasked(&self) -> bool {
        self.shared.free.load(Ordering::Relaxed) && !self.careful() && !self.shield.tricky && self.shield.blocks == 0
    }

    fn commit(&self, what: &str) {
        if !GOING.found(what) {
            let mut note = self.note.lock().unwrap();
            (note.kind, note.back, note.sent) = (Kind::Final, None, !what.contains("Ctrl+S"));
        }
    }

    pub fn guard(&mut self) -> Res<Window> {
        if !self.alive(self.window) {
            self.follow();
        }
        let now = self.window;
        if !self.alive(now) {
            return wrong("That window is closed. Focus another one first.");
        }
        if self.is_vault(now) {
            return refused("Password managers are off limits.");
        }
        if self.minimized(now) {
            self.os.reveal(now);
            self.pause(0.2)?;
        }
        Ok(now)
    }

    fn describe(&self, action: &Step) -> String {
        let word = |key: &str| action.get(key).and_then(Value::as_str).unwrap_or("");
        let short = squish(word("text"));
        let text = cut(&short, 60);
        match word("do") {
            "autoscroll" => "Scrolling. Say stop to finish".into(),
            kind @ ("click" | "fill") => {
                let name = id_of(action).and_then(|id| self.elements.get(&id)).map_or("", |one| cut(&one.name, 60));
                format!("{} {name}", if kind == "click" { "Clicking" } else { "Filling in" }).trim().into()
            }
            "tool" if text.is_empty() => format!("Using {}", word("name")),
            "tool" => format!("Using {} on {}", word("name"), text.split('|').next().unwrap_or("").trim()),
            "switch" => switches::words_for(switches::DOING, word("what"), action["on"] == true).into(),
            "open" => format!("Opening {text}"),
            "focus" => format!("Switching to {text}"),
            "move" if !word("tile").is_empty() => format!("Moving {text} to {}", if word("tile") == "full" { "fill the screen".into() } else { format!("the {}", word("tile")) }),
            "move" => format!("Moving {text} to the {} monitor", word("to")),
            "type" => format!("Typing {text}"),
            "key" => format!("Pressing {text}"),
            kind => match kind {
                "scroll" => "Scrolling",
                "drag" => "Dragging",
                "picture" | "sketch" | "trace" => "Drawing",
                "chase" => "Hitting targets",
                "react" => "Watching for the signal",
                "recall" => "Remembering what came up",
                "repeat" => "Remembering what shows",
                "order" => "Clicking them in order",
                "echo" => "Watching the pattern",
                "track" => "Keeping up with it",
                "hold" => "Holding it down",
                "turn" => "Looking around",
                "watch" => "Watching",
                "maze" => "Finding the way",
                "mash" => "Pressing it again and again",
                "solve" => "Working it out",
                "typealong" => "Typing what the page shows",
                "copy" => "Copying the text",
                "volume" => "Setting the volume",
                "wait" => "Waiting",
                "draw" => "Pointing it out",
                "at" => "Setting a reminder",
                "when" => "Keeping an eye on it",
                "remember" => "Remembering that",
                "forget" => "Forgetting that",
                "send" => "Sending it",
                "bar" => "Moving my box",
                _ => "Working",
            }
            .into(),
        }
    }

    pub fn follow(&mut self) {
        let (now, open) = (self.front(), self.alive(self.window));
        if now != 0 && now != self.window && now != self.stepped_from && self.os.pid(now) == self.pid {
            self.aim(now);
        } else if !open {
            let next = self.os.windows().into_iter().find(|window| self.os.pid(*window) == self.pid).unwrap_or(now);
            self.aim(next);
        }
    }

    pub fn carry_out(&mut self, action: &Step) -> Res<()> {
        self.check()?;
        if self.explaining {
            return refused("Answer their question about confirmations without taking action.");
        }
        let does = action["do"].as_str().unwrap_or("");
        let still = |combo: &str| ["esc", "tab", "home", "end", "pageup", "pagedown"].contains(&last_key(&normal_combo(combo)));
        if self.only_watching && (TOUCHING.contains(&does) || does == "key" && !still(text_of(action))) {
            return refused("They only asked to be told when something happens. Use when, and don't type or start anything");
        }
        self.perform(action)
    }

    pub fn perform(&mut self, action: &Step) -> Res<()> {
        let (what, does) = (self.describe(action), action["do"].as_str().unwrap_or("").to_string());
        self.jot(&what, &does);
        self.act(what);
        (self.stepped_from, self.step_at) = (self.front(), clock());
        self.dispatch(&does, action)
    }

    fn dispatch(&mut self, does: &str, action: &Step) -> Res<()> {
        match does {
            "open" => self.do_open(text_of(action)),
            "focus" => self.do_focus(text_of(action)),
            "move" => self.do_move(action),
            "click" => self.do_click(action),
            "fill" => self.do_fill(action),
            "type" => self.do_type(text_of(action)),
            "typealong" => self.do_typealong(text_of(action)),
            "key" => self.do_key(text_of(action)),
            "copy" => self.do_copy(action),
            "volume" => self.do_volume(action["amount"].as_u64().unwrap_or(50) as u32),
            "scroll" => self.do_scroll(action, 0),
            "autoscroll" => self.do_autoscroll(),
            "drag" => self.do_drag(action),
            "draw" => self.do_draw(action),
            "picture" => self.do_picture(text_of(action)),
            "trace" => self.do_trace(action),
            "maze" => self.do_maze(action),
            "sketch" => self.do_sketch(action),
            "track" => self.do_track(action),
            "hold" => self.do_hold(action),
            "turn" => self.do_turn(action),
            "watch" => self.do_watch(action),
            "mash" => self.do_mash(action),
            "solve" => self.do_solve(action),
            "chase" => self.do_chase(action),
            "echo" => self.do_echo(action),
            "react" => self.do_react(action),
            "repeat" => self.do_repeat(action),
            "order" => self.do_order(action),
            "recall" => self.do_recall(action),
            "switch" => self.do_switch(action),
            "send" => self.do_send(),
            "bar" => self.do_bar(action),
            "at" => self.do_at(action),
            "when" => self.do_when(action),
            "remember" => self.do_remember(text_of(action)),
            "forget" => self.do_forget(text_of(action)),
            "wait" => self.pause(action["amount"].as_f64().unwrap_or(1.0).clamp(0.0, 5.0)),
            "tool" => {
                let said = crate::kit::run(self, action)?;
                self.remarks.push(said);
                Ok(())
            }
            _ => wrong(format!("Unknown step: {does}")),
        }
    }

    pub fn jot(&mut self, what: &str, does: &str) -> Held<Pc> {
        self.note = Note::new(what, self.window, does).held();
        self.journal.push(self.note.clone());
        self.note.clone()
    }

    pub fn ahead(&mut self, line: &str) {
        if self.early.is_none() {
            let before = self.glimpse();
            self.early = Some(Early { steps: Vec::new(), error: None, open: true, before });
        }
        if !self.early.as_ref().is_some_and(|early| early.open) {
            return;
        }
        let action = parse_step(line, alerts::now()).ok().filter(|action| action["do"].as_str().is_some_and(|does| AHEAD.contains(&does)));
        let result = action.as_ref().map(|action| self.carry_out(action));
        if let Some(early) = &mut self.early {
            match result {
                Some(Ok(())) => early.steps.push(line.into()),
                Some(Err(error)) => (early.error, early.open) = (Some(error), false),
                None => early.open = false,
            }
        }
    }

    pub fn drop_early(&mut self) {
        self.early = None;
    }

    pub fn run(&mut self, steps: &[String]) -> Res<(Reply, bool)> {
        let early = self.early.take();
        let ran = early.as_ref().map_or(0, |early| early.steps.len());
        let mut done = ran;
        self.shapes.clear();
        self.moved = false;
        self.film = None;
        if early.as_ref().is_none_or(|early| early.steps.is_empty() && early.error.is_none()) {
            self.remarks.clear();
        }
        let (mut early_steps, mut early_error, mut before) = (Vec::new(), None, None);
        match early {
            Some(early) => (early_steps, early_error, before) = (early.steps, early.error, early.before),
            None if !steps.is_empty() => before = self.glimpse(),
            None => {}
        }
        let (mut actions, mut broken) = (Vec::new(), None);
        for line in steps {
            match parse_step(line, alerts::now()) {
                Ok(action) => actions.push(action),
                Err(error) => {
                    broken = Some(Fault::Wrong(format!("\"{}\" isn't a valid step. {error}", cut(line, 60))));
                    break;
                }
            }
        }
        let does = |action: &Step, kind: &str| action["do"] == kind;
        let reading = actions.iter().any(|action| does(action, "read"));
        let shots: Vec<&str> = actions.iter().filter(|action| does(action, "shot")).map(text_of).collect();
        static WHOLE: LazyLock<Re> = LazyLock::new(|| Re::of(format!("screen|all|{}", crate::tables::monitors::NAMED), "i"));
        let near = shots.iter().find(|text| rx!(r"\[?\d+\]?|\(?\d+\s*,\s*\d+\)?").is(text)).map(|text| format!("near {text}"));
        let shot = near.or_else(|| shots.first().map(|text| if WHOLE.is(text) { text.to_lowercase() } else { "window".into() })).unwrap_or_default();
        let find = actions.iter().filter(|action| does(action, "find")).map(text_of).collect::<Vec<_>>().join(" ");
        actions.retain(|action| !["shot", "find", "read"].iter().any(|kind| does(action, kind)));
        self.check()?;
        let mut trouble = early_error;
        if trouble.is_none() && !steps.starts_with(&early_steps) {
            trouble = Some(Fault::Wrong("The steps changed while they were running".into()));
        }
        if trouble.is_none() {
            for action in actions.iter().skip(ran) {
                match self.carry_out(action) {
                    Ok(()) => done += 1,
                    Err(error) => {
                        trouble = Some(error);
                        break;
                    }
                }
            }
            trouble = trouble.or(broken);
        }
        let all = |kinds: &dyn Fn(&str) -> bool| !actions.is_empty() && actions.iter().all(|action| kinds(action["do"].as_str().unwrap_or("")));
        let only_tools = all(&|kind| kind == "tool");
        if let Some(error) = trouble {
            if error.is_stop() {
                return Err(error);
            }
            if only_tools {
                let lines: Vec<String> = self.remarks.iter().cloned().chain([format!("Failed: {error}")]).collect();
                return Ok((Reply::text(lines.join("\n")), false));
            }
            let note = format!("Did {done} of {} steps, then failed: {error}", steps.len());
            return Ok((self.look(&shot, &find, &note)?, false));
        }
        if !self.shapes.is_empty() {
            self.show(Show::Shapes(self.shapes.clone()));
        }
        if let Some(film) = self.film.take() {
            return Ok((film, true));
        }
        if only_tools {
            return Ok((Reply { text: self.remarks.join("\n"), picture: self.kit.picture.clone() }, true));
        }
        if reading {
            self.pause(if actions.is_empty() { 0.0 } else { 0.3 })?;
            return Ok((self.read_page()?, true));
        }
        if all(&|kind| QUIET.contains(&kind) && !matches!(kind, "draw" | "wait")) {
            return Ok((Reply::text("Done."), true));
        }
        if actions.is_empty() || all(&|kind| QUIET.contains(&kind)) {
            return Ok((self.look(&shot, &find, "")?, true));
        }
        let (end, last) = (clock() + 0.7, actions[actions.len() - 1]["do"].as_str().unwrap_or("").to_string());
        self.pause(0.08)?;
        let mut repainted = false;
        while self.remarks.is_empty() && self.scan_changes() == 0 && clock() < end {
            repainted = matches!((&before, &self.glimpse()), (Some(then), Some(now)) if !then.alike(now, 24));
            if repainted {
                break;
            }
            self.pause(0.06)?;
        }
        let mut result = self.look(&shot, &find, "")?;
        if !self.remarks.is_empty() {
            result.text = format!("{}\n{}", crate::py::unique(self.remarks.iter().cloned()).join(" "), result.text);
        }
        if repainted && !self.moved {
            result.text = result.text.replace("No visible change.", "The list is the same, but the picture changed.");
        }
        let worked = self.moved || repainted || !self.remarks.is_empty() || !["click", "fill", "drag"].contains(&last.as_str());
        Ok((result, worked))
    }

    pub fn quick(&mut self, steps: &[String], sure: bool) -> Res<String> {
        self.sure = sure;
        self.kit.why.clear();
        let mut tool = false;
        let result = steps.iter().try_for_each(|line| {
            self.check()?;
            let action = parse_step(line, alerts::now())?;
            tool = action["do"] == "tool";
            if action["do"] == "key" && steps.len() > 1 {
                let (combo, what, window) = (normal_combo(text_of(&action)), self.describe(&action), self.window);
                self.act(what.clone());
                self.jot(&what, "key");
                self.shield_key(&combo, window)?;
                self.weigh_key(&combo, window);
                return self.press_or_click(&combo, window);
            }
            self.perform(&action)
        });
        self.sure = false;
        match result {
            Ok(()) => Ok(String::new()),
            Err(error @ (Fault::Stopped | Fault::Refused(_) | Fault::Blocked(_))) => {
                if tool && matches!(error, Fault::Blocked(_)) {
                    self.kit.why = error.to_string();
                }
                Err(Fault::Stopped)
            }
            Err(error) => Ok(error.to_string()),
        }
    }

    pub fn monitor_of(&self, window: Window) -> Monitor {
        let among = self.os.monitors();
        monitor_among(self.os.rect(window), &among)
    }

    fn within_screen(&self, window: Window) -> Rect {
        let (rect, screen) = (self.os.rect(window).unwrap_or_default(), self.monitor_of(window).rect);
        crate::marks::meet(rect, screen)
    }

    fn do_at(&mut self, action: &Step) -> Res<()> {
        let Some(alert) = alerts::Alert::from_json(&action["alert"]) else { return wrong("That reminder has no time") };
        let why = if alert.kind == "do" { self.shield.later(&alert.text) } else { String::new() };
        self.refuse(why)?;
        let Some(alerts) = self.alerts.clone() else { return wrong("Reminders aren't ready") };
        let before = alerts.items();
        alerts.add(alert);
        self.keep_alerts(before);
        Ok(())
    }

    pub fn keep_alerts(&self, before: Vec<alerts::Alert>) {
        let Some(alerts) = self.alerts.clone() else { return };
        let after = alerts.items();
        let fresh: Vec<_> = after.iter().filter(|one| !before.contains(one)).cloned().collect();
        let gone: Vec<_> = before.iter().filter(|one| !after.contains(one)).cloned().collect();
        if fresh.is_empty() && gone.is_empty() {
            return self.note_kind(Kind::Safe);
        }
        self.note_sure(true, move |_| {
            alerts.swap(&fresh, &gone);
            Ok(())
        });
    }

    pub fn keep_facts(&self, before: Vec<String>) {
        let Some(memory) = self.memory.clone() else { return };
        let after = memory.facts();
        let fresh: Vec<_> = after.iter().filter(|one| !before.contains(one)).cloned().collect();
        let gone: Vec<_> = before.iter().filter(|one| !after.contains(one)).cloned().collect();
        if fresh.is_empty() && gone.is_empty() {
            return self.note_kind(Kind::Safe);
        }
        self.note_sure(true, move |_| {
            memory.swap(&fresh, &gone);
            Ok(())
        });
    }

    pub fn keep_notes(&self, before: Vec<crate::mem::Note>) {
        let Some(mem) = self.mem.clone() else { return };
        let after = mem.lock().unwrap().notes.clone();
        let fresh: Vec<_> = after.iter().filter(|one| !before.contains(one)).cloned().collect();
        let gone: Vec<_> = before.iter().filter(|one| !after.contains(one)).cloned().collect();
        if fresh.is_empty() && gone.is_empty() {
            return self.note_kind(Kind::Safe);
        }
        self.note_sure(true, move |_| {
            mem.lock().unwrap().swap(&fresh, &gone);
            Ok(())
        });
    }

    fn do_remember(&mut self, text: &str) -> Res<()> {
        let why = self.shield.keep(text);
        self.refuse(why)?;
        let Some(memory) = self.memory.clone() else { return wrong("Memory isn't ready") };
        let before = memory.facts();
        memory.keep(text).map_err(Fault::Wrong)?;
        self.keep_facts(before);
        Ok(())
    }

    fn do_forget(&mut self, text: &str) -> Res<()> {
        let why = self.shield.drop();
        self.refuse(why)?;
        let Some(memory) = self.memory.clone() else { return wrong("Memory isn't ready") };
        let before = memory.facts();
        let gone = Memory::drop(&memory, text);
        self.keep_facts(before);
        if gone.is_none() { wrong("Nothing remembered matches that") } else { Ok(()) }
    }

    fn do_when(&mut self, action: &Step) -> Res<()> {
        let word = |key: &str| action[key].as_str().unwrap_or("").to_string();
        let (mut kind, does, text, mut target) = (word("kind"), word("action"), word("text"), word("target"));
        let why = if does == "do" { self.shield.later(&text) } else { String::new() };
        self.refuse(why)?;
        let window = self.here();
        if kind != "still" && rx!(r"\d+").is(&target) {
            target = self.element(target.parse().unwrap_or(0))?.name;
        }
        let names = self.os.names(window, false).unwrap_or_default();
        let wanted = target.to_lowercase();
        if kind == "gone" && !names.iter().any(|name| name.to_lowercase() == wanted) {
            match names.iter().filter(|name| name.to_lowercase().contains(&wanted)).min_by_key(|name| name.chars().count()) {
                Some(close) => target = close.clone(),
                None => return wrong(format!("{target} isn't showing now, so there is nothing to wait for")),
            }
        }
        if self.exe(window).starts_with("t3")
            && let Some(thread) = rx!("(.+), Working, [^,]+").full(&target.clone()) {
                (kind, target) = ("thread".into(), thread.at(1).to_string());
            }
        let title = self.os.title(window);
        let watch = Watch::new(window as isize, &kind, &target, &does, &text, cut(&title, 40));
        let id = watch.id.clone();
        (self.watch)(watch);
        let unwatch = self.unwatch.clone();
        self.note_sure(true, move |_| {
            unwatch(&id);
            Ok(())
        });
        Ok(())
    }

    fn do_bar(&mut self, action: &Step) -> Res<()> {
        let (was, show) = (crate::store::load_settings().get("place").cloned().unwrap_or(json!("")), self.show.clone());
        self.note_sure(true, move |_| {
            show(Show::PutBack(was.clone()));
            Ok(())
        });
        let to = match &action["to"] {
            Value::Array(pair) => monitors::Spot::At(pair[0].as_str().unwrap_or("").into(), pair[1].as_str().unwrap_or("").into()),
            other => monitors::Spot::Screen(other.as_str().unwrap_or("").into()),
        };
        match self.place_box(&to)? {
            said if said.is_empty() => Ok(()),
            said => wrong(format!("{said}, so nothing moved")),
        }
    }

    pub fn place_box(&mut self, to: &monitors::Spot) -> Res<String> {
        let place = match to {
            monitors::Spot::Home => BoxPlace::Home,
            monitors::Spot::Screen(name) => BoxPlace::Screen(name.clone()),
            monitors::Spot::At(spot, of) => self.room_for_box(spot, of)?,
        };
        let (tell, told) = std::sync::mpsc::sync_channel(1);
        self.show(Show::Place(place, tell));
        let said = told.recv_timeout(Duration::from_secs(1)).unwrap_or(Ok(String::new())).map_err(Fault::Wrong)?;
        self.boxed_at = clock();
        Ok(said)
    }

    fn room_for_box(&self, spot: &str, of: &str) -> Res<BoxPlace> {
        let at = |place: &str, rects: Vec<Rect>| Ok(BoxPlace::At { spot: spot.into(), place: place.into(), rects });
        if of == "screen" || of.is_empty() && !rx!("left|right").found(spot) {
            return at("", Vec::new());
        }
        static NAMED: LazyLock<Re> = LazyLock::new(|| Re::new(crate::tables::monitors::NAMED, ""));
        if NAMED.is(of) {
            return at(of, Vec::new());
        }
        let wide = |window: Window| self.os.rect(window).map_or(0, |rect| rect.2 - rect.0);
        let mut usable: Vec<Window> = self.os.windows().into_iter().filter(|window| self.os.role(*window) == Role::Normal && !self.minimized(*window) && wide(*window) > 400 && !self.os.small_tool(*window)).collect();
        let mine = usable.contains(&self.window);
        if of == "window" {
            usable = if mine { vec![self.window] } else { usable.into_iter().take(1).collect() };
        } else if rx!("(?:web |internet )?browser").is(of) {
            usable.retain(|window| self.is_browser(*window));
            usable.truncate(1);
        } else if !of.is_empty() {
            usable = self.windows_named(of).into_iter().filter(|window| usable.contains(window)).take(1).collect();
        } else if mine {
            usable.retain(|window| *window != self.window);
            usable.insert(0, self.window);
        }
        if !of.is_empty() && usable.is_empty() {
            return wrong(format!("I can't see a window called {of}"));
        }
        at(if of.is_empty() { "" } else { "there" }, usable.iter().filter_map(|window| self.os.rect(*window)).collect())
    }

    pub fn agent_threads(&self) -> (Window, Vec<String>, String) {
        let Some(window) = self.os.windows().into_iter().find(|window| self.exe(*window).starts_with("t3")) else { return (0, Vec::new(), String::new()) };
        let names = self.os.names(window, false).unwrap_or_default();
        let busy = crate::py::unique(names.iter().filter_map(|name| rx!("(.+), Working, [^,]+").full(name)).map(|found| found.at(1).to_string()));
        let showing = names.iter().filter_map(|name| rx!("Message (.+)").full(name)).map(|found| found.at(1).to_string()).find(|name| busy.contains(name)).unwrap_or_default();
        (window, busy, showing)
    }
}

pub fn id_of(action: &Step) -> Option<u32> {
    action.get("id").and_then(Value::as_u64).map(|id| id as u32)
}

pub fn text_of(action: &Step) -> &str {
    action.get("text").and_then(Value::as_str).unwrap_or("")
}

pub fn is_address(value: &str) -> bool {
    cut(value, 12).contains("://")
}

pub fn use_node(item: &Handle, kind: &str, count: u64) -> bool {
    use crate::os::Act;
    if matches!(kind, "edit" | "document") && count == 1 {
        return kind == "edit" && item.focus();
    }
    item.act(match kind {
        _ if count > 1 => Act::Invoke,
        "item" | "tab" | "radio" | "treeitem" | "row" => Act::Select,
        "checkbox" => Act::Toggle,
        "combobox" => Act::Expand,
        _ => Act::Invoke,
    })
}

pub fn monitor_among(rect: Option<Rect>, among: &[Monitor]) -> Monitor {
    let shared = |one: &Monitor, rect: Rect| {
        let both = crate::marks::meet(one.rect, rect);
        (both.2 - both.0).max(0) as i64 * (both.3 - both.1).max(0) as i64
    };
    let best = rect.and_then(|rect| among.iter().max_by_key(|one| (shared(one, rect), std::cmp::Reverse(distance(middle_of(one.rect), middle_of(rect)) as i64))));
    best.or(among.first()).copied().unwrap_or(Monitor { rect: (0, 0, 1280, 720), work: (0, 0, 1280, 720), main: true, side: "" })
}

pub fn app_of(exe: &str, apps: &[String]) -> String {
    let stem = commands::short_name(exe.strip_suffix(".exe").unwrap_or(exe));
    if stem.is_empty() {
        return String::new();
    }
    let flat = |name: &str| rx!("[^a-z0-9]").sub("", &name.to_lowercase());
    let (short, wanted) = (apps.iter().map(|name| commands::short_name(name)).collect::<Vec<_>>(), flat(&stem));
    let same: Vec<&String> = short.iter().filter(|name| flat(name) == wanted).collect();
    let known = if same.is_empty() { short.iter().filter(|name| wanted.len() > 3 && flat(name).ends_with(&wanted)).collect() } else { same };
    let shortest = known.into_iter().min_by_key(|name| name.chars().count()).cloned();
    shortest.unwrap_or_else(|| KNOWN_AS.iter().find(|(name, _)| *name == stem).map_or(String::new(), |(_, known)| known.to_string()))
}

fn travel(shared: &Shared, show: &Shower, spot: Spot, straight: bool, urgent: bool) -> f64 {
    let mut pointer = shared.pointer.lock().unwrap();
    let gap = pointer.map_or(900.0, |from| distance(from, spot));
    let mut seconds = if gap > 2.0 { *shared.tempo.lock().unwrap() * (0.2 + 0.25 * (gap / 1600.0).min(1.0)) } else { 0.0 };
    if urgent {
        seconds = seconds.min(0.055);
    }
    *pointer = Some(spot);
    drop(pointer);
    show(Show::Cursor { spot, seconds, straight });
    seconds
}

impl Hand for Pc {
    fn point_at(&mut self, spot: Spot) -> Res<()> {
        self.glide(spot, false)
    }

    fn tap(&mut self, spot: Spot) {
        self.show(Show::Press(spot));
    }

    fn rest(&mut self, seconds: f64) -> Res<()> {
        Pc::pause(self, seconds)
    }

    fn busy(&self) -> bool {
        self.in_use()
    }

    fn typed_keys(&mut self) {
        self.shared.own_esc.store(clock().to_bits(), Ordering::Relaxed);
        self.sent();
    }
}

pub fn site_title(url: &str) -> Option<Re> {
    let (parsed, host) = shield::split_address(url);
    let parsed = parsed.filter(|one| matches!(one.path.as_str(), "" | "/") && one.query.is_empty() && one.fragment.is_empty())?;
    let _ = parsed;
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let (site, _) = commands::SITES.iter().find(|(_, address)| *address == host)?;
    Some(Re::of(format!("(?:^| [-|\u{2013}] ){}(?: - (?:playing audio|muted))?$", escape(site)), "i"))
}

#[derive(Clone)]
pub struct Eyes {
    pub os: Machine,
    pub shared: Arc<Shared>,
    pub show: Shower,
}

impl Eyes {
    fn foreign(&self, window: Window) -> bool {
        window != 0 && self.os.pid(window) != std::process::id()
    }

    pub fn speech_context(&self) -> Option<Speech> {
        let window = self.os.front();
        (self.foreign(window) && !VAULTS.contains(&self.os.exe(window).as_str())).then(|| (clock(), window, cut(&self.os.title(window), 80).to_string(), self.os.cursor()))
    }

    pub fn observe(&self) -> String {
        let Some((_, window, title, _)) = self.speech_context().filter(|start| !self.shared.is_careful() && !crate::memory::SECRET.found(&start.2)) else { return String::new() };
        let mut parts = vec![title];
        for item in self.os.hints(window).into_iter().take(12) {
            if item.password {
                return String::new();
            }
            let name = squish(&item.name);
            let name = cut(&name, 55);
            if !name.is_empty() && !crate::memory::SECRET.found(name) && !shield::CONTACT.found(name) {
                parts.push(format!("{} {}: {name}", if item.focused { "focus" } else { "selected" }, item.kind));
            }
        }
        if self.os.front() != window || self.shared.is_careful() {
            return String::new();
        }
        parts.truncate(4);
        cut(&parts.join(" | "), 190).to_string()
    }

    pub fn quick_click(&self, target: &str, start: Option<&Speech>, claim: impl Fn() -> bool) -> bool {
        self.quick_click_now(target, start, claim).unwrap_or(false)
    }

    fn quick_click_now(&self, target: &str, start: Option<&Speech>, claim: impl Fn() -> bool) -> Option<bool> {
        let (at, window, title, _) = start?;
        let (window, exe) = (*window, self.os.exe(*window));
        let risky = rx!(r"\b(?:checkout|payment|purchase|billing|order|subscription|transfer|booking|password|security|delete|uninstall|installing|copying|moving|uploading|downloading)\b", "i");
        let fits = || !self.shared.is_careful() && self.os.front() == window && clock() - at <= 5.0;
        if !fits() || !self.foreign(window) || VAULTS.contains(&exe.as_str()) || TERMINALS.contains(&exe.as_str()) || crate::memory::SECRET.found(title) || risky.found(title) {
            return Some(false);
        }
        let labels = commands::quick_labels(target);
        let named = |name: &str| labels.contains(&squish(name).to_lowercase().as_str());
        let found: Vec<_> = self.os.read(window).into_iter().filter(|raw| raw.kind == "button" && named(&raw.name)).collect();
        let [only] = found.as_slice() else { return Some(false) };
        let item = only.node.clone()?;
        let rect = item.rect().filter(|rect| item.ready() && rect.2 > rect.0 && rect.3 > rect.1)?;
        let point = middle_of(rect);
        let clear = || self.os.at(point).1 == window;
        if !clear() {
            return Some(false);
        }
        let seconds = travel(&self.shared, &self.show, point, false, true);
        std::thread::sleep(Duration::from_secs_f64(seconds));
        if !item.ready() || !clear() || cut(&self.os.title(window), 80) != title || !named(&item.name()?) || !fits() || !claim() {
            return Some(false);
        }
        (self.show)(Show::Press(point));
        Some(item.act(crate::os::Act::Invoke))
    }

    pub fn predict(&self, text: &str) -> Option<Plan> {
        let (apps, now) = (self.shared.app_names(), alerts::now());
        let found = commands::matching(text, &apps, now).or_else(|| commands::chain(&commands::clauses(text), &apps, now))?;
        let steps = found.steps()?.to_vec();
        let first = steps.first()?;
        if !steps.iter().all(|step| ["open ", "focus ", "move ", "scroll "].iter().any(|start| step.starts_with(start))) {
            return None;
        }
        let words = text.to_lowercase();
        let mut plan = Plan { words: crate::py::trim(&words, " .").into(), found, at: clock(), tab: 0, app: String::new() };
        if first.starts_with("open https://") {
            if let Some(shape) = site_title(first.split_whitespace().nth(1)?) {
                let has = |window: &Window| BROWSERS.contains(&self.os.exe(*window).as_str()) && self.os.chrome(*window, "tab").iter().any(|tab| tab.name().is_some_and(|name| shape.found(&name)));
                plan.tab = self.os.windows().into_iter().find(has).unwrap_or(0);
            }
        } else if let Some(app) = first.strip_prefix("open ").filter(|app| apps.iter().any(|known| known == app)) {
            plan.app = app.into();
        }
        Some(plan)
    }

    pub fn in_front(&self) -> Option<(String, String)> {
        let window = self.os.front();
        if window == 0 || self.os.idle() > 60.0 {
            return None;
        }
        let exe = self.os.exe(window);
        let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
        if stem.is_empty() || VAULTS.contains(&exe.as_str()) {
            return None;
        }
        let app = app_of(&exe, &self.shared.app_names());
        let side = monitor_among(self.os.rect(window), &self.os.monitors()).side;
        Some((if app.is_empty() { stem.into() } else { app }, side.into()))
    }
}
