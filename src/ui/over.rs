use std::time::{Duration, Instant};

use egui::{Pos2, Rect, Ui, pos2, vec2};
use egui_winit::winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use tiny_skia::{Pixmap, Transform};

use super::Wake;
use super::motion::{LIVELY, smooth};
use super::paint::{Glass, Mark, Theme, app_icon, mark, panel, picture_in, pointer, ripple};
use super::pane::{Kind, Pane, medium, units};
use super::widgets::{Press, job, kind};
use crate::marks::along;
use crate::pc::Shape;

type Dot = (f64, f64);

const RING: f32 = 0.38;
const ARRIVE: f32 = 0.45;
const FADE: f32 = 0.5;
const TUBE: f32 = 6.0;
const HALO: f32 = 20.0;
const SPAN: f32 = 96.0;
pub const LASTS: Duration = Duration::from_secs(30);

fn carry(part: f64) -> f64 {
    part - 6.0 * part.powi(3) + 8.0 * part.powi(4) - 3.0 * part.powi(5)
}

pub struct Pointer {
    pub spot: Dot,
    start: Dot,
    goal: Dot,
    began: Instant,
    seconds: f64,
    bend: f64,
    speed: Dot,
    pushed: Dot,
    pub active: bool,
    pub moving: bool,
    pressed: Option<Instant>,
    pane: Option<Pane>,
    drawn: f32,
}

impl Pointer {
    pub fn new(spot: Dot) -> Self {
        Self { spot, start: spot, goal: spot, began: Instant::now(), seconds: 0.0, bend: 0.0, speed: (0.0, 0.0), pushed: (0.0, 0.0), active: false, moving: false, pressed: None, pane: None, drawn: 0.0 }
    }

    pub fn travel(&mut self, goal: Dot, seconds: f64, straight: bool) {
        self.pushed = if self.moving { self.speed } else { (0.0, 0.0) };
        (self.start, self.goal, self.began, self.seconds) = (self.spot, goal, Instant::now(), seconds);
        let far = (goal.0 - self.start.0).hypot(goal.1 - self.start.1);
        self.bend = if straight { 0.0 } else { (40.0 / far.max(1.0)).min(0.08) };
        (self.active, self.moving) = (true, true);
    }

    pub fn press(&mut self) {
        self.pressed = Some(Instant::now());
    }

    fn ring(&self) -> f32 {
        self.pressed.map_or(1.0, |at| (at.elapsed().as_secs_f32() / RING).min(1.0))
    }

    pub fn rest(&mut self) {
        (self.active, self.moving) = (false, false);
        if let Some(pane) = &mut self.pane {
            pane.vanish();
        }
    }

    pub fn tick(&mut self, wake: &EventLoopProxy<Wake>, on: &ActiveEventLoop, theme: &Theme, scale: impl Fn((i32, i32)) -> f32, opacity: f32) -> bool {
        if self.moving {
            self.go(self.began.elapsed().as_secs_f64());
        }
        let ring = self.ring();
        if ring >= 1.0 {
            self.pressed = None;
        }
        if self.active {
            self.draw(wake, on, theme, scale((self.spot.0 as i32, self.spot.1 as i32)), ring, opacity);
        }
        self.moving || self.pressed.is_some()
    }

    fn at(&self, passed: f64) -> Dot {
        let part = if self.seconds > 0.0 { (passed / self.seconds).min(1.0) } else { 1.0 };
        let spot = along(self.start, self.goal, part, self.bend);
        let carried = carry(part) * self.seconds;
        (spot.0 + self.pushed.0 * carried, spot.1 + self.pushed.1 * carried)
    }

    fn go(&mut self, passed: f64) {
        let (before, after) = (self.at((passed - 0.002).max(0.0)), self.at(passed + 0.002));
        let long = passed + 0.002 - (passed - 0.002).max(0.0);
        self.speed = ((after.0 - before.0) / long, (after.1 - before.1) / long);
        self.spot = self.at(passed);
        self.moving = passed < self.seconds;
    }

