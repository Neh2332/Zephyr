use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use egui::epaint::PaintCallback;
use egui::{Color32, Painter, Rect, pos2, vec2};
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, PixmapMut, PixmapPaint, PixmapRef, Point, RadialGradient, Shader, SpreadMode,
    Stroke, SweepGradient, Transform,
};

use super::raster::Art;
use crate::tables::ui::{ACCENT, BRIGHT, ICONS, ON_ACCENT, THEMES};

pub const POINTER: f32 = 40.0;
pub const TIP: f32 = 8.0;

macro_rules! theme {
    ($($name:ident),*) => {
        #[derive(Clone, Copy, PartialEq)]
        pub struct Theme { pub dark: bool, $(pub $name: Color32),* }

        impl Theme {
            fn made(name: &str) -> Self {
                let held = &THEMES.iter().find(|one| one.0 == name).unwrap_or(&THEMES[0]).1;
                let find = |key: &str| color(held.iter().find(|one| one.0 == key).map_or("#000000", |one| one.1));
                Self { dark: name != "Light", $($name: find(stringify!($name))),* }
            }
        }
    };
}

theme!(base, glass, sheen, rim, glow, raised, press, line, text, second, muted, faint, strong, accent, bright);

static DARK: LazyLock<Theme> = LazyLock::new(|| Theme::made("Dark"));
static LIGHT: LazyLock<Theme> = LazyLock::new(|| Theme::made("Light"));
pub static ON: LazyLock<Color32> = LazyLock::new(|| color(ON_ACCENT));
pub static WARM: LazyLock<Color32> = LazyLock::new(|| color(ACCENT));
pub static LIT: LazyLock<Color32> = LazyLock::new(|| color(BRIGHT));

pub fn theme(name: &str) -> &'static Theme {
    if name == "Light" { &LIGHT } else { &DARK }
}

pub fn color(hex: &str) -> Color32 {
    let bits = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let alpha = if hex.len() > 7 { (bits >> 24) as u8 } else { 255 };
    Color32::from_rgba_unmultiplied((bits >> 16) as u8, (bits >> 8) as u8, bits as u8, alpha)
}

pub fn faded(color: Color32, share: f32) -> Color32 {
    color.gamma_multiply(share.clamp(0.0, 1.0))
}

fn ink(color: Color32, strength: f32) -> Color {
    let [red, green, blue, alpha] = color.to_srgba_unmultiplied();
    Color::from_rgba(red as f32 / 255.0, green as f32 / 255.0, blue as f32 / 255.0, (alpha as f32 / 255.0 * strength).clamp(0.0, 1.0)).unwrap_or(Color::TRANSPARENT)
}

fn plain(color: Color) -> Paint<'static> {
    Paint { shader: Shader::SolidColor(color), ..Paint::default() }
}

fn shaded(shader: Option<Shader<'static>>) -> Paint<'static> {
    Paint { shader: shader.unwrap_or(Shader::SolidColor(Color::TRANSPARENT)), ..Paint::default() }
}

fn stops(held: &[(f32, Color)]) -> Vec<GradientStop> {
    held.iter().map(|(spot, color)| GradientStop::new(*spot, *color)).collect()
}

fn across(from: egui::Pos2, to: egui::Pos2, held: &[(f32, Color)]) -> Paint<'static> {
    shaded(LinearGradient::new(Point::from_xy(from.x, from.y), Point::from_xy(to.x, to.y), stops(held), SpreadMode::Pad, Transform::identity()))
}

fn around(middle: egui::Pos2, reach: f32, held: &[(f32, Color)]) -> Paint<'static> {
    let middle = Point::from_xy(middle.x, middle.y);
    shaded(RadialGradient::new(middle, 0.0, middle, reach, stops(held), SpreadMode::Pad, Transform::identity()))
}

pub fn rounded(rect: Rect, radius: f32) -> Option<Path> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let (left, top, right, bottom, k) = (rect.min.x, rect.min.y, rect.max.x, rect.max.y, r * 0.447_715_24);
    let mut path = PathBuilder::new();
    path.move_to(left + r, top);
    path.line_to(right - r, top);
    path.cubic_to(right - k, top, right, top + k, right, top + r);
    path.line_to(right, bottom - r);
    path.cubic_to(right, bottom - k, right - k, bottom, right - r, bottom);
    path.line_to(left + r, bottom);
    path.cubic_to(left + k, bottom, left, bottom - k, left, bottom - r);
    path.line_to(left, top + r);
    path.cubic_to(left, top + k, left + k, top, left + r, top);
    path.close();
    path.finish()
}

