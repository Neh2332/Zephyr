use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use objc2_app_kit::{NSScreen, NSWorkspace};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFString, CFType, CGPoint, CGRect};
use objc2_core_graphics::*;

use super::ax;
use crate::marks::{Spot, dot, inside};
use crate::monitors::{Monitor, Rect, arranged, new_rect};
use crate::os::known::exe_name;
use crate::os::{Placement, Role, Window};

const FRESH: Duration = Duration::from_millis(12);

#[derive(Clone)]
pub struct About {
    pub id: Window,
    pub pid: u32,
    pub layer: i64,
    pub title: String,
    pub owner: String,
    pub rect: Rect,
    pub shown: bool,
    alpha: f64,
}

pub fn edges(held: CGRect) -> Rect {
    let (x, y) = (held.origin.x.round() as i32, held.origin.y.round() as i32);
    (x, y, x + held.size.width.round() as i32, y + held.size.height.round() as i32)
}

fn listed() -> Vec<About> {
    let Some(held) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionAll, 0) else { return Vec::new() };
    let held = unsafe { &*(&*held as *const objc2_core_foundation::CFArray).cast::<objc2_core_foundation::CFArray<CFDictionary<CFString, CFType>>>() };
    let one = |held: &CFDictionary<CFString, CFType>| -> Option<About> {
        let number = |key: &CFString| held.get(key).and_then(|one| one.downcast_ref::<CFNumber>().and_then(CFNumber::as_f64)).unwrap_or(0.0);
        let text = |key: &CFString| held.get(key).and_then(|one| one.downcast_ref::<CFString>().map(ToString::to_string)).unwrap_or_default();
        let mut rect = CGRect::ZERO;
        let bounds = held.get(unsafe { kCGWindowBounds })?;
        if !unsafe { CGRectMakeWithDictionaryRepresentation(bounds.downcast_ref::<CFDictionary>(), &mut rect) } {
            return None;
        }
        Some(About {
            id: number(unsafe { kCGWindowNumber }) as Window,
            pid: number(unsafe { kCGWindowOwnerPID }) as u32,
            layer: number(unsafe { kCGWindowLayer }) as i64,
            title: text(unsafe { kCGWindowName }),
            owner: text(unsafe { kCGWindowOwnerName }),
            shown: held.get(unsafe { kCGWindowIsOnscreen }).is_some_and(|one| one.downcast_ref::<CFBoolean>().is_some_and(CFBoolean::as_bool)),
            alpha: number(unsafe { kCGWindowAlpha }),
            rect: edges(rect),
        })
    };
    held.iter().filter_map(|held| one(&held)).collect()
}

pub fn every() -> Vec<About> {
    static HELD: Mutex<Option<(Instant, Vec<About>)>> = Mutex::new(None);
    let mut held = HELD.lock().unwrap_or_else(|held| held.into_inner());
    if held.as_ref().is_none_or(|held| held.0.elapsed() > FRESH) {
        *held = Some((Instant::now(), listed()));
    }
    held.as_ref().map(|held| held.1.clone()).unwrap_or_default()
}

pub fn about(window: Window) -> Option<About> {
    every().into_iter().find(|one| one.id == window)
}

fn plain(one: &About) -> bool {
    one.layer == 0 && one.shown && one.alpha > 0.0 && one.rect.2 - one.rect.0 > 40 && one.rect.3 - one.rect.1 > 40
}

pub fn windows() -> Vec<Window> {
    let own = std::process::id();
    every().iter().filter(|one| plain(one) && one.pid != own).map(|one| one.id).collect()
}

pub fn front_pid() -> u32 {
    NSWorkspace::sharedWorkspace().frontmostApplication().map_or(0, |app| app.processIdentifier().max(0) as u32)
}

pub fn front() -> Window {
    let pid = front_pid();
    every().iter().find(|one| plain(one) && one.pid == pid).map_or(0, |one| one.id)
}

pub fn title(window: Window) -> String {
    let Some(one) = about(window) else { return String::new() };
    let named = if one.title.is_empty() { ax::window(window).map_or(String::new(), |held| held.text("AXTitle")) } else { one.title };
    if named.is_empty() { one.owner } else { named }
}

pub fn path_of(pid: u32) -> Option<PathBuf> {
    let mut held = vec![0u8; 4096];
    let long = unsafe { libc::proc_pidpath(pid as i32, held.as_mut_ptr().cast(), held.len() as u32) };
    (long > 0).then(|| PathBuf::from(String::from_utf8_lossy(&held[..long as usize]).into_owned()))
}

pub fn exe_at(path: &Path) -> String {
    let bundle = path.ancestors().filter(|one| one.extension().is_some_and(|end| end == "app")).last();
    exe_name(&bundle.unwrap_or(path).file_stem().unwrap_or_default().to_string_lossy())
}

