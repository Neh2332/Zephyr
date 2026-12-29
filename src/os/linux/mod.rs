mod apps;
mod bus;
mod gnome;
mod tree;
mod x11;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::known::{exe_name, known};
use super::*;

pub enum Fake {
    Move(Spot),
    Button(u8, bool),
}

#[derive(Default)]
struct Pointer {
    home: Option<Spot>,
    dragged: bool,
}

pub trait Desk: Send + Sync {
    fn wayland(&self) -> bool;
    fn windows(&self) -> Vec<Window>;
    fn front(&self) -> Window;
    fn title(&self, window: Window) -> String;
    fn class(&self, window: Window) -> String;
    fn pid(&self, window: Window) -> u32;
    fn role(&self, window: Window) -> Role;
    fn rect(&self, window: Window) -> Option<Rect>;
    fn origin(&self, window: Window) -> Spot;
    fn exists(&self, window: Window) -> bool;
    fn alive(&self, window: Window) -> bool;
    fn placement(&self, window: Window) -> Option<Placement>;
    fn settle(&self, spot: &Placement);
    fn reveal(&self, window: Window);
    fn raise(&self, window: Window);
    fn close(&self, window: Window);
    fn place(&self, window: Window, rect: Rect);
    fn move_maximized(&self, window: Window, start: &Monitor, end: &Monitor);
    fn covers_screen(&self, window: Window) -> bool;
    fn popups(&self, window: Window) -> Vec<Window>;
    fn special(&self, role: Role) -> Vec<Window>;
    fn monitors(&self) -> Vec<Monitor>;
    fn under(&self, spot: Spot) -> Window;
    fn cursor(&self) -> Spot;
    fn idle(&self) -> f64;
    fn typing(&self) -> bool;
    fn left_down(&self) -> bool;
    fn held(&self, _key: u16) -> bool {
        false
    }
    fn taps(&self) -> bool {
        false
    }
    fn tapped(&self, _keys: &[&str]) -> Option<String> {
        None
    }
    fn fake(&self, list: &[Fake]);
    fn keys(&self, keys: &[Key]);
    fn portrait(&self, window: Window) -> Option<Frame>;
    fn grab(&self, area: Rect) -> Option<Frame>;
    fn own_boxes(&self) -> Vec<Rect>;
    fn launch(&self, _id: &str) -> bool {
        false
    }
    fn clipboard(&self) -> String {
        clip::text()
    }
    fn set_clipboard(&self, text: &str) -> bool {
        clip::set(text)
    }
    fn lend(&self, picture: &Frame) -> Res<Kept> {
        clip::lend(picture)
    }
}

pub fn keysym(code: u16) -> Option<u32> {
    Some(match code {
        8 => 0xFF08,
        9 => 0xFF09,
        13 => 0xFF0D,
        16 => 0xFFE1,
        17 => 0xFFE3,
        18 => 0xFFE9,
        27 => 0xFF1B,
        163 => 0xFFE4,
        165 => 0xFFEA,
        32 => 0x20,
        33 => 0xFF55,
        34 => 0xFF56,
        35 => 0xFF57,
        36 => 0xFF50,
        37..=40 => 0xFF51 + (code - 37) as u32,
        44 => 0xFF61,
        45 => 0xFF63,
        46 => 0xFFFF,
        48..=57 => code as u32,
        65..=90 => code as u32 + 32,
        91 => 0xFFEB,
        112..=123 => 0xFFBE + (code - 112) as u32,
        173 => 0x1008_FF12,
        174 => 0x1008_FF11,
        175 => 0x1008_FF13,
        176 => 0x1008_FF17,
        177 => 0x1008_FF16,
        179 => 0x1008_FF14,
        186 => ';' as u32,
        187 => '=' as u32,
        188 => ',' as u32,
        189 => '-' as u32,
        190 => '.' as u32,
        191 => '/' as u32,
        192 => '`' as u32,
        219 => '[' as u32,
        220 => '\\' as u32,
        221 => ']' as u32,
        222 => '\'' as u32,
        _ => return None,
    })
}

pub fn letter_sym(letter: char) -> u32 {
    match letter {
        '\n' | '\r' => 0xFF0D,
        '\t' => 0xFF09,
        '\u{20}'..='\u{7E}' | '\u{A0}'..='\u{FF}' => letter as u32,
        _ => 0x0100_0000 | letter as u32,
    }
}

pub struct Linux {
    desk: Arc<dyn Desk>,
    pointer: Mutex<Pointer>,
}

impl Linux {
    pub fn new() -> Option<Self> {
        let desk: Arc<dyn Desk> = match gnome::Gnome::open() {
            Some(shell) => Arc::new(shell),
            None => Arc::new(x11::X11::open()?),
        };
        Some(Self { desk, pointer: Mutex::default() })
    }