fn fill(on: &mut PixmapMut, path: &Path, paint: &Paint, at: Transform) {
    on.fill_path(path, paint, FillRule::Winding, at, None);
}

fn round_stroke(width: f32) -> Stroke {
    Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }
}

pub fn art(painter: &Painter, rect: Rect, draw: impl Fn(&mut PixmapMut, Transform) + Send + Sync + 'static) {
    painter.add(PaintCallback { rect, callback: Arc::new(Art(Box::new(draw))) });
}

fn lighter(color: Color32, share: f32) -> Color32 {
    let side = |value: u8| (value as f32 * (1.0 + share)).min(255.0) as u8;
    Color32::from_rgb(side(color.r()), side(color.g()), side(color.b()))
}

pub fn accent(painter: &Painter, rect: Rect, radius: f32, lift: f32, strength: f32) {
    art(painter, rect.expand(1.0), move |on, at| {
        if let Some(path) = rounded(rect, radius) {
            fill(on, &path, &across(rect.min, rect.max, &[(0.0, ink(lighter(*LIT, 0.08 * lift), strength)), (1.0, ink(lighter(*WARM, 0.1 * lift), strength))]), at);
        }
    });
}

type Drawn = HashMap<(&'static str, [u8; 4], u32), Arc<Pixmap>>;

pub fn drawn(name: &'static str, color: Color32, side: u32) -> Option<Arc<Pixmap>> {
    static KEPT: LazyLock<Mutex<Drawn>> = LazyLock::new(Default::default);
    let key = (name, color.to_array(), side);
    let mut kept = KEPT.lock().unwrap_or_else(|held| held.into_inner());
    if let Some(found) = kept.get(&key) {
        return Some(found.clone());
    }
    let body = ICONS.iter().find(|one| one.0 == name)?.1;
    let [red, green, blue, _] = color.to_srgba_unmultiplied();
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"rgb({red},{green},{blue})\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{body}</svg>");
    let tree = resvg::usvg::Tree::from_str(&svg, &Default::default(), &Default::default()).ok()?;
    let mut picture = Pixmap::new(side, side)?;
    resvg::render(&tree, Transform::from_scale(side as f32 / 24.0, side as f32 / 24.0), &mut picture.as_mut());
    let picture = Arc::new(picture);
    kept.insert(key, picture.clone());
    Some(picture)
}

