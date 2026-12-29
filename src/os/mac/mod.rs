mod ax;
mod hands;
mod look;
mod win;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use objc2_app_kit::NSWorkspace;
use objc2_application_services::{AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSString, NSURL};

use super::known::exe_name;
use super::unix::said;
use super::*;
use crate::fault::Fault;
use crate::safe;
use crate::store::home;

const PLAYERS: [&str; 2] = ["Spotify", "Music"];

pub struct Mac;

impl Mac {
    pub fn new() -> Self {
        Self
    }

    pub fn allowed(ask: bool) -> (bool, bool) {
        let options = CFDictionary::from_slices(&[unsafe { kAXTrustedCheckOptionPrompt }], &[CFBoolean::new(ask)]);
        let options = unsafe { &*(&*options as *const CFDictionary<_, _>).cast::<CFDictionary>() };
        let hands = unsafe { AXIsProcessTrustedWithOptions(Some(options)) };
        (hands, CGPreflightScreenCaptureAccess() || ask && CGRequestScreenCaptureAccess())
    }
}

fn script(lines: &[&str], given: &[&str]) -> Option<String> {
    let mut all: Vec<&str> = lines.iter().flat_map(|line| ["-e", line]).collect();
    all.extend(given);
    said("osascript", &all)
}

fn bundles() -> Vec<PathBuf> {
    let mut found = vec![PathBuf::from("/System/Library/CoreServices/Finder.app")];
    let mut folders: Vec<PathBuf> = ["/Applications", "/System/Applications"].iter().map(PathBuf::from).chain([home().join("Applications")]).collect();
    let mut deeper = Vec::new();
    for depth in 0..2 {
        for one in folders.iter().filter_map(|folder| std::fs::read_dir(folder).ok()).flatten().flatten().map(|one| one.path()) {
            if one.extension().is_some_and(|end| end == "app") {
                found.push(one);
            } else if depth == 0 && one.is_dir() {
                deeper.push(one);
            }
        }
        folders = std::mem::take(&mut deeper);
    }
    found
}

fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

fn creative(id: &str) -> Option<(&'static str, &'static str)> {
    let low = id.to_lowercase();
    if low.starts_with("photoshop") {
        Some(("Adobe Photoshop", "com.adobe.Photoshop"))
    } else if low.starts_with("illustrator") {
        Some(("Adobe Illustrator", "com.adobe.illustrator"))
    } else {
        None
    }
}

