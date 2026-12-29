use std::collections::VecDeque;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align2, Color32, FontFamily, FontId, Id, Label, Pos2, Rect, Response, Sense, Stroke, Ui, WidgetInfo, WidgetText, Role, pos2, vec2};

use super::paint::{LIT, ON, Theme, WARM, accent, faded, icon};
use super::pane::bold;

#[derive(Clone, Copy)]
pub struct Type {
    pub size: f32,
    pub family: fn() -> FontFamily,
    pub color: Color32,
}

pub fn plain() -> FontFamily {
    FontFamily::Proportional
}

pub fn kind(size: f32, family: fn() -> FontFamily, color: Color32) -> Type {
    Type { size, family, color }
}

pub fn job(text: &str, look: Type, wide: f32) -> LayoutJob {
    LayoutJob {
        wrap: TextWrapping { max_width: wide, ..Default::default() },
        ..LayoutJob::single_section(text.into(), TextFormat { font_id: FontId::new(look.size, (look.family)()), color: look.color, line_height: Some((look.size * 1.3).round()), ..Default::default() })
    }
}

pub fn words(ui: &mut Ui, text: &str, look: Type) -> Response {
    let wide = ui.available_width();
    ui.add(Label::new(WidgetText::from(job(text, look, wide))).wrap())
}

pub fn words_at(ui: &mut Ui, spot: Pos2, side: Align2, text: &str, look: Type, wide: f32) -> Rect {
    let mut job = job(text, look, wide);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.fonts_mut(|held| held.layout_job(job));
    let rect = side.anchor_size(spot, galley.size());
    ui.painter().galley(rect.min, galley, look.color);
    rect
}

pub fn text_width(ui: &Ui, text: &str, look: Type) -> f32 {
    ui.fonts_mut(|held| held.layout_job(job(text, look, f32::INFINITY))).size().x
}

#[derive(Clone, Copy)]
pub struct Press<'a> {
    pub label: &'a str,
    pub picture: &'static str,
    pub words: &'a str,
    pub main: bool,
    pub on: bool,
    pub enabled: bool,
    pub size: f32,
    pub wide: f32,
}

impl<'a> Press<'a> {
    pub fn icon(label: &'a str, picture: &'static str) -> Self {
        Self { label, picture, words: "", main: false, on: false, enabled: true, size: 36.0, wide: 0.0 }
    }

    pub fn words(label: &'a str, words: &'a str) -> Self {
        Self { words, picture: "", ..Self::icon(label, "") }
    }

    pub fn main(self, main: bool) -> Self {
        Self { main, ..self }
    }

