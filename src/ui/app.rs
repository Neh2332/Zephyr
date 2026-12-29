use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Rect, pos2, vec2};
use egui_winit::winit;
use serde_json::{Value, json};
use tiny_skia::{Pixmap, PixmapPaint, Transform};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::WindowId;

use super::Wake;
use super::bar::{DOWN, Deed, RADIUS, SHADOW, State, TALL, View, WIDTH};
use super::motion::{Beat, LIVELY};
use super::over::{Drawing, Flight, Pointer, Screen};
use super::paint::rounded;
use super::pane::{Kind, Pane, units};
use super::settings::{self, Board, Want};
use super::tray::{Line, Pick, Tray};
use crate::agent::Agent;
use crate::brain::plan_used;
use crate::marks::{Spot, along};
use crate::monitors::{self, Monitor, holding, inside_of, spot_in};
use crate::os::{Machine, Window as Id};
use crate::pc::{BoxPlace, Show};
use crate::store::{self, Settings};
use crate::tables::app::WELCOME;
use crate::tell::{Spent, Tell};
use crate::{alerts, install, updates};

const REST: Duration = Duration::from_millis(1500);
const LOOK: Duration = Duration::from_millis(700);
const HAUL: f64 = 0.5;

#[derive(Clone, Copy, PartialEq)]
enum What {
    Bar,
    Window,
}

struct Drag {
    what: What,
    edge: [i32; 2],
    grip: Spot,
    from: Spot,
    size: (u32, u32),
}

struct Room {
    bar: Pane,
    window: Option<Pane>,
    tray: Tray,
    keys: Keys,
}

pub struct App {
    wake: EventLoopProxy<Wake>,
    agent: Arc<Agent>,
    os: Machine,
    settings: Settings,
    room: Option<Room>,
    view: View,
    board: Board,
    pointer: Pointer,
    drawing: Drawing,
    flight: Option<Flight>,
    drag: Option<Drag>,
    haul: Option<(Spot, Instant)>,
    carried: bool,
    rest_at: Spot,
    rest: Option<Instant>,
    look_at: Instant,
    stepped: Instant,
    beat: Beat,
    away: bool,
    tucked: bool,
    hidden: bool,
    previous: Id,
    last_alarm: String,
    used: Option<i64>,
    refresh: Option<Instant>,
    welcomed: bool,
}

pub fn run(os: Machine, alone: install::Alone) -> Result<(), String> {
    let mut making = EventLoop::<Wake>::with_user_event();
    #[cfg(target_os = "linux")]
    winit::platform::x11::EventLoopBuilderExtX11::with_x11(&mut making);
    #[cfg(target_os = "macos")]
    winit::platform::macos::EventLoopBuilderExtMacOS::with_activation_policy(&mut making, winit::platform::macos::ActivationPolicy::Accessory);
    let events = making.build().map_err(|error| error.to_string())?;
    let wake = events.create_proxy();
    let words = wake.clone();
    alone.answer(move |word| {
        let _ = words.send_event(Wake::Word(word.into()));
    });
    let tells = std::sync::Mutex::new(wake.clone());
    let tell = Arc::new(move |one: Tell| {
        let _ = tells.lock().unwrap_or_else(|held| held.into_inner()).send_event(Wake::Tell(one));
    });
    let settings = Settings(store::load_settings());
    let agent = Agent::new(os.clone(), tell, settings.clone());
    let mut app = App::new(wake, agent.clone(), os, settings);
    events.run_app(&mut app).map_err(|error| error.to_string())?;
    drop(app);
    agent.leave(Duration::from_secs(4));
    Ok(())
}

fn rect_of(held: monitors::Rect) -> Rect {
    Rect::from_min_max(pos2(held.0 as f32, held.1 as f32), pos2(held.2 as f32, held.3 as f32))
}

fn scale_at(on: &ActiveEventLoop, spot: Spot) -> f32 {
    let area = |one: &winit::monitor::MonitorHandle| {
        let by = if cfg!(target_os = "macos") { one.scale_factor() } else { 1.0 };
        let (at, size) = (one.position().cast::<f64>(), one.size().cast::<f64>());
        Rect::from_min_size(pos2((at.x / by) as f32, (at.y / by) as f32), vec2((size.width / by) as f32, (size.height / by) as f32))
    };
    let spot = pos2(spot.0 as f32, spot.1 as f32);
    on.available_monitors().min_by(|one, other| area(one).distance_to_pos(spot).total_cmp(&area(other).distance_to_pos(spot))).map_or(1.0, |one| one.scale_factor() as f32)
}

fn chime() -> Vec<f32> {
    let rate = 44100.0f32;
    let tones = [(0.0, 659.26, 0.5), (0.0, 1318.5, 0.12), (0.17, 987.77, 0.5), (0.17, 1975.5, 0.1)];
    let mut made: Vec<f32> = (0..(rate * 1.6) as usize).map(|at| {
        let at = at as f32 / rate;
        tones.iter().filter(|one| at >= one.0).map(|(start, pitch, loud)| (-(at - start) * 4.2).exp() * (std::f32::consts::TAU * pitch * (at - start)).sin() * ((at - start) * 250.0).min(1.0) * loud).sum()
    }).collect();
    let most = made.iter().fold(0.0f32, |most, one| most.max(one.abs()));
    made.iter_mut().for_each(|one| *one *= 0.35 / most);
    made
}

fn resting(place: Option<Spot>, among: &[Monitor], scale: impl Fn(&Monitor) -> f32, size: (f32, f32), window: f32) -> Option<(Spot, f32)> {
    let gap = |one: &Monitor, spot: Spot| (spot.0 - spot.0.clamp(one.rect.0, one.rect.2 - 1)).abs() + (spot.1 - spot.1.clamp(one.rect.1, one.rect.3 - 1)).abs();
    let near = place.and_then(|spot| among.iter().min_by_key(|one| gap(one, spot)).filter(|one| gap(one, spot) < 300).map(|one| (one, spot)));
    let (screen, (middle, top)) = near.or_else(|| {
        let one = among.iter().find(|one| one.main).or(among.first())?;
        Some((one, ((one.work.0 + one.work.2) / 2, one.work.1)))
    })?;
    let (scale, area) = (scale(screen), rect_of(screen.work));
    let by = units(scale);
    let (wide, tall, down) = (size.0 * by, size.1 * by, DOWN * by);
    let left = (middle as f32 - wide / 2.0).min(area.max.x - down - wide).max(area.min.x + down);
    let top = (top as f32).min(area.max.y - tall - 2.0 * down).max(area.min.y) + down;
    Some((((left + (wide - window * by) / 2.0) as i32, (top - SHADOW * by) as i32), scale))
}