pub fn icon(painter: &Painter, rect: Rect, name: &'static str, color: Color32) {
    art(painter, rect, move |on, at| {
        let Some(picture) = drawn(name, color, (rect.width() * at.sx).round() as u32) else { return };
        let (x, y) = ((rect.min.x * at.sx + at.tx).round() as i32, (rect.min.y * at.sy + at.ty).round() as i32);
        on.draw_pixmap(x, y, (*picture).as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    });
}

fn shadow(on: &mut PixmapMut, body: Rect, radius: f32, reach: f32, at: Transform) {
    let scale = at.sx;
    let area = body.translate(vec2(0.0, 3.0));
    let (soft, near) = (reach / 2.6, 2.5);
    let table: Vec<f32> = (0..=((2.0 * reach + 2.0) * 4.0) as usize).map(|step| {
        let away = step as f32 / 4.0 - reach;
        let spread = |width: f32| 1.0 / (1.0 + (1.6 * away / width).exp());
        let fade = ((reach - 1.0 - away) / 6.0).clamp(0.0, 1.0);
        (0.3 * spread(soft) + 0.16 * spread(near)) * fade * 255.0
    }).collect();
    let side = |value: f32, most: u32| (value.max(0.0) as u32).min(most);
    let (left, right) = (side((area.min.x - reach) * scale + at.tx, on.width()), side((area.max.x + reach) * scale + at.tx + 1.0, on.width()));
    let (top, bottom) = (side((area.min.y - reach) * scale + at.ty, on.height()), side((area.max.y + reach) * scale + at.ty + 1.0, on.height()));
    let core = body.shrink(radius.max(2.0));
    let (middle, half) = (area.center(), area.size() / 2.0 - vec2(radius, radius));
    let wide = on.width();
    let data = on.data_mut();
    for y in top..bottom {
        let down = (y as f32 + 0.5 - at.ty) / scale;
        let inner_row = down > core.min.y && down < core.max.y;
        for x in left..right {
            let over = (x as f32 + 0.5 - at.tx) / scale;
            if inner_row && over > body.min.x + 2.0 && over < body.max.x - 2.0 {
                continue;
            }
            let (dx, dy) = ((over - middle.x).abs() - half.x, (down - middle.y).abs() - half.y);
            let away = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
            let Some(strength) = table.get(((away + reach).max(0.0) * 4.0) as usize) else { continue };
            data[((y * wide + x) * 4 + 3) as usize] = *strength as u8;
        }
    }
}

#[derive(Clone, Copy)]
pub struct Glass {
    pub body: Rect,
    pub radius: f32,
    pub reach: f32,
    pub clear: bool,
    pub energy: f32,
    pub turn: Option<f32>,
}

pub fn panel(painter: &Painter, glass: Glass, theme: &'static Theme) {
    art(painter, glass.body.expand(glass.reach + 4.0), move |on, at| paint_panel(on, glass, theme, at));
}

pub fn paint_panel(on: &mut PixmapMut, glass: Glass, theme: &Theme, at: Transform) {
    let Glass { body, radius, reach, clear, energy, turn } = glass;
    let Some(path) = rounded(body, radius) else { return };
    if reach > 0.0 {
        shadow(on, body, radius, reach, at);
        fill(on, &path, &Paint { blend_mode: BlendMode::DestinationOut, ..plain(Color::BLACK) }, at);
    }
    fill(on, &path, &plain(ink(if clear { theme.glass } else { theme.base }, 1.0)), at);
    let warm = |strength: f32| ink(theme.accent, strength.min(1.0));
    fill(on, &path, &around(body.min + vec2(26.0, 26.0), 260.0 + 160.0 * energy, &[(0.0, warm(0.17 + 0.4 * energy)), (0.45, warm(0.06 + 0.16 * energy)), (1.0, warm(0.0))]), at);
    fill(on, &path, &across(body.min, pos2(body.min.x, body.min.y + body.height().min(56.0)), &[(0.0, ink(theme.sheen, 1.0)), (1.0, Color::from_rgba8(255, 255, 255, 0))]), at);
    let edge = across(body.min, pos2(body.min.x + body.width().min(160.0) * 0.3, body.max.y), &[(0.0, ink(theme.rim, 1.0)), (0.4, ink(theme.line, 1.0)), (1.0, ink(theme.glow, 1.0))]);
    if let Some(line) = rounded(body.shrink(0.5), radius - 0.5) {
        on.stroke_path(&line, &edge, &Stroke::default(), at, None);
    }
    if let Some(turn) = turn && let Some(line) = rounded(body.shrink(0.9), radius - 0.9) {
        let light = [(0.0, 1.0), (0.1, 0.55), (0.28, 0.0), (0.5, 0.0), (0.6, 0.5), (0.68, 0.0), (0.98, 0.0), (1.0, 1.0)].map(|(spot, strength)| (spot, ink(theme.bright, strength)));
        let middle = Point::from_xy(body.center().x, body.center().y);
        let shader = SweepGradient::new(middle, 0.0, 360.0, stops(&light), SpreadMode::Pad, Transform::from_rotate_at(turn * 360.0, middle.x, middle.y));
        on.stroke_path(&line, &shaded(shader), &Stroke { width: 1.8, ..Stroke::default() }, at, None);
    }
}

fn mask_of(on: &PixmapMut, draw: impl Fn(&mut Mask)) -> Option<Mask> {
    let mut mask = Mask::new(on.width(), on.height())?;
    draw(&mut mask);
    Some(mask)
}

struct Tube<'a> {
    lines: Vec<(&'a Path, Stroke)>,
    solid: Option<&'a Path>,
}

impl Tube<'_> {
    fn mask(&self, on: &PixmapMut, wider: f32, at: Transform) -> Option<Mask> {
        mask_of(on, |mask| {
            if let Some(solid) = self.solid {
                mask.fill_path(solid, FillRule::Winding, true, at);
            }
            for (line, stroke) in &self.lines {
                let dash = stroke.dash.clone();
                let drawn = dash.and_then(|dash| line.dash(&dash, at.sx));
                let held = Stroke { width: stroke.width + wider, dash: None, ..stroke.clone() };
                if let Some(shape) = drawn.as_ref().unwrap_or(line).stroke(&held, at.sx) {
                    mask.fill_path(&shape, FillRule::Winding, true, at);
                }
            }
        })
    }

    fn paint(&self, on: &mut PixmapMut, drop: f32, layers: i32, fill: &Paint, rim: &Paint, gloss: Option<&Paint>, at: Transform) {
        let Some(area) = tiny_skia::Rect::from_xywh(0.0, 0.0, on.width() as f32, on.height() as f32) else { return };
        let shift = at.pre_translate(0.0, drop);
        let layers: Vec<i32> = (1..=layers).rev().step_by(2).collect();
        for width in layers {
            if let Some(mask) = self.mask(on, width as f32, shift) {
                on.fill_rect(area, &plain(Color::from_rgba8(30, 10, 4, 12)), Transform::identity(), Some(&mask));
            }
        }
        let Some(body) = self.mask(on, 0.0, at) else { return };
        on.fill_rect(area, &Paint { blend_mode: BlendMode::DestinationOut, ..plain(Color::BLACK) }, Transform::identity(), Some(&body));
        let whole = whole(on, at);
        on.fill_rect(whole, fill, at, Some(&body));
        if let Some(gloss) = gloss {
            on.fill_rect(whole, gloss, at, Some(&body));
        }
        let (Some(mut ring), Some(inner)) = (self.mask(on, 1.0, at), self.mask(on, -1.0, at)) else { return };
        for (outer, inner) in ring.data_mut().iter_mut().zip(inner.data()) {
            *outer = (*outer as u32 * (255 - *inner as u32) / 255) as u8;
        }
        on.fill_rect(whole, rim, at, Some(&ring));
    }
}

