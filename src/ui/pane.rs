use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::epaint::text::{FallbackRequest, FontInsert};
use egui::{FontData, FontDefinitions, FontFamily, FontId, RawInput, Ui, ViewportId, pos2, vec2};
use egui_winit::winit;
use tiny_skia::{Color, Pixmap};
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize, Position, Size};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::{Window, WindowAttributes, WindowLevel};

use super::Wake;
use super::paint::Theme;
use super::present::Present;
use super::raster::Raster;
use crate::marks::Spot;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Bar,
    Float,
    Card,
    Settings,
}

pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

fn fonts() -> FontDefinitions {
    let mut held = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8], family: FontFamily| {
        held.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        let mut all = vec![name.to_string()];
        all.extend(held.families.get(&FontFamily::Proportional).into_iter().flatten().filter(|one| !one.starts_with("inter")).cloned());
        held.families.insert(family, all);
    };
    add("inter-500", include_bytes!("../assets/fonts/inter-500.ttf"), medium());
    add("inter-600", include_bytes!("../assets/fonts/inter-600.ttf"), bold());
    add("inter-400", include_bytes!("../assets/fonts/inter-400.ttf"), FontFamily::Proportional);
    held
}

pub fn dress(ctx: &egui::Context, theme: &Theme) {
    let theme = *theme;
    ctx.all_styles_mut(|style| {
        let look = &mut style.visuals;
        look.dark_mode = theme.dark;
        look.override_text_color = Some(theme.text);
        look.weak_text_color = Some(theme.muted);
        look.selection.bg_fill = *super::paint::WARM;
        look.selection.stroke = egui::Stroke::new(1.0, *super::paint::ON);
        look.text_cursor.stroke = egui::Stroke::new(1.5, theme.strong);
        look.window_fill = theme.base;
        look.window_stroke = egui::Stroke::new(1.0, theme.line);
        look.panel_fill = egui::Color32::TRANSPARENT;
        look.popup_shadow = egui::Shadow::NONE;
        look.window_shadow = egui::Shadow::NONE;
        look.menu_corner_radius = 12.into();
        look.extreme_bg_color = egui::Color32::TRANSPARENT;
        for one in [&mut look.widgets.noninteractive, &mut look.widgets.inactive, &mut look.widgets.hovered, &mut look.widgets.active, &mut look.widgets.open] {
            one.bg_fill = theme.press;
            one.weak_bg_fill = theme.press;
            one.fg_stroke.color = theme.press;
        }
        style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
        style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.0));
        style.interaction.selectable_labels = false;
        style.interaction.tooltip_delay = 0.6;
        style.spacing.item_spacing = vec2(0.0, 0.0);
        style.spacing.scroll = egui::style::ScrollStyle::floating();
        style.spacing.scroll.bar_width = 6.0;
        style.spacing.scroll.floating_width = 4.0;
        style.spacing.scroll.foreground_color = false;
    });
}

pub struct Face {
    pub ctx: egui::Context,
    raster: Raster,
    pub canvas: Pixmap,
}

impl Face {
    pub fn new(theme: &Theme) -> Self {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts());
        ctx.add_font_provider(Arc::new(|wanted: &FallbackRequest<'_>| font_with(wanted.cluster.chars().next()?)));
        dress(&ctx, theme);
        Self { ctx, raster: Raster::default(), canvas: Pixmap::new(1, 1).expect("one pixel") }
    }

    pub fn paint(&mut self, mut raw: RawInput, size: (u32, u32), scale: f32, ui: impl FnMut(&mut Ui)) -> (egui::PlatformOutput, Duration) {
        raw.screen_rect = Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(size.0 as f32, size.1 as f32) / scale));
        raw.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
        let mut out = self.ctx.run_ui(raw, ui);
        self.raster.take(&out.textures_delta);
        let parts = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        if (self.canvas.width(), self.canvas.height()) != size && let Some(fresh) = Pixmap::new(size.0.max(1), size.1.max(1)) {
            self.canvas = fresh;
        }
        self.canvas.fill(Color::TRANSPARENT);
        self.raster.paint(&mut self.canvas, &parts, out.pixels_per_point);
        self.raster.forget(&out.textures_delta);
        out.textures_delta.clear();
        (out.platform_output, out.viewport_output.get(&ViewportId::ROOT).map_or(Duration::MAX, |one| one.repaint_delay))
    }
}