    fn draw(&mut self, wake: &EventLoopProxy<Wake>, on: &ActiveEventLoop, theme: &Theme, scale: f32, ring: f32, opacity: f32) {
        let half = (SPAN / 2.0 * units(scale)) as f64;
        let at = ((self.spot.0 - half).round() as i32, (self.spot.1 - half).round() as i32);
        if self.pane.is_none() {
            self.pane = Pane::new(wake, on, Kind::Float, "Zephyr pointer", theme, scale, at, (SPAN, SPAN)).inspect_err(|error| eprintln!("The pointer couldn't be shown: {error}")).ok();
            self.drawn = 0.0;
        }
        let Some(pane) = &mut self.pane else { return };
        if pane.scale != scale {
            pane.rescale(scale);
            self.drawn = 0.0;
        }
        pane.place(at);
        if self.drawn != ring {
            self.drawn = ring;
            let middle = pos2(SPAN / 2.0, SPAN / 2.0);
            let size = if ring < 0.625 { 1.0 - 0.14 * (std::f32::consts::PI * (ring * 1.6).min(1.0)).sin() } else { 1.0 };
            let canvas = pane.canvas();
            if ring < 1.0 {
                ripple(&mut canvas.as_mut(), middle, ring, Transform::from_scale(scale, scale));
            }
            pointer(&mut canvas.as_mut(), middle, size, scale);
            pane.opacity = opacity;
            pane.show();
        }
        pane.opacity = opacity;
        pane.appear();
    }

    pub fn fade(&mut self, opacity: f32) {
        self.pane.iter_mut().for_each(|pane| pane.fade(opacity));
    }

    pub fn keep_in_front(&mut self) {
        self.pane.iter_mut().for_each(Pane::keep_in_front);
    }
}

pub struct Screen {
    pub area: Rect,
    pub scale: f32,
}

struct Sheet {
    pane: Pane,
    marks: Vec<Mark>,
}

pub struct Card {
    pub pane: Pane,
    shape: usize,
    text: String,
    pub closed: bool,
}

pub struct Drawing {
    pub shapes: Vec<Shape>,
    sheets: Vec<Sheet>,
    pub cards: Vec<Card>,
    until: Instant,
    began: Instant,
    settling: bool,
    strength: f32,
}

fn local(spot: (i32, i32), screen: &Screen) -> Pos2 {
    let by = units(screen.scale);
    pos2((spot.0 as f32 - screen.area.min.x) / by, (spot.1 as f32 - screen.area.min.y) / by)
}

fn mark_of(shape: &Shape, screen: &Screen) -> Option<(Mark, Rect)> {
    let (a, b) = (local(shape.a, screen), local(shape.b, screen));
    let edge = Rect::from_two_pos(a, b);
    Some(match shape.kind {
        "circle" => {
            let reach = if shape.size > 0 { shape.size.min(600) as f32 } else { 40.0 };
            (Mark::Circle(a, reach), Rect::from_center_size(a, vec2(reach, reach) * 2.0))
        }
        "box" => (Mark::Box(edge), edge),
        "arrow" => (Mark::Arrow(a, b), edge.expand((a - b).length() * 0.17 + 18.0)),
        _ => return None,
    })
}

fn place(shape: &Shape, screen: &Screen, size: egui::Vec2) -> Option<Pos2> {
    let whole = screen.area.size() / units(screen.scale);
    let (a, b) = (local(shape.a, screen), local(shape.b, screen));
    if !Rect::from_min_size(Pos2::ZERO, whole).contains(a) {
        return None;
    }
    let edge = match mark_of(shape, screen) {
        Some((Mark::Circle(..), edge)) => edge,
        _ => Rect::from_two_pos(a, b),
    };
    let spot = if shape.text.is_empty() {
        pos2(edge.max.x - size.x / 2.0, edge.min.y - size.y / 2.0)
    } else if shape.kind == "arrow" {
        pos2(a.x - size.x / 2.0, if a.y >= b.y { a.y - 8.0 } else { a.y - size.y + 8.0 })
    } else if shape.kind == "text" {
        a - size / 2.0
    } else {
        let below = edge.max.y - 4.0;
        pos2(edge.center().x - size.x / 2.0, if below + size.y > whole.y { edge.min.y - size.y + 4.0 } else { below })
    };
    Some(pos2(spot.x.min(whole.x - size.x).max(0.0), spot.y.min(whole.y - size.y).max(0.0)))
}

impl Default for Drawing {
    fn default() -> Self {
        Self { shapes: Vec::new(), sheets: Vec::new(), cards: Vec::new(), until: Instant::now(), began: Instant::now(), settling: false, strength: 1.0 }
    }
}