fn whole(on: &PixmapMut, at: Transform) -> tiny_skia::Rect {
    let (x, y) = (-at.tx / at.sx - 1.0, -at.ty / at.sy - 1.0);
    tiny_skia::Rect::from_xywh(x, y, on.width() as f32 / at.sx + 2.0, on.height() as f32 / at.sy + 2.0).unwrap_or(tiny_skia::Rect::from_xywh(0.0, 0.0, 1.0, 1.0).unwrap())
}

fn cream(strength: f32) -> Color {
    Color::from_rgba8(255, 250, 246, strength as u8)
}

pub fn pointer(on: &mut PixmapMut, spot: egui::Pos2, size: f32, scale: f32) {
    static KEPT: LazyLock<Mutex<HashMap<u32, Arc<Pixmap>>>> = LazyLock::new(Default::default);
    let picture = {
        let mut kept = KEPT.lock().unwrap_or_else(|held| held.into_inner());
        let made = kept.entry((scale * 100.0) as u32).or_insert_with(|| Arc::new(glass_pointer(scale)));
        made.clone()
    };
    let paint = PixmapPaint { quality: if size == 1.0 { FilterQuality::Nearest } else { FilterQuality::Bilinear }, ..PixmapPaint::default() };
    let (x, y) = (spot.x * scale, spot.y * scale);
    on.draw_pixmap(0, 0, (*picture).as_ref(), &paint, Transform::from_translate(-TIP * scale, -TIP * scale).post_scale(size, size).post_translate(x, y), None);
}