pub fn exe_of(pid: u32) -> String {
    static KNOWN: OnceLock<Mutex<HashMap<u32, String>>> = OnceLock::new();
    let mut known = KNOWN.get_or_init(Default::default).lock().unwrap_or_else(|held| held.into_inner());
    known.entry(pid).or_insert_with(|| path_of(pid).map_or(String::new(), |path| exe_at(&path))).clone()
}

pub fn role(window: Window) -> Role {
    match about(window) {
        Some(one) if one.layer < -1000 => Role::Desktop,
        Some(one) if one.layer == 24 || one.layer == 20 && one.owner == "Dock" => Role::Taskbar,
        Some(one) if one.layer == 0 && ax::window(window).is_some_and(|held| matches!(held.text("AXSubrole").as_str(), "AXDialog" | "AXSystemDialog")) => Role::Dialog,
        _ => Role::Normal,
    }
}

pub fn special(wanted: Role) -> Vec<Window> {
    let fits = |one: &&About| if wanted == Role::Desktop { one.layer < -1000 && one.owner == "Finder" } else { one.layer == 20 && one.owner == "Dock" };
    every().iter().filter(|one| one.shown).filter(fits).map(|one| one.id).collect()
}

pub fn placement(window: Window) -> Option<Placement> {
    let one = about(window)?;
    let held = ax::window(window);
    let filled = monitors().iter().any(|screen| screen.work == one.rect);
    Some(Placement { window, rect: one.rect, maximized: filled, minimized: !one.shown && held.is_some_and(|held| held.is("AXMinimized")) })
}

pub fn settle(spot: &Placement) {
    let Some(held) = ax::window(spot.window) else { return };
    held.set("AXMinimized", CFBoolean::new(spot.minimized));
    if !spot.minimized {
        held.place(spot.rect);
    }
}

pub fn raise(window: Window) {
    let (Some(one), Some(held)) = (about(window), ax::window(window)) else { return };
    held.set("AXMinimized", CFBoolean::new(false));
    held.act("AXRaise");
    held.set("AXMain", CFBoolean::new(true));
    ax::Thing::app(one.pid).set("AXFrontmost", CFBoolean::new(true));
}

pub fn close(window: Window) {
    if let Some(button) = ax::window(window).and_then(|held| held.one("AXCloseButton")) {
        button.act("AXPress");
    }
}

pub fn place(window: Window, rect: Rect) {
    if let Some(held) = ax::window(window) {
        held.place(rect);
    }
}

pub fn move_maximized(window: Window, start: &Monitor, end: &Monitor) {
    let rect = about(window).map_or(start.work, |one| one.rect);
    place(window, if rect == start.work { end.work } else { new_rect(rect, start, end) });
}

pub fn covers(window: Window) -> bool {
    about(window).is_some_and(|one| one.layer == 0 && monitors().iter().any(|screen| inside(screen.rect, one.rect)))
}

pub fn popups(window: Window) -> Vec<Window> {
    let Some(owner) = about(window) else { return Vec::new() };
    let big = |one: &About| one.rect.2 - one.rect.0 > 8 && one.rect.3 - one.rect.1 > 8;
    every().iter().filter(|one| one.shown && one.pid == owner.pid && one.id != window && (3..=102).contains(&one.layer) && big(one)).map(|one| one.id).collect()
}

pub fn monitors() -> Vec<Monitor> {
    let (mut ids, mut many) = ([0u32; 16], 0u32);
    unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut many) };
    let main = CGMainDisplayID();
    let held: Vec<(Rect, Rect, bool)> = ids[..many as usize].iter().map(|id| {
        let rect = edges(CGDisplayBounds(*id));
        (rect, work_of(rect), *id == main)
    }).collect();
    if held.is_empty() { arranged(vec![((0, 0, 1440, 900), (0, 25, 1440, 900), true)]) } else { arranged(held) }
}

fn work_of(rect: Rect) -> Rect {
    let tall = CGDisplayBounds(CGMainDisplayID()).size.height;
    let marker = unsafe { objc2::MainThreadMarker::new_unchecked() };
    let flip = |held: CGRect| edges(CGRect::new(CGPoint::new(held.origin.x, tall - held.origin.y - held.size.height), held.size));
    NSScreen::screens(marker).iter().find(|one| flip(one.frame()) == rect).map_or(rect, |one| flip(one.visibleFrame()))
}

pub fn under(spot: Spot) -> Window {
    let own = std::process::id();
    let solid = |one: &&About| one.shown && one.alpha > 0.0 && one.layer > -1000 && one.pid != own && !(one.owner == "Dock" && one.rect == whole(spot)) && !["Window Server", "Notification Center"].contains(&one.owner.as_str());
    every().iter().filter(solid).find(|one| inside(dot(spot), one.rect)).map_or(0, |one| one.id)
}

fn whole(spot: Spot) -> Rect {
    monitors().iter().map(|one| one.rect).find(|rect| inside(dot(spot), *rect)).unwrap_or_default()
}