impl Drawing {
    pub fn draw(&mut self, shapes: Vec<Shape>, wake: &EventLoopProxy<Wake>, on: &ActiveEventLoop, theme: &'static Theme, screens: &[Screen], fonts: &egui::Context) {
        if self.shapes.is_empty() || shapes.iter().any(|one| !self.shapes.contains(one)) {
            (self.began, self.until, self.settling) = (Instant::now(), Instant::now() + LASTS, !shapes.is_empty());
        }
        self.shapes = shapes;
        self.sheets.clear();
        self.cards.clear();
        self.strength = 1.0;
        for screen in screens.iter().filter(|_| !self.shapes.is_empty()) {
            let by = units(screen.scale);
            let whole = Rect::from_min_size(Pos2::ZERO, screen.area.size() / by);
            let found: Vec<(Mark, Rect)> = self.shapes.iter().filter_map(|one| mark_of(one, screen)).filter(|one| one.1.intersects(whole)).collect();
            let spread = found.iter().fold(Rect::NOTHING, |all, one| all.union(one.1)).expand(24.0).intersect(whole);
            if !found.is_empty() && spread.is_positive() {
                let corner = (spread.min.to_vec2() * screen.scale).round() / screen.scale;
                let at = ((screen.area.min.x + corner.x * by).round() as i32, (screen.area.min.y + corner.y * by).round() as i32);
                match Pane::new(wake, on, Kind::Float, "Zephyr drawing", theme, screen.scale, at, (spread.width(), spread.height())) {
                    Ok(pane) => self.sheets.push(Sheet { pane, marks: found.into_iter().map(|one| moved(one.0, -corner)).collect() }),
                    Err(error) => eprintln!("A drawing couldn't be shown: {error}"),
                }
            }
            for (at, shape) in self.shapes.iter().enumerate() {
                let words = fonts.fonts_mut(|held| held.layout_job(job(&shape.text, kind(14.0, medium, theme.text), 300.0))).size().ceil();
                let size = if shape.text.is_empty() { vec2(28.0, 28.0) } else { vec2(words.x + 4.0 + 14.0 + 8.0 + 24.0 + 8.0, (words.y + 2.0).max(24.0) + 18.0) } + vec2(HALO, HALO) * 2.0;
                let Some(spot) = place(shape, screen, size) else { continue };
                let spot = ((screen.area.min.x + spot.x * by).round() as i32, (screen.area.min.y + spot.y * by).round() as i32);
                match Pane::new(wake, on, Kind::Card, "Zephyr note", theme, screen.scale, spot, (size.x, size.y)) {
                    Ok(pane) => self.cards.push(Card { pane, shape: at, text: shape.text.clone(), closed: false }),
                    Err(error) => eprintln!("A note couldn't be shown: {error}"),
                }
            }
        }
        self.paint();
        for sheet in &mut self.sheets {
            sheet.pane.appear();
        }
        for card in &mut self.cards {
            card.draw(theme, true);
            card.pane.appear();
        }
    }

    pub fn left(&mut self) -> Option<Vec<Shape>> {
        let gone = self.cards.iter().find(|one| one.closed)?.shape;
        let mut shapes = self.shapes.clone();
        shapes.remove(gone);
        Some(shapes)
    }

    pub fn finish(&mut self, seconds: f64) {
        self.until = self.until.min(Instant::now() + Duration::from_secs_f64(seconds.max(0.0)));
    }

    fn arrival(&self) -> f32 {
        if *LIVELY { (self.began.elapsed().as_secs_f32() / ARRIVE).min(1.0) } else { 1.0 }
    }

    fn paint(&mut self) {
        let part = 1.0 - (1.0 - self.arrival()).powi(3);
        for sheet in &mut self.sheets {
            let scale = sheet.pane.scale;
            let canvas = sheet.pane.canvas();
            for one in &sheet.marks {
                mark(&mut canvas.as_mut(), one, part, TUBE, Transform::from_scale(scale, scale));
            }
            sheet.pane.show();
        }
    }

    pub fn tick(&mut self, theme: &'static Theme) -> Option<Instant> {
        if self.shapes.is_empty() {
            return None;
        }
        let now = Instant::now();
        if now >= self.until {
            self.shapes.clear();
            self.sheets.clear();
            self.cards.clear();
            return None;
        }
        if self.settling {
            self.settling = self.arrival() < 1.0;
            self.paint();
        }
        let strength = (self.until.duration_since(now).as_secs_f32() / FADE).min(1.0);
        if strength != self.strength {
            let first = self.strength == 1.0;
            self.strength = strength;
            for card in &mut self.cards {
                if first {
                    card.pane.glass(None);
                    card.draw(theme, false);
                }
                card.pane.fade(strength);
            }
            self.sheets.iter_mut().for_each(|one| one.pane.fade(strength));
        }
        let soon = Duration::from_millis(16);
        Some(if self.settling || strength < 1.0 { now + soon } else { self.until - Duration::from_secs_f32(FADE) + soon })
    }

