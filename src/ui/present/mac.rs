use egui::Rect;
use egui_winit::winit;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSColor, NSStatusWindowLevel, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowCollectionBehavior, NSWindowOrderingMode, NSWorkspace};
use objc2_core_foundation::{CFData, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo};
use objc2_quartz_core::{CALayer, CATransaction};
use tiny_skia::Pixmap;
use winit::platform::macos::WindowAttributesExtMacOS;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

use crate::marks::Spot;
use crate::ui::pane::{Kind, native_position, native_size};

pub struct Present {
    main: MainThreadMarker,
    view: Retained<NSView>,
    window: Retained<NSWindow>,
    layer: Retained<CALayer>,
    blur: Option<Retained<NSVisualEffectView>>,
}

pub fn clear_glass() -> bool {
    !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}

fn image(canvas: &Pixmap) -> Option<objc2_core_foundation::CFRetained<CGImage>> {
    let (wide, tall) = (canvas.width() as usize, canvas.height() as usize);
    let held = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(canvas.data())))?;
    let space = CGColorSpace::new_device_rgb()?;
    unsafe { CGImage::new(wide, tall, 8, 32, wide * 4, Some(&space), CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0), Some(&held), std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault) }
}

impl Present {
    pub fn wanted(look: WindowAttributes, _kind: Kind) -> WindowAttributes {
        look.with_has_shadow(false).with_accepts_first_mouse(true)
    }

    pub fn new(window: &Window, kind: Kind) -> Result<Self, String> {
        let main = MainThreadMarker::new().ok_or("Windows can only be made on the main thread")?;
        let RawWindowHandle::AppKit(held) = window.window_handle().map_err(|error| error.to_string())?.as_raw() else { return Err("The window has no handle".into()) };
        let view: Retained<NSView> = unsafe { Retained::retain(held.ns_view.as_ptr().cast()) }.ok_or("The window has no view")?;
        let own = view.window().ok_or("The view has no window")?;
        view.setWantsLayer(true);
        let layer = CALayer::new();
        layer.setZPosition(1.0);
        view.layer().ok_or("The view has no layer")?.addSublayer(&layer);
        own.setOpaque(false);
        own.setBackgroundColor(Some(&NSColor::clearColor()));
        if kind != Kind::Settings {
            own.setLevel(NSStatusWindowLevel);
            own.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle);
        }
        if kind == Kind::Float {
            own.setIgnoresMouseEvents(true);
        }
        Ok(Self { main, view, window: own, layer, blur: None })
    }

    pub fn show(&mut self, _window: &Window, canvas: &Pixmap, opacity: f32) {
        let Some(picture) = image(canvas) else { return };
        let scale = self.window.backingScaleFactor();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer.setFrame(CGRect::new(CGPoint::ZERO, CGSize::new(canvas.width() as f64 / scale, canvas.height() as f64 / scale)));
        self.layer.setContentsScale(scale);
        unsafe { self.layer.setContents(Some(picture.as_ref())) };
        CATransaction::commit();
        self.window.setAlphaValue(opacity as f64);
    }

    pub fn place(&mut self, window: &Window, at: Spot) {
        window.set_outer_position(native_position(at));
    }

    pub fn size(&mut self, window: &Window, size: (u32, u32)) {
        let _ = window.request_inner_size(native_size(size, self.window.backingScaleFactor() as f32));
    }

    pub fn appear(&mut self, _window: &Window) {
        self.window.orderFrontRegardless();
    }

    pub fn vanish(&mut self, _window: &Window) {
        self.window.orderOut(None);
    }

    pub fn id(&self) -> Option<crate::os::Window> {
        Some(self.window.windowNumber() as crate::os::Window)
    }

    pub fn takes_focus(&mut self, _window: &Window, _on: bool) {}

    pub fn glass(&mut self, _window: &Window, inner: Option<(Rect, f32)>) {
        let Some((rect, radius)) = inner else {
            if let Some(old) = self.blur.take() {
                old.removeFromSuperview();
            }
            return;
        };
        let Some(above) = (unsafe { self.view.superview() }) else { return };
        let blur = self.blur.get_or_insert_with(|| {
            let made = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(self.main), CGRect::ZERO);
            made.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            made.setMaterial(NSVisualEffectMaterial::HUDWindow);
            made.setState(NSVisualEffectState::Active);
            made.setWantsLayer(true);
            above.addSubview_positioned_relativeTo(&made, NSWindowOrderingMode::Below, Some(&self.view));
            made
        });
        let scale = self.window.backingScaleFactor();
        let inner = rect.shrink(1.0);
        let whole = above.bounds().size.height;
        let bottom = whole - inner.max.y as f64 / scale;
        blur.setFrame(CGRect::new(CGPoint::new(inner.min.x as f64 / scale, bottom), CGSize::new(inner.width() as f64 / scale, inner.height() as f64 / scale)));
        if let Some(layer) = blur.layer() {
            layer.setCornerRadius((radius - 1.0) as f64 / scale);
            layer.setMasksToBounds(true);
        }
    }

    pub fn keep_in_front(&mut self, _window: &Window) {}
}