impl App {
    fn new(wake: EventLoopProxy<Wake>, agent: Arc<Agent>, os: Machine, settings: Settings) -> Self {
        let now = Instant::now();
        let main = os.monitors().into_iter().find(|one| one.main).map_or((0, 0, 800, 600), |one| one.rect);
        Self {
            view: View::new(settings.word("theme"), settings.word("talk_key")),
            board: Board::new(agent.clone()),
            pointer: Pointer::new((((main.0 + main.2) / 2) as f64, (main.3 - 60) as f64)),
            beat: Beat::new(wake.clone()),
            wake,
            agent,
            os,
            settings,
            room: None,
            drawing: Drawing::default(),
            flight: None,
            drag: None,
            haul: None,
            carried: false,
            rest_at: (0, 0),
            rest: None,
            look_at: now,
            stepped: now,
            away: false,
            tucked: false,
            hidden: false,
            previous: 0,
            last_alarm: String::new(),
            used: None,
            refresh: None,
            welcomed: false,
        }
    }

    fn open_room(&mut self, on: &ActiveEventLoop) -> Result<(), String> {
        let size = (WIDTH + 2.0 * SHADOW + 24.0, TALL + 2.0 * SHADOW + 6.0);
        let mut bar = Pane::new(&self.wake, on, Kind::Bar, "Zephyr", self.view.theme, scale_at(on, (0, 0)), (0, 0), size)?;
        bar.soon();
        self.room = Some(Room { bar, window: None, tray: Tray::new(self.wake.clone()), keys: Keys::new(self.wake.clone(), &*self.os) });
        self.lay(on);
        self.show_bar();
        self.apply();
        Ok(())
    }

    fn apply(&mut self) {
        self.agent.apply(self.settings.clone());
        self.view.theme = super::paint::theme(self.settings.word("theme"));
        self.view.talk_key = self.settings.word("talk_key").into();
        self.board.reflect(self.settings.clone());
        let Some(room) = &mut self.room else { return };
        room.keys.set(self.settings.word("shortcut"));
        for pane in std::iter::once(&mut room.bar).chain(&mut room.window) {
            super::pane::dress(&pane.face.ctx, self.view.theme);
            pane.soon();
        }
    }

    fn change(&mut self, key: &str, value: Value) {
        if self.settings.0.get(key) != Some(&value) {
            self.settings.set(key, value);
            store::save_settings(&self.settings.0);
            self.apply();
        }
    }

    fn redraw(&mut self) {
        if let Some(room) = &mut self.room {
            room.bar.soon();
        }
    }

    fn put(&mut self, on: &ActiveEventLoop, place: Option<Spot>) {
        self.settings.set("place", place.map_or(Value::Null, |spot| json!([spot.0, spot.1])));
        store::save_settings(&self.settings.0);
        self.settle(on);
    }

    fn settle(&mut self, on: &ActiveEventLoop) {
        let Some(room) = &mut self.room else { return };
        let (wide, tall) = (self.view.wanted_width(), self.view.measured);
        let still = !room.bar.shown;
        self.view.wide.aim(wide as f64, still);
        self.view.tall.aim(tall as f64, still);
        if self.drag.as_ref().is_some_and(|one| one.what == What::Bar) {
            return;
        }
        let window = WIDTH + 2.0 * SHADOW + 24.0;
        let middle = |one: &Monitor| scale_at(on, ((one.rect.0 + one.rect.2) / 2, (one.rect.1 + one.rect.3) / 2));
        let Some((rest, scale)) = resting(self.settings.place(), &self.os.monitors(), middle, (wide, tall), window) else { return };
        self.rest_at = rest;
        if !self.carried {
            if room.bar.scale != scale {
                room.bar.rescale(scale);
            }
            room.bar.place(rest);
        }
        room.bar.soon();
    }

    fn draw_bar(&mut self) {
        let Some(room) = &mut self.room else { return };
        room.bar.resize((WIDTH + 2.0 * SHADOW + 24.0, self.view.window_height().max(if self.view.tall.moving() { room.bar.size.1 as f32 / room.bar.scale } else { 0.0 })));
        let view = &mut self.view;
        room.bar.draw(|ui| view.show(ui));
        let inner = Rect::from_min_size(view.shape(WIDTH + 2.0 * SHADOW + 24.0).min, view.shape(WIDTH + 2.0 * SHADOW + 24.0).size());
        room.bar.glass(view.clear.then_some((inner, RADIUS)));
    }

    fn lay(&mut self, on: &ActiveEventLoop) {
        self.draw_bar();
        self.settle(on);
        self.draw_bar();
        self.settle(on);
    }

    fn show_bar(&mut self) {
        if let Some(room) = &mut self.room {
            room.bar.opacity = if self.hidden { 0.0 } else { 1.0 };
            room.bar.appear();
        }
    }

    fn body(&self) -> Rect {
        let Some(room) = &self.room else { return Rect::ZERO };
        let by = units(room.bar.scale);
        let shape = self.view.shape(WIDTH + 2.0 * SHADOW + 24.0);
        Rect::from_min_size(pos2(room.bar.at.0 as f32, room.bar.at.1 as f32) + shape.min.to_vec2() * by, shape.size() * by)
    }

    fn nest(&self, on: &ActiveEventLoop) -> Rect {
        let main = self.os.monitors().into_iter().find(|one| one.main).map_or((0, 0, 1280, 720), |one| one.rect);
        let scale = scale_at(on, ((main.0 + main.2) / 2, (main.1 + main.3) / 2));
        let by = units(scale);
        let corner = Rect::from_min_size(pos2(main.2 as f32 - 260.0 * by, if cfg!(target_os = "macos") { main.1 as f32 } else { main.3 as f32 - 32.0 * by }), vec2(24.0, 24.0) * by);
        let spot = self.room.as_ref().and_then(|room| room.tray.spot(scale)).unwrap_or(corner);
        let side = (24.0 * by).min(spot.width()).min(spot.height());
        Rect::from_center_size(spot.center(), vec2(side, side))
    }

