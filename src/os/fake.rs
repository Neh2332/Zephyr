use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::*;
use crate::marks::inside;

#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    Mouse(Window, Mouse, Spot),
    Keys(Vec<Key>),
    Raised(Window),
    Closed(Window),
    Act(String, Act),
    Opened(String),
    Lent(usize, usize),
}

#[derive(Default)]
pub struct Thing {
    pub kind: &'static str,
    pub name: String,
    pub value: String,
    pub rect: Rect,
    pub focused: bool,
    pub selected: bool,
    pub toggled: Option<bool>,
    pub stubborn: bool,
}

pub struct Piece(pub Mutex<Thing>, Arc<Mutex<Vec<Did>>>, Arc<dyn Fn(&str) + Send + Sync>, Pieces);

type Pieces = Arc<Mutex<Vec<std::sync::Weak<Piece>>>>;

impl Node for Piece {
    fn name(&self) -> Option<String> {
        Some(self.0.lock().unwrap().name.clone())
    }
    fn value(&self) -> String {
        self.0.lock().unwrap().value.clone()
    }
    fn kind(&self) -> &'static str {
        self.0.lock().unwrap().kind
    }
    fn rect(&self) -> Option<Rect> {
        Some(self.0.lock().unwrap().rect)
    }
    fn ready(&self) -> bool {
        true
    }
    fn focused(&self) -> bool {
        self.0.lock().unwrap().focused
    }
    fn selected(&self) -> bool {
        self.0.lock().unwrap().selected
    }
    fn toggled(&self) -> Option<bool> {
        self.0.lock().unwrap().toggled
    }
    fn password(&self) -> bool {
        false
    }
    fn writable(&self) -> bool {
        self.kind() == "edit"
    }
    fn act(&self, how: Act) -> bool {
        let name = self.name().unwrap_or_default();
        if self.0.lock().unwrap().stubborn {
            return false;
        }
        self.1.lock().unwrap().push(Did::Act(name.clone(), how));
        (self.2)(&name);
        true
    }
    fn focus(&self) -> bool {
        for other in self.3.lock().unwrap().iter().filter_map(|one| one.upgrade()) {
            other.0.lock().unwrap().focused = false;
        }
        self.0.lock().unwrap().focused = true;
        true
    }
    fn set_value(&self, text: &str) -> bool {
        self.0.lock().unwrap().value = text.into();
        true
    }
    fn buttons(&self) -> Vec<Handle> {
        Vec::new()
    }
}

#[derive(Clone)]
pub struct Pane {
    pub id: Window,
    pub title: String,
    pub exe: String,
    pub rect: Rect,
    pub things: Vec<Arc<Piece>>,
    pub picture: Option<Frame>,
}

type React = Arc<dyn Fn(&Did) + Send + Sync>;
type Reaction = Arc<dyn Fn(&str) + Send + Sync>;

pub struct Fake {
    pub panes: Mutex<Vec<Pane>>,
    pub did: Arc<Mutex<Vec<Did>>>,
    pub clip: Mutex<String>,
    pub loud: Mutex<u32>,
    pub shared: AtomicBool,
    pub words: Mutex<Vec<Line>>,
    pub on_enter: Mutex<bool>,
    pub browser: Mutex<String>,
    pub apps: Mutex<Vec<(String, String)>>,
    pub react: Mutex<Option<React>>,
    pieces: Pieces,
    screens: Mutex<HashMap<&'static str, usize>>,
}

impl Fake {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { panes: Default::default(), did: Default::default(), clip: Default::default(), loud: Default::default(), shared: Default::default(), words: Default::default(), on_enter: Mutex::new(true), browser: Mutex::new("firefox.exe".into()), apps: Default::default(), react: Default::default(), pieces: Default::default(), screens: Default::default() })
    }

    pub fn open(&self, exe: &str, title: &str) -> Window {
        let mut panes = self.panes.lock().unwrap();
        let id = 100 + panes.len() as Window;
        panes.insert(0, Pane { id, title: title.into(), exe: exe.into(), rect: (0, 0, 1000, 800), things: Vec::new(), picture: None });
        id
    }

    pub fn put(&self, window: Window, thing: Thing) -> Arc<Piece> {
        self.put_doing(window, thing, Arc::new(|_| {}))
    }

    pub fn put_doing(&self, window: Window, thing: Thing, then: Reaction) -> Arc<Piece> {
        let piece = Arc::new(Piece(Mutex::new(thing), self.did.clone(), then, self.pieces.clone()));
        self.pieces.lock().unwrap().push(Arc::downgrade(&piece));
        self.pane_of(window, |pane| pane.things.push(piece.clone()));
        piece
    }

    pub fn pane_of<T>(&self, window: Window, with: impl FnOnce(&mut Pane) -> T) -> Option<T> {
        self.panes.lock().unwrap().iter_mut().find(|pane| pane.id == window).map(with)
    }

    pub fn told(&self) -> Vec<Did> {
        self.did.lock().unwrap().clone()
    }

    fn note(&self, what: Did) -> bool {
        let react = self.react.lock().unwrap().clone();
        if let Some(react) = &react {
            react(&what);
        }
        self.did.lock().unwrap().push(what);
        react.is_some()
    }

    pub fn typed(&self) -> String {
        let mut held = String::new();
        for key in self.told().into_iter().filter_map(|did| if let Did::Keys(keys) = did { Some(keys) } else { None }).flatten() {
            match key {
                Key::Letter(letter) => held.push(letter),
                Key::Down(8) => held.truncate(held.len().saturating_sub(1)),
                _ => {}
            }
        }
        held
    }

    pub fn times(&self, name: &'static str) -> usize {
        self.screens.lock().unwrap().get(name).copied().unwrap_or(0)
    }

    fn tick(&self, name: &'static str) {
        *self.screens.lock().unwrap().entry(name).or_default() += 1;
    }
}