fn glass_pointer(scale: f32) -> Pixmap {
    let side = (POINTER * scale).round().max(1.0) as u32;
    let mut picture = Pixmap::new(side, side).expect("a pointer has a size");
    let mut slim = PathBuilder::new();
    slim.move_to(1.6, 1.8);
    for (x, y) in [(7.6, 20.4), (10.6, 12.3), (18.6, 9.0)] {
        slim.line_to(x, y);
    }
    slim.close();
    let slim = slim.finish().expect("a pointer has a shape");
    let tube = Tube { lines: vec![(&slim, round_stroke(2.6))], solid: Some(&slim) };
    let fill = across(pos2(0.0, 0.0), pos2(13.0, 18.0), &[(0.0, ink(color("#a8ffc2a4"), 1.0)), (0.45, ink(color("#b8f3946b"), 1.0)), (1.0, ink(color("#ccdc6a40"), 1.0))]);
    let shine = around(pos2(3.0, 3.0), 12.0, &[(0.0, Color::from_rgba8(255, 255, 255, 165)), (1.0, Color::from_rgba8(255, 255, 255, 0))]);
    let rim = across(pos2(0.0, 0.0), pos2(12.0, 18.0), &[(0.0, cream(255.0)), (0.5, cream(215.0)), (1.0, cream(235.0))]);
    tube.paint(&mut picture.as_mut(), 1.5, 8, &fill, &rim, Some(&shine), Transform::from_scale(scale, scale).pre_translate(TIP, TIP));
    picture
}

pub fn ripple(on: &mut PixmapMut, spot: egui::Pos2, part: f32, at: Transform) {
    let (away, reach) = ((1.0 - part).powf(1.5), 5.0 + 17.0 * (1.0 - (1.0 - part).powi(3)));
    let Some(ring) = PathBuilder::from_circle(spot.x, spot.y, reach) else { return };
    fill(on, &ring, &around(spot, reach, &[(0.0, 0.05), (0.7, 0.16), (1.0, 0.42)].map(|(place, strength)| (place, ink(*LIT, strength * away)))), at);
    on.stroke_path(&ring, &plain(cream(230.0 * away)), &Stroke { width: 1.1, ..Stroke::default() }, at, None);
}

pub fn app_icon(side: u32) -> Pixmap {
    let mut picture = Pixmap::new(side, side).expect("an icon has a size");
    let at = Transform::from_scale(side as f32 / 256.0, side as f32 / 256.0);
    if let Some(back) = rounded(Rect::from_min_size(pos2(8.0, 8.0), vec2(240.0, 240.0)), 56.0) {
        fill(&mut picture.as_mut(), &back, &plain(ink(DARK.base, 1.0)), at);
    }
    let mut arrow = PathBuilder::new();
    arrow.move_to(0.0, 0.0);
    for (x, y) in [(0.0, 21.0), (5.6, 16.2), (9.4, 25.0), (13.2, 23.4), (9.5, 14.8), (16.6, 14.4)] {
        arrow.line_to(x, y);
    }
    arrow.close();
    if let Some(arrow) = arrow.finish() {
        let at = at.pre_translate(76.0, 48.0).pre_scale(6.4, 6.4);
        fill(&mut picture.as_mut(), &arrow, &plain(ink(*WARM, 1.0)), at);
        picture.as_mut().stroke_path(&arrow, &plain(Color::WHITE), &round_stroke(2.2), at, None);
    }
    picture
}


pub enum Mark {
    Circle(egui::Pos2, f32),
    Box(Rect),
    Arrow(egui::Pos2, egui::Pos2),
}