    fn portrait(&self) -> Option<Pixmap> {
        let room = self.room.as_ref()?;
        let scale = room.bar.scale;
        let shape = self.view.shape(WIDTH + 2.0 * SHADOW + 24.0) * scale;
        let mut made = Pixmap::new(shape.width().round() as u32, shape.height().round() as u32)?;
        let mut paint = tiny_skia::Paint::default();
        let [r, g, b, _] = self.view.theme.base.to_array();
        paint.set_color_rgba8(r, g, b, 255);
        paint.anti_alias = true;
        let path = rounded(Rect::from_min_size(egui::Pos2::ZERO, shape.size()), RADIUS * scale)?;
        made.fill_path(&path, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
        made.draw_pixmap(-(shape.min.x.round() as i32), -(shape.min.y.round() as i32), room.bar.face.canvas.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        Some(made)
    }

    fn fly(&mut self, on: &ActiveEventLoop, away: bool) {
        if let Some(flight) = self.flight.as_mut().filter(|one| one.flying()) {
            flight.turn(away);
            return;
        }
        let (Some(picture), Some(scale)) = (self.portrait(), self.room.as_ref().map(|room| room.bar.scale)) else { return };
        self.flight = Flight::new(&self.wake, on, self.view.theme, scale, picture, self.body(), self.nest(on), RADIUS, away);
        if self.hidden && let Some(flight) = &mut self.flight {
            flight.hide();
        }
    }

    fn fly_off(&mut self, on: &ActiveEventLoop) {
        if self.away {
            return;
        }
        self.away = true;
        self.view.keep_until = Instant::now();
        self.view.fold_at = None;
        let shown = self.room.as_ref().is_some_and(|room| room.bar.shown);
        if *LIVELY && (shown || self.flight.is_some()) { self.fly(on, true) } else { self.flight = None }
        if let Some(room) = &mut self.room {
            room.bar.vanish();
        }
        self.view.note = None;
        if !self.view.questioning {
            self.view.reply = false;
        }
        self.view.compact = false;
        self.lay(on);
    }

    fn come_back(&mut self, on: &ActiveEventLoop, at_once: bool) {
        if !self.away {
            return;
        }
        self.away = false;
        self.view.compact = false;
        self.view.fold_later();
        self.lay(on);
        if at_once || !*LIVELY {
            self.flight = None;
            self.show_bar();
        } else {
            self.fly(on, false);
            if self.flight.is_none() {
                self.show_bar();
            }
        }
    }

    fn put_away(&mut self, away: bool) {
        if away != self.tucked {
            self.tucked = away;
            self.agent.put_down(away);
        }
    }

    fn reopen(&mut self, on: &ActiveEventLoop) {
        self.put_away(false);
        self.come_back(on, false);
    }

    fn tuck(&mut self, on: &ActiveEventLoop) {
        self.put_away(true);
        self.give_focus_back();
        self.fly_off(on);
    }

    fn note_front(&mut self) {
        let front = self.os.front();
        if front != 0 && self.os.pid(front) != std::process::id() {
            self.previous = front;
        }
    }

    fn take_focus(&mut self) {
        self.note_front();
        let Some(room) = &mut self.room else { return };
        room.bar.takes_focus(true);
        room.bar.come_forward(&*self.os);
        self.view.want_focus = true;
        self.view.fold_later();
        room.bar.soon();
    }

    fn give_focus_back(&mut self) {
        let Some(room) = &mut self.room else { return };
        room.bar.takes_focus(false);
        self.view.want_focus = false;
        if room.bar.active(&*self.os) && self.previous != 0 && self.os.exists(self.previous) {
            self.os.raise(self.previous);
        }
    }

    fn summon(&mut self, on: &ActiveEventLoop) {
        if self.room.as_ref().is_some_and(|room| room.bar.active(&*self.os)) {
            self.give_focus_back();
            self.fold(on);
            return;
        }
        self.put_away(false);
        self.come_back(on, true);
        self.flight = None;
        self.show_bar();
        self.view.compact = false;
        self.take_focus();
    }

    fn fold(&mut self, on: &ActiveEventLoop) {
        if self.away || !self.view.folds() {
            return;
        }
        if self.tucked { self.fly_off(on) } else { self.view.compact = self.view.call.is_none() }
        self.redraw();
    }

    fn open_window(&mut self, on: &ActiveEventLoop, page: Option<&str>) {
        self.board.open(page);
        self.show_window(on);
    }

    fn show_window(&mut self, on: &ActiveEventLoop) {
        let spot = self.settings.place().map_or((0, 0, 0, 0), |(x, y)| (x, y, x + 1, y + 1));
        let main = holding(spot, &self.os.monitors()).map_or((0, 0, 1280, 720), |one| one.work);
        let Some(room) = &mut self.room else { return };
        if room.window.is_none() {
            let scale = scale_at(on, ((main.0 + main.2) / 2, (main.1 + main.3) / 2));
            let by = units(scale);
            let whole = vec2((main.2 - main.0) as f32, (main.3 - main.1) as f32) / by;
            let size = vec2(880.0, 700.0).min(whole).max(vec2(480.0, 320.0));
            let at = ((main.0 as f32 + (whole.x - size.x) / 2.0 * by) as i32, (main.1 as f32 + (whole.y - size.y) / 2.0 * by) as i32);
            match Pane::new(&self.wake, on, Kind::Settings, "Zephyr settings", self.view.theme, scale, at, (size.x, size.y)) {
                Ok(pane) => room.window = Some(pane),
                Err(error) => {
                    eprintln!("The settings window couldn't be opened: {error}");
                    return;
                }
            }
        }
        self.draw_window(on);
        let Some(window) = self.room.as_mut().and_then(|room| room.window.as_mut()) else { return };
        window.window.set_minimized(false);
        window.opacity = if self.hidden { 0.0 } else { 1.0 };
        window.appear();
        window.come_forward(&*self.os);
        window.soon();
    }

    fn window_shown(&self) -> bool {
        self.room.as_ref().and_then(|room| room.window.as_ref()).is_some_and(|window| window.shown)
    }

    fn draw_window(&mut self, on: &ActiveEventLoop) {
        let Some(window) = self.room.as_mut().and_then(|room| room.window.as_mut()) else { return };
        let board = &mut self.board;
        window.draw(|ui| board.show(ui));
        let whole = Rect::from_min_size(egui::Pos2::ZERO, vec2(window.size.0 as f32, window.size.1 as f32) / window.scale);
        window.glass(self.view.clear.then_some((whole.shrink(settings::SHADOW), settings::RADIUS)));
        let (at, size) = (window.at, window.size);
        for want in std::mem::take(&mut self.board.wants) {
            match want {
                Want::Change(key, value) => self.change(key, value),
                Want::Startup(yes) => self.set_startup(yes),
                Want::ClearDrawings => self.draw(on, Vec::new()),
                Want::Close => self.close_window(),
                Want::Minimize => {
                    if let Some(window) = self.room.as_ref().and_then(|room| room.window.as_ref()) {
                        window.window.set_minimized(true);
                    }
                }
                Want::Drag(edge) => self.drag = Some(Drag { what: What::Window, edge, grip: self.os.cursor(), from: at, size }),
            }
        }
    }

    fn close_window(&mut self) {
        self.board.leave();
        for want in std::mem::take(&mut self.board.wants) {
            if let Want::Change(key, value) = want {
                self.change(key, value);
            }
        }
        if let Some(room) = &mut self.room {
            room.window = None;
        }
    }

    fn set_startup(&mut self, yes: bool) {
        if let Err(error) = install::start_with_computer(yes) {
            self.view.notice(&format!("That couldn't be changed. {error}"));
        }
        self.board.reflect(self.settings.clone());
        self.redraw();
    }

    fn refresh_window(&mut self) {
        if self.window_shown() && self.refresh.is_none() {
            self.refresh = Some(settings::refresh_later());
        }
    }

    fn draw(&mut self, on: &ActiveEventLoop, shapes: Vec<crate::pc::Shape>) {
        let Some(room) = &self.room else { return };
        let screens: Vec<Screen> = self.os.monitors().iter().map(|one| Screen { area: rect_of(one.rect), scale: scale_at(on, ((one.rect.0 + one.rect.2) / 2, (one.rect.1 + one.rect.3) / 2)) }).collect();
        self.drawing.draw(shapes, &self.wake, on, self.view.theme, &screens, &room.bar.face.ctx);
        if self.hidden {
            self.drawing.fade(0.0);
        }
    }

    fn fade(&mut self, opacity: f32) {
        self.hidden = opacity == 0.0;
        self.pointer.fade(opacity);
        self.drawing.fade(opacity);
        if self.hidden && let Some(flight) = &mut self.flight {
            flight.hide();
        }
        if let Some(room) = &mut self.room {
            for pane in std::iter::once(&mut room.bar).chain(&mut room.window) {
                pane.fade(opacity);
            }
        }
    }

    fn snooze(&mut self, seconds: f64, text: &str) {
        let text = if text.is_empty() { self.last_alarm.clone() } else { text.to_string() };
        if !text.is_empty() {
            self.agent.alerts.add(alerts::Alert { kind: "tell".into(), text: text.clone(), at: alerts::now() + chrono::Duration::milliseconds((seconds * 1000.0) as i64), days: Vec::new(), sort: "reminder".into(), ..Default::default() });
            self.view.alarms.retain(|one| *one != text);
            self.view.alarm(None);
        }
    }

    fn ring(&self) {
        if self.settings.on("chime") {
            std::thread::spawn(|| crate::sound::play(chime(), 44100));
        }
    }

    fn notice_usage(&mut self, info: Value) {
        store::write_json(&store::at("plan.json"), &info);
        let used = plan_used(&info);
        let step = (used * 10.0) as i64;
        if step != 0 && Some(step) != self.used {
            let week = info["unifiedWindows"]["seven_day"]["utilization"].as_f64() == Some(used);
            self.view.notice(&format!("{:.0}% of your {} Claude limit is used, across everything you use Claude for", used * 100.0, if week { "weekly" } else { "5 hour" }));
        }
        self.used = Some(step);
        self.board.show_plan(info);
    }

    fn grip(&self) -> (f64, f64) {
        let Some(room) = &self.room else { return (0.0, 0.0) };
        let by = units(room.bar.scale);
        (room.bar.at.0 as f64 + ((WIDTH + 2.0 * SHADOW + 24.0) / 2.0 * by) as f64, room.bar.at.1 as f64 + (44.0 * by) as f64)
    }

    fn put_at(&mut self, on: &ActiveEventLoop, place: BoxPlace) -> Result<(), String> {
        let among = self.os.monitors();
        let here = self.room.as_ref().map(|room| room.bar.at).and_then(|at| holding((at.0, at.1, at.0 + room_width(self), at.1 + 60), &among));
        let (spot, name, rects) = match place {
            BoxPlace::Home => {
                self.put(on, None);
                return Ok(());
            }
            BoxPlace::Screen(name) => {
                let chosen = monitors::pick(&name, here, &among)?;
                self.put(on, (!chosen.main).then_some(((chosen.work.0 + chosen.work.2) / 2, chosen.work.1)));
                return Ok(());
            }
            BoxPlace::At { spot, place, rects } => (spot, place, rects),
        };
        let there = name == "there";
        let first = if !name.is_empty() && !there { Some(monitors::pick(&name, here, &among)?) } else { here };
        let mut chosen = first.or(among.first().copied()).ok_or("No screen was found.")?;
        let mut area = None;
        for rect in rects {
            let one = among.iter().find(|one| inside_of(rect, one.rect)).copied().or(here);
            if (there || one == here) && let Some(one) = one {
                (chosen, area) = (one, Some(rect));
                break;
            }
        }
        let by = units(scale_at(on, ((chosen.rect.0 + chosen.rect.2) / 2, (chosen.rect.1 + chosen.rect.3) / 2)));
        let work = chosen.work;
        let edges = area.map_or(work, |held| (work.0.max(held.0), work.1.max(held.1), work.2.min(held.2), work.3.min(held.3)));
        let at_edge = spot.contains("left") && edges.0 == work.0 || spot.contains("right") && edges.2 == work.2;
        let half = if at_edge { 0 } else { ((WIDTH / 2.0 + DOWN) * by) as i32 };
        self.put(on, Some(spot_in(&spot, edges, (self.view.tall.goal as f32 * by) as i32, half)));
        Ok(())
    }

    fn carry(&mut self, on: &ActiveEventLoop, change: impl FnOnce(&mut Self) -> Result<(), String>) -> Result<bool, String> {
        let shown = self.room.as_ref().is_some_and(|room| room.bar.shown);
        if !shown || self.drag.is_some() || !*LIVELY {
            return change(self).map(|()| true);
        }
        self.rest = None;
        self.carried = true;
        if let Err(error) = change(self) {
            self.carried = false;
            return Err(error);
        }
        let at = self.room.as_ref().map_or((0, 0), |room| room.bar.at);
        if (self.rest_at.0 - at.0).abs() + (self.rest_at.1 - at.1).abs() < 12 {
            (self.haul, self.carried) = (None, false);
            self.settle(on);
            return Ok(false);
        }
        self.pointer.travel(self.grip(), 0.35, false);
        self.haul = Some((at, Instant::now() + Duration::from_millis(380)));
        Ok(true)
    }

    fn pull(&mut self, on: &ActiveEventLoop) -> bool {
        let Some((start, began)) = self.haul else { return false };
        let now = Instant::now();
        if self.drag.is_none() {
            if now < began {
                return true;
            }
            let part = now.duration_since(began).as_secs_f64() / HAUL;
            if part < 1.0 {
                let at = along((start.0 as f64, start.1 as f64), (self.rest_at.0 as f64, self.rest_at.1 as f64), part, 0.0);
                if let Some(room) = &mut self.room {
                    room.bar.place((at.0.round() as i32, at.1.round() as i32));
                }
                if !self.pointer.moving {
                    self.pointer.spot = self.grip();
                }
                return true;
            }
        }
        (self.haul, self.carried) = (None, false);
        self.settle(on);
        self.rest = Some(now + REST);
        false
    }

    fn drag_on(&mut self) {
        let Some(drag) = &self.drag else { return };
        let now = self.os.cursor();
        let by = (now.0 - drag.grip.0, now.1 - drag.grip.1);
        let Some(room) = &mut self.room else { return };
        let pane = if drag.what == What::Bar { Some(&mut room.bar) } else { room.window.as_mut() };
        let Some(pane) = pane else { return };
        if drag.edge == [0, 0] {
            pane.place((drag.from.0 + by.0, drag.from.1 + by.1));
            return;
        }
        let unit = pane.scale / units(pane.scale);
        let least = (800.0 * pane.scale, 560.0 * pane.scale);
        let size = |edge: i32, held: u32, by: i32, least: f32| ((held as f32 + (edge * by) as f32 * unit).max(least.min(held as f32))) as u32;
        let fresh = (size(drag.edge[0], drag.size.0, by.0, least.0), size(drag.edge[1], drag.size.1, by.1, least.1));
        let shift = |edge: i32, held: u32, fresh: u32| if edge < 0 { ((held as f32 - fresh as f32) / unit).round() as i32 } else { 0 };
        let at = (drag.from.0 + shift(drag.edge[0], drag.size.0, fresh.0), drag.from.1 + shift(drag.edge[1], drag.size.1, fresh.1));
        pane.set_size(fresh);
        pane.place(at);
    }

    fn drop_it(&mut self, on: &ActiveEventLoop) {
        let Some(drag) = self.drag.take() else { return };
        if drag.what == What::Window {
            if let Some(window) = self.room.as_mut().and_then(|room| room.window.as_mut()) {
                window.rescale(scale_at(on, (window.at.0 + 40, window.at.1 + 40)));
                window.soon();
            }
            return;
        }
        let Some(room) = &self.room else { return };
        let (at, by) = (room.bar.at, units(room.bar.scale));
        if (at.0 - drag.from.0).abs() + (at.1 - drag.from.1).abs() < 4 {
            self.settle(on);
            return;
        }
        let (middle, top) = (at.0 + room_width(self) / 2, at.1 + ((SHADOW - DOWN) * by) as i32);
        let home = self.os.monitors().into_iter().find(|one| one.main).map(|one| one.work);
        let near = home.is_some_and(|home| ((middle - (home.0 + home.2) / 2).abs() as f32) < 40.0 * by && ((top - home.1).abs() as f32) < 30.0 * by);
        self.put(on, (!near).then_some((middle, top)));
    }

    fn act(&mut self, on: &ActiveEventLoop, deed: Deed) {
        match deed {
            Deed::Ask(text) => self.agent.submit(&text),
            Deed::Answer(text) => self.agent.write_answer(&text),
            Deed::Listen => {
                self.reopen(on);
                self.agent.talk();
            }
            Deed::Stop => self.agent.halt("Stopping"),
            Deed::Settings => self.open_window(on, None),
            Deed::Call => self.agent.toggle_call(),
            Deed::Mind => self.agent.toggle_mind(),
            Deed::Tuck => self.tuck(on),
            Deed::Power => on.exit(),
            Deed::Snooze(text) => self.snooze(600.0, &text),
            Deed::AlarmDone => {
                if !self.view.alarms.is_empty() {
                    self.view.alarms.remove(0);
                }
                self.view.alarm(None);
            }
            Deed::Notes(path) => {
                self.board.open_notes(Some(path), "call");
                self.show_window(on);
            }
            Deed::Brief(path) => self.agent.brief(Some(path)),
            Deed::Focus(_) => self.take_focus(),
            Deed::Unfocus => self.give_focus_back(),
            Deed::Drag => {
                if let Some(room) = &self.room {
                    self.drag = Some(Drag { what: What::Bar, edge: [0, 0], grip: self.os.cursor(), from: room.bar.at, size: room.bar.size });
                }
            }
            Deed::Home => self.put(on, None),
            Deed::Expand => {
                self.view.compact = false;
                self.view.fold_later();
            }
        }
    }

    fn picked(&mut self, on: &ActiveEventLoop, pick: Pick) {
        match pick {
            Pick::Open => if self.away { self.reopen(on) } else { self.open_window(on, None) },
            Pick::Listen => self.act(on, Deed::Listen),
            Pick::Call => self.agent.toggle_call(),
            Pick::Mind => self.agent.toggle_mind(),
            Pick::Type => self.summon(on),
            Pick::Hide => if self.away { self.reopen(on) } else { self.tuck(on) },
            Pick::Stop => self.agent.halt("Stopping"),
            Pick::Settings => self.open_window(on, None),
            Pick::Usage => self.open_window(on, Some("Usage")),
            Pick::Home => self.put(on, None),
            Pick::Update => {
                let agent = self.agent.clone();
                std::thread::spawn(move || agent.update());
            }
            Pick::Startup => self.set_startup(!install::starts_with_computer()),
            Pick::Quit => on.exit(),
        }
    }

    fn menu(&mut self) {
        let hearing = self.agent.is_hearing();
        let (minding, call) = (self.agent.minding(), self.agent.call().is_some());
        let mut lines = vec![
            Line::words(&self.view.status_line()),
            Line::gap(),
            Line::new(if hearing { "Turn listening off" } else { "Turn listening on" }, Pick::Listen, "mic").key(self.settings.word("talk_key")),
            Line::new(if call && !minding { "End call mode" } else { "Start call mode" }, Pick::Call, "call").enabled(!minding),
            Line::new(if minding { "End masterminding" } else { "Start masterminding" }, Pick::Mind, "mind").enabled(minding || !call),
            Line::new("Type a task", Pick::Type, "keyboard").key(self.settings.word("shortcut")),
            Line::new(if self.away { "Show Zephyr" } else { "Hide Zephyr" }, Pick::Hide, "down"),
            Line::new("Stop", Pick::Stop, "stop").enabled(self.agent.is_busy()),
            Line::gap(),
            Line::new("Settings", Pick::Settings, "settings"),
            Line::new("Usage", Pick::Usage, "usage"),
        ];
        if self.settings.place().is_some() {
            lines.push(Line::new("Move the box back to the top", Pick::Home, "home"));
        }
        if self.agent.newer() {
            lines.push(Line::new("Update Zephyr", Pick::Update, "down"));
        }
        if updates::installed() {
            lines.push(Line { checked: Some(install::starts_with_computer()), ..Line::new(settings::START, Pick::Startup, "") });
        }
        lines.extend([Line::gap(), Line::new("Quit Zephyr", Pick::Quit, "power")]);
        if let Some(room) = &mut self.room {
            room.tray.update(lines, if hearing { "Zephyr is listening" } else { "Zephyr is not listening" });
        }
    }

    fn told(&mut self, on: &ActiveEventLoop, tell: Tell) {
        self.look_at = self.look_at.min(Instant::now() + Duration::from_millis(60));
        match tell {
            Tell::Level(level) => {
                if self.agent.is_testing() { self.board.wave.feed(level) } else { self.view.hear(level) }
                if self.agent.is_testing() && let Some(window) = self.room.as_mut().and_then(|room| room.window.as_mut()) {
                    window.soon();
                }
            }
            Tell::Them(level) => self.view.theirs.feed(level),
            Tell::Talking(talking) => {
                if talking {
                    let shown = self.view.reply && !self.view.questioning && !self.away;
                    self.agent.set_reading(if shown { format!("{}\n{}", self.view.message, self.view.detail) } else { String::new() });
                }
                self.view.set_talking(talking && !self.agent.is_testing());
            }
            Tell::Kept | Tell::Past | Tell::Board => self.refresh_window(),
            Tell::Update(text) => self.board.show_update(&text),
            Tell::GetUpdate => {
                let agent = self.agent.clone();
                std::thread::spawn(move || agent.ask_update());
            }
            Tell::History => self.open_window(on, Some("History")),
            Tell::Settings => self.open_window(on, None),
            Tell::News(text) => {
                self.ring();
                self.view.notice(&text);
                self.come_back(on, false);
            }
            Tell::Alarm(text) => {
                self.last_alarm = text.clone();
                self.ring();
                self.view.alarm(Some(&text));
                self.come_back(on, false);
            }
            Tell::Snooze(seconds) => self.snooze(seconds, ""),
            Tell::CallMode(yes) => self.agent.set_call(yes, "call"),
            Tell::MindMode(yes) => self.agent.set_call(yes, "mastermind"),
            Tell::Call(call) => {
                let live = call.is_some();
                self.view.set_call(call, self.agent.minding());
                if live {
                    self.come_back(on, false);
                }
                self.refresh_window();
            }
            Tell::Mind(text, _) => {
                self.view.join_in(&text);
                if !text.is_empty() {
                    self.come_back(on, false);
                }
            }
            Tell::GetBrief => self.agent.brief(None),
            Tell::Brief(path, state, text) => {
                if !text.is_empty() {
                    self.os.set_clipboard(&text);
                }
                self.view.notice(match state.as_str() {
                    "Writing" => "Writing your brief. It takes a few seconds",
                    "Copied" => "Your brief is copied. Paste it into your AI",
                    other => other,
                });
                self.board.show_brief(path, state.clone());
                self.come_back(on, false);
            }
            Tell::Notes { said, path, about } => {
                self.view.notes(&said, path, about);
                self.come_back(on, false);
                self.refresh_window();
            }
            Tell::ReadNotes(kind) => {
                self.board.open_notes(None, kind);
                self.show_window(on);
            }
            Tell::Fetching(part) => self.notice(on, &if part < 1.0 { format!("Getting the better speech model, {:.0}%", part * 100.0) } else { "The better speech model is ready".into() }),
            Tell::Usage(info) => {
                self.notice_usage(info);
                self.come_back(on, false);
            }
            Tell::Notice(text) => self.notice(on, &text),
            Tell::Theme(name) => self.change("theme", json!(name)),
            Tell::Set(key, value) => self.change(key, value),
            Tell::Clear => self.draw(on, Vec::new()),
            Tell::Quit => on.exit(),
            Tell::Aside(done) => {
                if self.room.as_ref().and_then(|room| room.window.as_ref()).is_some_and(|pane| pane.active(&*self.os)) {
                    self.close_window();
                }
                let _ = done.send(());
            }
            Tell::Test(testing, text) => self.board.show_test(testing, &text),
            Tell::Spent(Spent { input, cached, output, requests, seconds }) => {
                store::add_usage(&store::at("usage.json"), &[("input", input as f64), ("cached", cached as f64), ("output", output as f64), ("requests", requests as f64), ("seconds", seconds)]);
                self.refresh_window();
            }
            Tell::Account(text, signed) => self.board.show_account(&text, signed),
            Tell::Starting(text) => self.view.set_state(State::Starting, &text),
            Tell::SignIn => {
                self.view.set_state(State::Ready, "");
                let said = self.board.account().to_string();
                self.say(on, &said, None);
                self.open_window(on, Some("Account"));
            }
            Tell::Summon => self.summon(on),
            Tell::Ear(yes) => self.view.set_hearing(yes || self.agent.is_hearing()),
            Tell::Hearing(yes, trouble) => {
                self.view.set_hearing(yes);
                if !trouble.is_empty() {
                    self.notice(on, &trouble);
                }
                if !self.agent.is_busy() && !self.tucked {
                    let said = if yes { format!("Listening. Tap {} to turn it off", self.settings.word("talk_key")) } else { "Not listening".into() };
                    self.say(on, &said, Some(""));
                }
            }
            Tell::Heard(text) => self.view.say("", Some(&text), &[], ""),
            Tell::Resume => {
                self.view.questioning = false;
                self.view.set_state(State::Working, "Working");
                self.view.say("", None, &[], "");
            }
            Tell::Ready => {
                self.view.set_state(State::Ready, "");
                let how = std::env::var("ZEPHYR_UPDATED").ok().filter(|_| !self.welcomed);
                self.welcomed = true;
                let word = how.and_then(|how| WELCOME.iter().find(|one| one.0 == how)).map_or("Ready", |one| one.1);
                let ready = format!("{word}. Tap {} to turn listening on", self.settings.word("talk_key"));
                self.say(on, self.os.prepare().unwrap_or(&ready), None);
            }
            Tell::Written(_) | Tell::Aloud(_) => {}
            Tell::Say(text) => {
                self.view.questioning = false;
                self.view.set_state(State::Ready, "");
                self.say(on, &text, None);
                if text.is_empty() {
                    self.fold(on);
                }
                self.rest = Some(Instant::now() + REST);
                self.drawing.finish(self.view.read_by.saturating_duration_since(Instant::now()).as_secs_f64().max(4.0));
            }
            Tell::Ask { question, options, detail } => {
                self.view.questioning = true;
                self.view.set_state(State::Working, "");
                self.view.say(&question, None, &options, &detail);
                self.come_back(on, false);
            }
            Tell::Pc(show) => self.showed(on, show),
        }
        self.redraw();
        if let Some(window) = self.room.as_mut().and_then(|room| room.window.as_mut()) {
            window.soon();
        }
    }

    fn say(&mut self, on: &ActiveEventLoop, text: &str, heard: Option<&str>) {
        self.view.say(text, heard, &[], "");
        if !text.is_empty() {
            self.come_back(on, false);
        }
    }

    fn notice(&mut self, on: &ActiveEventLoop, text: &str) {
        self.view.notice(text);
        self.come_back(on, false);
    }

    fn showed(&mut self, on: &ActiveEventLoop, show: Show) {
        match show {
            Show::Act(text) => {
                if !self.view.questioning {
                    self.view.set_state(State::Working, &text);
                }
            }
            Show::Cursor { spot, seconds, straight } => {
                self.rest = Some(Instant::now() + REST);
                self.pointer.travel((spot.0 as f64, spot.1 as f64), seconds, straight);
            }
            Show::Press(_) => {
                self.rest = Some(Instant::now() + REST);
                self.pointer.press();
            }
            Show::Shapes(shapes) => self.draw(on, shapes),
            Show::Hide(done) => {
                self.fade(0.0);
                let _ = done.send(());
            }
            Show::Unhide => self.fade(1.0),
            Show::Blocked(text) => self.notice(on, &format!("Blocked: {text}")),
            Show::Place(place, done) => {
                let went = self.carry(on, |held| held.put_at(on, place));
                let _ = done.send(went.map(|moved| if moved { String::new() } else { "I'm already there".into() }));
            }
            Show::PutBack(place) => {
                let place = place.as_array().and_then(|held| Some((held.first()?.as_f64()? as i32, held.get(1)?.as_f64()? as i32)));
                let _ = self.carry(on, |held| {
                    held.put(on, place);
                    Ok(())
                });
            }
        }
    }

    fn turn(&mut self, on: &ActiveEventLoop) {
        if self.room.is_none() {
            return;
        }
        let now = Instant::now();
        let mut next = self.look_at;
        let mut until = |at: Instant| next = next.min(at);
        let (beat, opacity) = (self.beat.now(), if self.hidden { 0.0 } else { 1.0 });
        let mut again = false;
        if beat {
            again |= self.pull(on);
            again |= self.pointer.tick(&self.wake, on, self.view.theme, |spot| scale_at(on, spot), opacity);
        }
        if self.rest.is_some_and(|at| at <= now) {
            self.rest = self.pointer.moving.then_some(now + REST);
            if self.rest.is_none() {
                self.pointer.rest();
                *self.agent.shared.pointer.lock().unwrap_or_else(|held| held.into_inner()) = None;
            }
        }
        self.rest.into_iter().for_each(&mut until);
        if !self.hidden {
            if let Some(left) = self.drawing.left() {
                self.draw(on, left);
            }
            self.drawing.tick(self.view.theme).into_iter().for_each(&mut until);
            if let Some(flight) = self.flight.as_mut().filter(|_| beat) {
                let going = flight.tick();
                let landed = flight.just_landed() && !flight.away;
                if !going {
                    self.flight = None;
                }
                if landed {
                    self.show_bar();
                }
                again = true;
            }
        }
        if self.view.note.as_ref().is_some_and(|one| one.1 <= now) {
            self.view.note = None;
            self.redraw();
        }
        self.view.note.iter().for_each(|one| until(one.1));
        if self.view.fold_at.is_some_and(|at| at <= now) {
            self.fold(on);
        }
        self.view.fold_at.into_iter().for_each(&mut until);
        if self.refresh.is_some_and(|at| at <= now) {
            self.refresh = None;
            self.board.refresh();
            if let Some(window) = self.room.as_mut().and_then(|room| room.window.as_mut()) {
                window.soon();
            }
        }
        self.refresh.into_iter().for_each(&mut until);
        if self.look_at <= now {
            self.look_at = now + LOOK;
            until(self.look_at);
            self.menu();
            if let Some(room) = &mut self.room && !self.hidden {
                room.window.iter_mut().for_each(Pane::keep_in_front);
                room.bar.keep_in_front();
                self.pointer.keep_in_front();
            }
            if self.haul.is_none() && self.drag.is_none() && self.room.as_ref().is_some_and(|room| room.bar.shown) {
                let (old, scale) = (self.rest_at, self.room.as_ref().map(|room| room.bar.scale));
                let was = self.room.as_ref().and_then(|room| room.bar.next);
                self.settle(on);
                if let Some(room) = &mut self.room && old == self.rest_at && scale == Some(room.bar.scale) {
                    room.bar.next = was;
                }
            }
        }
        again |= self.bar_turn(on, now, beat);
        if self.room.as_ref().and_then(|room| room.window.as_ref()).is_some_and(|window| window.shown && window.due(now)) {
            self.draw_window(on);
        }
        for card in &mut self.drawing.cards {
            if card.pane.due(now) {
                card.draw(self.view.theme, true);
            }
        }
        if self.drawing.cards.iter().any(|card| card.closed) {
            until(now);
        }
        if let Some(room) = &self.room {
            std::iter::once(&room.bar).filter(|bar| bar.shown).chain(room.window.as_ref().filter(|one| one.shown)).chain(self.drawing.cards.iter().map(|one| &one.pane)).filter_map(|pane| pane.next).for_each(&mut until);
        }
        if again || self.flight.is_some() {
            self.beat.again();
        }
        next = next.min(self.look_at);
        on.set_control_flow(ControlFlow::WaitUntil(next));
    }

    fn bar_turn(&mut self, on: &ActiveEventLoop, now: Instant, beat: bool) -> bool {
        if self.room.as_ref().is_none_or(|room| !room.bar.shown) {
            for deed in std::mem::take(&mut self.view.deeds) {
                self.act(on, deed);
            }
            return false;
        }
        if self.view.wide.goal != self.view.wanted_width() as f64 || self.view.tall.goal != self.view.measured as f64 {
            self.settle(on);
            self.stepped = now;
        }
        let moving = self.view.wide.moving() || self.view.tall.moving();
        if !moving && self.room.as_ref().is_some_and(|room| !room.bar.due(now)) {
            self.stepped = now;
            return false;
        }
        let passed = now.duration_since(self.stepped).as_secs_f64().min(0.03);
        if moving && !beat && self.room.as_ref().is_some_and(|room| !room.bar.due(now)) {
            return true;
        }
        self.stepped = now;
        let still = !(self.view.wide.step(passed) | self.view.tall.step(passed));
        self.draw_bar();
        for deed in std::mem::take(&mut self.view.deeds) {
            self.act(on, deed);
        }
        !still || self.view.wide.goal != self.view.wanted_width() as f64 || self.view.tall.goal != self.view.measured as f64
    }
}

fn room_width(app: &App) -> i32 {
    app.room.as_ref().map_or(0, |room| (room.bar.size.0 as f32 / room.bar.scale * units(room.bar.scale)) as i32)
}

impl ApplicationHandler<Wake> for App {
    fn resumed(&mut self, on: &ActiveEventLoop) {
        if self.room.is_some() {
            return;
        }
        if let Err(error) = self.open_room(on) {
            eprintln!("The bar couldn't be shown: {error}");
            on.exit();
            return;
        }
        self.agent.start();
        self.turn(on);
    }

    fn user_event(&mut self, on: &ActiveEventLoop, wake: Wake) {
        match wake {
            Wake::Tell(tell) => self.told(on, tell),
            Wake::Tray(pick) => self.picked(on, pick),
            Wake::Summon => self.summon(on),
            Wake::Frame => self.beat.came(),
            Wake::Word(word) => match word.as_str() {
                "settings" => self.open_window(on, None),
                "quit" => on.exit(),
                _ => {}
            },
            Wake::Access(event) => {
                if let Some(room) = &mut self.room {
                    let cards = self.drawing.cards.iter_mut().map(|one| &mut one.pane);
                    if let Some(pane) = std::iter::once(&mut room.bar).chain(&mut room.window).chain(cards).find(|pane| pane.window.id() == event.window_id) {
                        pane.access(event.window_event);
                    }
                }
            }
        }
        self.turn(on);
    }

    fn window_event(&mut self, on: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(room) = &mut self.room else { return };
        let bar = room.bar.window.id() == id;
        let window = room.window.as_ref().is_some_and(|one| one.window.id() == id);
        if bar {
            room.bar.event(&event);
        } else if window {
            room.window.iter_mut().for_each(|one| one.event(&event));
        } else {
            self.drawing.cards.iter_mut().filter(|one| one.pane.window.id() == id).for_each(|one| one.pane.event(&event));
        }
        match event {
            WindowEvent::Focused(yes) if bar => {
                self.view.active = yes;
                if !yes {
                    room.bar.takes_focus(false);
                }
                room.bar.soon();
            }
            WindowEvent::CursorEntered { .. } if bar => self.note_front(),
            WindowEvent::CursorMoved { .. } if self.drag.is_some() => self.drag_on(),
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } if self.drag.is_some() => self.drop_it(on),
            WindowEvent::CloseRequested if window => self.close_window(),
            _ => {}
        }
        self.turn(on);
    }

    fn about_to_wait(&mut self, on: &ActiveEventLoop) {
        self.turn(on);
    }
}

struct Keys {
    held: Option<global_hotkey::GlobalHotKeyManager>,
    now: Option<global_hotkey::hotkey::HotKey>,
}

impl Keys {
    fn new(wake: EventLoopProxy<Wake>, os: &dyn crate::os::System) -> Self {
        let wake = std::sync::Mutex::new(wake);
        global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(move |event: global_hotkey::GlobalHotKeyEvent| {
            if event.state() == global_hotkey::HotKeyState::Pressed {
                let _ = wake.lock().unwrap_or_else(|held| held.into_inner()).send_event(Wake::Summon);
            }
        }));
        let held = (!os.taps()).then(global_hotkey::GlobalHotKeyManager::new).and_then(|made| made.inspect_err(|error| eprintln!("Shortcuts don't work: {error}")).ok());
        Self { held, now: None }
    }

