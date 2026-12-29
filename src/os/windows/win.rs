use std::ffi::c_void;
use std::path::PathBuf;

use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PWSTR, w};

use crate::marks::{Spot, dot, inside};
use crate::monitors::{Monitor, Rect, arranged, new_rect};
use crate::os::{Placement, Role, Window};

pub fn hwnd(window: Window) -> HWND {
    HWND(window as usize as *mut c_void)
}

pub fn id(found: HWND) -> Window {
    found.0 as usize as Window
}

pub fn point(spot: Spot) -> POINT {
    POINT { x: spot.0, y: spot.1 }
}

pub fn edges(rect: RECT) -> Rect {
    (rect.left, rect.top, rect.right, rect.bottom)
}

pub fn exists(window: Window) -> bool {
    window != 0 && unsafe { IsWindow(Some(hwnd(window))) }.as_bool()
}

pub fn class(window: Window) -> String {
    let mut name = [0u16; 256];
    let long = unsafe { GetClassNameW(hwnd(window), &mut name) };
    String::from_utf16_lossy(&name[..long.max(0) as usize])
}

pub fn title(window: Window) -> String {
    let mut name = [0u16; 1024];
    let long = unsafe { GetWindowTextW(hwnd(window), &mut name) };
    String::from_utf16_lossy(&name[..long.max(0) as usize])
}

pub fn rect(window: Window) -> Option<Rect> {
    let mut found = RECT::default();
    unsafe { GetWindowRect(hwnd(window), &mut found) }.ok()?;
    Some(edges(found))
}

pub fn margin(window: Window) -> Rect {
    let mut seen = RECT::default();
    let known = unsafe { DwmGetWindowAttribute(hwnd(window), DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as *mut c_void, size_of::<RECT>() as u32) };
    let Some(whole) = rect(window).filter(|_| known.is_ok()) else { return (0, 0, 0, 0) };
    let edge = |far: i32| if (0..=24).contains(&far) { far } else { 0 };
    (edge(seen.left - whole.0), edge(seen.top - whole.1), edge(whole.2 - seen.right), edge(whole.3 - seen.bottom))
}

pub fn pid(window: Window) -> u32 {
    let mut found = 0;
    unsafe { GetWindowThreadProcessId(hwnd(window), Some(&mut found)) };
    found
}

pub fn path(window: Window) -> Option<PathBuf> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid(window)).ok()?;
        let (mut name, mut long) = ([0u16; 1024], 1024);
        let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut long);
        let _ = CloseHandle(process);
        found.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&name[..long as usize])))
    }
}

pub fn exe(window: Window) -> String {
    path(window).and_then(|path| Some(path.file_name()?.to_string_lossy().to_lowercase())).unwrap_or_default()
}

fn parent_of(process: u32) -> u32 {
    unsafe {
        let Ok(held) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else { return 0 };
        let mut facts = PROCESS_BASIC_INFORMATION::default();
        let failed = NtQueryInformationProcess(held, ProcessBasicInformation, &mut facts as *mut _ as *mut c_void, size_of_val(&facts) as u32, std::ptr::null_mut());
        let _ = CloseHandle(held);
        if failed.is_ok() { facts.InheritedFromUniqueProcessId as u32 } else { 0 }
    }
}

pub fn style(window: Window) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd(window), GWL_EXSTYLE) as u32 }
}

fn cloaked(window: Window) -> bool {
    let mut hidden = 0i32;
    let _ = unsafe { DwmGetWindowAttribute(hwnd(window), DWMWA_CLOAKED, &mut hidden as *mut _ as *mut c_void, 4) };
    hidden != 0
}

pub fn shown(window: Window) -> bool {
    unsafe { IsWindowVisible(hwnd(window)) }.as_bool()
}

pub fn alive(window: Window) -> bool {
    exists(window) && shown(window) && !cloaked(window)
}

