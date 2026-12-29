use std::sync::Mutex;
use std::time::Duration;

use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::*;

use super::win;
use crate::marks::Spot;
use crate::os::mac_keys::{Chords, Stroke, code_of};
use crate::os::{Button, Key, Mouse, Window};

#[derive(Default)]
struct Hands {
    chords: Chords,
    home: Option<Spot>,
    dragged: bool,
}

static HANDS: Mutex<Option<Hands>> = Mutex::new(None);
const REAL: CGEventSourceStateID = CGEventSourceStateID::HIDSystemState;

fn with<T>(work: impl FnOnce(&mut Hands) -> T) -> T {
    work(HANDS.lock().unwrap_or_else(|held| held.into_inner()).get_or_insert_default())
}

fn post(event: &CGEvent, flags: u64) {
    CGEvent::set_flags(Some(event), CGEventFlags(flags));
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event));
}

fn private() -> Option<CFRetained<CGEventSource>> {
    CGEventSource::new(CGEventSourceStateID::Private)
}

pub fn keys(keys: &[Key]) {
    let terminal = crate::tables::pc::TERMINALS.contains(&win::exe_of(win::front_pid()).as_str());
    let source = private();
    for stroke in with(|hands| hands.chords.play(keys, terminal)) {
        match stroke {
            Stroke::Press { code, down, flags } => {
                if let Some(event) = CGEvent::new_keyboard_event(source.as_deref(), code, down) {
                    post(&event, flags);
                }
            }
            Stroke::Write(letter) => {
                let mut held = [0u16; 2];
                let units = letter.encode_utf16(&mut held);
                for down in [true, false] {
                    if let Some(event) = CGEvent::new_keyboard_event(source.as_deref(), 0, down) {
                        unsafe { CGEvent::keyboard_set_unicode_string(Some(&event), units.len() as _, units.as_ptr()) };
                        post(&event, 0);
                    }
                }
                std::thread::sleep(Duration::from_micros(800));
            }
        }
    }
}

pub fn cursor() -> Spot {
    let held = CGEvent::new(None);
    let at = CGEvent::location(held.as_deref());
    (at.x.round() as i32, at.y.round() as i32)
}

pub fn idle() -> f64 {
    CGEventSource::seconds_since_last_event_type(REAL, CGEventType(u32::MAX))
}

pub fn left_down() -> bool {
    CGEventSource::button_state(REAL, CGMouseButton::Left)
}

pub fn typing() -> bool {
    left_down() || (0..128).any(|code| CGEventSource::key_state(REAL, code))
}

pub fn held(key: u16) -> bool {
    code_of(key).is_some_and(|code| CGEventSource::key_state(REAL, code))
}

fn point(spot: Spot) -> CGPoint {
    CGPoint::new(spot.0 as f64, spot.1 as f64)
}

pub fn mouse(window: Window, what: Mouse, spot: Spot) {
    with(|hands| {
        if hands.home.is_none() {
            hands.home = Some(cursor());
            let above = win::under(spot);
            if window != 0 && above != window && !win::popups(window).contains(&above) {
                win::raise(window);
                std::thread::sleep(Duration::from_millis(80));
            }
        }
        let (source, flags) = (private(), hands.chords.flags());
        let kinds = |button: Button| match button {
            Button::Left => (CGMouseButton::Left, CGEventType::LeftMouseDown, CGEventType::LeftMouseUp, CGEventType::LeftMouseDragged),
            Button::Right => (CGMouseButton::Right, CGEventType::RightMouseDown, CGEventType::RightMouseUp, CGEventType::RightMouseDragged),
            Button::Middle => (CGMouseButton::Center, CGEventType::OtherMouseDown, CGEventType::OtherMouseUp, CGEventType::OtherMouseDragged),
        };
        static CLICKS: Mutex<i64> = Mutex::new(1);
        let mut clicks = CLICKS.lock().unwrap_or_else(|held| held.into_inner());
        let send = |kind: CGEventType, button: CGMouseButton, clicks: i64| {
            if let Some(event) = CGEvent::new_mouse_event(source.as_deref(), kind, point(spot), button) {
                CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventClickState, clicks);
                post(&event, flags);
            }
        };
        match what {
            Mouse::Move { held: None } => {
                *clicks = 0;
                send(CGEventType::MouseMoved, CGMouseButton::Left, 0);
            }
            Mouse::Move { held: Some(button) } => {
                hands.dragged = true;
                send(kinds(button).3, kinds(button).0, 1);
            }
            Mouse::Down { button, .. } => {
                *clicks += 1;
                send(kinds(button).1, kinds(button).0, *clicks);
            }
            Mouse::Up { button } => send(kinds(button).2, kinds(button).0, *clicks),
            Mouse::Wheel { notches } => {
                send(CGEventType::MouseMoved, CGMouseButton::Left, 0);
                let mut left = (-notches * 40.0).round() as i32;
                while left != 0 {
                    let part = left.clamp(-60, 60);
                    if let Some(event) = CGEvent::new_scroll_wheel_event2(source.as_deref(), CGScrollEventUnit::Pixel, 1, part, 0, 0) {
                        post(&event, flags);
                    }
                    left -= part;
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        }
        if matches!(what, Mouse::Up { .. } | Mouse::Wheel { .. }) {
            std::thread::sleep(Duration::from_millis(if std::mem::take(&mut hands.dragged) { 80 } else { 15 }));
            if let Some(home) = hands.home.take() {
                CGWarpMouseCursorPosition(point(home));
            }
        }
    });
}
