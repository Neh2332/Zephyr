use std::ffi::c_void;
use std::sync::OnceLock;

use egui::Rect;
use egui_winit::winit;
use tiny_skia::Pixmap;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACK_BRUSH, BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection, CreateRoundRectRgn, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetStockObject, HBITMAP, HBRUSH, HDC, SelectObject, SetWindowRgn,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDPREV, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GWLP_HWNDPARENT, GetClassNameW, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HTTRANSPARENT, HWND_TOPMOST, IsIconic, IsWindowVisible,
    MA_NOACTIVATE, RegisterClassW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSENDCHANGING, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, SetWindowLongPtrW, SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WM_MOUSEACTIVATE, WM_NCHITTEST,
    WNDCLASSW, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_EX_WINDOWEDGE, WS_POPUP, WS_THICKFRAME,
};
use windows::core::{BOOL, w};
use winit::platform::windows::WindowAttributesExtWindows;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

use crate::marks::Spot;
use crate::tables::ui::PASSING_BY;
use crate::ui::pane::Kind;

struct Sheet {
    dc: HDC,
    bitmap: HBITMAP,
    size: (u32, u32),
    bits: *mut u8,
}

impl Sheet {
    fn new(size: (u32, u32)) -> Option<Self> {
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.0 as i32, biHeight: -(size.1 as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        let mut bits: *mut c_void = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(None);
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            SelectObject(dc, bitmap.into());
            Some(Self { dc, bitmap, size, bits: bits.cast() })
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

pub struct Present {
    hwnd: HWND,
    kind: Kind,
    sheet: Option<Sheet>,
    quiet: bool,
    pane: HWND,
    inner: Option<(Rect, f32)>,
    cut: (i32, i32),
}

fn handle(window: &Window) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(held) => Some(HWND(held.hwnd.get() as *mut c_void)),
        _ => None,
    }
}

pub fn clear_glass() -> bool {
    let (mut on, mut size) = (1u32, 4u32);
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("EnableTransparency"), RRF_RT_REG_DWORD, None, Some((&raw mut on).cast()), Some(&mut size)) };
    read.is_err() || on != 0
}

impl Present {
    pub fn wanted(look: WindowAttributes, kind: Kind) -> WindowAttributes {
        look.with_skip_taskbar(kind != Kind::Settings).with_class_name("Zephyr")
    }

    pub fn new(window: &Window, kind: Kind) -> Result<Self, String> {
        let hwnd = handle(window).ok_or("The window has no handle")?;
        let made = Self { hwnd, kind, sheet: None, quiet: kind != Kind::Settings, pane: HWND::default(), inner: None, cut: (0, 0) };
        made.dress();
        Ok(made)
    }

