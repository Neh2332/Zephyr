use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::fault::{Res, wrong};
use crate::frame::Frame;
use crate::marks::{Handle, Spot};
use crate::monitors::{Monitor, Rect};
use crate::switches::Session;

#[cfg(test)]
pub mod fake;
#[cfg(not(windows))]
mod clip;
#[cfg(not(windows))]
mod known;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(any(target_os = "macos", test))]
mod mac_keys;
#[cfg(target_os = "macos")]
mod mac_sound;
#[cfg(target_os = "linux")]
pub mod ocr;
#[cfg(not(windows))]
mod unix;
#[cfg(windows)]
pub mod windows;

pub type Window = u64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Invoke,
    Select,
    Toggle,
    Expand,
}

pub trait Node: Send + Sync {
    fn name(&self) -> Option<String>;
    fn value(&self) -> String;
    fn text(&self) -> String {
        self.value()
    }
    fn kind(&self) -> &'static str;
    fn rect(&self) -> Option<Rect>;
    fn ready(&self) -> bool;
    fn focused(&self) -> bool;
    fn selected(&self) -> bool;
    fn toggled(&self) -> Option<bool>;
    fn password(&self) -> bool;
    fn writable(&self) -> bool;
    fn act(&self, how: Act) -> bool;
    fn focus(&self) -> bool;
    fn set_value(&self, text: &str) -> bool;
    fn buttons(&self) -> Vec<Handle>;
    fn parent(&self) -> Option<Handle> {
        None
    }
}

