use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use windows::Win32::Foundation::{HANDLE, HGLOBAL, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use super::win;
use crate::fault::{Res, wrong};
use crate::frame::Frame;
use crate::marks::Spot;
use crate::os::{Button, Kept, Key, Mouse, Window};

use crate::tables::pc::{EXTENDED, HOLDS, WATCHED};

const TEXT: u32 = 13;
const PICTURE: u32 = 8;

fn stroke(code: u16, scan: u16, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(code), wScan: scan, dwFlags: KEYBD_EVENT_FLAGS(flags), time: 0, dwExtraInfo: 0 } } }
}

fn send(strokes: &[INPUT]) {
    if !strokes.is_empty() {
        unsafe { SendInput(strokes, size_of::<INPUT>() as i32) };
    }
}

fn nudge(by: Spot, flags: MOUSE_EVENT_FLAGS) -> bool {
    send(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: by.0, dy: by.1, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }]);
    true
}

pub fn shove(by: Spot) -> bool {
    nudge(by, MOUSEEVENTF_MOVE)
}

pub fn warp(to: Spot) {
    let _ = unsafe { SetCursorPos(to.0, to.1) };
}

pub fn button(button: Button, down: bool) -> bool {
    nudge((0, 0), match (button, down) {
        (Button::Right, true) => MOUSEEVENTF_RIGHTDOWN,
        (Button::Right, false) => MOUSEEVENTF_RIGHTUP,
        (Button::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
        (Button::Middle, false) => MOUSEEVENTF_MIDDLEUP,
        (_, true) => MOUSEEVENTF_LEFTDOWN,
        (_, false) => MOUSEEVENTF_LEFTUP,
    })
}

pub fn keys(keys: &[Key]) {
    let scan = |code: u16| unsafe { MapVirtualKeyW(code.into(), MAPVK_VK_TO_VSC) } as u16;
    let wide = |code: u16| u32::from(EXTENDED.contains(&(code as i64)));
    let mut strokes = Vec::with_capacity(keys.len() * 2);
    for key in keys {
        match key {
            Key::Down(code) => strokes.push(stroke(*code, scan(*code), wide(*code))),
            Key::Up(code) => strokes.push(stroke(*code, scan(*code), 2 | wide(*code))),
            Key::Letter(letter) => {
                for unit in letter.encode_utf16(&mut [0; 2]) {
                    strokes.extend([stroke(0, *unit, 4), stroke(0, *unit, 6)]);
                }
            }
        }
    }
    send(&strokes);
}

pub fn raise(window: Window) {
    let held = win::hwnd(window);
    if unsafe { IsIconic(held) }.as_bool() {
        win::show(window, SW_RESTORE);
    }
    send(&[stroke(0x87, 0, 0), stroke(0x87, 0, 2)]);
    unsafe {
        if SetForegroundWindow(held).as_bool() {
            return;
        }
        let front = GetForegroundWindow();
        if IsHungAppWindow(front).as_bool() {
            return;
        }
        let (mine, theirs) = (GetCurrentThreadId(), GetWindowThreadProcessId(front, None));
        let joined = AttachThreadInput(mine, theirs, true).as_bool();
        let _ = BringWindowToTop(held);
        let _ = SetForegroundWindow(held);
        if joined {
            let _ = AttachThreadInput(mine, theirs, false);
        }
    }
}

pub fn pressed(code: i64) -> bool {
    unsafe { GetAsyncKeyState(code as i32) as u16 & 0x8000 != 0 }
}

pub fn typing() -> bool {
    WATCHED.iter().any(|code| pressed(*code))
}

pub fn idle() -> f64 {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        let _ = GetLastInputInfo(&mut last);
        GetTickCount().wrapping_sub(last.dwTime) as f64 / 1000.0
    }
}

pub fn mouse(window: Window, what: Mouse, spot: Spot, holding: &[&str]) {
    let flags: usize = HOLDS.iter().filter(|one| holding.contains(&one.0)).map(|one| one.1[1] as usize).sum();
    let codes = |button: Button| match button {
        Button::Left => (0x201, 0x202, 1),
        Button::Right => (0x204, 0x205, 2),
        Button::Middle => (0x207, 0x208, 16),
    };
    let mut place = win::point(spot);
    let (message, wparam) = match what {
        Mouse::Move { held } => (0x200, held.map_or(0, |button| codes(button).2) | flags),
        Mouse::Down { button, again } => (codes(button).0 + if again { 2 } else { 0 }, codes(button).2 | flags),
        Mouse::Up { button } => (codes(button).1, flags),
        Mouse::Wheel { notches } => (0x20A, ((notches * -120.0) as i32 as u32 as usize & 0xFFFF) << 16 | flags),
    };
    unsafe {
        if message != 0x20A {
            let _ = ScreenToClient(win::hwnd(window), &mut place);
        }
        let _ = PostMessageW(Some(win::hwnd(window)), message, WPARAM(wparam), LPARAM(((place.y & 0xFFFF) << 16 | place.x & 0xFFFF) as isize));
    }
}

type Missed = (u16, u16, u32);

