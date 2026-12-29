mod hands;
mod look;
mod office;
mod tree;
mod win;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::HWND;
use ::windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use ::windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, SW_SHOWNOACTIVATE, SW_SHOWNORMAL};
use ::windows::core::{PCWSTR, w};

use super::*;
use crate::marks::middle_of;
use crate::pc::{installed, letters, tap_search_result};
use crate::re::{Re, escape};

pub use office::{lock_folder, run_entry, set_run_entry};

pub fn ask_the_old_one(quit: bool) -> bool {
    use ::windows::Win32::Foundation::CloseHandle;
    use ::windows::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    unsafe {
        let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, w!("ZephyrQuit")) else { return false };
        if quit {
            let _ = SetEvent(event);
        }
        let _ = CloseHandle(event);
    }
    true
}

pub struct Windows;

impl Default for Windows {
    fn default() -> Self {
        Self::new()
    }
}

impl Windows {
    pub fn new() -> Self {
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        Self
    }

    fn search_button(&self) -> Option<Window> {
        let tray = *win::taskbars().first()?;
        let inner = |parent: Window, class: PCWSTR| unsafe { FindWindowExW(Some(win::hwnd(parent)), None, class, None) }.ok().filter(|found: &HWND| !found.is_invalid()).map(win::id);
        let button = inner(inner(tray, w!("TrayDummySearchControl"))?, w!("Button"))?;
        (win::exe(tray) == "explorer.exe").then_some(button)
    }

    fn searching(&self) -> Option<Window> {
        Some(win::front()).filter(|now| *now != 0 && self.is_search(&win::exe(*now)))
    }

    fn pick_result(&self, name: &str, hand: &mut dyn Hand, search: &mut Option<Window>) -> Res<bool> {
        let until = Instant::now() + Duration::from_millis(800);
        let field = loop {
            if Instant::now() > until {
                return Ok(false);
            }
            hand.rest(0.015)?;
            *search = self.searching().or(*search);
            if let Some(now) = self.searching().filter(|now| tree::typing_in(*now, "SearchTextBox")) {
                break now;
            }
        };
        if hand.busy() || win::front() != field {
            return Ok(false);
        }
        hand.typed_keys();
        self.keys(&letters(name));
        let (until, shape) = (Instant::now() + Duration::from_millis(850), installed(name));
        while Instant::now() < until && win::front() == field && !hand.busy() {
            hand.rest(0.035)?;
            if let Some(item) = tree::search_result(field, name, |label| shape.starts(label)) {
                let done = tap_search_result(hand, &item, || item.name().is_some())?;
                if done {
                    *search = None;
                }
                return Ok(done);
            }
        }
        Ok(false)
    }
}