unsafe extern "system" fn gather(window: HWND, list: LPARAM) -> BOOL {
    unsafe { (*(list.0 as *mut Vec<Window>)).push(id(window)) };
    true.into()
}

pub fn every() -> Vec<Window> {
    let mut found: Vec<Window> = Vec::new();
    let _ = unsafe { EnumWindows(Some(gather), LPARAM(&mut found as *mut _ as isize)) };
    found
}

fn visible() -> impl Iterator<Item = Window> {
    let own = std::process::id();
    every().into_iter().filter(move |window| shown(*window) && !cloaked(*window) && pid(*window) != own)
}

fn is_page(window: Window) -> bool {
    class(window) == "Chrome_WidgetWin_1" && style(window) & WS_EX_NOACTIVATE.0 != 0 && exe(window) == "msedgewebview2.exe"
}

pub fn page_of(window: Window) -> Window {
    if !exists(window) || class(window).starts_with("Chrome_") {
        return 0;
    }
    let Some(edge) = rect(window) else { return 0 };
    let owner = pid(window);
    let area = |rect: Rect| (rect.2 - rect.0) as i64 * (rect.3 - rect.1) as i64;
    let pages = visible().filter(|one| is_page(*one) && parent_of(pid(*one)) == owner).filter_map(|one| Some((one, rect(one)?)));
    pages.filter(|one| inside(one.1, edge)).max_by_key(|one| area(one.1)).map_or(0, |one| one.0)
}

pub fn host_of(window: Window) -> Window {
    if !exists(window) || !is_page(window) {
        return window;
    }
    let (Some(edge), owner) = (rect(window), parent_of(pid(window))) else { return window };
    visible().find(|one| pid(*one) == owner && rect(*one).is_some_and(|held| inside(edge, held))).unwrap_or(window)
}

pub fn page_at(top: Window, spot: Spot) -> Window {
    let page = page_of(top);
    if page != 0 && rect(page).is_some_and(|held| inside(dot(spot), held)) { page } else { 0 }
}

pub fn listed() -> Vec<Window> {
    visible().filter(|window| !title(*window).is_empty() && class(*window) != "Progman" && !is_page(*window)).collect()
}

pub fn front() -> Window {
    host_of(id(unsafe { GetForegroundWindow() }))
}

pub fn desktop() -> Window {
    unsafe { FindWindowW(w!("Progman"), None) }.map_or(0, id)
}

pub fn taskbars() -> Vec<Window> {
    let named = [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")];
    named.iter().filter_map(|name| unsafe { FindWindowW(*name, None) }.ok()).map(id).filter(|found| *found != 0).collect()
}

pub fn role(window: Window) -> Role {
    match class(window).as_str() {
        "Progman" | "WorkerW" => Role::Desktop,
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => Role::Taskbar,
        "#32770" => Role::Dialog,
        _ => Role::Normal,
    }
}

pub fn under(spot: Spot) -> (Window, Window) {
    let found = unsafe { WindowFromPoint(point(spot)) };
    (id(found), host_of(id(unsafe { GetAncestor(found, GA_ROOT) })))
}

pub fn beneath(window: Window, spot: Spot) -> Window {
    let mut held = hwnd(window);
    loop {
        let mut place = point(spot);
        let child = unsafe {
            let _ = ScreenToClient(held, &mut place);
            ChildWindowFromPointEx(held, place, CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT)
        };
        if child.is_invalid() || child == held {
            return id(held);
        }
        held = child;
    }
}

pub fn popups(window: Window) -> Vec<Window> {
    let owner = pid(window);
    let owned = |one: Window| unsafe { GetWindow(hwnd(one), GW_OWNER) }.is_ok_and(|held| id(held) == window) || class(one) == "#32768";
    let big = |one: Window| rect(one).is_some_and(|held| held.2 - held.0 > 8 && held.3 - held.1 > 8);
    visible().filter(|one| *one != window && pid(*one) == owner && owned(*one) && big(*one)).collect()
}

pub fn placed(window: Window) -> Option<WINDOWPLACEMENT> {
    let mut found = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd(window), &mut found) }.ok()?;
    Some(found)
}