fn font_with(wanted: char) -> Option<FontInsert> {
    static ALL: std::sync::LazyLock<resvg::usvg::fontdb::Database> = std::sync::LazyLock::new(|| {
        let mut held = resvg::usvg::fontdb::Database::new();
        held.load_system_fonts();
        held
    });
    use resvg::usvg::fontdb::Style;
    let plain = |face: &&resvg::usvg::fontdb::FaceInfo| face.style == Style::Normal && face.weight.0 == 400;
    let face = ALL.faces().filter(plain).find(|face| has(&ALL, face.id, wanted)).or_else(|| ALL.faces().find(|face| has(&ALL, face.id, wanted)))?;
    ALL.with_face_data(face.id, |bytes, index| {
        let mut data = FontData::from_owned(bytes.to_vec());
        data.index = index;
        FontInsert::new(&face.post_script_name, data, Vec::new())
    })
}

fn has(all: &resvg::usvg::fontdb::Database, id: resvg::usvg::fontdb::ID, wanted: char) -> bool {
    all.with_face_data(id, |bytes, index| ttf_parser::Face::parse(bytes, index).is_ok_and(|face| face.glyph_index(wanted).is_some())).unwrap_or(false)
}

pub struct Pane {
    pub window: Arc<Window>,
    pub face: Face,
    state: egui_winit::State,
    present: Present,
    pub kind: Kind,
    pub at: Spot,
    pub size: (u32, u32),
    pub scale: f32,
    pub shown: bool,
    pub opacity: f32,
    pub next: Option<Instant>,
}

pub fn units(scale: f32) -> f32 {
    if cfg!(target_os = "macos") { 1.0 } else { scale }
}

fn position(at: Spot) -> Position {
    if cfg!(target_os = "macos") { LogicalPosition::new(at.0, at.1).into() } else { PhysicalPosition::new(at.0, at.1).into() }
}

fn sized(size: (u32, u32), scale: f32) -> Size {
    if cfg!(target_os = "macos") { LogicalSize::new(size.0 as f32 / scale, size.1 as f32 / scale).into() } else { PhysicalSize::new(size.0, size.1).into() }
}

impl Pane {
    pub fn new(wake: &EventLoopProxy<Wake>, on: &ActiveEventLoop, kind: Kind, title: &str, theme: &Theme, scale: f32, at: Spot, points: (f32, f32)) -> Result<Self, String> {
        let size = ((points.0 * scale).ceil() as u32, (points.1 * scale).ceil() as u32);
        let look = WindowAttributes::default().with_title(title).with_visible(false).with_decorations(false).with_transparent(true).with_active(false).with_resizable(false);
        let look = look.with_window_level(WindowLevel::AlwaysOnTop).with_position(position(at)).with_inner_size(sized(size, scale));
        let window = Arc::new(on.create_window(Present::wanted(look, kind)).map_err(|error| error.to_string())?);
        let face = Face::new(theme);
        let mut state = egui_winit::State::new(face.ctx.clone(), ViewportId::ROOT, &*window, Some(scale), None, None);
        if kind != Kind::Float {
            state.init_accesskit(on, &window, wake.clone());
        }
        let present = Present::new(&window, kind)?;
        Ok(Self { window, face, state, present, kind, at, size, scale, shown: false, opacity: 1.0, next: None })
    }

    pub fn event(&mut self, event: &WindowEvent) {
        if self.state.on_window_event(&self.window, event).repaint {
            self.soon();
        }
    }