    fn nudge(&self, times: usize) {
        for _ in 0..times {
            std::thread::sleep(Duration::from_millis(6));
            self.desk.cursor();
        }
    }

    fn target(window: Window) -> Target {
        Target { window, page: false, web: false }
    }
}

impl System for Linux {
    fn windows(&self) -> Vec<Window> {
        self.desk.windows()
    }
    fn front(&self) -> Window {
        self.desk.front()
    }
    fn title(&self, window: Window) -> String {
        self.desk.title(window)
    }
    fn exe(&self, window: Window) -> String {
        let class = self.desk.class(window);
        let short = class.rsplit('.').next().unwrap_or("");
        let program = self.program_path(window).and_then(|path| path.file_name().map(|name| name.to_string_lossy().into_owned())).unwrap_or_default();
        let named = [class.as_str(), program.as_str(), short].into_iter().find_map(known);
        named.map_or_else(|| exe_name(if short.is_empty() { &program } else { short }), String::from)
    }
    fn program_path(&self, window: Window) -> Option<PathBuf> {
        std::fs::read_link(format!("/proc/{}/exe", self.desk.pid(window))).ok()
    }
    fn pid(&self, window: Window) -> u32 {
        self.desk.pid(window)
    }
    fn role(&self, window: Window) -> Role {
        self.desk.role(window)
    }
    fn rect(&self, window: Window) -> Option<Rect> {
        self.desk.rect(window)
    }
    fn exists(&self, window: Window) -> bool {
        self.desk.exists(window)
    }
    fn alive(&self, window: Window) -> bool {
        self.desk.alive(window)
    }
    fn placement(&self, window: Window) -> Option<Placement> {
        self.desk.placement(window)
    }
    fn settle(&self, spot: &Placement) {
        self.desk.settle(spot);
    }
    fn reveal(&self, window: Window) {
        self.desk.reveal(window);
    }
    fn raise(&self, window: Window) {
        self.desk.raise(window);
    }
    fn close(&self, window: Window) {
        self.desk.close(window);
    }
    fn place(&self, window: Window, rect: Rect) {
        self.desk.place(window, rect);
    }
    fn move_maximized(&self, window: Window, start: &Monitor, end: &Monitor) {
        self.desk.move_maximized(window, start, end);
    }
    fn covers_screen(&self, window: Window) -> bool {
        self.desk.covers_screen(window)
    }
    fn popups(&self, window: Window) -> Vec<Window> {
        self.desk.popups(window)
    }
    fn taskbars(&self) -> Vec<Window> {
        self.desk.special(Role::Taskbar)
    }
    fn desktop(&self) -> Window {
        self.desk.special(Role::Desktop).first().copied().unwrap_or(0)
    }
    fn monitors(&self) -> Vec<Monitor> {
        self.desk.monitors()
    }
    fn at(&self, spot: Spot) -> (Target, Window) {
        let window = self.desk.under(spot);
        (Self::target(window), window)
    }
    fn beneath(&self, window: Window, _: Spot) -> Target {
        Self::target(window)
    }
    fn cursor(&self) -> Spot {
        self.desk.cursor()
    }
    fn idle(&self) -> f64 {
        self.desk.idle()
    }
    fn typing(&self) -> bool {
        self.desk.typing()
    }
    fn held(&self, key: u16) -> bool {
        self.desk.held(key)
    }
    fn prepare(&self) -> Option<&'static str> {
        std::thread::spawn(|| {
            if let Err(error) = crate::fetch::fetch(&super::ocr::folder(), &super::ocr::MODELS, &|_| {}) {
                eprintln!("The reading models couldn't be fetched: {error}");
            }
        });
        if !gnome::here() {
            return None;
        }
        if let Err(error) = gnome::install() {
            eprintln!("The GNOME extension couldn't be added: {error}");
        }
        (!self.desk.taps()).then_some("Sign out of your computer and back in once, so I can use your windows")
    }
    fn taps(&self) -> bool {
        self.desk.taps()
    }
    fn tapped(&self, keys: &[&str]) -> Option<String> {
        self.desk.tapped(keys)
    }
    fn mouse(&self, target: Target, what: Mouse, spot: Spot, _: &[&str]) {
        let mut pointer = self.pointer.lock().unwrap_or_else(|held| held.into_inner());
        if pointer.home.is_none() {
            pointer.home = Some(self.desk.cursor());
            let (window, above) = (target.window, self.desk.under(spot));
            if window != 0 && above != window && !self.desk.popups(window).contains(&above) {
                self.desk.raise(window);
                std::thread::sleep(Duration::from_millis(60));
            }
        }
        let number = |button: Button| match button {
            Button::Left => 1,
            Button::Middle => 2,
            Button::Right => 3,
        };
        let mut list = vec![Fake::Move(spot)];
        match what {
            Mouse::Move { held } => pointer.dragged |= held.is_some(),
            Mouse::Down { button, .. } => list.push(Fake::Button(number(button), true)),
            Mouse::Up { button } if pointer.dragged => list.push(Fake::Button(number(button), false)),
            Mouse::Up { button } => list = vec![Fake::Button(number(button), false)],
            Mouse::Wheel { notches } => {
                let button = if notches > 0.0 { 5 } else { 4 };
                list.extend((0..notches.abs().round().max(1.0) as usize).flat_map(|_| [Fake::Button(button, true), Fake::Button(button, false)]));
            }
        }
        self.desk.fake(&list);
        if matches!(what, Mouse::Down { .. }) {
            self.nudge(2);
        }
        if matches!(what, Mouse::Up { .. } | Mouse::Wheel { .. }) {
            self.nudge(if pointer.dragged { 13 } else { 4 });
            if let Some(home) = std::mem::take(&mut *pointer).home {
                self.desk.fake(&[Fake::Move(home)]);
            }
        }
    }
    fn keys(&self, keys: &[Key]) {
        self.desk.keys(keys);
    }
    fn hold_back(&self) -> Kept {
        Kept::new(|| {})
    }
    fn own_boxes(&self) -> Vec<Rect> {
        self.desk.own_boxes()
    }
    fn clipboard(&self) -> String {
        self.desk.clipboard()
    }
    fn set_clipboard(&self, text: &str) -> bool {
        self.desk.set_clipboard(text)
    }
    fn lend(&self, picture: &Frame) -> Res<Kept> {
        self.desk.lend(picture)
    }
    fn portrait(&self, window: Window) -> Option<Frame> {
        self.desk.portrait(window)
    }
    fn grab(&self, area: Rect) -> Option<Frame> {
        self.desk.grab(area)
    }
    fn read_words(&self, picture: &Frame) -> Vec<Line> {
        ocr::read_words(picture)
    }
    fn read(&self, window: Window) -> Vec<Raw> {
        tree::read(&self.desk, window)
    }
    fn hints(&self, window: Window) -> Vec<Raw> {
        tree::hints(&self.desk, window)
    }
    fn names(&self, window: Window, only_text: bool) -> Option<Vec<String>> {
        Some(tree::names(&self.desk, window, only_text))
    }
    fn bits(&self, window: Window) -> Vec<(String, Rect)> {
        tree::bits(&self.desk, window)
    }
    fn table(&self, window: Window) -> Vec<Cell> {
        tree::table(&self.desk, window)
    }
    fn chrome(&self, window: Window, kind: &'static str) -> Vec<Handle> {
        tree::chrome(&self.desk, window, kind)
    }
    fn focus(&self) -> Option<Handle> {
        tree::focus(&self.desk)
    }
    fn node_at(&self, spot: Spot) -> Option<Handle> {
        tree::node_at(&self.desk, self.desk.under(spot), spot)
    }
    fn apps(&self) -> Vec<(String, String)> {
        apps::apps()
    }
    fn open_app(&self, name: &str, id: &str, hand: &mut dyn Hand) -> Res<bool> {
        Ok(!hand.busy() && (!id.is_empty() && self.desk.launch(id) || apps::launch(name, id)))
    }
    fn default_browser(&self) -> String {
        apps::default_browser()
    }
    fn browser_named(&self, name: &str) -> Option<String> {
        apps::browser_named(name)
    }
    fn open_file(&self, path: &Path) -> Res<()> {
        apps::open_file(path)
    }
    fn selected_files(&self, window: Window) -> Vec<PathBuf> {
        let chosen: Vec<String> = tree::hints(&self.desk, window).into_iter().filter(|one| one.selected).map(|one| one.name).collect();
        apps::selected_files(&self.title(window), &chosen)
    }
    fn recycle(&self, paths: &[PathBuf]) -> Res<()> {
        apps::recycle(paths)
    }
    fn left_down(&self) -> bool {
        self.desk.left_down()
    }
    fn printer(&self) -> Option<String> {
        unix::printer()
    }
    fn print_file(&self, path: &Path, copies: usize) -> Res<()> {
        unix::print_file(path, copies)
    }
    fn scan_page(&self) -> Res<Frame> {
        unix::scan_page()
    }
    fn sessions(&self) -> Vec<Session> {
        apps::sessions()
    }
    fn steer(&self, chosen: &Session, on: bool) -> bool {
        apps::steer(chosen, on)
    }
    fn muted(&self) -> bool {
        apps::muted()
    }
    fn mute(&self, on: bool) {
        apps::mute(on);
    }
    fn volume(&self) -> Option<u32> {
        apps::volume()
    }
    fn set_volume(&self, percent: u32) -> bool {
        apps::set_volume(percent)
    }
    fn microphone_shared(&self) -> bool {
        apps::microphone_shared()
    }
}