    pub fn on(self, on: bool) -> Self {
        Self { on, ..self }
    }

    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }

    pub fn size(self, size: f32) -> Self {
        Self { size, ..self }
    }

    pub fn wide(self, wide: f32) -> Self {
        Self { wide, ..self }
    }

    pub fn needed(&self, ui: &Ui) -> f32 {
        if self.words.is_empty() { self.size } else { text_width(ui, self.words, kind(13.0, bold, Color32::WHITE)) + 32.0 }
    }

    pub fn show(self, ui: &mut Ui, theme: &Theme) -> bool {
        let wide = if self.wide > 0.0 { self.wide } else { self.needed(ui) };
        let (rect, _) = ui.allocate_exact_size(vec2(wide, self.size), Sense::hover());
        self.show_in(ui, rect, theme)
    }

    pub fn show_in(self, ui: &mut Ui, rect: Rect, theme: &Theme) -> bool {
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let mut held = ui.interact(rect, ui.scope_id().with(("press", self.label, self.words)), sense);
        held.widget_info(|| WidgetInfo::labeled(Role::Button, self.enabled, self.label));
        if self.enabled {
            held = held.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        let lift = ui.ctx().animate_bool_with_time(held.id.with("lift"), held.hovered() && self.enabled, 0.12);
        let push = ui.ctx().animate_bool_with_time(held.id.with("push"), held.is_pointer_button_down_on(), 0.07);
        if ui.is_rect_visible(rect) {
            let body = rect.scale_from_center(1.0 - 0.08 * push).shrink(1.0);
            let round = body.height() / 2.0;
            let lit = (self.main || self.on) && self.enabled;
            if lit {
                accent(ui.painter(), body, round, lift, 1.0);
            } else {
                let strength = if self.words.is_empty() { lift } else { 0.55 + 0.45 * lift };
                ui.painter().rect_filled(body, round, faded(theme.press, strength));
            }
            if held.has_focus() {
                ui.painter().rect_stroke(body, round, Stroke::new(2.0, theme.strong), egui::StrokeKind::Middle);
            }
            let ink = if lit { *ON } else if !self.words.is_empty() || lift > 0.5 { theme.text } else { theme.second };
            if self.words.is_empty() {
                let side = (self.size / 2.0).round();
                icon(ui.painter(), Rect::from_center_size(rect.center(), vec2(side, side)), self.picture, if self.enabled { ink } else { theme.faint });
            } else {
                words_at(ui, rect.center(), Align2::CENTER_CENTER, self.words, kind(13.0, bold, if self.enabled { ink } else { theme.faint }), rect.width() - 28.0);
            }
        }
        if self.words.is_empty() {
            held = held.on_hover_text(self.label);
        }
        held.clicked()
    }
}

pub fn switch(ui: &mut Ui, theme: &Theme, label: &str, on: bool, enabled: bool) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(50.0, 30.0), Sense::hover());
    let held = ui.interact(rect, ui.scope_id().with(("switch", label)), if enabled { Sense::click() } else { Sense::hover() });
    held.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, label));
    let slid = ui.ctx().animate_bool_with_time(held.id, on, 0.16);
    let slid = 1.0 - (1.0 - slid).powi(3);
    let shown = if enabled { 1.0 } else { 0.45 };
    let track = Rect::from_min_size(rect.min + vec2(3.0, 3.0), vec2(44.0, 24.0));
    let paint = ui.painter();
    if held.has_focus() {
        paint.rect_stroke(track.expand(2.0), 14.0, Stroke::new(2.0, theme.strong), egui::StrokeKind::Middle);
    }
    paint.rect_filled(track, 12.0, faded(theme.muted, 0.4 * shown));
    if slid > 0.0 {
        accent(paint, track, 12.0, 0.0, slid * shown);
    }
    let knob = rect.min + vec2(15.0 + 20.0 * slid, 15.0);
    paint.circle_filled(knob + vec2(0.0, 1.0), 10.0, Color32::from_black_alpha((40.0 * shown) as u8));
    paint.circle_filled(knob, 10.0, faded(Color32::WHITE, shown));
    held.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