pub fn placement(window: Window) -> Option<Placement> {
    let held = placed(window)?;
    let is = |state: SHOW_WINDOW_CMD| held.showCmd == state.0 as u32;
    Some(Placement { window, rect: rect(window)?, maximized: is(SW_SHOWMAXIMIZED), minimized: is(SW_SHOWMINIMIZED) })
}

pub fn show(window: Window, how: SHOW_WINDOW_CMD) {
    let _ = unsafe { ShowWindow(hwnd(window), how) };
}

pub fn place(window: Window, rect: Rect) {
    let _ = unsafe { SetWindowPos(hwnd(window), None, rect.0, rect.1, rect.2 - rect.0, rect.3 - rect.1, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
}

fn unfold(window: Window) {
    if let Some(mut held) = placed(window) {
        held.showCmd = SW_SHOWNOACTIVATE.0 as u32;
        let _ = unsafe { SetWindowPlacement(hwnd(window), &held) };
    }
}

pub fn settle(spot: &Placement) {
    if spot.minimized {
        return show(spot.window, SW_SHOWMINNOACTIVE);
    }
    unfold(spot.window);
    place(spot.window, spot.rect);
    if spot.maximized {
        show(spot.window, SW_MAXIMIZE);
    }
}

pub fn move_maximized(window: Window, start: &Monitor, end: &Monitor) {
    let was_big = placed(window).is_some_and(|held| held.showCmd == SW_SHOWMAXIMIZED.0 as u32);
    if let Some(mut held) = placed(window) {
        let normal = held.rcNormalPosition;
        let to = new_rect((normal.left, normal.top, normal.right, normal.bottom), start, end);
        held.rcNormalPosition = RECT { left: to.0, top: to.1, right: to.2, bottom: to.3 };
        held.showCmd = SW_SHOWNOACTIVATE.0 as u32;
        let _ = unsafe { SetWindowPlacement(hwnd(window), &held) };
    }
    if was_big {
        show(window, SW_MAXIMIZE);
    }
}

pub fn close(window: Window) {
    let _ = unsafe { PostMessageW(Some(hwnd(window)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}

unsafe extern "system" fn note_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    if let Some(one) = about(monitor) {
        unsafe { (*(list.0 as *mut Vec<(Rect, Rect, bool)>)).push(one) };
    }
    true.into()
}

fn about(monitor: HMONITOR) -> Option<(Rect, Rect, bool)> {
    let mut held = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(monitor, &mut held) }.as_bool().then(|| (edges(held.rcMonitor), edges(held.rcWork), held.dwFlags & 1 != 0))
}

pub fn monitors() -> Vec<Monitor> {
    for wait in [0, 50, 200, 600] {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        let mut found: Vec<(Rect, Rect, bool)> = Vec::new();
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(note_monitor), LPARAM(&mut found as *mut _ as isize)) };
        if !found.is_empty() {
            return arranged(found);
        }
    }
    vec![Monitor { rect: (0, 0, 1920, 1080), work: (0, 0, 1920, 1040), main: true, side: "" }]
}

pub fn covers(window: Window) -> bool {
    if !exists(window) || matches!(role(window), Role::Desktop | Role::Taskbar) {
        return false;
    }
    let framed = unsafe { GetWindowLongPtrW(hwnd(window), GWL_STYLE) } as u32 & WS_CAPTION.0 == WS_CAPTION.0;
    let screen = about(unsafe { MonitorFromWindow(hwnd(window), MONITOR_DEFAULTTONEAREST) });
    !framed && rect(window).zip(screen).is_some_and(|(held, screen)| inside(screen.0, held))
}

pub fn cursor() -> Spot {
    let mut found = POINT::default();
    let _ = unsafe { GetCursorPos(&mut found) };
    (found.x, found.y)
}