pub fn mark(on: &mut PixmapMut, mark: &Mark, part: f32, width: f32, at: Transform) {
    let (mut line, mut head) = (PathBuilder::new(), None);
    match mark {
        Mark::Circle(middle, reach) => line.push_circle(middle.x, middle.y, *reach),
        Mark::Box(rect) => {
            let Some(path) = rounded(*rect, 12.0) else { return };
            line.push_path(&path);
        }
        Mark::Arrow(a, b) => {
            let bend = pos2((a.x + b.x) / 2.0 + (b.y - a.y) * 0.16, (a.y + b.y) / 2.0 + (a.x - b.x) * 0.16);
            line.move_to(a.x, a.y);
            line.quad_to(bend.x, bend.y, b.x, b.y);
            let angle = (b.y - bend.y).atan2(b.x - bend.x);
            let mut path = PathBuilder::new();
            path.move_to(b.x + (angle + 2.55).cos() * 17.0, b.y + (angle + 2.55).sin() * 17.0);
            path.line_to(b.x, b.y);
            path.line_to(b.x + (angle - 2.55).cos() * 17.0, b.y + (angle - 2.55).sin() * 17.0);
            head = path.finish();
        }
    }
    let Some(line) = line.finish() else { return };
    let area = line.bounds();
    let area = Rect::from_min_max(pos2(area.left(), area.top()), pos2(area.right(), area.bottom()));
    if !matches!(mark, Mark::Arrow(..)) {
        let tint = [(0.0, 0.0), (0.6, 0.03), (1.0, 0.13)].map(|(place, strength)| (place, ink(*LIT, strength * part)));
        fill(on, &line, &around(area.center(), area.width().max(area.height()) / 2.0, &tint), at);
    }
    let mut shaft = round_stroke(width);
    if part < 1.0 {
        let length = length_of(&line);
        shaft.dash = tiny_skia::StrokeDash::new(vec![(length * part).max(0.01), length * 2.0], 0.0);
    }
    let mut lines = vec![(&line, shaft)];
    if let Some(head) = head.as_ref().filter(|_| part > 0.85) {
        lines.push((head, round_stroke(width)));
    }
    let area = area.expand(width);
    let fill = across(area.min, area.max, &[(0.0, ink(color("#d0ffc2a4"), 1.0)), (0.5, ink(color("#d0f3946b"), 1.0)), (1.0, ink(color("#dcdc6a40"), 1.0))]);
    let rim = across(area.min, area.max, &[(0.0, cream(255.0)), (0.5, cream(190.0)), (1.0, cream(235.0))]);
    Tube { lines, solid: None }.paint(on, 2.0, 11, &fill, &rim, None, at);
}

fn length_of(path: &Path) -> f32 {
    let (mut long, mut last) = (0.0, Point::zero());
    for piece in path.segments() {
        use tiny_skia::PathSegment::*;
        let mut walk = |spots: &[Point]| {
            let from = last;
            let mut before = from;
            for step in 1..=24 {
                let part = step as f32 / 24.0;
                let mut held: Vec<Point> = std::iter::once(from).chain(spots.iter().copied()).collect();
                while held.len() > 1 {
                    held = held.windows(2).map(|pair| Point::from_xy(pair[0].x + (pair[1].x - pair[0].x) * part, pair[0].y + (pair[1].y - pair[0].y) * part)).collect();
                }
                long += (held[0] - before).length();
                before = held[0];
            }
            last = before;
        };
        match piece {
            MoveTo(to) => last = to,
            LineTo(to) => walk(&[to]),
            QuadTo(by, to) => walk(&[by, to]),
            CubicTo(one, two, to) => walk(&[one, two, to]),
            Close => {}
        }
    }
    long
}

pub fn picture_in(on: &mut PixmapMut, picture: PixmapRef, place: Rect, radius: f32, strength: f32, at: Transform) {
    let Some(mask) = rounded(place, radius).and_then(|path| mask_of(on, |mask| mask.fill_path(&path, FillRule::Winding, true, at))) else { return };
    let fit = Transform::from_scale(place.width() / picture.width() as f32, place.height() / picture.height() as f32).post_translate(place.min.x, place.min.y).post_concat(at);
    on.draw_pixmap(0, 0, picture, &PixmapPaint { opacity: strength, quality: FilterQuality::Bilinear, ..PixmapPaint::default() }, fit, Some(&mask));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_colours_are_read_with_their_strength() {
        assert_eq!(color("#ff9d72"), Color32::from_rgb(255, 157, 114));
        assert_eq!(color("#80ffffff").a(), 128);
        assert!(theme("Dark").dark && !theme("Light").dark && theme("Light").base == color("#fbf7f3"));
    }

    #[test]
    fn every_icon_can_be_drawn() {
        for (name, _) in ICONS {
            let picture = drawn(name, Color32::WHITE, 24).unwrap();
            assert!(picture.pixels().iter().any(|one| one.alpha() > 200), "{name}");
        }
        assert!(app_icon(64).pixel(32, 28).unwrap().alpha() == 255);
    }

    #[test]
    fn a_line_is_measured_along_its_bends() {
        let mut path = PathBuilder::new();
        path.push_circle(50.0, 50.0, 10.0);
        assert!((length_of(&path.finish().unwrap()) - 62.8).abs() < 0.5);
    }
}