pub fn segments(ui: &mut Ui, theme: &Theme, label: &str, names: &[&'static str], chosen: &str) -> Option<&'static str> {
    let look = kind(13.0, bold, theme.text);
    let sizes: Vec<f32> = names.iter().map(|name| text_width(ui, name, look).ceil() + 26.0).collect();
    let (rect, _) = ui.allocate_exact_size(vec2(sizes.iter().sum::<f32>() + 6.0, 34.0), Sense::hover());
    ui.painter().rect_filled(rect, 10.0, theme.raised);
    let id = ui.scope_id().with(("segments", label));
    let starts: Vec<f32> = sizes.iter().scan(rect.min.x + 3.0, |left, wide| Some(std::mem::replace(left, *left + wide))).collect();
    if let Some(now) = names.iter().position(|name| *name == chosen) {
        let left = ui.ctx().animate_value_with_time(id.with("left"), starts[now] - rect.min.x, 0.16) + rect.min.x;
        let wide = ui.ctx().animate_value_with_time(id.with("wide"), sizes[now], 0.16);
        let thumb = Rect::from_min_size(pos2(left, rect.min.y + 3.0), vec2(wide, 28.0));
        ui.painter().rect_filled(thumb.translate(vec2(0.0, 1.0)), 8.0, Color32::from_black_alpha(34));
        ui.painter().rect_filled(thumb, 8.0, if theme.dark { Color32::from_rgba_unmultiplied(255, 240, 232, 77) } else { Color32::WHITE });
    }
    let mut picked = None;
    for (at, name) in names.iter().enumerate() {
        let one = Rect::from_min_size(pos2(starts[at], rect.min.y + 3.0), vec2(sizes[at], 28.0));
        let held = ui.interact(one, id.with(at), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        held.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, *name == chosen, format!("{label}: {name}")));
        if held.has_focus() {
            ui.painter().rect_stroke(one, 8.0, Stroke::new(2.0, theme.strong), egui::StrokeKind::Inside);
        }
        words_at(ui, one.center(), Align2::CENTER_CENTER, name, Type { color: if *name == chosen { theme.text } else { theme.second }, ..look }, f32::INFINITY);
        if held.clicked() && *name != chosen {
            picked = Some(*name);
        }
    }
    picked
}

pub fn meter(ui: &mut Ui, theme: &Theme, label: &str, share: f32) {
    let (rect, held) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    held.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, format!("{label}, {:.0}%", share * 100.0)));
    ui.painter().rect_filled(rect, 4.0, theme.press);
    if share > 0.0 {
        let body = Rect::from_min_size(rect.min, vec2((rect.width() * share.min(1.0)).max(8.0), 8.0));
        accent(ui.painter(), body, 4.0, 0.0, 1.0);
    }
}

pub fn field(ui: &mut Ui, theme: &Theme, id: Id, rect: Rect, text: &mut String, hint: &str, name: &str, most: usize, secret: bool) -> Response {
    let line = if ui.memory(|held| held.has_focus(id)) { *WARM } else { theme.line };
    ui.painter().rect(rect, 12.0, theme.raised, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    let edit = egui::TextEdit::singleline(text).id(id).frame(egui::Frame::NONE).char_limit(most).password(secret).hint_text(egui::RichText::new(hint).color(theme.muted)).align(Align2::LEFT_CENTER).desired_width(f32::INFINITY);
    let held = ui.put(rect.shrink2(vec2(10.0, 4.0)), edit);
    held.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, name));
    held
}

#[derive(Clone)]
pub struct Wave {
    levels: VecDeque<f32>,
    thick: f32,
    name: &'static str,
}

impl Wave {
    pub fn new(bars: usize, thick: f32, name: &'static str) -> Self {
        Self { levels: VecDeque::from(vec![0.0; bars]), thick, name }
    }

    pub fn feed(&mut self, level: f32) {
        let loud = (level.max(0.0).sqrt() * 2.6).min(1.0);
        self.levels.pop_front();
        self.levels.push_back(if loud < 0.09 { 0.0 } else { loud });
    }

    pub fn clear(&mut self) {
        self.levels.iter_mut().for_each(|one| *one = 0.0);
    }

    pub fn show_in(&self, ui: &mut Ui, rect: Rect) {
        let held = ui.interact(rect, ui.scope_id().with(("wave", self.name)), Sense::hover());
        held.widget_info(|| WidgetInfo::labeled(Role::Image, true, self.name));
        let (count, middle) = (self.levels.len() as f32, rect.center().y);
        let step = rect.width() / count;
        for (place, level) in self.levels.iter().enumerate() {
            let near = place as f32 / count;
            let color = if *level > 0.0 { faded(*LIT, 0.35 + 0.65 * near) } else { faded(*WARM, 0.3 + 0.25 * near) };
            let tall = self.thick + level * (rect.height() - self.thick - 2.0);
            let spot = pos2(rect.min.x + (place as f32 + 0.5) * step, middle);
            ui.painter().rect_filled(Rect::from_center_size(spot, vec2(self.thick, tall)), self.thick / 2.0, color);
        }
    }
}