thread_local! {
    static MISSED: RefCell<Vec<Missed>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == 0 {
        let key = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if key.flags.0 & 0x10 == 0 {
            MISSED.with_borrow_mut(|missed| missed.push((key.vkCode as u16, key.scanCode as u16, key.flags.0)));
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

pub fn hold_back() -> Kept {
    let over = Arc::new(AtomicBool::new(false));
    let (ready, started) = mpsc::channel();
    let ending = over.clone();
    let watcher = std::thread::spawn(move || unsafe {
        let own = GetModuleHandleW(None).ok().map(Into::into);
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), own, 0);
        let _ = ready.send(());
        let mut message = MSG::default();
        while !ending.load(Ordering::Relaxed) {
            MsgWaitForMultipleObjects(None, false, 5, QS_ALLINPUT);
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {}
        }
        if let Ok(hook) = hook {
            let _ = UnhookWindowsHookEx(hook);
        }
        MISSED.with_borrow_mut(std::mem::take)
    });
    let _ = started.recv_timeout(Duration::from_millis(500));
    Kept::new(move || {
        over.store(true, Ordering::Relaxed);
        let missed = watcher.join().unwrap_or_default();
        send(&missed.iter().map(|(code, scan, flags)| stroke(*code, *scan, flags & 1 | if flags & 0x80 != 0 { 2 } else { 0 })).collect::<Vec<_>>());
    })
}

struct Clip;

impl Clip {
    fn open() -> Option<Self> {
        for attempt in 0..20 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(20));
            }
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Some(Self);
            }
        }
        None
    }

    fn get(&self, format: u32) -> Option<Vec<u8>> {
        unsafe {
            let held = HGLOBAL(GetClipboardData(format).ok()?.0);
            let (from, long) = (GlobalLock(held) as *const u8, GlobalSize(held));
            if from.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(from, long).to_vec();
            let _ = GlobalUnlock(held);
            Some(bytes)
        }
    }

    fn put(&self, format: u32, bytes: &[u8]) -> bool {
        unsafe {
            let Ok(held) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else { return false };
            let to = GlobalLock(held) as *mut u8;
            if to.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
            let _ = GlobalUnlock(held);
            SetClipboardData(format, Some(HANDLE(held.0))).is_ok()
        }
    }

    fn all(&self) -> Vec<(u32, Vec<u8>)> {
        let formats = std::iter::successors(Some(unsafe { EnumClipboardFormats(0) }), |last| Some(unsafe { EnumClipboardFormats(*last) })).take_while(|format| *format != 0);
        formats.filter(|format| ![2, 3, 9, 14].contains(format) && !(0x80..0x400).contains(format)).filter_map(|format| Some((format, self.get(format)?))).collect()
    }
}

impl Drop for Clip {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

pub fn clipboard() -> String {
    let Some(bytes) = Clip::open().and_then(|clip| clip.get(TEXT)) else { return String::new() };
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes([pair[0], pair[1]])).take_while(|unit| *unit != 0).collect();
    String::from_utf16_lossy(&units)
}

pub fn set_clipboard(text: &str) -> bool {
    let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    Clip::open().is_some_and(|clip| unsafe { EmptyClipboard() }.is_ok() && clip.put(TEXT, &bytes))
}

pub fn bitmap(picture: &Frame) -> Vec<u8> {
    let row = (picture.wide * 3).next_multiple_of(4);
    let mut bytes = Vec::with_capacity(40 + row * picture.tall);
    for number in [40, picture.wide as u32, picture.tall as u32, 1 | 24 << 16, 0, (row * picture.tall) as u32, 0, 0, 0, 0] {
        bytes.extend(number.to_le_bytes());
    }
    for line in picture.bgra.chunks_exact(picture.wide * 4).rev() {
        let start = bytes.len();
        line.as_chunks::<4>().0.iter().for_each(|pixel| bytes.extend_from_slice(&pixel[..3]));
        bytes.resize(start + row, 0);
    }
    bytes
}

pub fn lend(picture: &Frame) -> Res<Kept> {
    let Some(clip) = Clip::open() else { return wrong("Another app is using the clipboard") };
    let before = clip.all();
    let _ = unsafe { EmptyClipboard() };
    if !clip.put(PICTURE, &bitmap(picture)) {
        return wrong("The picture couldn't be copied");
    }
    clip.put(unsafe { RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")) }, &[0; 4]);
    drop(clip);
    let ours = unsafe { GetClipboardSequenceNumber() };
    Ok(Kept::new(move || {
        let Some(clip) = Clip::open() else { return };
        if unsafe { GetClipboardSequenceNumber() } == ours {
            let _ = unsafe { EmptyClipboard() };
            before.iter().for_each(|(format, bytes)| {
                clip.put(*format, bytes);
            });
        }
    }))
}

pub fn paste_over(window: Window) -> bool {
    [0xE12A, 0xE125].iter().all(|command| unsafe { SendMessageTimeoutW(win::hwnd(window), WM_COMMAND, WPARAM(*command), LPARAM(0), SMTO_ABORTIFHUNG, 4000, None) }.0 != 0)
}