impl System for Mac {
    fn prepare(&self) -> Option<&'static str> {
        (Mac::allowed(true) != (true, true)).then_some("Turn on Zephyr under Accessibility and Screen Recording in System Settings, Privacy and Security, then open me again")
    }
    fn windows(&self) -> Vec<Window> {
        win::windows()
    }
    fn front(&self) -> Window {
        win::front()
    }
    fn title(&self, window: Window) -> String {
        win::title(window)
    }
    fn exe(&self, window: Window) -> String {
        win::about(window).map_or(String::new(), |one| win::exe_of(one.pid))
    }
    fn program_path(&self, window: Window) -> Option<PathBuf> {
        win::path_of(win::about(window)?.pid)
    }
    fn pid(&self, window: Window) -> u32 {
        win::about(window).map_or(0, |one| one.pid)
    }
    fn role(&self, window: Window) -> Role {
        win::role(window)
    }
    fn rect(&self, window: Window) -> Option<Rect> {
        win::about(window).map(|one| one.rect)
    }
    fn exists(&self, window: Window) -> bool {
        win::about(window).is_some()
    }
    fn alive(&self, window: Window) -> bool {
        win::about(window).is_some_and(|one| one.shown || ax::window(window).is_some_and(|held| held.is("AXMinimized")))
    }
    fn placement(&self, window: Window) -> Option<Placement> {
        win::placement(window)
    }
    fn settle(&self, spot: &Placement) {
        win::settle(spot);
    }
    fn reveal(&self, window: Window) {
        if let Some(held) = ax::window(window) {
            held.set("AXMinimized", CFBoolean::new(false));
        }
    }
    fn raise(&self, window: Window) {
        win::raise(window);
    }
    fn close(&self, window: Window) {
        win::close(window);
    }
    fn place(&self, window: Window, rect: Rect) {
        win::place(window, rect);
    }
    fn move_maximized(&self, window: Window, start: &Monitor, end: &Monitor) {
        win::move_maximized(window, start, end);
    }
    fn covers_screen(&self, window: Window) -> bool {
        win::covers(window)
    }
    fn popups(&self, window: Window) -> Vec<Window> {
        win::popups(window)
    }
    fn taskbars(&self) -> Vec<Window> {
        win::special(Role::Taskbar)
    }
    fn desktop(&self) -> Window {
        win::special(Role::Desktop).first().copied().unwrap_or(0)
    }
    fn monitors(&self) -> Vec<Monitor> {
        win::monitors()
    }
    fn at(&self, spot: Spot) -> (Target, Window) {
        let window = win::under(spot);
        (Target { window, page: false, web: false }, window)
    }
    fn beneath(&self, window: Window, _: Spot) -> Target {
        Target { window, page: false, web: false }
    }
    fn cursor(&self) -> Spot {
        hands::cursor()
    }
    fn idle(&self) -> f64 {
        hands::idle()
    }
    fn typing(&self) -> bool {
        hands::typing()
    }
    fn held(&self, key: u16) -> bool {
        hands::held(key)
    }
    fn mouse(&self, target: Target, what: Mouse, spot: Spot, _: &[&str]) {
        hands::mouse(target.window, what, spot);
    }
    fn keys(&self, keys: &[Key]) {
        hands::keys(keys);
    }
    fn hold_back(&self) -> Kept {
        Kept::new(|| {})
    }
    fn own_boxes(&self) -> Vec<Rect> {
        Vec::new()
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
    fn portrait(&self, window: Window) -> Option<Frame> {
        look::portrait(window)
    }
    fn grab(&self, area: Rect) -> Option<Frame> {
        look::grab(area)
    }
    fn read_words(&self, picture: &Frame) -> Vec<Line> {
        look::read_words(picture)
    }
    fn read(&self, window: Window) -> Vec<Raw> {
        ax::read(window)
    }
    fn hints(&self, window: Window) -> Vec<Raw> {
        ax::hints(window)
    }
    fn names(&self, window: Window, only_text: bool) -> Option<Vec<String>> {
        Some(ax::names(window, only_text))
    }
    fn bits(&self, window: Window) -> Vec<(String, Rect)> {
        ax::bits(window)
    }
    fn table(&self, window: Window) -> Vec<Cell> {
        ax::table(window)
    }
    fn chrome(&self, window: Window, kind: &'static str) -> Vec<Handle> {
        ax::chrome(window, kind)
    }
    fn focus(&self) -> Option<Handle> {
        ax::focus()
    }
    fn node_at(&self, spot: Spot) -> Option<Handle> {
        ax::node_at(win::under(spot), spot)
    }
    fn apps(&self) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = bundles().iter().map(|path| (stem(path), path.to_string_lossy().into_owned())).collect();
        found.sort_by_key(|one| one.0.to_lowercase());
        found.dedup_by(|one, other| one.0 == other.0);
        found
    }
    fn open_app(&self, name: &str, id: &str, hand: &mut dyn Hand) -> Res<bool> {
        Ok(!hand.busy() && if id.is_empty() { said("open", &["-a", name]) } else { said("open", &[id]) }.is_some())
    }
    fn default_browser(&self) -> String {
        let page = NSURL::URLWithString(&NSString::from_str("https://example.com"));
        let app = page.and_then(|page| NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&page)).and_then(|app| app.path());
        app.map_or_else(|| "safari.exe".into(), |path| exe_name(&stem(Path::new(&path.to_string()))))
    }
    fn browser_named(&self, name: &str) -> Option<String> {
        let wanted = name.trim().to_lowercase();
        let known = |exe: &String| crate::tables::pc::BROWSERS.contains(&exe.as_str()) || exe == "safari.exe";
        bundles().iter().map(|path| stem(path)).filter(|name| !wanted.is_empty() && name.to_lowercase().contains(&wanted)).map(|name| exe_name(&name)).find(known)
    }
    fn open_file(&self, path: &Path) -> Res<()> {
        let held = path.to_string_lossy();
        said("open", &["--", &held]).map(drop).ok_or_else(|| Fault::Wrong(format!("The Mac couldn't open {}", path.file_name().unwrap_or(path.as_os_str()).to_string_lossy())))
    }
    fn selected_files(&self, window: Window) -> Vec<PathBuf> {
        if self.exe(window) != "explorer.exe" {
            return Vec::new();
        }
        let lines = ["set told to \"\"", "tell application \"Finder\" to set chosen to selection as alias list", "repeat with one in chosen", "set told to told & POSIX path of one & linefeed", "end repeat", "told"];
        script(&lines, &[]).unwrap_or_default().lines().map(PathBuf::from).filter(|path| path.is_file()).collect()
    }
    fn recycle(&self, paths: &[PathBuf]) -> Res<()> {
        let checked: Vec<PathBuf> = paths.iter().map(|path| safe::check(path)).collect::<Res<_>>()?;
        trash::delete_all(&checked).map_err(|_| Fault::Wrong("That couldn't be moved to the Trash".into()))
    }
    fn left_down(&self) -> bool {
        hands::left_down()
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
    fn scripted(&self, id: &str) -> bool {
        creative(id).is_some_and(|(name, _)| win::every().iter().any(|one| one.owner.starts_with(name)))
    }
    fn script(&self, id: &str, code: &str) -> Res<(String, Option<Undo>)> {
        let Some((_, bundle)) = creative(id) else { return wrong("Scripting that app isn't available on a Mac") };
        let line = format!("tell application id \"{bundle}\" to do javascript (item 1 of argv)");
        match script(&["on run argv", &line, "end run"], &[code]) {
            Some(told) => Ok((told, None)),
            None => wrong("That app refused the script"),
        }
    }
    fn sessions(&self) -> Vec<Session> {
        let running: Vec<String> = win::every().into_iter().map(|one| one.owner).collect();
        let ask = |app: &str| script(&[&format!("tell application \"{app}\" to (player state as text) & tab & (name of current track)")], &[]);
        let told = PLAYERS.iter().enumerate().filter(|(_, app)| running.iter().any(|name| name == *app)).filter_map(|(place, app)| {
            let held = ask(app)?;
            let (state, title) = held.split_once('\t').unwrap_or((&held, ""));
            Some(Session { place, app: exe_name(app), title: title.into(), playing: state == "playing", current: state == "playing" })
        });
        told.collect()
    }
    fn steer(&self, chosen: &Session, on: bool) -> bool {
        PLAYERS.get(chosen.place).is_some_and(|app| script(&[&format!("tell application \"{app}\" to {}", if on { "play" } else { "pause" })], &[]).is_some())
    }
    fn muted(&self) -> bool {
        script(&["output muted of (get volume settings)"], &[]).is_some_and(|told| told == "true")
    }
    fn mute(&self, on: bool) {
        script(&[&format!("set volume output muted {on}")], &[]);
    }
    fn volume(&self) -> Option<u32> {
        script(&["output volume of (get volume settings)"], &[])?.trim().parse().ok()
    }
    fn set_volume(&self, percent: u32) -> bool {
        script(&[&format!("set volume output volume {percent}")], &[]).is_some()
    }
    fn microphone_shared(&self) -> bool {
        super::mac_sound::others_listen()
    }
}
