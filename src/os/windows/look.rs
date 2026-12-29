use std::ffi::c_void;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::mpsc;
use std::time::Duration;

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Printing::GetDefaultPrinterW;
use windows::Win32::Storage::Xps::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use super::{hands, tree, win};
use crate::fault::{Fault, Res, wrong};
use crate::files;
use crate::frame::Frame;
use crate::images;
use crate::monitors::Rect;
use crate::os::{Line, Window};
use crate::papers;
use crate::py::cut;

pub fn within<T: Send + 'static>(seconds: u64, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (done, wait) = mpsc::channel();
    std::thread::spawn(move || {
        tree::ready();
        let _ = done.send(work());
    });
    wait.recv_timeout(Duration::from_secs(seconds)).ok()
}

fn header(wide: i32, tall: i32) -> BITMAPINFO {
    BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -tall, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }
}

fn drawn(source: HDC, wide: i32, tall: i32, draw: impl FnOnce(HDC) -> bool) -> Option<Frame> {
    if wide <= 0 || tall <= 0 {
        return None;
    }
    unsafe {
        let canvas = CreateCompatibleDC(Some(source));
        let bitmap = CreateCompatibleBitmap(source, wide, tall);
        let before = SelectObject(canvas, bitmap.into());
        let good = draw(canvas);
        SelectObject(canvas, before);
        let mut bgra = vec![0u8; wide as usize * tall as usize * 4];
        let rows = if good { GetDIBits(canvas, bitmap, 0, tall as u32, Some(bgra.as_mut_ptr() as *mut c_void), &mut header(wide, tall), DIB_RGB_COLORS) } else { 0 };
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(canvas);
        bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[3] = 255);
        (rows == tall).then(|| Frame::new(wide as usize, tall as usize, bgra))
    }
}

pub fn portrait(window: Window) -> Option<Frame> {
    let rect = win::rect(window)?;
    let held = win::hwnd(window);
    unsafe {
        let source = GetWindowDC(Some(held));
        let made = drawn(source, rect.2 - rect.0, rect.3 - rect.1, |canvas| PrintWindow(held, canvas, PRINT_WINDOW_FLAGS(2)).as_bool());
        ReleaseDC(Some(held), source);
        made
    }
}

pub fn grab(area: Rect) -> Option<Frame> {
    let (wide, tall) = (area.2 - area.0, area.3 - area.1);
    unsafe {
        let source = GetDC(None);
        let made = drawn(source, wide, tall, |canvas| BitBlt(canvas, 0, 0, wide, tall, Some(source), area.0, area.1, SRCCOPY | CAPTUREBLT).is_ok());
        ReleaseDC(None, source);
        made
    }
}

fn engine() -> Option<&'static OcrEngine> {
    static MADE: OnceLock<Option<OcrEngine>> = OnceLock::new();
    MADE.get_or_init(|| OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| OcrEngine::TryCreateFromLanguage(&OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?)).ok()).as_ref()
}

fn recognize(picture: &Frame) -> Result<Vec<Line>> {
    let Some(engine) = engine() else { return Ok(Vec::new()) };
    let writer = DataWriter::new()?;
    writer.WriteBytes(&picture.bgra)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, picture.wide as i32, picture.tall as i32)?;
    let mut lines = Vec::new();
    for line in engine.RecognizeAsync(&bitmap)?.join()?.Lines()? {
        let mut words = Vec::new();
        for word in line.Words()? {
            let area = word.BoundingRect()?;
            let (x, y) = (area.X as f64, area.Y as f64);
            words.push((word.Text()?.to_string_lossy(), (x, y, x + area.Width as f64, y + area.Height as f64)));
        }
        lines.push(words);
    }
    Ok(lines)
}

pub fn read_words(picture: &Frame) -> Vec<Line> {
    let picture = picture.clone();
    within(4, move || recognize(&picture).unwrap_or_default()).unwrap_or_default()
}