    pub fn fade(&mut self, opacity: f32) {
        self.sheets.iter_mut().map(|one| &mut one.pane).chain(self.cards.iter_mut().map(|one| &mut one.pane)).for_each(|pane| pane.fade(opacity));
    }
}

fn moved(mark: Mark, by: egui::Vec2) -> Mark {
    match mark {
        Mark::Circle(middle, reach) => Mark::Circle(middle + by, reach),
        Mark::Box(rect) => Mark::Box(rect.translate(by)),
        Mark::Arrow(a, b) => Mark::Arrow(a + by, b + by),
    }
}

impl Card {
    pub fn draw(&mut self, theme: &'static Theme, clear: bool) {
        let clear = clear && super::present::clear_glass();
        let (text, mut closed, mut body) = (&self.text, self.closed, Rect::ZERO);
        let radius = if text.is_empty() { 14.0 } else { 16.0 };
        self.pane.draw(|ui: &mut Ui| {
            body = ui.max_rect().shrink(HALO);
            panel(ui.painter(), Glass { body, radius, reach: HALO, clear, energy: 0.0, turn: None }, theme);
            let close = if text.is_empty() { Rect::from_center_size(body.center(), vec2(24.0, 24.0)) } else { Rect::from_min_size(pos2(body.max.x - 32.0, body.min.y + 9.0), vec2(24.0, 24.0)) };
            if !text.is_empty() {
                let words = Rect::from_min_max(body.min + vec2(14.0, 9.0), pos2(close.min.x - 6.0, body.max.y));
                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(words));
                super::widgets::words(&mut inner, text, kind(14.0, medium, theme.text));
            }
            closed |= Press::icon("Remove highlight", "close").size(24.0).show_in(ui, close, theme);
        });
        self.closed = closed;
        self.pane.glass(clear.then_some((body, radius)));
    }
}

pub struct Flight {
    pane: Pane,
    picture: Pixmap,
    badge: Pixmap,
    big: Rect,
    small: Rect,
    radius: f32,
    part: f32,
    pub away: bool,
    last: Instant,
    fading: f32,
    landed: bool,
}

const FLIGHT: f32 = 0.46;
const LANDING: f32 = 0.14;

pub fn on_the_way(big: Rect, small: Rect, part: f32) -> Rect {
    let (moved, shrunk) = (smooth(part as f64).powf(1.35) as f32, smooth(part as f64 * 1.12) as f32);
    let (start, end) = (big.center(), small.center());
    let middle = pos2(start.x + (end.x - start.x) * moved, start.y + (end.y - start.y) * moved.powf(1.25));
    Rect::from_center_size(middle, big.size() + (small.size() - big.size()) * shrunk)
}

impl Flight {
    pub fn new(wake: &EventLoopProxy<Wake>, on: &ActiveEventLoop, theme: &Theme, scale: f32, picture: Pixmap, big: Rect, small: Rect, radius: f32, away: bool) -> Option<Self> {
        let by = units(scale);
        let size = (big.size() / by).round() + vec2(4.0, 4.0);
        let part = if away { 0.0 } else { 1.0 };
        let pane = Pane::new(wake, on, Kind::Float, "Zephyr", theme, scale, (big.min.x as i32, big.min.y as i32), (size.x, size.y)).inspect_err(|error| eprintln!("The bar couldn't fly: {error}")).ok()?;
        let mut made = Self { pane, picture, badge: app_icon(128), big, small, radius, part, away, last: Instant::now(), fading: 0.0, landed: false };
        made.paint();
        made.pane.appear();
        Some(made)
    }

    pub fn hide(&mut self) {
        self.pane.vanish();
    }

    pub fn turn(&mut self, away: bool) {
        self.away = away;
        self.last = Instant::now();
    }

    pub fn flying(&self) -> bool {
        self.fading == 0.0
    }

    pub fn just_landed(&mut self) -> bool {
        std::mem::take(&mut self.landed)
    }