impl System for Fake {
    fn windows(&self) -> Vec<Window> {
        self.panes.lock().unwrap().iter().map(|pane| pane.id).collect()
    }
    fn front(&self) -> Window {
        self.panes.lock().unwrap().first().map_or(0, |pane| pane.id)
    }
    fn title(&self, window: Window) -> String {
        self.pane_of(window, |pane| pane.title.clone()).unwrap_or_default()
    }
    fn exe(&self, window: Window) -> String {
        self.pane_of(window, |pane| pane.exe.clone()).unwrap_or_default()
    }
    fn program_path(&self, _: Window) -> Option<PathBuf> {
        None
    }
    fn pid(&self, window: Window) -> u32 {
        4_000_000 + window as u32
    }
    fn role(&self, _: Window) -> Role {
        Role::Normal
    }
    fn rect(&self, window: Window) -> Option<Rect> {
        self.pane_of(window, |pane| pane.rect)
    }
    fn exists(&self, window: Window) -> bool {
        self.rect(window).is_some()
    }
    fn alive(&self, window: Window) -> bool {
        self.exists(window)
    }
    fn placement(&self, window: Window) -> Option<Placement> {
        Some(Placement { window, rect: self.rect(window)?, maximized: false, minimized: false })
    }
    fn settle(&self, spot: &Placement) {
        self.place(spot.window, spot.rect);
    }
    fn reveal(&self, _: Window) {}
    fn raise(&self, window: Window) {
        if self.note(Did::Raised(window)) {
            return;
        }
        let mut panes = self.panes.lock().unwrap();
        if let Some(at) = panes.iter().position(|pane| pane.id == window) {
            let pane = panes.remove(at);
            panes.insert(0, pane);
        }
    }
    fn close(&self, window: Window) {
        self.note(Did::Closed(window));
        self.panes.lock().unwrap().retain(|pane| pane.id != window);
    }
    fn place(&self, window: Window, rect: Rect) {
        self.pane_of(window, |pane| pane.rect = rect);
    }
    fn move_maximized(&self, _: Window, _: &Monitor, _: &Monitor) {}
    fn covers_screen(&self, _: Window) -> bool {
        false
    }
    fn popups(&self, _: Window) -> Vec<Window> {
        Vec::new()
    }
    fn taskbars(&self) -> Vec<Window> {
        Vec::new()
    }
    fn monitors(&self) -> Vec<Monitor> {
        vec![Monitor { rect: (0, 0, 1920, 1080), work: (0, 0, 1920, 1040), main: true, side: "" }]
    }
    fn at(&self, spot: Spot) -> (Target, Window) {
        let top = self.panes.lock().unwrap().iter().find(|pane| inside(crate::marks::dot(spot), pane.rect)).map_or(0, |pane| pane.id);
        (Target { window: top, page: false, web: false }, top)
    }
    fn beneath(&self, window: Window, _: Spot) -> Target {
        Target { window, page: false, web: false }
    }
    fn cursor(&self) -> Spot {
        (5, 5)
    }
    fn idle(&self) -> f64 {
        0.0
    }
    fn typing(&self) -> bool {
        false
    }
    fn mouse(&self, target: Target, what: Mouse, spot: Spot, _: &[&str]) {
        self.note(Did::Mouse(target.window, what, spot));
    }
    fn keys(&self, keys: &[Key]) {
        if self.note(Did::Keys(keys.to_vec())) {
            return;
        }
        let front = self.front();
        let sends = *self.on_enter.lock().unwrap();
        self.pane_of(front, |pane| {
            for thing in &pane.things {
                let mut thing = thing.0.lock().unwrap();
                if thing.kind != "edit" || !thing.focused {
                    continue;
                }
                for key in keys {
                    match key {
                        Key::Letter(letter) => thing.value.push(*letter),
                        Key::Down(13) if sends => thing.value.clear(),
                        _ => {}
                    }
                }
            }
        });
    }
    fn hold_back(&self) -> Kept {
        Kept::new(|| {})
    }
    fn own_boxes(&self) -> Vec<Rect> {
        Vec::new()
    }
    fn clipboard(&self) -> String {
        self.clip.lock().unwrap().clone()
    }
    fn set_clipboard(&self, text: &str) -> bool {
        *self.clip.lock().unwrap() = text.into();
        true
    }
    fn lend(&self, picture: &Frame) -> Res<Kept> {
        self.note(Did::Lent(picture.wide, picture.tall));
        Ok(Kept::new(|| {}))
    }
    fn portrait(&self, window: Window) -> Option<Frame> {
        self.tick("portrait");
        self.pane_of(window, |pane| pane.picture.clone()).flatten()
    }
    fn grab(&self, area: Rect) -> Option<Frame> {
        self.tick("grab");
        let pane = self.panes.lock().unwrap().first().cloned()?;
        let picture = pane.picture?;
        let (left, top) = (area.0 - pane.rect.0, area.1 - pane.rect.1);
        Some(picture.crop((left, top, left + area.2 - area.0, top + area.3 - area.1)))
    }
    fn read_words(&self, _: &Frame) -> Vec<Line> {
        self.words.lock().unwrap().clone()
    }
    fn read(&self, window: Window) -> Vec<Raw> {
        let things = self.pane_of(window, |pane| pane.things.clone()).unwrap_or_default();
        let raws = things.into_iter().enumerate().map(|(at, piece)| {
            let thing = piece.0.lock().unwrap();
            Raw {
                key: if self.react.lock().unwrap().is_some() { String::new() } else { at.to_string() },
                kind: thing.kind,
                name: thing.name.clone(),
                value: thing.value.clone(),
                help: String::new(),
                made: String::new(),
                rect: thing.rect,
                toggled: thing.toggled,
                pressed: false,
                selected: thing.selected,
                focused: thing.focused,
                password: false,
                node: Some(piece.clone() as Handle),
            }
        });
        raws.collect()
    }
    fn hints(&self, window: Window) -> Vec<Raw> {
        self.read(window).into_iter().filter(|raw| raw.focused || raw.selected).collect()
    }
    fn names(&self, window: Window, _: bool) -> Option<Vec<String>> {
        Some(self.read(window).into_iter().map(|raw| raw.name).filter(|name| !name.is_empty()).collect())
    }
    fn bits(&self, _: Window) -> Vec<(String, Rect)> {
        Vec::new()
    }
    fn table(&self, _: Window) -> Vec<Cell> {
        Vec::new()
    }
    fn chrome(&self, window: Window, kind: &'static str) -> Vec<Handle> {
        self.read(window).into_iter().filter(|raw| raw.kind == kind).filter_map(|raw| raw.node).collect()
    }
    fn focus(&self) -> Option<Handle> {
        self.read(self.front()).into_iter().find(|raw| raw.focused).and_then(|raw| raw.node)
    }
    fn node_at(&self, spot: Spot) -> Option<Handle> {
        self.read(self.at(spot).1).into_iter().find(|raw| inside(crate::marks::dot(spot), raw.rect)).and_then(|raw| raw.node)
    }
    fn apps(&self) -> Vec<(String, String)> {
        self.apps.lock().unwrap().clone()
    }
    fn open_app(&self, name: &str, _: &str, _: &mut dyn Hand) -> Res<bool> {
        if self.note(Did::Opened(name.into())) {
            return Ok(true);
        }
        self.open(&format!("{}.exe", name.to_lowercase()), name);
        Ok(true)
    }
    fn default_browser(&self) -> String {
        self.browser.lock().unwrap().clone()
    }
    fn browser_named(&self, name: &str) -> Option<String> {
        Some(self.default_browser()).filter(|exe| exe.starts_with(&name.to_lowercase()))
    }
    fn open_file(&self, path: &Path) -> Res<()> {
        self.note(Did::Opened(path.display().to_string()));
        Ok(())
    }
    fn selected_files(&self, _: Window) -> Vec<PathBuf> {
        Vec::new()
    }
    fn recycle(&self, paths: &[PathBuf]) -> Res<()> {
        paths.iter().try_for_each(|path| Ok(std::fs::remove_file(path)?))
    }
    fn sessions(&self) -> Vec<Session> {
        Vec::new()
    }
    fn steer(&self, _: &Session, _: bool) -> bool {
        false
    }
    fn muted(&self) -> bool {
        false
    }
    fn mute(&self, _: bool) {}
    fn volume(&self) -> Option<u32> {
        Some(*self.loud.lock().unwrap())
    }
    fn set_volume(&self, percent: u32) -> bool {
        *self.loud.lock().unwrap() = percent;
        true
    }
    fn microphone_shared(&self) -> bool {
        self.shared.load(Ordering::Relaxed)
    }
}