#[derive(Clone)]
pub struct Raw {
    pub key: String,
    pub kind: &'static str,
    pub name: String,
    pub value: String,
    pub help: String,
    pub made: String,
    pub rect: Rect,
    pub toggled: Option<bool>,
    pub pressed: bool,
    pub selected: bool,
    pub focused: bool,
    pub password: bool,
    pub node: Option<Handle>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Normal,
    Desktop,
    Taskbar,
    Dialog,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Target {
    pub window: Window,
    pub page: bool,
    pub web: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    pub fn named(name: &str) -> Self {
        match name {
            "right" => Button::Right,
            "middle" => Button::Middle,
            _ => Button::Left,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mouse {
    Move { held: Option<Button> },
    Down { button: Button, again: bool },
    Up { button: Button },
    Wheel { notches: f64 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Down(u16),
    Up(u16),
    Letter(char),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Placement {
    pub window: Window,
    pub rect: Rect,
    pub maximized: bool,
    pub minimized: bool,
}

pub struct Kept(Option<Box<dyn FnOnce() + Send>>);

impl Kept {
    pub fn new(back: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(back)))
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        if let Some(back) = self.0.take() {
            back();
        }
    }
}

pub type Line = Vec<(String, (f64, f64, f64, f64))>;
pub type Cell = (i32, i32, String);
pub type Undo = Box<dyn Fn() -> Res<()> + Send + Sync>;

pub trait Hand {
    fn point_at(&mut self, spot: Spot) -> Res<()>;
    fn tap(&mut self, spot: Spot);
    fn rest(&mut self, seconds: f64) -> Res<()>;
    fn busy(&self) -> bool;
    fn typed_keys(&mut self);
}

pub trait System: Send + Sync {
    fn windows(&self) -> Vec<Window>;
    fn front(&self) -> Window;
    fn title(&self, window: Window) -> String;
    fn exe(&self, window: Window) -> String;
    fn program_path(&self, window: Window) -> Option<PathBuf>;
    fn pid(&self, window: Window) -> u32;
    fn role(&self, window: Window) -> Role;
    fn rect(&self, window: Window) -> Option<Rect>;
    fn exists(&self, window: Window) -> bool;
    fn alive(&self, window: Window) -> bool;
    fn small_tool(&self, _window: Window) -> bool {
        false
    }
    fn placement(&self, window: Window) -> Option<Placement>;
    fn settle(&self, spot: &Placement);
    fn reveal(&self, window: Window);
    fn raise(&self, window: Window);
    fn close(&self, window: Window);
    fn place(&self, window: Window, rect: Rect);
    fn margin(&self, _window: Window) -> Rect {
        (0, 0, 0, 0)
    }
    fn move_maximized(&self, window: Window, start: &Monitor, end: &Monitor);
    fn covers_screen(&self, window: Window) -> bool;
    fn popups(&self, window: Window) -> Vec<Window>;
    fn taskbars(&self) -> Vec<Window>;
    fn monitors(&self) -> Vec<Monitor>;
    fn desktop(&self) -> Window {
        0
    }

    fn at(&self, spot: Spot) -> (Target, Window);
    fn beneath(&self, window: Window, spot: Spot) -> Target;
    fn cursor(&self) -> Spot;
    fn idle(&self) -> f64;
    fn typing(&self) -> bool;
    fn mouse(&self, target: Target, what: Mouse, spot: Spot, holding: &[&str]);
    fn keys(&self, keys: &[Key]);
    fn hold_back(&self) -> Kept;
    fn shove(&self, _by: Spot) -> bool {
        false
    }
    fn button(&self, _button: Button, _down: bool) -> bool {
        false
    }
    fn warp(&self, _to: Spot) {}
    fn own_boxes(&self) -> Vec<Rect>;

    fn clipboard(&self) -> String;
    fn set_clipboard(&self, text: &str) -> bool;
    fn lend(&self, picture: &Frame) -> Res<Kept>;
    fn paste_over(&self, _window: Window) -> bool {
        false
    }

    fn portrait(&self, window: Window) -> Option<Frame>;
    fn grab(&self, area: Rect) -> Option<Frame>;
    fn read_words(&self, picture: &Frame) -> Vec<Line>;

    fn read(&self, window: Window) -> Vec<Raw>;
    fn hints(&self, window: Window) -> Vec<Raw>;
    fn names(&self, window: Window, only_text: bool) -> Option<Vec<String>>;
    fn bits(&self, window: Window) -> Vec<(String, Rect)>;
    fn table(&self, window: Window) -> Vec<Cell>;
    fn chrome(&self, window: Window, kind: &'static str) -> Vec<Handle>;
    fn focus(&self) -> Option<Handle>;
    fn node_at(&self, spot: Spot) -> Option<Handle>;
    fn taskbar_button(&self, _name: &str) -> Option<Handle> {
        None
    }

    fn apps(&self) -> Vec<(String, String)>;
    fn open_app(&self, name: &str, id: &str, hand: &mut dyn Hand) -> Res<bool>;
    fn is_search(&self, _exe: &str) -> bool {
        false
    }
    fn default_browser(&self) -> String;
    fn browser_named(&self, name: &str) -> Option<String>;
    fn open_file(&self, path: &Path) -> Res<()>;
    fn selected_files(&self, window: Window) -> Vec<PathBuf>;
    fn recycle(&self, paths: &[PathBuf]) -> Res<()>;

    fn held(&self, _key: u16) -> bool {
        false
    }
    fn prepare(&self) -> Option<&'static str> {
        None
    }
    fn taps(&self) -> bool {
        false
    }
    fn tapped(&self, _keys: &[&str]) -> Option<String> {
        None
    }
    fn left_down(&self) -> bool {
        false
    }
    fn printer(&self) -> Option<String> {
        None
    }
    fn print_file(&self, _path: &Path, _copies: usize) -> Res<()> {
        wrong("Printing isn't available here")
    }
    fn scan_page(&self) -> Res<Frame> {
        wrong("I can't find a scanner. Check that it's on and connected")
    }
    fn scripted(&self, _id: &str) -> bool {
        false
    }
    fn script(&self, _id: &str, _code: &str) -> Res<(String, Option<Undo>)> {
        wrong("Scripting that app isn't available here")
    }

    fn sessions(&self) -> Vec<Session>;
    fn steer(&self, chosen: &Session, on: bool) -> bool;
    fn muted(&self) -> bool;
    fn mute(&self, on: bool);
    fn volume(&self) -> Option<u32>;
    fn set_volume(&self, percent: u32) -> bool;
    fn microphone_shared(&self) -> bool {
        false
    }
}

pub type Machine = Arc<dyn System>;

#[cfg(windows)]
pub use windows::lock_folder;

#[cfg(unix)]
pub fn lock_folder(folder: &Path) -> bool {
    std::fs::set_permissions(folder, std::os::unix::fs::PermissionsExt::from_mode(0o700)).is_ok()
}

#[cfg(windows)]
pub fn machine() -> Res<Machine> {
    Ok(Arc::new(windows::Windows::new()))
}

#[cfg(target_os = "macos")]
pub fn machine() -> Res<Machine> {
    Ok(Arc::new(mac::Mac::new()))
}

#[cfg(target_os = "linux")]
pub fn machine() -> Res<Machine> {
    match linux::Linux::new() {
        Some(found) => Ok(Arc::new(found)),
        None => wrong("Zephyr needs an X11 screen, or XWayland on a Wayland desktop"),
    }
}