    fn set(&mut self, name: &str) {
        use global_hotkey::hotkey::{Code, HotKey, Modifiers};
        let Some(held) = &self.held else { return };
        let mods = Modifiers::CONTROL | if name.contains("Alt") { Modifiers::ALT } else { Modifiers::SHIFT };
        let wanted = HotKey::new(Some(mods), Code::Space);
        if self.now == Some(wanted) {
            return;
        }
        if let Some(old) = self.now.take() {
            let _ = held.unregister(old);
        }
        match held.register(wanted) {
            Ok(()) => self.now = Some(wanted),
            Err(error) => eprintln!("{name} is taken by another app: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens() -> Vec<Monitor> {
        monitors::arranged(vec![((0, 0, 1920, 1080), (0, 0, 1920, 1040), true), ((1920, 0, 4480, 1440), (1920, 0, 4480, 1400), false)])
    }

    #[test]
    fn the_bar_rests_at_the_top_or_where_it_was_put() {
        let at = |place| resting(place, &screens(), |_| 1.0, (540.0, 52.0), 620.0).unwrap().0;
        assert_eq!(at(None), (960 - 310, 12 - 28));
        assert_eq!(at(Some((3000, 1390))), (3000 - 310, 1400 - 52 - 24 + 12 - 28));
        assert_eq!(at(Some((1930, 0))).0, 1920 + 12 + 270 - 310);
        assert_eq!(at(Some((9000, 9000))), at(None));
    }

    #[test]
    fn the_chime_is_soft_and_fades() {
        let made = chime();
        let most = |part: &[f32]| part.iter().fold(0.0f32, |most, one| most.max(one.abs()));
        assert!((most(&made) - 0.35).abs() < 0.001);
        assert!(most(&made[made.len() - 4410..]) < 0.02);
    }
}