pub fn printer() -> Option<String> {
    let (mut name, mut long) = ([0u16; 512], 512);
    unsafe { GetDefaultPrinterW(Some(PWSTR(name.as_mut_ptr())), &mut long) }.as_bool().then(|| String::from_utf16_lossy(&name[..long.saturating_sub(1) as usize]))
}

struct Paper(HDC, bool);

impl Paper {
    fn open(title: &str) -> Res<Self> {
        let Some(name) = printer() else { return wrong("This PC has no printer set up") };
        let page = unsafe { CreateDCW(w!("WINSPOOL"), &HSTRING::from(name), PCWSTR::null(), None) };
        if page.is_invalid() {
            return wrong("The printer didn't answer");
        }
        let paper = Self(page, false);
        let title = HSTRING::from(cut(title, 60));
        let about = DOCINFOW { cbSize: size_of::<DOCINFOW>() as i32, lpszDocName: PCWSTR(title.as_ptr()), ..Default::default() };
        if unsafe { StartDocW(page, &about) } <= 0 { wrong("The printer refused that") } else { Ok(paper) }
    }

    fn put(&self, picture: &Frame) -> Res<()> {
        let (wide, tall) = unsafe { (GetDeviceCaps(Some(self.0), HORZRES), GetDeviceCaps(Some(self.0), VERTRES)) };
        let turned = ((picture.wide > picture.tall) != (wide > tall)).then(|| images::frame_of(&images::image_of(picture).rotate270()));
        let picture = turned.as_ref().unwrap_or(picture);
        let share = (wide as f64 / picture.wide as f64).min(tall as f64 / picture.tall as f64);
        let size = ((picture.wide as f64 * share) as i32, (picture.tall as f64 * share) as i32);
        let drawn = unsafe {
            StartPage(self.0);
            SetStretchBltMode(self.0, HALFTONE);
            let (across, down) = (picture.wide as i32, picture.tall as i32);
            let lines = StretchDIBits(self.0, (wide - size.0) / 2, (tall - size.1) / 2, size.0, size.1, 0, 0, across, down, Some(picture.bgra.as_ptr() as *const c_void), &header(across, down), DIB_RGB_COLORS, SRCCOPY);
            EndPage(self.0) > 0 && lines != 0
        };
        if drawn { Ok(()) } else { wrong("The printer stopped") }
    }
}

impl Drop for Paper {
    fn drop(&mut self) {
        unsafe {
            if self.1 {
                EndDoc(self.0);
            } else {
                AbortDoc(self.0);
            }
            let _ = DeleteDC(self.0);
        }
    }
}

pub fn print_file(path: &Path, copies: usize) -> Res<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match files::kind_of(path) {
        "pdf" => {
            let mut paper = Paper::open(&name)?;
            for _ in 0..copies {
                papers::pages(path, 200.0 / 72.0, 200, &mut |page| paper.put(&page))?;
            }
            paper.1 = true;
        }
        "picture" => {
            let picture = images::frame_of(&images::open(path)?);
            let mut paper = Paper::open(&name)?;
            (0..copies).try_for_each(|_| paper.put(&picture))?;
            paper.1 = true;
        }
        _ => (0..copies).try_for_each(|_| super::office::start("print", path, SW_HIDE))?,
    }
    Ok(())
}

pub fn picture_at(path: &Path) -> Res<Frame> {
    let held = image::open(path).map_err(|error| Fault::Wrong(format!("The scan couldn't be read: {error}")))?;
    Ok(images::frame_of(&held))
}

pub fn own_boxes() -> Vec<Rect> {
    let own = std::process::id();
    win::every().into_iter().filter(|one| win::shown(*one) && win::pid(*one) == own && win::style(*one) & 0x20 == 0).filter_map(win::rect).collect()
}

pub fn left_down() -> bool {
    hands::pressed(1)
}
