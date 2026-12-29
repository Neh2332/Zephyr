use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Align2, CornerRadius, Id, Key, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, pos2, vec2};

use super::motion::{LIVELY, Spring};
use super::paint::{Glass, Theme, panel, theme};
use super::pane::{bold, medium};
use super::widgets::{Press, Wave, kind, plain, words, words_at};
use crate::calls::Call;
use crate::tables::bar as sizes;

pub const WIDTH: f32 = sizes::WIDTH as f32;
pub const SHADOW: f32 = sizes::SHADOW as f32;
pub const RADIUS: f32 = sizes::RADIUS as f32;
pub const TALL: f32 = sizes::TALL as f32;
pub const DOWN: f32 = sizes::DOWN as f32;
pub const INSIDE: f32 = sizes::INSIDE as f32;
const SMALL: f32 = sizes::SMALL as f32;
const LONG: f32 = sizes::LONG as f32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Starting,
    Ready,
    Working,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Deed {
    Ask(String),
    Answer(String),
    Listen,
    Stop,
    Settings,
    Call,
    Mind,
    Tuck,
    Power,
    Snooze(String),
    Notes(PathBuf),
    Brief(PathBuf),
    Focus(bool),
    Unfocus,
    Drag,
    Home,
    Expand,
    AlarmDone,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Choice {
    pub label: String,
    pub words: String,
    pub main: bool,
    pub deed: Deed,
}

pub struct View {
    pub theme: &'static Theme,
    pub clear: bool,
    pub state: State,
    pub status: String,
    pub talk_key: String,
    pub questioning: bool,
    pub compact: bool,
    pub talking: bool,
    pub hearing: bool,
    pub call: Option<Arc<Call>>,
    pub minding: bool,
    pub alarms: Vec<String>,
    pub energy: f32,
    pub reply: bool,
    pub heard: String,
    pub message: String,
    pub detail: String,
    pub choices: Vec<Choice>,
    pub fill: bool,
    pub note: Option<(String, Instant)>,
    pub composer: String,
    pub active: bool,
    pub hovered: bool,
    pub want_focus: bool,
    pub dragging: bool,
    pub wide: Spring,
    pub tall: Spring,
    pub measured: f32,
    pub keep_until: Instant,
    pub read_by: Instant,
    pub fold_at: Option<Instant>,
    pub deeds: Vec<Deed>,
    wave: Wave,
    small: Wave,
    long: Wave,
    mine: Wave,
    pub theirs: Wave,
    began: Instant,
}

const FOLD: Duration = Duration::from_secs(9);

fn seconds(value: f64) -> Duration {
    Duration::from_secs_f64(value.max(0.0))
}

impl View {
    pub fn new(look: &str, talk_key: &str) -> Self {
        let now = Instant::now();
        Self {
            theme: theme(look),
            clear: super::present::clear_glass(),
            state: State::Starting,
            status: "Starting".into(),
            talk_key: talk_key.into(),
            questioning: false,
            compact: false,
            talking: false,
            hearing: false,
            call: None,
            minding: false,
            alarms: Vec::new(),
            energy: 0.0,
            reply: false,
            heard: String::new(),
            message: String::new(),
            detail: String::new(),
            choices: Vec::new(),
            fill: true,
            note: None,
            composer: String::new(),
            active: false,
            hovered: false,
            want_focus: false,
            dragging: false,
            wide: Spring::new(WIDTH as f64),
            tall: Spring::new(TALL as f64),
            measured: TALL,
            keep_until: now,
            read_by: now,
            fold_at: None,
            deeds: Vec::new(),
            wave: Wave::new(44, 3.0, "Listening"),
            small: Wave::new(11, 3.0, "Listening"),
            long: Wave::new(40, 3.0, "Hearing you"),
            mine: Wave::new(22, 2.5, "Your side"),
            theirs: Wave::new(22, 2.5, "Their side"),
            began: now,
        }
    }

    pub fn fold_later(&mut self) {
        self.fold_at = Some(Instant::now() + FOLD);
    }

    pub fn status_line(&self) -> String {
        let said = match self.state {
            State::Ready => if self.hearing { "Listening" } else { "Not listening" }.into(),
            State::Working if self.questioning => self.message.clone(),
            _ => self.status.clone(),
        };
        if said.is_empty() { "Working".into() } else { said }
    }

    fn hint(&self) -> String {
        if self.questioning {
            return if self.hearing { "Say or type an answer" } else { "Type an answer" }.into();
        }
        if self.minding {
            return "Say \"Zephyr\" to ask me, or type".into();
        }
        if self.call.is_some() { "Say \"Zephyr\" first, or type a task".into() } else { format!("Type a task, or tap {} to talk", self.talk_key) }
    }

    pub fn set_hearing(&mut self, on: bool) {
        self.hearing = on;
        for wave in [&mut self.wave, &mut self.small, &mut self.long] {
            wave.clear();
        }
        self.talking &= on;
        self.energy = 0.0;
        self.compact = false;
    }

    pub fn hear(&mut self, level: f32) {
        for wave in [&mut self.wave, &mut self.small, &mut self.long] {
            wave.feed(level);
        }
        if self.call.is_some() {
            self.mine.feed(level);
        }
        let loud = (level.max(0.0).sqrt() * 2.2).min(1.0);
        self.energy += (loud - self.energy) * if loud > self.energy { 0.5 } else { 0.12 };
    }

    pub fn set_call(&mut self, call: Option<Arc<Call>>, minding: bool) {
        self.keep_until = Instant::now();
        self.mine.clear();
        self.theirs.clear();
        (self.call, self.minding, self.compact) = (call, minding, false);
        self.fold_later();
    }

    pub fn set_state(&mut self, state: State, status: &str) {
        self.state = state;
        if state != State::Ready && !self.questioning {
            self.status = status.into();
        }
        self.compact = false;
    }

    pub fn notice(&mut self, text: &str) {
        self.note = Some((text.into(), Instant::now() + Duration::from_secs(12)));
        self.compact = false;
    }

    pub fn alarm(&mut self, text: Option<&str>) {
        if let Some(text) = text && !self.alarms.iter().any(|one| one == text) {
            self.alarms.push(text.into());
        }
        self.compact = false;
        self.fold_later();
    }

    pub fn say(&mut self, text: &str, heard: Option<&str>, options: &[String], detail: &str) {
        let count = text.split_whitespace().count() as f64;
        let now = Instant::now();
        self.keep_until = if count > 16.0 { now + seconds((count * 0.55).min(90.0)) } else { now };
        self.read_by = now + seconds((count * 0.3).clamp(4.0, 8.0));
        if let Some(heard) = heard {
            self.heard = heard.into();
        }
        (self.message, self.detail) = (text.into(), detail.into());
        let decided = options.iter().map(|one| one.to_lowercase()).eq(["yes", "no"]);
        self.choices = options.iter().map(|one| Choice { label: one.clone(), words: one.clone(), main: decided && one.eq_ignore_ascii_case("yes"), deed: Deed::Answer(one.clone()) }).collect();
        if decided {
            self.choices.reverse();
        }
        self.fill = true;
        self.reply = !text.is_empty() || !self.heard.is_empty();
        self.fold_later();
    }

    pub fn join_in(&mut self, text: &str) {
        if self.questioning {
            if !text.is_empty() && text != "Thinking" {
                self.notice(text);
            }
            return;
        }
        self.say(text, Some(if text.is_empty() { "" } else { "Masterminding" }), &[], "");
        let count = text.split_whitespace().count() as f64;
        self.keep_until = Instant::now() + if text.is_empty() { Duration::ZERO } else { seconds((count * 0.7).clamp(14.0, 75.0)) };
    }

    pub fn notes(&mut self, text: &str, path: Option<PathBuf>, about: &str) {
        self.say(text, Some(about), &[], "");
        if let Some(path) = path {
            let plain = about == "Call notes";
            let read = Choice { label: "Read notes".into(), words: "Read notes".into(), main: plain, deed: Deed::Notes(path.clone()) };
            let brief = Choice { label: "Copy a full brief for another AI".into(), words: "Copy brief".into(), main: true, deed: Deed::Brief(path) };
            self.choices = if plain { vec![read] } else { vec![brief, read] };
            self.fill = false;
        }
    }

    pub fn set_talking(&mut self, on: bool) {
        if on == self.talking {
            return;
        }
        self.talking = on;
        if on {
            self.long.clear();
        }
        if self.compact {
            return;
        }
        if self.reply && !self.message.is_empty() {
            self.fold_at = if on { None } else { Some(Instant::now() + FOLD) };
        } else if on && !self.kept_open() {
            self.compact = true;
        }
    }

    fn kept_open(&self) -> bool {
        self.state != State::Ready || self.questioning || self.call.is_some() || !self.alarms.is_empty() || self.note.is_some() || self.active || !self.composer.is_empty() || self.hovered
    }

    pub fn folds(&mut self) -> bool {
        if self.talking || self.hovered || self.active || self.note.is_some() || Instant::now() < self.keep_until {
            self.fold_later();
            return false;
        }
        self.fold_at = None;
        let folds = self.state == State::Ready && !self.questioning && self.alarms.is_empty();
        if folds {
            self.reply = false;
        }
        folds
    }

    pub fn glowing(&self) -> bool {
        matches!(self.state, State::Working | State::Starting) && !self.questioning && *LIVELY
    }

    pub fn wanted_width(&self) -> f32 {
        if self.compact { 36.0 + if self.talking { LONG } else { SMALL } + 24.0 } else { WIDTH }
    }

    pub fn shape(&self, window: f32) -> Rect {
        let wide = self.wide.value as f32;
        Rect::from_min_size(pos2((window - wide) / 2.0, SHADOW), vec2(wide, (self.tall.value as f32).max(TALL)))
    }

    pub fn window_height(&self) -> f32 {
        (self.tall.value.max(self.tall.goal) as f32).max(TALL).ceil() + 2.0 * SHADOW + 6.0
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let shape = self.shape(ui.max_rect().width());
        let glass = Glass { body: shape, radius: RADIUS, reach: SHADOW, clear: self.clear, energy: if self.hearing { self.energy } else { 0.0 }, turn: self.glowing().then(|| (self.began.elapsed().as_secs_f32() * 0.45).fract()) };
        panel(ui.painter(), glass, self.theme);
        if self.glowing() {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
        if self.call.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        let hovered = ui.input(|held| held.pointer.latest_pos()).is_some_and(|spot| shape.contains(spot));
        self.hovered = hovered;
        let back = ui.interact(shape, Id::unique("back"), Sense::click_and_drag());
        if back.drag_started() {
            self.deeds.push(Deed::Drag);
        }
        if back.double_clicked() {
            self.deeds.push(Deed::Home);
        }
        if self.active && ui.input(|held| held.key_pressed(Key::Escape)) {
            self.deeds.push(Deed::Unfocus);
        }
        let wide = self.wanted_width();
        let left = shape.center().x - wide / 2.0;
        let mut inner = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(pos2(left, shape.min.y), vec2(wide, 4000.0))));
        inner.set_clip_rect(shape);
        self.controls(&mut inner, Rect::from_min_size(pos2(left, shape.min.y), vec2(wide, TALL)));
        let mut down = shape.min.y + TALL;
        if self.call.is_some() {
            down = self.calling(&mut inner, left, down);
        }
        let mut part = |view: &mut Self, inner: &mut Ui, show: fn(&mut Self, &mut Ui)| {
            let mut box_ = inner.new_child(UiBuilder::new().max_rect(Rect::from_min_size(pos2(left + 22.0, down), vec2(INSIDE, 4000.0))));
            show(view, &mut box_);
            down = box_.min_rect().bottom() + 16.0;
        };
        if !self.alarms.is_empty() {
            part(self, &mut inner, Self::ringing);
        }
        if self.reply {
            part(self, &mut inner, Self::replied);
        }
        if self.note.is_some() {
            part(self, &mut inner, |view, ui| {
                let text = view.note.as_ref().map(|one| one.0.clone()).unwrap_or_default();
                words(ui, &text, kind(13.0, plain, view.theme.strong));
            });
        }
        self.measured = (down - shape.min.y).ceil();
        if self.compact && hovered {
            self.deeds.push(Deed::Expand);
        }
    }

    fn controls(&mut self, ui: &mut Ui, row: Rect) {
        let theme = self.theme;
        let button = |ui: &mut Ui, left: f32, press: Press| press.show_in(ui, Rect::from_min_size(pos2(left, row.center().y - 18.0), vec2(36.0, 36.0)), theme);
        let started = self.state != State::Starting;
        let label = format!("Turn listening {} ({})", if self.hearing { "off" } else { "on" }, self.talk_key);
        if button(ui, row.min.x + 8.0, Press::icon(&label, "mic").on(self.hearing).enabled(started)) {
            self.deeds.push(Deed::Listen);
        }
        let start = row.min.x + 48.0;
        if self.compact {
            let (wave, wide, tall) = if self.talking { (&self.long, LONG, 30.0) } else { (&self.small, SMALL, 24.0) };
            wave.show_in(ui, Rect::from_min_size(pos2(start, row.center().y - tall / 2.0), vec2(wide, tall)));
            return;
        }
        let mut right = row.max.x - 8.0;
        let mut put = |ui: &mut Ui, press: Press, deed: Deed, deeds: &mut Vec<Deed>| {
            right -= 36.0;
            if button(ui, right, press) {
                deeds.push(deed);
            }
            right -= 4.0;
        };
        put(ui, Press::icon("Quit Zephyr", "power"), Deed::Power, &mut self.deeds);
        put(ui, Press::icon("Hide Zephyr", "close"), Deed::Tuck, &mut self.deeds);
        put(ui, Press::icon("Settings", "settings"), Deed::Settings, &mut self.deeds);
        let on_call = self.call.is_some();
        put(ui, Press::icon(if self.minding { "End masterminding" } else { "Start masterminding" }, "mind").on(self.minding).enabled(started && (self.minding || !on_call)), Deed::Mind, &mut self.deeds);
        put(ui, Press::icon(if on_call && !self.minding { "End call mode" } else { "Start call mode" }, "call").on(on_call && !self.minding).enabled(started && !self.minding), Deed::Call, &mut self.deeds);
        if self.state == State::Working {
            put(ui, Press::icon("Stop (Esc twice)", "stop"), Deed::Stop, &mut self.deeds);
        }
        let mut send = false;
        if !self.composer.trim().is_empty() && started {
            right -= 36.0;
            send = button(ui, right, Press::icon("Send", "send").main(true));
            right -= 4.0;
        }
        let middle = Rect::from_min_max(pos2(start, row.center().y - 18.0), pos2(right, row.center().y + 18.0));
        let busy = matches!(self.state, State::Working | State::Starting) && !self.questioning;
        let typing = self.active || self.want_focus || !self.composer.is_empty();
        if busy {
            words_at(ui, middle.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, &self.status, kind(14.0, medium, theme.second), middle.width() - 12.0);
        } else if self.state == State::Ready && !self.questioning && self.hearing && !typing {
            self.wave.show_in(ui, middle);
            if ui.interact(middle, Id::unique("waves"), Sense::click()).clicked() {
                self.deeds.push(Deed::Focus(true));
            }
        } else {
            send |= self.compose(ui, middle);
        }
        if send {
            let text = std::mem::take(&mut self.composer).trim().to_string();
            if !text.is_empty() {
                self.deeds.push(Deed::Unfocus);
                self.deeds.push(if self.questioning { Deed::Answer(text) } else { Deed::Ask(text) });
            }
        }
    }

    fn compose(&mut self, ui: &mut Ui, middle: Rect) -> bool {
        let id = Id::unique("composer");
        if self.want_focus && self.active {
            ui.memory_mut(|held| held.request_focus(id));
            self.want_focus = false;
        }
        let hint = egui::RichText::new(self.hint()).color(self.theme.muted);
        let edit = egui::TextEdit::singleline(&mut self.composer).id(id).frame(egui::Frame::NONE).char_limit(4000).hint_text(hint).align(Align2::LEFT_CENTER).desired_width(f32::INFINITY);
        let held = ui.put(middle.shrink2(vec2(8.0, 4.0)), edit);
        held.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Task"));
        if held.drag_started() && self.composer.is_empty() {
            self.deeds.push(Deed::Drag);
        } else if held.clicked() && !self.active {
            self.deeds.push(Deed::Focus(true));
        }
        held.lost_focus() && ui.input(|held| held.key_pressed(Key::Enter))
    }

    fn calling(&mut self, ui: &mut Ui, left: f32, top: f32) -> f32 {
        let theme = self.theme;
        let Some(call) = self.call.clone() else { return top };
        let spent = call.length() as u64;
        let clock = if spent >= 3600 { format!("{}:{:02}:{:02}", spent / 3600, spent % 3600 / 60, spent % 60) } else { format!("{}:{:02}", spent / 60, spent % 60) };
        let middle = top + 16.0;
        words_at(ui, pos2(left + 22.0, middle), Align2::LEFT_CENTER, &clock, kind(13.0, bold, theme.strong), 60.0);
        let mut right = left + WIDTH - 12.0;
        let mut put = |ui: &mut Ui, press: Press| {
            let wide = press.needed(ui);
            right -= wide;
            let clicked = press.show_in(ui, Rect::from_min_size(pos2(right, top), vec2(wide, 32.0)), theme);
            right -= 10.0;
            clicked
        };
        if put(ui, Press::words("End and write the notes", if self.minding { "End" } else { "End call" }).size(32.0)) {
            self.deeds.push(if self.minding { Deed::Mind } else { Deed::Call });
        }
        if self.minding && put(ui, Press::words("Show what's decided and what's open", "Board").size(32.0)) {
            self.deeds.push(Deed::Notes(call.path.clone()));
        }
        let start = left + 22.0 + 62.0;
        let half = (right - start) / 2.0;
        for (at, (name, wave)) in [(if self.minding { "Here" } else { "You" }, &self.mine), (if self.minding { "Call" } else { "Them" }, &self.theirs)].into_iter().enumerate() {
            let from = start + half * at as f32;
            let drawn = words_at(ui, pos2(from, middle), Align2::LEFT_CENTER, name, kind(12.0, plain, theme.muted), 60.0);
            wave.show_in(ui, Rect::from_min_max(pos2(drawn.max.x + 10.0, middle - 11.0), pos2(from + half - 10.0, middle + 11.0)));
        }
        top + 44.0
    }

    fn ringing(&mut self, ui: &mut Ui) {
        let Some(text) = self.alarms.first().cloned() else { return };
        words(ui, &text, kind(18.0, bold, self.theme.text));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let half = (INSIDE - 8.0) / 2.0;
            if Press::words("Remind me again in 10 minutes", "10 more minutes").wide(half).show(ui, self.theme) {
                self.deeds.push(Deed::Snooze(text.clone()));
            }
            if Press::words("Done", "Done").main(true).wide(half).show(ui, self.theme) {
                self.deeds.push(Deed::AlarmDone);
            }
        });
    }

    fn replied(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 6.0;
        if !self.heard.is_empty() {
            words(ui, &self.heard, kind(13.0, plain, self.theme.muted));
        }
        if !self.message.is_empty() {
            words(ui, &self.message, kind(15.0, medium, self.theme.text));
        }
        if !self.detail.is_empty() {
            egui::Frame::new().fill(self.theme.raised).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::symmetric(12, 10)).stroke(Stroke::NONE).show(ui, |ui| {
                ui.set_width(INSIDE - 24.0);
                ScrollArea::vertical().max_height(170.0).min_scrolled_height(24.0).show(ui, |ui| {
                    ui.add(egui::Label::new(super::widgets::job(&self.detail, kind(14.0, plain, self.theme.text), INSIDE - 36.0)).selectable(true).wrap());
                });
            });
        }
        if !self.choices.is_empty() {
            ui.add_space(8.0);
            self.offer(ui);
        }
    }

    fn offer(&mut self, ui: &mut Ui) {
        const GAP: f32 = 8.0;
        let sizes: Vec<f32> = self.choices.iter().map(|one| Press::words(&one.label, &one.words).needed(ui).min(INSIDE)).collect();
        let widest = sizes.iter().copied().fold(0.0, f32::max);
        let together = sizes.iter().map(|one| one + GAP).sum::<f32>() - GAP <= INSIDE;
        let across = if together { sizes.len() } else if 2.0 * widest + GAP <= INSIDE { 2 } else { 1 };
        let mut picked = None;
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for (line, pair) in self.choices.chunks(across).zip(sizes.chunks(across)) {
            let spare = (INSIDE - pair.iter().sum::<f32>() - GAP * (pair.len() - 1) as f32).max(0.0) / pair.len() as f32;
            ui.horizontal(|ui| {
                for (one, wide) in line.iter().zip(pair) {
                    if Press::words(&one.label, &one.words).main(one.main).wide(wide + if self.fill { spare } else { 0.0 }).show(ui, self.theme) {
                        picked = Some(one.deed.clone());
                    }
                }
            });
        }
        self.deeds.extend(picked);
    }
}