impl System for Windows {
    fn windows(&self) -> Vec<Window> {
        win::listed()
    }
    fn front(&self) -> Window {
        win::front()
    }
    fn title(&self, window: Window) -> String {
        win::title(window)
    }
    fn exe(&self, window: Window) -> String {
        win::exe(window)
    }
    fn program_path(&self, window: Window) -> Option<PathBuf> {
        win::path(window)
    }
    fn pid(&self, window: Window) -> u32 {
        win::pid(window)
    }
    fn role(&self, window: Window) -> Role {
        win::role(window)
    }
    fn rect(&self, window: Window) -> Option<Rect> {
        win::rect(window)
    }
    fn exists(&self, window: Window) -> bool {
        win::exists(window)
    }
    fn alive(&self, window: Window) -> bool {
        win::alive(window)
    }
    fn small_tool(&self, window: Window) -> bool {
        win::style(window) & 0x80 != 0
    }
    fn placement(&self, window: Window) -> Option<Placement> {
        win::placement(window)
    }
    fn settle(&self, spot: &Placement) {
        win::settle(spot);
    }
    fn reveal(&self, window: Window) {
        win::show(window, SW_SHOWNOACTIVATE);
    }
    fn raise(&self, window: Window) {
        hands::raise(window);
    }
    fn close(&self, window: Window) {
        win::close(window);
    }
    fn margin(&self, window: Window) -> Rect {
        win::margin(window)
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
        win::taskbars()
    }
    fn desktop(&self) -> Window {
        win::desktop()
    }
    fn monitors(&self) -> Vec<Monitor> {
        win::monitors()
    }
    fn at(&self, spot: Spot) -> (Target, Window) {
        let (found, top) = win::under(spot);
        let page = win::page_at(top, spot);
        let window = if page != 0 { page } else { found };
        (Target { window, page: page != 0, web: win::class(window).starts_with("Chrome_") }, top)
    }
    fn beneath(&self, window: Window, spot: Spot) -> Target {
        let page = win::page_at(window, spot);
        let found = if page != 0 { page } else { win::beneath(window, spot) };
        Target { window: found, page: page != 0, web: win::class(found).starts_with("Chrome_") }
    }
    fn cursor(&self) -> Spot {
        win::cursor()
    }
    fn idle(&self) -> f64 {
        hands::idle()
    }
    fn typing(&self) -> bool {
        hands::typing()
    }
    fn mouse(&self, target: Target, what: Mouse, spot: Spot, holding: &[&str]) {
        hands::mouse(target.window, what, spot, holding);
    }
    fn keys(&self, keys: &[Key]) {
        hands::keys(keys);
    }
    fn held(&self, key: u16) -> bool {
        hands::pressed(key as i64)
    }
    fn shove(&self, by: Spot) -> bool {
        hands::shove(by)
    }
    fn button(&self, button: Button, down: bool) -> bool {
        hands::button(button, down)
    }
    fn warp(&self, to: Spot) {
        hands::warp(to);
    }
    fn hold_back(&self) -> Kept {
        hands::hold_back()
    }
    fn own_boxes(&self) -> Vec<Rect> {
        look::own_boxes()
    }
    fn clipboard(&self) -> String {
        hands::clipboard()
    }
    fn set_clipboard(&self, text: &str) -> bool {
        hands::set_clipboard(text)
    }
    fn lend(&self, picture: &Frame) -> Res<Kept> {
        hands::lend(picture)
    }
    fn paste_over(&self, window: Window) -> bool {
        hands::paste_over(window)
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
        tree::read(window)
    }
    fn hints(&self, window: Window) -> Vec<Raw> {
        tree::hints(window)
    }
    fn names(&self, window: Window, only_text: bool) -> Option<Vec<String>> {
        tree::names(window, only_text)
    }
    fn bits(&self, window: Window) -> Vec<(String, Rect)> {
        tree::bits(window)
    }
    fn table(&self, window: Window) -> Vec<Cell> {
        tree::table(window)
    }
    fn chrome(&self, window: Window, kind: &'static str) -> Vec<Handle> {
        tree::chrome(window, kind)
    }
    fn focus(&self) -> Option<Handle> {
        tree::focus()
    }
    fn node_at(&self, spot: Spot) -> Option<Handle> {
        tree::node_at(spot)
    }
    fn taskbar_button(&self, name: &str) -> Option<Handle> {
        let shape = Re::of(format!(r"{}(?: \([^)]+\))? - 1 running window", escape(name)), "i");
        let mut found = tree::buttons_named(*win::taskbars().first()?, |label| shape.is(label));
        if found.len() == 1 { found.pop() } else { None }
    }
    fn apps(&self) -> Vec<(String, String)> {
        office::apps()
    }
    fn open_app(&self, name: &str, _: &str, hand: &mut dyn Hand) -> Res<bool> {
        let before = win::front();
        if hand.busy() || before == 0 || name.chars().count() > 80 || name.chars().any(char::is_control) || self.is_search(&win::exe(before)) {
            return Ok(false);
        }
        let Some(button) = self.search_button() else { return Ok(false) };
        let point = middle_of(win::rect(button).unwrap_or_default());
        let clear = || win::under(point).0 == button;
        if !clear() {
            return Ok(false);
        }
        hand.point_at(point)?;
        if win::front() != before || hand.busy() || !clear() {
            return Ok(false);
        }
        hand.tap(point);
        if !tree::invoke_window(button) {
            return Ok(false);
        }
        let mut search = None;
        let result = self.pick_result(name, hand, &mut search);
        if search.is_some_and(|search| !hand.busy() && win::front() == search) {
            hand.typed_keys();
            self.keys(&[Key::Down(27), Key::Up(27)]);
        }
        result
    }
    fn is_search(&self, exe: &str) -> bool {
        matches!(exe, "searchapp.exe" | "searchhost.exe" | "searchui.exe")
    }
    fn default_browser(&self) -> String {
        office::default_browser()
    }
    fn browser_named(&self, name: &str) -> Option<String> {
        office::browser_named(name)
    }
    fn open_file(&self, path: &Path) -> Res<()> {
        office::start("open", path, SW_SHOWNORMAL)
    }
    fn selected_files(&self, window: Window) -> Vec<PathBuf> {
        office::selected_files(window)
    }
    fn recycle(&self, paths: &[PathBuf]) -> Res<()> {
        office::recycle(paths)
    }
    fn left_down(&self) -> bool {
        look::left_down()
    }
    fn printer(&self) -> Option<String> {
        look::printer()
    }
    fn print_file(&self, path: &Path, copies: usize) -> Res<()> {
        look::print_file(path, copies)
    }
    fn scan_page(&self) -> Res<Frame> {
        office::scan_page()
    }
    fn scripted(&self, id: &str) -> bool {
        office::scripted(id)
    }
    fn script(&self, id: &str, code: &str) -> Res<(String, Option<Undo>)> {
        office::script(id, code)
    }
    fn sessions(&self) -> Vec<Session> {
        office::sessions()
    }
    fn steer(&self, chosen: &Session, on: bool) -> bool {
        office::steer(chosen, on)
    }
    fn muted(&self) -> bool {
        office::muted()
    }
    fn mute(&self, on: bool) {
        office::mute(on);
    }
    fn volume(&self) -> Option<u32> {
        office::loudness()
    }
    fn set_volume(&self, percent: u32) -> bool {
        office::set_loudness(percent)
    }
    fn microphone_shared(&self) -> bool {
        office::microphone_shared()
    }
}
