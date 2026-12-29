use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, msg_send};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::{NSArray, NSDictionary, NSError, NSRange};
use objc2_screen_capture_kit::*;
use objc2_vision::*;

use super::win;
use crate::frame::Frame;
use crate::marks::meet;
use crate::monitors::Rect;
use crate::os::{Line, Window};

struct Sent<T>(T);
unsafe impl<T> Send for Sent<T> {}

fn content() -> Option<Retained<SCShareableContent>> {
    let (done, wait) = mpsc::channel();
    let told = RcBlock::new(move |found: *mut SCShareableContent, _: *mut NSError| {
        let _ = done.send(Sent(unsafe { Retained::retain(found) }));
    });
    unsafe { SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, false, &told) };
    wait.recv_timeout(Duration::from_secs(3)).ok()?.0
}

fn space() -> CGBitmapInfo {
    CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0)
}

fn drawn(image: &CGImage, wide: usize, tall: usize) -> Option<Frame> {
    let mut bgra = vec![0u8; wide * tall * 4];
    let colors = CGColorSpace::new_device_rgb()?;
    let canvas = unsafe { CGBitmapContextCreate(bgra.as_mut_ptr().cast(), wide, tall, 8, wide * 4, Some(&colors), space().0) }?;
    CGContext::draw_image(Some(&canvas), CGRect::new(CGPoint::ZERO, CGSize::new(wide as f64, tall as f64)), Some(image));
    drop(canvas);
    bgra.chunks_exact_mut(4).for_each(|pixel| pixel[3] = 255);
    Some(Frame::new(wide, tall, bgra))
}

fn shot(filter: &SCContentFilter, from: Option<CGRect>, wide: i32, tall: i32) -> Option<Frame> {
    if wide <= 0 || tall <= 0 {
        return None;
    }
    let (done, wait) = mpsc::channel();
    let told = RcBlock::new(move |found: *mut CGImage, _: *mut NSError| {
        let _ = done.send(Sent(NonNull::new(found).map(|found| unsafe { CFRetained::retain(found) })));
    });
    unsafe {
        let plan = SCStreamConfiguration::new();
        plan.setWidth(wide as usize);
        plan.setHeight(tall as usize);
        plan.setShowsCursor(false);
        plan.setIgnoreShadowsSingleWindow(true);
        if let Some(from) = from {
            plan.setSourceRect(from);
        }
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(filter, &plan, Some(&told));
    }
    drawn(&*wait.recv_timeout(Duration::from_secs(3)).ok()?.0?, wide as usize, tall as usize)
}

pub fn portrait(window: Window) -> Option<Frame> {
    let rect = win::about(window)?.rect;
    let held = unsafe { content()?.windows() };
    let one = held.iter().find(|one| unsafe { one.windowID() } as Window == window)?;
    let filter = unsafe { SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &one) };
    shot(&filter, None, rect.2 - rect.0, rect.3 - rect.1)
}

pub fn grab(area: Rect) -> Option<Frame> {
    let held = content()?;
    let own = std::process::id() as i32;
    let ours: Vec<Retained<SCWindow>> = unsafe { held.windows() }.iter().filter(|one| unsafe { one.owningApplication() }.is_some_and(|app| unsafe { app.processID() } == own)).collect();
    let ours = NSArray::from_retained_slice(&ours);
    let mut whole: Option<Frame> = None;
    for display in unsafe { held.displays() }.iter() {
        let edge = win::edges(unsafe { display.frame() });
        let seen = meet(area, edge);
        if seen.2 <= seen.0 || seen.3 <= seen.1 {
            continue;
        }
        let filter = unsafe { SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &display, &ours) };
        let from = CGRect::new(CGPoint::new((seen.0 - edge.0) as f64, (seen.1 - edge.1) as f64), CGSize::new((seen.2 - seen.0) as f64, (seen.3 - seen.1) as f64));
        let part = shot(&filter, Some(from), seen.2 - seen.0, seen.3 - seen.1)?;
        whole = Some(match whole {
            Some(whole) => whole.over(&part, (seen.0 - area.0, seen.1 - area.1)),
            None => part.within(seen, area),
        });
    }
    whole
}

pub fn read_words(picture: &Frame) -> Vec<Line> {
    let mut bgra = picture.bgra.clone();
    let read = || -> Option<Vec<Line>> {
        let colors = CGColorSpace::new_device_rgb()?;
        let canvas = unsafe { CGBitmapContextCreate(bgra.as_mut_ptr().cast(), picture.wide, picture.tall, 8, picture.wide * 4, Some(&colors), space().0) }?;
        let image = CGBitmapContextCreateImage(Some(&canvas))?;
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(false);
        let handler = unsafe { VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), &image, &NSDictionary::new()) };
        let asked: Retained<VNRequest> = Retained::into_super(Retained::into_super(request.clone()));
        handler.performRequests_error(&NSArray::from_retained_slice(&[asked])).ok()?;
        let (wide, tall) = (picture.wide as f64, picture.tall as f64);
        Some(request.results()?.iter().filter_map(|seen| {
            let best = seen.topCandidates(1).firstObject()?;
            let text = best.string().to_string();
            let mut from = 0;
            let mut words = Vec::new();
            for word in text.split(' ') {
                let long = word.encode_utf16().count();
                let area: Option<Retained<AnyObject>> = unsafe { msg_send![&best, boundingBoxForRange: NSRange::new(from, long), error: std::ptr::null_mut::<*mut NSError>()] };
                from += long + 1;
                if let Some(area) = area.filter(|_| !word.is_empty()) {
                    let held: CGRect = unsafe { msg_send![&area, boundingBox] };
                    let (left, bottom) = (held.origin.x * wide, tall - held.origin.y * tall);
                    words.push((word.to_string(), (left, bottom - held.size.height * tall, left + held.size.width * wide, bottom)));
                }
            }
            Some(words)
        }).collect())
    };
    objc2::rc::autoreleasepool(|_| std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).ok().flatten()).unwrap_or_default()
}