    pub fn tick(&mut self) -> bool {
        let passed = self.last.elapsed().as_secs_f32().min(0.03);
        self.last = Instant::now();
        if self.fading > 0.0 {
            self.fading = (self.fading - passed / LANDING).max(0.0);
            if self.fading == 0.0 {
                self.pane.vanish();
                return false;
            }
        } else {
            self.part = (self.part + if self.away { passed } else { -passed } / FLIGHT).clamp(0.0, 1.0);
            if self.part == if self.away { 1.0 } else { 0.0 } {
                (self.fading, self.landed) = (1.0, true);
            }
        }
        self.paint();
        true
    }

    fn paint(&mut self) {
        let by = units(self.pane.scale);
        let now = on_the_way(self.big, self.small, self.part);
        let whole = vec2(self.pane.size.0 as f32, self.pane.size.1 as f32);
        let corner = now.center() - whole / self.pane.scale * by / 2.0;
        self.pane.place((corner.x.round() as i32, corner.y.round() as i32));
        let turned = smooth((self.part as f64 - 0.55) / 0.35) as f32;
        let strength = if self.fading > 0.0 { self.fading } else { 1.0 };
        let shape = Rect::from_center_size((whole / 2.0).to_pos2(), now.size() / by * self.pane.scale);
        let round = (self.radius * self.pane.scale).min(shape.width() / 2.0).min(shape.height() / 2.0);
        let side = shape.width().min(shape.height()).max(20.0 * self.pane.scale);
        let (picture, badge) = (&self.picture, &self.badge);
        let canvas = self.pane.canvas();
        if turned < 1.0 {
            picture_in(&mut canvas.as_mut(), picture.as_ref(), shape, round, strength * (1.0 - turned), Transform::identity());
        }
        if turned > 0.0 {
            picture_in(&mut canvas.as_mut(), badge.as_ref(), Rect::from_center_size(shape.center(), vec2(side, side)), 0.0, strength * turned, Transform::identity());
        }
        self.pane.show();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_goal_bends_the_way_without_a_stop() {
        let mut pointer = Pointer::new((0.0, 0.0));
        pointer.travel((1000.0, 0.0), 0.5, true);
        pointer.go(0.25);
        let (spot, speed) = (pointer.spot, pointer.speed);
        assert!(speed.0 > 3000.0);
        pointer.travel((1000.0, 600.0), 0.5, true);
        pointer.go(0.005);
        assert!((pointer.spot.0 - spot.0 - speed.0 * 0.005).abs() < 1.0, "{:?}", pointer.spot);
        pointer.go(0.5);
        assert!(!pointer.moving && (pointer.spot.0 - 1000.0).abs() < 0.01 && (pointer.spot.1 - 600.0).abs() < 0.01);
    }

    fn shape(kind: &'static str, a: (i32, i32), b: (i32, i32), text: &str) -> Shape {
        Shape { kind, a, b, size: 0, text: text.into() }
    }

    #[test]
    fn notes_stay_on_their_screen_and_off_the_thing_they_point_at() {
        let screen = Screen { area: Rect::from_min_size(pos2(1000.0, 0.0), vec2(1000.0, 800.0)), scale: 1.0 };
        let size = vec2(200.0, 60.0);
        let at = |one: &Shape| place(one, &screen, size);
        assert_eq!(at(&shape("box", (100, 100), (200, 200), "x")), None);
        assert_eq!(at(&shape("box", (1400, 100), (1600, 200), "x")), Some(pos2(400.0, 196.0)));
        assert_eq!(at(&shape("box", (1400, 700), (1600, 780), "x")), Some(pos2(400.0, 644.0)));
        assert_eq!(at(&shape("text", (1005, 5), (1005, 5), "x")), Some(pos2(0.0, 0.0)));
        assert_eq!(at(&shape("arrow", (1500, 400), (1500, 200), "x")), Some(pos2(400.0, 392.0)));
    }

    #[test]
    fn the_bar_shrinks_into_the_tray() {
        let (big, small) = (Rect::from_min_size(pos2(500.0, 0.0), vec2(540.0, 52.0)), Rect::from_min_size(pos2(1700.0, 1050.0), vec2(24.0, 24.0)));
        assert_eq!(on_the_way(big, small, 0.0), big);
        assert!((on_the_way(big, small, 1.0).center() - small.center()).length() < 0.1);
        let half = on_the_way(big, small, 0.5);
        assert!(half.width() < 300.0 && half.center().x > big.center().x);
    }
}