    fn dress(&self) {
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
            let plain = style & !(WS_CAPTION.0 as isize | WS_THICKFRAME.0 as isize) | WS_POPUP.0 as isize;
            if style != plain {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, plain);
            }
            let held = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let mut wanted = held & !(WS_EX_WINDOWEDGE.0 as isize | WS_EX_NOACTIVATE.0 as isize) | WS_EX_LAYERED.0 as isize;
            if self.kind != Kind::Settings {
                wanted = wanted & !(WS_EX_APPWINDOW.0 as isize) | WS_EX_TOOLWINDOW.0 as isize;
            }
            if self.kind == Kind::Float {
                wanted |= WS_EX_TRANSPARENT.0 as isize;
            }
            if self.quiet {
                wanted |= WS_EX_NOACTIVATE.0 as isize;
            }
            if wanted != held {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, wanted);
            }
        }
    }

    pub fn show(&mut self, _window: &Window, canvas: &Pixmap, opacity: f32) {
        self.dress();
        let size = (canvas.width(), canvas.height());
        if self.sheet.as_ref().is_none_or(|one| one.size != size) {
            self.sheet = Sheet::new(size);
        }
        let Some(sheet) = &self.sheet else { return };
        let bits = unsafe { std::slice::from_raw_parts_mut(sheet.bits.cast::<[u8; 4]>(), (size.0 * size.1) as usize) };
        for (out, one) in bits.iter_mut().zip(canvas.data().as_chunks::<4>().0) {
            *out = [one[2], one[1], one[0], one[3]];
        }
        let whole = SIZE { cx: size.0 as i32, cy: size.1 as i32 };
        let mix = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (opacity * 255.0).round() as u8, AlphaFormat: AC_SRC_ALPHA as u8 };
        if let Err(error) = unsafe { UpdateLayeredWindow(self.hwnd, None, None, Some(&whole), Some(sheet.dc), Some(&POINT::default()), COLORREF(0), Some(&mix), ULW_ALPHA) } {
            eprintln!("A window couldn't be painted: {error}");
        }
        if !self.pane.is_invalid() {
            unsafe {
                let _ = ShowWindow(self.pane, if opacity > 0.99 && self.inner.is_some() && IsWindowVisible(self.hwnd).as_bool() { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
            self.follow();
        }
    }

    pub fn place(&mut self, _window: &Window, at: Spot) {
        let _ = unsafe { SetWindowPos(self.hwnd, None, at.0, at.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
        self.follow();
    }

    pub fn size(&mut self, _window: &Window, size: (u32, u32)) {
        let _ = unsafe { SetWindowPos(self.hwnd, None, 0, 0, size.0 as i32, size.1 as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
    }

    pub fn appear(&mut self, _window: &Window) {
        self.dress();
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    pub fn vanish(&mut self, _window: &Window) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            if !self.pane.is_invalid() {
                let _ = ShowWindow(self.pane, SW_HIDE);
            }
        }
    }

    pub fn id(&self) -> Option<crate::os::Window> {
        Some(self.hwnd.0 as crate::os::Window)
    }

    pub fn takes_focus(&mut self, _window: &Window, on: bool) {
        self.quiet = !on;
        self.dress();
    }

    pub fn glass(&mut self, _window: &Window, inner: Option<(Rect, f32)>) {
        self.inner = inner;
        if inner.is_some() && self.pane.is_invalid() {
            self.pane = pane().unwrap_or_default();
            if !self.pane.is_invalid() && self.kind != Kind::Settings {
                unsafe { SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, self.pane.0 as isize) };
            }
        }
    }

    fn follow(&mut self) {
        let Some((rect, radius)) = self.inner.filter(|_| !self.pane.is_invalid()) else { return };
        let mut held = RECT::default();
        if unsafe { GetWindowRect(self.hwnd, &mut held) }.is_err() {
            return;
        }
        let inner = rect.shrink(1.0);
        let size = ((inner.width().round() as i32).max(1), (inner.height().round() as i32).max(1));
        unsafe {
            if size != self.cut {
                let around = (2.0 * (radius - 1.0)).round() as i32;
                SetWindowRgn(self.pane, Some(CreateRoundRectRgn(0, 0, size.0 + 1, size.1 + 1, around, around)), true);
                self.cut = size;
            }
            let _ = SetWindowPos(self.pane, Some(self.hwnd), held.left + inner.min.x.round() as i32, held.top + inner.min.y.round() as i32, size.0, size.1, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING);
        }
    }

    pub fn keep_in_front(&mut self, _window: &Window) {
        unsafe {
            if !IsWindowVisible(self.hwnd).as_bool() || IsIconic(self.hwnd).as_bool() {
                return;
            }
            if GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize != 0 && !hidden(self.hwnd) {
                return;
            }
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        self.follow();
    }
}

impl Drop for Present {
    fn drop(&mut self) {
        if !self.pane.is_invalid() {
            unsafe {
                if GetWindow(self.hwnd, GW_OWNER).is_ok() {
                    SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, 0);
                }
                let _ = DestroyWindow(self.pane);
            }
        }
    }
}

fn hidden(hwnd: HWND) -> bool {
    let own = std::process::id();
    let (mut mine, mut above) = (RECT::default(), hwnd);
    unsafe {
        let _ = GetWindowRect(hwnd, &mut mine);
        for _ in 0..200 {
            let Ok(next) = GetWindow(above, GW_HWNDPREV) else { return false };
            above = next;
            let mut owner = 0;
            GetWindowThreadProcessId(above, Some(&mut owner));
            let mut name = [0u16; 64];
            let long = GetClassNameW(above, &mut name) as usize;
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(above, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            if !IsWindowVisible(above).as_bool() || owner == own || cloaked != 0 || PASSING_BY.contains(&String::from_utf16_lossy(&name[..long]).as_str()) {
                continue;
            }
            let mut rect = RECT::default();
            let _ = GetWindowRect(above, &mut rect);
            if rect.left < mine.right && rect.right > mine.left && rect.top < mine.bottom && rect.bottom > mine.top {
                return true;
            }
        }
    }
    false
}

unsafe extern "system" fn quiet(hwnd: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, message, wide, long) },
    }
}

#[repr(C)]
struct Accent {
    state: i32,
    flags: i32,
    color: u32,
    animation: i32,
}

#[repr(C)]
struct Attribute {
    kind: i32,
    data: *mut Accent,
    size: usize,
}

fn pane() -> Option<HWND> {
    static MADE: OnceLock<u16> = OnceLock::new();
    unsafe {
        let own = GetModuleHandleW(None).ok()?;
        MADE.get_or_init(|| RegisterClassW(&WNDCLASSW { lpszClassName: w!("ZephyrGlass"), hInstance: own.into(), hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), lpfnWndProc: Some(quiet), ..Default::default() }));
        let look = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST;
        let hwnd = CreateWindowExW(look, w!("ZephyrGlass"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(own.into()), None).ok()?;
        type Set = unsafe extern "system" fn(HWND, *mut Attribute) -> BOOL;
        let user = GetModuleHandleW(w!("user32.dll")).ok()?;
        if let Some(set) = GetProcAddress(user, windows::core::s!("SetWindowCompositionAttribute")) {
            let set: Set = std::mem::transmute(set);
            let mut accent = Accent { state: 3, flags: 0, color: 0, animation: 0 };
            let _ = set(hwnd, &mut Attribute { kind: 19, data: &mut accent, size: size_of::<Accent>() });
        }
        Some(hwnd)
    }
}