    pub fn access(&mut self, event: egui_winit::accesskit_winit::WindowEvent) {
        use egui_winit::accesskit_winit::WindowEvent::*;
        match event {
            InitialTreeRequested => self.face.ctx.enable_accesskit(),
            ActionRequested(request) => self.state.on_accesskit_action_request(request),
            AccessibilityDeactivated => self.face.ctx.disable_accesskit(),
        }
        self.soon();
    }

    pub fn soon(&mut self) {
        self.next = Some(Instant::now());
    }

    pub fn due(&self, now: Instant) -> bool {
        self.next.is_some_and(|next| next <= now)
    }

    pub fn draw(&mut self, ui: impl FnMut(&mut Ui)) {
        self.next = None;
        let raw = self.state.take_egui_input(&self.window);
        let (out, wait) = self.face.paint(raw, self.size, self.scale, ui);
        self.state.handle_platform_output(&self.window, out);
        self.next = Instant::now().checked_add(wait.max(Duration::from_millis(7))).filter(|_| wait < Duration::from_secs(3600));
        self.show();
    }

    pub fn show(&mut self) {
        if self.shown {
            self.present.show(&self.window, &self.face.canvas, self.opacity);
        }
    }

    pub fn fade(&mut self, opacity: f32) {
        self.opacity = opacity;
        self.show();
    }

    pub fn canvas(&mut self) -> &mut Pixmap {
        if (self.face.canvas.width(), self.face.canvas.height()) != self.size && let Some(fresh) = Pixmap::new(self.size.0.max(1), self.size.1.max(1)) {
            self.face.canvas = fresh;
        }
        self.face.canvas.fill(Color::TRANSPARENT);
        &mut self.face.canvas
    }

    pub fn place(&mut self, at: Spot) {
        if at != self.at {
            self.at = at;
            self.present.place(&self.window, at);
        }
    }

    pub fn resize(&mut self, points: (f32, f32)) {
        self.set_size(((points.0 * self.scale).ceil() as u32, (points.1 * self.scale).ceil() as u32));
    }

    pub fn set_size(&mut self, size: (u32, u32)) {
        if size != self.size {
            self.size = size;
            self.present.size(&self.window, size);
            self.soon();
        }
    }

    pub fn rescale(&mut self, scale: f32) {
        if (scale - self.scale).abs() > 0.001 {
            let points = (self.size.0 as f32 / self.scale, self.size.1 as f32 / self.scale);
            self.scale = scale;
            self.resize(points);
        }
    }

    pub fn appear(&mut self) {
        if !self.shown {
            self.shown = true;
            self.present.show(&self.window, &self.face.canvas, self.opacity);
            self.present.appear(&self.window);
            self.present.place(&self.window, self.at);
            self.present.show(&self.window, &self.face.canvas, self.opacity);
        }
    }

    pub fn vanish(&mut self) {
        if self.shown {
            self.shown = false;
            self.present.vanish(&self.window);
        }
    }

    pub fn glass(&mut self, inner: Option<(egui::Rect, f32)>) {
        let scale = self.scale;
        self.present.glass(&self.window, inner.map(|(rect, radius)| (rect * scale, radius * scale)));
    }

    pub fn takes_focus(&mut self, on: bool) {
        self.present.takes_focus(&self.window, on);
    }

    pub fn come_forward(&mut self, os: &dyn crate::os::System) {
        if !cfg!(windows) {
            self.window.focus_window();
        }
        if let Some(id) = self.present.id() {
            os.raise(id);
        }
    }

    pub fn active(&self, os: &dyn crate::os::System) -> bool {
        self.window.has_focus() && (!cfg!(windows) || self.present.id() == Some(os.front()))
    }

    pub fn keep_in_front(&mut self) {
        if self.shown {
            self.present.keep_in_front(&self.window);
        }
    }
}

pub fn native_position(at: Spot) -> Position {
    position(at)
}

pub fn native_size(size: (u32, u32), scale: f32) -> Size {
    sized(size, scale)
}
