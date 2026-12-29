use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{Datelike, Local, NaiveDateTime, TimeZone, Timelike};
use egui::text::LayoutJob;
use egui::{Align2, Color32, CornerRadius, CursorIcon, Id, Key, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2};
use serde_json::{Value, json};

use super::paint::{Glass, ON, Theme, accent, faded, icon, panel, theme};
use super::pane::{bold, medium};
use super::widgets::{Press, Type, Wave, field, job, kind, meter, plain, segments, switch, words, words_at};
use crate::agent::Agent;
use crate::calls;
use crate::intent::Skipped;
use crate::mem::Contact;
use crate::store::{self, Settings};
use crate::tables::settings_window::{MOST_STEPS, PAGES, PLAN, SHOWN};
use crate::{alerts, desk, install, mastermind, safe, updates};

pub const SHADOW: f32 = 28.0;
pub const RADIUS: f32 = 22.0;
pub const GRIP: f32 = 6.0;
const SIDE: f32 = 196.0;

pub const SYSTEM_MIC: &str = if cfg!(windows) { "Windows default" } else { "System default" };
pub const START: &str = if cfg!(windows) { "Start with Windows" } else if cfg!(target_os = "macos") { "Start with this Mac" } else { "Start with the computer" };
const VAULT: &str = if cfg!(windows) { "Windows Credential Manager" } else if cfg!(target_os = "macos") { "your keychain" } else { "your system's keyring" };
const HERE: &str = if cfg!(target_os = "macos") { "this Mac" } else { "this PC" };

#[derive(Clone, PartialEq, Debug)]
pub enum Want {
    Change(&'static str, Value),
    Startup(bool),
    ClearDrawings,
    Close,
    Minimize,
    Drag([i32; 2]),
}

#[derive(Clone, PartialEq, Debug)]
enum Gone {
    Alert(String),
    Watch(String),
    Todo(String),
    Contact(Contact),
    Note(String),
    App(String),
    Fact(String),
    Taste(String),
}

type Row = (String, String, Gone);

#[derive(Default)]
struct Kept {
    alerts: Vec<Row>,
    watches: Vec<Row>,
    todos: Vec<Row>,
    contacts: Vec<Row>,
    notes: Vec<Row>,
    apps: Vec<Row>,
    facts: Vec<Row>,
    taste: Vec<Row>,
    calls: Vec<(PathBuf, String)>,
    minds: Vec<(PathBuf, String)>,
    skipped: Vec<Skipped>,
    past: Vec<(crate::history::Item, bool)>,
    usage: Vec<[String; 2]>,
}

struct Reader {
    path: PathBuf,
    title: String,
    length: String,
    minds: bool,
    notes: calls::Notes,
    brief: String,
}

pub struct Board {
    agent: Arc<Agent>,
    settings: Settings,
    theme: &'static Theme,
    clear: bool,
    page: &'static str,
    reader: Option<Reader>,
    brief: Option<(PathBuf, String)>,
    kept: Kept,
    plan: Value,
    account: (String, bool),
    update: String,
    testing: bool,
    heard: String,
    pub wave: Wave,
    log_words: String,
    own_words: String,
    rules: String,
    key: String,
    fact: String,
    fact_hint: String,
    microphones: Vec<String>,
    starts: bool,
    pub wants: Vec<Want>,
}

fn short(number: f64) -> String {
    if number >= 1000.0 { format!("{:.1}k", number / 1000.0).replace(".0k", "k") } else { format!("{number:.0}") }
}

fn when(stamp: &Value) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
    let Some(stamp) = stamp.as_f64().filter(|stamp| *stamp >= now) else { return String::new() };
    let Some(moment) = Local.timestamp_opt(stamp as i64, 0).single().map(|one| one.naive_local()) else { return String::new() };
    let clock = alerts::time_of_day(moment);
    if stamp - now < 86400.0 { format!("Resets at {clock}") } else { format!("Resets {} at {clock}", moment.format("%A")) }
}

fn day_of(moment: NaiveDateTime, today: chrono::NaiveDate) -> String {
    match (today - moment.date()).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => format!("{}, {} {}", moment.format("%A"), moment.format("%B"), moment.day()),
    }
}

fn clock(moment: NaiveDateTime) -> String {
    format!("{}:{:02} {}", moment.hour12().1, moment.minute(), if moment.hour12().0 { "PM" } else { "AM" })
}

fn rich(text: &str, look: Type, wide: f32) -> LayoutJob {
    let mut made = job("", look, wide);
    made.sections.clear();
    let pieces: Vec<&str> = text.split("**").collect();
    let whole = pieces.len() % 2 == 1;
    for (at, piece) in pieces.iter().enumerate() {
        let family = if whole && at % 2 == 1 { bold } else { look.family };
        let one = job(piece, Type { family, ..look }, wide);
        made.append(if whole || at == 0 { piece } else { "" }, 0.0, one.sections[0].format.clone());
        if !whole && at > 0 {
            made.append(&format!("**{piece}"), 0.0, one.sections[0].format.clone());
        }
    }
    made
}

fn passage(ui: &mut Ui, text: &str, look: Type) {
    let job = rich(text, look, ui.available_width());
    ui.add(egui::Label::new(job).selectable(true).wrap());
}

fn bullet(ui: &mut Ui, text: &str, look: Type) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.label(job("\u{2022}", look, 20.0));
        ui.vertical(|ui| passage(ui, text, look));
    });
}

fn markdown(ui: &mut Ui, text: &str, theme: &Theme) {
    let look = kind(14.0, plain, theme.text);
    for line in text.lines().map(str::trim_end).filter(|line| !line.trim().is_empty()) {
        let bare = line.trim_start();
        if let Some(head) = bare.strip_prefix('#') {
            ui.add_space(6.0);
            passage(ui, head.trim_start_matches(['#', ' ']), kind(15.0, bold, theme.text));
        } else if let Some(item) = bare.strip_prefix("- ").or_else(|| bare.strip_prefix("* ")) {
            bullet(ui, item, look);
        } else {
            passage(ui, bare, look);
        }
    }
}

fn head(ui: &mut Ui, theme: &Theme, title: &str) {
    if !title.is_empty() {
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            words(ui, title, kind(13.0, bold, theme.second));
        });
        ui.add_space(8.0);
    }
}

fn card(ui: &mut Ui, theme: &Theme, title: &str, pad: (i8, i8), inside: impl FnOnce(&mut Ui)) {
    head(ui, theme, title);
    egui::Frame::new().fill(theme.raised).stroke(Stroke::new(1.0, theme.line)).corner_radius(CornerRadius::same(16)).inner_margin(egui::Margin::symmetric(pad.0, pad.1)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        inside(ui);
    });
}

fn line(ui: &mut Ui, theme: &Theme) {
    if ui.min_rect().height() > 1.0 {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, theme.line);
    }
}

fn tall(ui: &Ui, text: &str, look: Type, wide: f32) -> f32 {
    if text.is_empty() { 0.0 } else { ui.fonts_mut(|held| held.layout_job(job(text, look, wide))).size().y }
}

fn row<R>(ui: &mut Ui, theme: &Theme, label: &str, help: &str, size: Vec2, control: impl FnOnce(&mut Ui) -> R) -> R {
    line(ui, theme);
    let wide = ui.available_width();
    let text = (wide - size.x - 24.0).max(80.0);
    let (name, about) = (kind(14.0, plain, theme.text), kind(13.0, plain, theme.muted));
    let block = tall(ui, label, name, text) + if help.is_empty() { 0.0 } else { 3.0 + tall(ui, help, about, text) };
    let (rect, _) = ui.allocate_exact_size(vec2(wide, block.max(size.y) + 26.0), Sense::hover());
    let left = Rect::from_min_size(pos2(rect.min.x, rect.center().y - block / 2.0), vec2(text, block));
    let mut side = ui.new_child(UiBuilder::new().max_rect(left).id_salt((label, "words")));
    words(&mut side, label, name);
    if !help.is_empty() {
        side.add_space(3.0);
        words(&mut side, help, about);
    }
    let right = Rect::from_min_size(pos2(rect.max.x - size.x, rect.center().y - size.y / 2.0), size);
    control(&mut ui.new_child(UiBuilder::new().max_rect(right).id_salt(label)))
}

fn press(ui: &mut Ui, theme: &Theme, label: &str, help: &str, button: Press) -> bool {
    let size = vec2(button.needed(ui), button.size);
    row(ui, theme, label, help, size, |ui| button.show(ui, theme))
}

impl Board {
    pub fn new(agent: Arc<Agent>) -> Self {
        let settings = agent.settings();
        Self {
            theme: theme(settings.word("theme")),
            clear: super::present::clear_glass(),
            own_words: settings.word("words").into(),
            rules: settings.word("instructions").into(),
            settings,
            agent,
            page: "General",
            reader: None,
            brief: None,
            kept: Kept::default(),
            plan: store::read_json(&store::at("plan.json")),
            account: ("Connecting to Claude".into(), false),
            update: String::new(),
            testing: false,
            heard: "Say something and see what Zephyr hears. Nothing is sent.".into(),
            wave: Wave::new(44, 3.0, "Listening"),
            log_words: "Finds lines that were edited or taken out of the middle.".into(),
            key: String::new(),
            fact: String::new(),
            fact_hint: "Something to remember, such as: my work browser is Firefox".into(),
            microphones: Vec::new(),
            starts: install::starts_with_computer(),
            wants: Vec::new(),
        }
    }

    pub fn open(&mut self, page: Option<&str>) {
        if let Some(page) = page {
            self.turn_to(page);
        }
        self.starts = install::starts_with_computer();
        self.refresh();
    }

    fn turn_to(&mut self, page: &str) {
        self.reader = None;
        self.page = PAGES.iter().map(|one| one[0]).find(|one| *one == page).unwrap_or("General");
    }

    pub fn reflect(&mut self, settings: Settings) {
        self.theme = theme(settings.word("theme"));
        self.settings = settings;
        self.starts = install::starts_with_computer();
    }

    pub fn show_plan(&mut self, info: Value) {
        self.plan = info;
    }

    pub fn show_account(&mut self, text: &str, on: bool) {
        self.account = (text.into(), on);
    }

    pub fn account(&self) -> &str {
        &self.account.0
    }

    pub fn show_update(&mut self, text: &str) {
        self.update = text.into();
    }

    pub fn show_test(&mut self, on: bool, text: &str) {
        self.testing = on;
        self.heard = text.into();
        self.wave.clear();
    }

    pub fn show_brief(&mut self, path: PathBuf, state: String) {
        self.brief = Some((path, state));
        self.reread();
    }

    pub fn refresh(&mut self) {
        let agent = self.agent.clone();
        let own = |text: &str| text.to_string();
        let now = alerts::now();
        let mut kept = Kept::default();
        for one in agent.alerts.items() {
            let at = if one.days.is_empty() { alerts::spell(one.at, now) } else { format!("{} at {}", alerts::spell_days(&one.days), alerts::time_of_day(one.at)) };
            kept.alerts.push((one.text.clone(), at, Gone::Alert(one.id.clone())));
        }
        for one in agent.watches.lock().unwrap_or_else(|held| held.into_inner()).iter() {
            kept.watches.push((if one.text.is_empty() { format!("{} is done", one.target) } else { one.text.clone() }, one.title.clone(), Gone::Watch(one.id.clone())));
        }
        for one in desk::todos().iter().filter(|one| one["done"] != json!(true)) {
            let text = one["text"].as_str().unwrap_or("");
            kept.todos.push((own(text), String::new(), Gone::Todo(own(text))));
        }
        {
            let mem = agent.mem.lock().unwrap_or_else(|held| held.into_inner());
            for one in &mem.contacts {
                let word = |key: &str| one.get(key).and_then(Value::as_str).unwrap_or("");
                kept.contacts.push((format!("{} · {}", word("name"), crate::py::title(word("app"))), own(if word("thread").is_empty() { "Name only" } else { "Conversation ID matched" }), Gone::Contact(one.clone())));
            }
            kept.notes = mem.lines(40).into_iter().map(|(note, text, times)| (text, times, Gone::Note(note.id))).collect();
            kept.apps = mem.usage(40).into_iter().map(|(name, used)| (name.clone(), used, Gone::App(name))).collect();
        }
        kept.facts = agent.memory.facts().into_iter().rev().map(|one| (one.clone(), String::new(), Gone::Fact(one))).collect();
        kept.taste = agent.taste.facts().into_iter().rev().map(|one| (one.clone(), String::new(), Gone::Taste(one))).collect();
        let live = agent.call().map(|call| call.path.clone());
        kept.calls = calls::recent_calls(20).into_iter().filter(|path| Some(path) != live.as_ref()).map(|path| (path.clone(), calls::spell_start(&path))).collect();
        kept.minds = mastermind::recent(20).into_iter().filter(|path| Some(path) != live.as_ref()).map(|path| (path.clone(), format!("{}, {}", mastermind::topic(&path), calls::spell_start(&path)))).collect();
        kept.skipped = agent.ear.lock().unwrap_or_else(|held| held.into_inner()).skipped.iter().rev().take(5).cloned().collect();
        {
            let past = agent.history.lock().unwrap_or_else(|held| held.into_inner());
            kept.past = past.items.iter().rev().take(SHOWN as usize).map(|item| (item.clone(), past.can_undo(item))).collect();
        }
        let totals = [0, 6].map(|days| store::usage_since(&store::at("usage.json"), days));
        let spell = |key: &str| {
            totals.each_ref().map(|total| {
                let of = |key: &str| total.get(key).and_then(Value::as_f64).unwrap_or(0.0);
                if key != "seconds" { short(of(key)) } else if of("tasks") > 0.0 { format!("{:.1} s", of("seconds") / of("tasks")) } else { "None yet".into() }
            })
        };
        kept.usage = ["tasks", "input", "cached", "output", "seconds"].map(spell).into();
        self.kept = kept;
        self.reread();
    }

    fn reread(&mut self) {
        if let Some(path) = self.reader.as_ref().map(|one| one.path.clone()) {
            self.read(&path);
        }
    }

    fn read(&mut self, path: &Path) -> bool {
        let minds = path.parent() == Some(store::at("masterminds").as_path());
        let Ok(notes) = calls::read_notes(path) else {
            self.turn_to(if minds { "Masterminding" } else { "Calls" });
            return false;
        };
        let live = self.agent.call().is_some_and(|call| call.path == path);
        let start = calls::spell_start(path);
        let brief = if minds { mastermind::brief_of(path) } else { String::new() };
        let brief = brief.split(crate::tables::mastermind::WHOLE).next().unwrap_or("").trim_start_matches(crate::tables::mastermind::HANDOVER).trim().to_string();
        let length = if live { "Now".into() } else if minds && !notes.length.is_empty() { format!("{start}, {}", notes.length) } else { notes.length.clone() };
        self.reader = Some(Reader { path: path.into(), title: if minds { mastermind::topic(path) } else { start }, length, minds, notes, brief });
        true
    }

    pub fn open_notes(&mut self, path: Option<PathBuf>, kind: &str) {
        let minds = kind == "mastermind";
        if self.brief.as_ref().is_some_and(|one| one.1 != "Writing") {
            self.brief = None;
        }
        let live = self.agent.call().map(|call| call.path.clone());
        let path = path.or_else(|| live.clone().filter(|_| minds && self.agent.minding())).or_else(|| if minds { mastermind::recent(20) } else { calls::recent_calls(20) }.into_iter().find(|one| Some(one) != live.as_ref()));
        match path {
            Some(path) => {
                self.open(None);
                self.read(&path);
            }
            None => self.open(Some(if minds { "Masterminding" } else { "Calls" })),
        }
    }

    pub fn leave(&mut self) {
        self.keep_words();
        self.keep_rules();
        if self.testing {
            self.agent.stop_test();
        }
    }

    fn change(&mut self, key: &'static str, value: impl Into<Value>) {
        self.wants.push(Want::Change(key, value.into()));
    }

    fn keep_words(&mut self) {
        let text = self.own_words.trim().to_string();
        if text != self.settings.word("words") {
            self.change("words", text);
        }
    }

    fn keep_rules(&mut self) {
        let text: String = self.rules.trim().chars().take(2000).collect();
        if text != self.settings.word("instructions") {
            self.change("instructions", text);
        }
    }

    fn drop_one(&mut self, gone: Gone) {
        let mem = || self.agent.mem.lock().unwrap_or_else(|held| held.into_inner());
        match gone {
            Gone::Alert(id) => drop(self.agent.alerts.remove(|one| one.id == id)),
            Gone::Watch(id) => self.agent.stop_watch(&id),
            Gone::Todo(text) => desk::finish_todo(&text),
            Gone::Contact(one) => mem().remove_contact(&one),
            Gone::Note(id) => mem().remove(&id),
            Gone::App(name) => mem().remove_app(&name),
            Gone::Fact(text) => self.agent.memory.remove(&text),
            Gone::Taste(text) => self.agent.taste.remove(&text),
        }
        self.refresh();
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let body = ui.max_rect().shrink(SHADOW);
        panel(ui.painter(), Glass { body, radius: RADIUS, reach: SHADOW, clear: self.clear, energy: 0.0, turn: None }, self.theme);
        let back = ui.interact(ui.max_rect(), Id::unique("back"), Sense::drag());
        if let Some(spot) = back.hover_pos().or_else(|| back.interact_pointer_pos()) {
            let near = |low: bool, high: bool| if low { -1 } else if high { 1 } else { 0 };
            let edge = [near(spot.x < body.min.x + GRIP, spot.x > body.max.x - GRIP), near(spot.y < body.min.y + GRIP, spot.y > body.max.y - GRIP)];
            match edge {
                [0, 0] => {}
                [_, 0] => ui.set_cursor_icon(CursorIcon::ResizeHorizontal),
                [0, _] => ui.set_cursor_icon(CursorIcon::ResizeVertical),
                [across, down] => ui.set_cursor_icon(if across == down { CursorIcon::ResizeNwSe } else { CursorIcon::ResizeNeSw }),
            }
            if back.drag_started() {
                self.wants.push(Want::Drag(edge));
            }
        }
        let typing = ui.ctx().egui_wants_keyboard_input();
        if ui.input(|held| held.key_pressed(Key::Escape)) && !egui::Popup::is_any_open(ui.ctx()) {
            if typing {
                ui.memory_mut(|held| held.stop_text_input());
            }
            self.wants.push(Want::Close);
        }
        let side = Rect::from_min_max(body.min + vec2(1.0, 1.0), pos2(body.min.x + SIDE, body.max.y - 1.0));
        self.sidebar(ui, side);
        let mut right = body.max.x - 11.0;
        for (label, picture, want) in [("Close", "close", Want::Close), ("Minimize", "minimize", Want::Minimize)] {
            right -= 34.0;
            if Press::icon(label, picture).size(34.0).show_in(ui, Rect::from_min_size(pos2(right, body.min.y + 11.0), vec2(34.0, 34.0)), self.theme) {
                self.wants.push(want);
            }
            right -= 4.0;
        }
        let area = Rect::from_min_max(pos2(side.max.x + 1.0, body.min.y + 45.0), pos2(body.max.x - 4.0, body.max.y - 13.0));
        let mut main = ui.new_child(UiBuilder::new().max_rect(area));
        main.set_clip_rect(area);
        let salt = self.reader.as_ref().map_or(self.page.to_string(), |one| one.path.display().to_string());
        ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show(&mut main, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 28, right: 24, top: 0, bottom: 16 }).show(ui, |ui| {
                if self.reader.is_some() {
                    self.reading(ui);
                    return;
                }
                words(ui, self.page, kind(24.0, bold, self.theme.text));
                ui.add_space(14.0);
                match self.page {
                    "Voice" => self.voice(ui),
                    "Screen" => self.screen(ui),
                    "Calls" => self.calls(ui),
                    "Masterminding" => self.masterminding(ui),
                    "Reminders" => self.reminders(ui),
                    "Memory" => self.memory(ui),
                    "History" => self.history(ui),
                    "Usage" => self.usage(ui),
                    "Account" => self.accounts(ui),
                    _ => self.general(ui),
                }
            });
        });
    }

    fn sidebar(&mut self, ui: &mut Ui, side: Rect) {
        let theme = self.theme;
        ui.painter().rect_filled(side, CornerRadius { nw: 21, sw: 21, ne: 0, se: 0 }, theme.raised);
        ui.painter().vline(side.max.x, side.y_range(), Stroke::new(1.0, theme.line));
        for (at, page) in PAGES.iter().enumerate() {
            let rect = Rect::from_min_size(side.min + vec2(12.0, 20.0 + 42.0 * at as f32), vec2(SIDE - 24.0, 38.0));
            let held = ui.interact(rect, Id::unique(("tab", page[0])), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let on = self.page == page[0];
            held.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, page[0]));
            if on {
                accent(ui.painter(), rect, 10.0, 0.0, 1.0);
            } else if held.hovered() {
                ui.painter().rect_filled(rect, 10.0, theme.raised);
            }
            if held.has_focus() {
                ui.painter().rect_stroke(rect, 10.0, Stroke::new(2.0, theme.strong), egui::StrokeKind::Inside);
            }
            let ink = if on { *ON } else { theme.second };
            icon(ui.painter(), Rect::from_center_size(pos2(rect.min.x + 21.0, rect.center().y), vec2(18.0, 18.0)), page[1], ink);
            words_at(ui, pos2(rect.min.x + 40.0, rect.center().y), Align2::LEFT_CENTER, page[0], kind(14.0, if on { bold } else { medium }, ink), SIDE - 70.0);
            if held.clicked() {
                self.keep_words();
                self.keep_rules();
                self.turn_to(page[0]);
                self.refresh();
            }
        }
        let version = format!("Zephyr {}", env!("CARGO_PKG_VERSION"));
        words_at(ui, pos2(side.min.x + 24.0, side.max.y - 24.0), Align2::LEFT_CENTER, &version, kind(13.0, plain, theme.muted), SIDE - 40.0);
    }

    fn pick(&mut self, ui: &mut Ui, label: &str, help: &str, key: &'static str) {
        let names = store::choices(key);
        let wide: f32 = names.iter().map(|name| super::widgets::text_width(ui, name, kind(13.0, bold, Color32::WHITE)).ceil() + 26.0).sum::<f32>() + 6.0;
        let now = self.settings.word(key).to_string();
        if let Some(chosen) = row(ui, self.theme, label, help, vec2(wide, 34.0), |ui| segments(ui, self.theme, label, &names, &now)) {
            self.change(key, chosen);
        }
    }

    fn flip(&mut self, ui: &mut Ui, label: &str, help: &str, key: &'static str) {
        let on = self.settings.on(key);
        if row(ui, self.theme, label, help, vec2(50.0, 30.0), |ui| switch(ui, self.theme, label, on, true)) {
            self.change(key, !on);
        }
    }

    fn list(&mut self, ui: &mut Ui, title: &str, of: fn(&Kept) -> &Vec<Row>, empty: &str) {
        let theme = self.theme;
        let mut gone = None;
        card(ui, theme, title, (18, 4), |ui| {
            if of(&self.kept).is_empty() {
                nothing(ui, theme, empty);
            }
            for (at, (text, note, what)) in of(&self.kept).iter().enumerate() {
                let label = format!("{} {text}", if matches!(what, Gone::Todo(_)) { "Done" } else { "Remove" });
                let button = if matches!(what, Gone::Todo(_)) { Press::words(&label, "Done") } else { Press::icon(&label, "close") }.size(30.0);
                ui.push_id(at, |ui| {
                    if entry(ui, theme, text, "", note, Some(button)) {
                        gone = Some(what.clone());
                    }
                });
            }
        });
        if let Some(gone) = gone {
            self.drop_one(gone);
        }
    }

    fn general(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        card(ui, theme, "", (18, 4), |ui| {
            self.pick(ui, "Open Zephyr with", "Shows the bar and puts the cursor in it, ready to type.", "shortcut");
            self.pick(ui, "Theme", "Used for the bar and this window.", "theme");
            let installed = updates::installed();
            let help = if installed { "Zephyr waits in the tray after you sign in." } else { "Available in the installed app." };
            if row(ui, theme, START, help, vec2(50.0, 30.0), |ui| switch(ui, theme, START, self.starts, installed)) {
                self.wants.push(Want::Startup(!self.starts));
            }
            self.flip(ui, "Instant commands", "Undo, scroll, volume, opening an app by name and similar requests run at once and use no tokens.", "instant");
            self.flip(ui, "Live context", "Track changes to the active window, selection and focus while you speak. Only relevant hints go to Claude. Off in Careful mode.", "live_context");
            self.flip(ui, "Start while I'm talking", "With Live context, click a single matching button like Cancel, Skip Ad or Dismiss as you speak. Without it, reversible steps like opening apps can start early.", "flow");
            self.pick(ui, "Email and calendar", "Where drafts open. Zephyr fills them in and you send them.", "mail");
            let (working, ready) = (matches!(self.update.as_str(), "Checking" | "Updating"), self.agent.newer());
            let about = if !updates::installed() { "Available in the installed app." } else if ready { "A new version is ready. Zephyr restarts by itself." } else { "You have the newest version. Zephyr looks for new ones by itself." };
            let about = match self.update.as_str() {
                "Checking" => "Looking for a new version.".into(),
                "Updating" => "Updating. Zephyr restarts by itself when it's done.".into(),
                "" => about.to_string(),
                said => said.into(),
            };
            let name = if working { self.update.clone() } else if ready { "Update".into() } else { "Check".into() };
            if press(ui, theme, "Updates", &about, Press::words(&name, &name).main(ready).size(34.0).enabled(updates::installed() && !working)) {
                let agent = self.agent.clone();
                std::thread::spawn(move || agent.update());
            }
        });
        card(ui, theme, "Privacy", (18, 4), |ui| {
            self.flip(ui, "Ask before risky steps", "Asks before it deletes, sends, buys or runs something. When this is off, what you ask for is done without asking again. It still asks if a page tries to give it orders, and in Careful mode.", "ask_first");
            self.flip(ui, "Direct sends", "Skip confirmation for one matching chat message or Instagram Reel you explicitly request. Careful mode always asks.", "direct_sends");
            self.flip(ui, "Careful mode", "Hides emails, phone, card and ID numbers before a request goes to Claude, sends no pictures, always asks before it sends anything, and turns off commands and app scripts. Names and other words still go to Claude. Slower at visual work.", "careful");
            self.flip(ui, "Activity log", &format!("Lists what was asked and what Zephyr did for {} days, on {HERE} only. Emails and long numbers are left out.", safe::KEPT_DAYS), "log");
            let small = |name| Press::words(name, name).size(34.0);
            if press(ui, theme, "Check the log", &self.log_words, small("Check")) {
                let lines = safe::read_log();
                self.log_words = if lines.is_empty() { "Nothing in it yet.".into() } else if safe::untouched(&lines) { format!("No changes found in {} lines.", lines.len()) } else { "Something changed this log. Don't rely on it.".into() };
            }
            if press(ui, theme, "Save a copy", "Puts the log in your Documents folder as a text file.", small("Save")) {
                self.log_words = if safe::read_log().is_empty() { "Nothing in it yet.".into() } else { safe::copy_log().map_or_else(|_| "The copy couldn't be saved.".into(), |path| format!("Saved as {} in Documents.", safe::name_of(&path))) };
            }
            if press(ui, theme, "Delete the log", "Removes every line. This can't be undone.", small("Delete")) {
                let gone = std::fs::remove_file(store::at("activity.jsonl"));
                self.log_words = if gone.is_err_and(|error| error.kind() != std::io::ErrorKind::NotFound) { "The log couldn't be deleted." } else { "The log is empty." }.into();
            }
        });
    }

    fn choose(&mut self, ui: &mut Ui, label: &str, help: &str, key: &'static str, shown: &str, names: Vec<String>, first: &str) {
        let theme = self.theme;
        let now = self.settings.word(key).to_string();
        let picked = row(ui, theme, label, help, vec2(264.0, 34.0), |ui| {
            let rect = ui.max_rect();
            let held = ui.interact(rect, ui.scope_id().with("menu"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            held.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, format!("{label}: {shown}")));
            let line = if held.has_focus() { Stroke::new(2.0, theme.strong) } else { Stroke::new(1.0, theme.line) };
            ui.painter().rect(rect, 17.0, if held.hovered() { theme.press } else { theme.raised }, line, egui::StrokeKind::Inside);
            words_at(ui, pos2(rect.min.x + 15.0, rect.center().y), Align2::LEFT_CENTER, shown, kind(14.0, plain, theme.text), 208.0);
            icon(ui.painter(), Rect::from_center_size(pos2(rect.max.x - 20.0, rect.center().y), vec2(14.0, 14.0)), "down", theme.second);
            let frame = egui::Frame::new().fill(theme.base).stroke(Stroke::new(1.0, theme.glow)).corner_radius(12).inner_margin(6);
            let mut picked = None;
            egui::Popup::menu(&held).gap(4.0).width(264.0).frame(frame).show(|ui| {
                ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for name in &names {
                        let (one, _) = ui.allocate_exact_size(vec2(252.0, 34.0), Sense::hover());
                        let item = ui.interact(one, ui.scope_id().with(name), Sense::click());
                        let on = *name == now || now.is_empty() && name == first;
                        item.widget_info(|| egui::WidgetInfo::selected(egui::Role::MenuItem, true, on, name));
                        if item.hovered() || item.has_focus() {
                            ui.painter().rect_filled(one, 6.0, theme.raised);
                        }
                        words_at(ui, pos2(one.min.x + 10.0, one.center().y), Align2::LEFT_CENTER, name, kind(13.0, plain, theme.text), 210.0);
                        if on {
                            icon(ui.painter(), Rect::from_center_size(pos2(one.max.x - 16.0, one.center().y), vec2(14.0, 14.0)), "check", theme.strong);
                        }
                        if item.clicked() {
                            picked = Some(if name == first { String::new() } else { name.clone() });
                            ui.close();
                        }
                    }
                });
            });
            if held.clicked() { Some(None) } else { picked.map(Some) }
        });
        match picked {
            Some(None) if key == "microphone" => self.microphones = crate::sound::microphones(),
            Some(Some(name)) => self.change(key, name),
            _ => {}
        }
    }

    fn voice(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        card(ui, theme, "", (18, 4), |ui| {
            let now = self.settings.word("microphone").to_string();
            let names = std::iter::once(SYSTEM_MIC.to_string()).chain(self.microphones.clone()).collect();
            self.choose(ui, "Microphone", &format!("{SYSTEM_MIC} follows whatever you plug in."), "microphone", if now.is_empty() { SYSTEM_MIC } else { &now }, names, SYSTEM_MIC);
            self.flip(ui, "Read answers aloud", &format!("Answers and questions are spoken on {HERE}, without tokens. Talk over it and it stops. It never takes its own voice for yours."), "speak");
            if self.settings.on("speak") {
                self.pick(ui, "Voice", "Pick one to hear it.", "speaker");
            }
            let spoken = self.settings.word("language").to_string();
            self.choose(ui, "Language you speak", "Any language but English needs the Best model, and everything you say while listening is on goes to Claude, so it uses more tokens.", "language", &spoken, store::choices("language").into_iter().map(String::from).collect(), "");
            let help = format!("Names and job words Zephyr should spell right in English, with commas between them. They stay on {HERE}.");
            let held = row(ui, theme, "Words to listen for", &help, vec2(264.0, 36.0), |ui| {
                let rect = ui.max_rect();
                field(ui, theme, Id::unique("own words"), rect, &mut self.own_words, "Names, products, job words", "Words to listen for", 1500, false)
            });
            if held.lost_focus() {
                self.keep_words();
            }
            self.pick(ui, "Understanding", "Best hears mumbled and half-said words much better and uses about 1.7 GB of graphics memory. Light frees that up for games.", "hearing");
            self.pick(ui, "Listening key", "Turns listening on and off. While it's on, Zephyr does what you say.", "talk_key");
            self.pick(ui, "Wait after you stop talking", "Zephyr answers sooner when a sentence sounds finished, and waits longer when you stop halfway.", "silence");
            self.flip(ui, "Skip talk that isn't for me", &format!("Tells requests from talk with other people on {HERE}, without tokens. On a call or in game chat it also listens to what your friend says, so it can tell who you are answering. Say \"Zephyr\" first and it always listens. What it skipped is in History until Zephyr closes. It also notes how your voice sounds as a few numbers, never the sound itself, so it can learn your tone later."), "only_mine");
            self.flip(ui, "Leave out um and uh", "Removes filler words before the request is sent.", "tidy_speech");
            let name = if self.testing { "Stop" } else { "Test" };
            if press(ui, theme, "Test your microphone", &self.heard, Press::words(name, name).size(34.0)) {
                if self.testing { self.agent.stop_test() } else { self.agent.test() }
            }
            if self.testing {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                self.wave.show_in(ui, rect);
            }
        });
    }

    fn screen(&mut self, ui: &mut Ui) {
        card(ui, self.theme, "", (18, 4), |ui| {
            self.pick(ui, "Pointer speed", "How fast the orange pointer moves. Your own mouse is never moved.", "speed");
            self.pick(ui, "Pictures of the screen", "When needed is faster and uses fewer tokens. Always sends one with every request.", "screenshots");
            if press(ui, self.theme, "Drawings", "Arrows and notes fade by themselves after 30 seconds.", Press::words("Clear drawings", "Clear drawings").size(34.0)) {
                self.wants.push(Want::ClearDrawings);
            }
        });
    }

    fn folder(&mut self, ui: &mut Ui, label: &str, help: &str, name: &str) {
        if press(ui, self.theme, label, help, Press::words("Open folder", "Open folder").size(34.0)) {
            let place = store::at(name);
            if let Err(error) = std::fs::create_dir_all(&place).map_err(crate::fault::Fault::Disk).and_then(|()| self.agent.eyes.os.open_file(&place)) {
                eprintln!("The folder couldn't be opened: {error}");
            }
        }
    }

    fn lines(&mut self, ui: &mut Ui, title: &str, of: fn(&Kept) -> &Vec<(PathBuf, String)>, empty: &str) {
        let theme = self.theme;
        let mut chosen = None;
        card(ui, theme, title, (if of(&self.kept).is_empty() { 18 } else { 6 }, 4), |ui| {
            if of(&self.kept).is_empty() {
                nothing(ui, theme, empty);
            }
            for (path, text) in of(&self.kept) {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
                let held = ui.interact(rect, ui.scope_id().with(path), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                held.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Read the notes from {text}")));
                let lift = ui.ctx().animate_bool_with_time(held.id, held.hovered(), 0.12);
                ui.painter().rect_filled(rect.shrink2(vec2(1.0, 3.0)), 10.0, faded(theme.press, if held.is_pointer_button_down_on() { 1.0 } else { 0.7 * lift }));
                if held.has_focus() {
                    ui.painter().rect_stroke(rect.shrink2(vec2(1.0, 3.0)), 10.0, Stroke::new(2.0, theme.strong), egui::StrokeKind::Inside);
                }
                words_at(ui, pos2(rect.min.x + 12.0, rect.center().y), Align2::LEFT_CENTER, text, kind(14.0, plain, theme.text), rect.width() - 52.0);
                icon(ui.painter(), Rect::from_center_size(pos2(rect.max.x - 21.0, rect.center().y), vec2(18.0, 18.0)), "next", if lift > 0.5 { theme.text } else { theme.second });
                if held.clicked() {
                    chosen = Some(path.clone());
                }
            }
        });
        if let Some(path) = chosen {
            self.open_notes(Some(path), "");
        }
    }

    fn calls(&mut self, ui: &mut Ui) {
        let (minding, on) = (self.agent.minding(), self.agent.call().is_some());
        let name = if on && !minding { "End" } else { "Start" };
        card(ui, self.theme, "", (18, 4), |ui| {
            if press(ui, self.theme, "Call mode", "Writes down both sides of a call and gives you the notes when it ends. Your computer's sound is never treated as a command. While it's on, start with \"Zephyr\" to ask for something.", Press::words(name, name).size(34.0).enabled(!minding)) {
                self.agent.toggle_call();
            }
            self.folder(ui, "Where notes go", &format!("Only text is kept, on {HERE}. The sound itself is never saved. Claude gets the text once, to write the summary."), "calls");
        });
        self.lines(ui, "Recent calls", |kept| &kept.calls, "Nothing yet. Notes show up here when a call ends.");
    }

    fn masterminding(&mut self, ui: &mut Ui) {
        let (minding, on) = (self.agent.minding(), self.agent.call().is_some());
        let name = if minding { "End" } else { "Start" };
        card(ui, self.theme, "", (18, 4), |ui| {
            if press(ui, self.theme, "Masterminding", "Think out loud together while Zephyr listens, keeps track of what's decided and what's still open, and learns how you think. It joins in when it helps. Say \"Zephyr\" to ask it something.", Press::words(name, name).size(34.0).enabled(minding || !on)) {
                self.agent.toggle_mind();
            }
            self.folder(ui, "What gets kept", &format!("Only text is kept, on {HERE}. The sound itself is never saved. Claude reads the conversation as it goes."), "masterminds");
        });
        self.lines(ui, "Earlier sessions", |kept| &kept.minds, "Nothing yet. Each session's board shows up here when it ends.");
        self.list(ui, "How you think, so far", |kept| &kept.taste, "Nothing yet. Zephyr picks up your taste and your reasons as you talk. Remove anything it got wrong.");
    }

    fn reminders(&mut self, ui: &mut Ui) {
        card(ui, self.theme, "", (18, 4), |ui| self.flip(ui, "Sound", "Plays a soft chime with reminders, timers and alerts.", "chime"));
        self.list(ui, "Coming up", |kept| &kept.alerts, "Nothing yet. Say \"remind me at 5 to call Sam\" or \"set a timer for 10 minutes\".");
        self.list(ui, "To do", |kept| &kept.todos, "Nothing yet. Say \"add call the bank to my to-do list\".");
        self.list(ui, "Watching for you", |kept| &kept.watches, "Nothing yet. Say \"tell me when the agent is done\".");
    }

    fn memory(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        card(ui, theme, "", (18, 12), |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
            let button = Press::words("Add", "Add").size(34.0);
            let wide = button.needed(ui);
            let hint = self.fact_hint.clone();
            let held = field(ui, theme, Id::unique("fact"), Rect::from_min_max(rect.min, pos2(rect.max.x - wide - 10.0, rect.max.y)), &mut self.fact, &hint, "Something to remember", 200, false);
            let entered = held.lost_focus() && ui.input(|held| held.key_pressed(Key::Enter));
            if (button.show_in(ui, Rect::from_min_size(pos2(rect.max.x - wide, rect.min.y + 1.0), vec2(wide, 34.0)), theme) || entered) && !self.fact.trim().is_empty() {
                if let Err(error) = self.agent.memory.keep(self.fact.trim()) {
                    self.fact_hint = error;
                }
                self.fact.clear();
                self.refresh();
            }
        });
        self.list(ui, "What Zephyr remembers", |kept| &kept.facts, "Nothing yet. Say \"remember that my meetings are on Tuesdays\", or type something above.");
        card(ui, theme, "Zephyr-Mem", (18, 4), |ui| {
            self.flip(ui, "Learn how I like things", &format!("Notes what you correct, prefer and undo, what worked, and which apps you use. Notes stay on {HERE}. Only your rules and the notes that fit a request go to Claude with it. Taking notes uses no tokens."), "learn");
            if press(ui, theme, "Start over", "Forgets learned notes, contacts and app usage.", Press::words("Forget all", "Forget all").size(34.0)) {
                self.agent.mem.lock().unwrap_or_else(|held| held.into_inner()).clear();
                self.refresh();
            }
        });
        self.list(ui, "People you message", |kept| &kept.contacts, "After a direct send, Zephyr remembers the name, app and conversation ID when available. No message text is saved here.");
        self.list(ui, "What it picked up", |kept| &kept.notes, "Nothing yet. Correct Zephyr, say \"I prefer Spotify for music\" when you ask for something, or \"from now on, open links in Firefox\".");
        self.list(ui, if cfg!(target_os = "macos") { "How you use your Mac" } else { "How you use your PC" }, |kept| &kept.apps, "Nothing yet. Only app names, time and which screen are kept, never what's in them.");
        card(ui, theme, "How Zephyr should behave", (18, 15), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            words(ui, "Followed on every request, so shorter is better.", kind(13.0, plain, theme.muted));
            let id = Id::unique("rules");
            let line = if ui.memory(|held| held.has_focus(id)) { *super::paint::WARM } else { theme.line };
            let held = egui::Frame::new().fill(theme.raised).stroke(Stroke::new(1.0, line)).corner_radius(12).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                ScrollArea::vertical().id_salt("rules").max_height(104.0).min_scrolled_height(104.0).show(ui, |ui| {
                    let hint = egui::RichText::new("Example: open links in Firefox. Ask before closing anything.").color(theme.muted);
                    let held = ui.add(egui::TextEdit::multiline(&mut self.rules).id(id).frame(egui::Frame::NONE).char_limit(2000).hint_text(hint).desired_rows(5).desired_width(f32::INFINITY));
                    held.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, "How Zephyr should behave"));
                    held
                })
            });
            if held.inner.inner.lost_focus() {
                self.keep_rules();
            }
            words(ui, &format!("{} of 2000 characters", self.rules.trim().chars().count()), kind(13.0, plain, theme.muted));
        });
    }

    fn history(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        card(ui, theme, "", (18, 4), |ui| {
            if press(ui, theme, "Take things back", "Say \"undo what you just did\", or press Undo below. Messages that were already sent and files that were saved can't be taken back.", Press::words("Clear history", "Clear history").size(34.0)) {
                self.agent.ear.lock().unwrap_or_else(|held| held.into_inner()).forget();
                self.agent.history.lock().unwrap_or_else(|held| held.into_inner()).clear();
                self.refresh();
            }
        });
        let mut mine = None;
        if !self.kept.skipped.is_empty() {
            card(ui, theme, "Skipped, not for Zephyr", (18, 4), |ui| {
                for (at, one) in self.kept.skipped.iter().enumerate() {
                    ui.push_id(at, |ui| {
                        if entry(ui, theme, &one.text, "", &clock(one.at), Some(Press::words(&format!("Do {}", one.text), "That was for me").size(30.0))) {
                            mine = Some(one.clone());
                        }
                    });
                }
            });
        }
        if self.kept.past.is_empty() {
            ui.add_space(20.0);
            card(ui, theme, "", (18, 4), |ui| nothing(ui, theme, &format!("Nothing yet. Everything Zephyr does for you is listed here, on {HERE} only.")));
        }
        let today = Local::now().date_naive();
        let moment = |item: &crate::history::Item| item.get("at").and_then(Value::as_str).and_then(alerts::from_iso).unwrap_or_default();
        let mut undo = None;
        for group in self.kept.past.chunk_by(|one, other| moment(&one.0).date() == moment(&other.0).date()) {
            card(ui, theme, &day_of(moment(&group[0].0), today), (18, 4), |ui| {
                for (item, can) in group {
                    let word = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or("");
                    let steps: Vec<&str> = item.get("steps").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
                    let most = MOST_STEPS as usize;
                    let more = (steps.len() > most).then(|| format!("and {} more", steps.len() - most));
                    let done = steps.iter().take(most).map(|one| one.to_string()).chain(more).collect::<Vec<_>>().join(", ");
                    let state = match word("state") {
                        "undone" => "Undone, ",
                        "stopped" => "Stopped, ",
                        "failed" => "Didn't work, ",
                        _ => "",
                    };
                    let label = format!("Undo {}", word("request"));
                    ui.push_id(word("id"), |ui| {
                        if entry(ui, theme, word("request"), &done, &format!("{state}{}", clock(moment(item))), can.then(|| Press::words(&label, "Undo").size(30.0))) {
                            undo = Some(word("id").to_string());
                        }
                    });
                }
            });
        }
        if let Some(line) = mine {
            self.agent.was_mine(&line);
        }
        if let Some(id) = undo {
            self.agent.undo(&id);
        }
    }

    fn usage(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        let planned = self.settings.word("claude") == "plan";
        let (text, note) = (kind(14.0, plain, theme.text), kind(13.0, plain, theme.muted));
        if planned {
            card(ui, theme, "", (18, 16), |ui| {
                for (at, one) in PLAN.iter().enumerate() {
                    let held = &self.plan["unifiedWindows"][one[0]];
                    let used = held["utilization"].as_f64().unwrap_or(0.0);
                    if at > 0 {
                        ui.add_space(16.0);
                    }
                    pair(ui, one[1], text, &if held.is_null() { "Not known yet".into() } else { format!("{:.0}% used", used * 100.0) }, note);
                    ui.add_space(8.0);
                    meter(ui, theme, one[1], used as f32);
                    ui.add_space(8.0);
                    let reset = if held["resetsAt"].is_null() { &held["resets_at"] } else { &held["resetsAt"] };
                    words(ui, &if held.is_null() { "Shows after your next request".into() } else { when(reset) }, note);
                }
            });
        }
        card(ui, theme, if planned { "What Zephyr used" } else { "" }, (18, 15), |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let names = ["", "Requests", "New tokens read", "Reused tokens", "Tokens written", "Average time"];
            let heads = [["Today".to_string(), "Last 7 days".to_string()]];
            for (at, (name, held)) in names.iter().zip(heads.iter().chain(&self.kept.usage)).enumerate() {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                let look = if at == 0 { note } else { text };
                words_at(ui, rect.left_center(), Align2::LEFT_CENTER, name, text, 300.0);
                words_at(ui, pos2(rect.max.x - 110.0, rect.center().y), Align2::RIGHT_CENTER, &held[0], look, 120.0);
                words_at(ui, rect.right_center(), Align2::RIGHT_CENTER, &held[1], look, 120.0);
            }
            words(ui, if planned { "It stops before paid credits would be used. Reused tokens count for about a tenth." } else { "Anthropic bills your API key for these. Set a spending limit in the Claude Console. Reused tokens cost about a tenth." }, note);
        });
    }

    fn accounts(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        let planned = self.settings.word("claude") == "plan";
        card(ui, theme, "", (18, 4), |ui| {
            let (text, signed) = self.account.clone();
            let shown = signed && !planned;
            if shown {
                if press(ui, theme, "Claude", &text, Press::words("Remove key", "Remove key").size(34.0)) {
                    self.agent.use_key("");
                }
            } else {
                row(ui, theme, "Claude", &text, Vec2::ZERO, |_| {});
            }
            let note = kind(13.0, plain, theme.muted);
            if planned {
                words(ui, &format!("Zephyr works with your Claude subscription, through the Claude Code sign-in on {HERE}. To change accounts, sign in again in Claude Code."), note);
                ui.add_space(12.0);
                return;
            }
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
            let button = Press::words("Save", "Save").size(34.0);
            let wide = button.needed(ui);
            let held = field(ui, theme, Id::unique("key"), Rect::from_min_max(pos2(rect.min.x, rect.min.y + 12.0), pos2(rect.max.x - wide - 10.0, rect.min.y + 48.0)), &mut self.key, "Paste your Claude API key", "Claude API key", 300, true);
            let entered = held.lost_focus() && ui.input(|held| held.key_pressed(Key::Enter));
            if button.show_in(ui, Rect::from_min_size(pos2(rect.max.x - wide, rect.min.y + 13.0), vec2(wide, 34.0)), theme) || entered {
                if self.key.trim().starts_with("sk-ant-") {
                    self.agent.use_key(std::mem::take(&mut self.key).trim());
                } else {
                    self.account.0 = "That isn't a Claude API key. They start with sk-ant-".into();
                }
            }
            words(ui, &format!("Make a key in the Claude Console, under API keys. Anthropic bills you for what Zephyr uses, so set a spending limit there. The key is kept in {VAULT} and only goes to Anthropic."), note);
            ui.add_space(12.0);
        });
    }

    fn reading(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        let Some(open) = &self.reader else { return };
        let (mut back, mut asked) = (false, None);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            back = Press::icon(if open.minds { "Back to Masterminding" } else { "Back to Calls" }, "back").size(34.0).show(ui, theme);
            ui.vertical(|ui| {
                words(ui, &open.title, kind(20.0, bold, theme.text));
                words(ui, &open.length, kind(13.0, plain, theme.muted));
            });
        });
        let live = self.agent.call().is_some_and(|call| call.path == open.path);
        if open.minds && !open.notes.said.is_empty() {
            ui.add_space(14.0);
            let state = self.brief.as_ref().filter(|one| one.0 == open.path).map_or("", |one| one.1.as_str());
            let about = match state {
                "Writing" => "Going through everything you said. This takes a few seconds.",
                "Copied" => "It's on your clipboard. Paste it into your AI.",
                "" => "Everything you want and said, in full detail, ready to paste.",
                said => said,
            };
            let name = if matches!(state, "Writing" | "Copied") { state } else { "Copy brief" };
            card(ui, theme, "", (18, 4), |ui| {
                if press(ui, theme, "Brief for a stronger AI", about, Press::words("Copy a full brief for another AI", name).size(34.0).main(state != "Writing").enabled(state != "Writing")) {
                    asked = Some(open.path.clone());
                }
            });
        }
        let look = kind(14.0, plain, theme.text);
        let instead = if live { ("The board", "Nothing on it yet. Decisions, ideas and open questions show up here as you talk.") } else { ("Summary", "The summary isn't ready, or couldn't be written. What was said is below.") };
        let instead = [(instead.0.to_string(), vec![(false, instead.1.to_string())])];
        for (name, lines) in if open.notes.parts.is_empty() { &instead[..] } else { &open.notes.parts[..] } {
            card(ui, theme, name, (18, 14), |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                for (dotted, text) in lines {
                    if *dotted { bullet(ui, text, look) } else { passage(ui, text, look) }
                }
            });
        }
        if !open.brief.is_empty() {
            card(ui, theme, "The brief", (18, 14), |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                markdown(ui, &open.brief, theme);
            });
        }
        if !open.notes.said.is_empty() {
            card(ui, theme, "What was said", (18, 14), |ui| {
                for (at, who, text) in &open.notes.said {
                    let who = match who.as_str() {
                        "Me" => if open.minds { "Here" } else { "You" },
                        "Them" => if open.minds { "On the call" } else { "Them" },
                        other => other,
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(job(who, kind(14.0, bold, theme.text), 300.0));
                        ui.label(job(at, kind(13.0, plain, theme.muted), 100.0));
                    });
                    ui.add(egui::Label::new(job(text, look, ui.available_width())).selectable(true).wrap());
                    ui.add_space(12.0);
                }
            });
        }
        if back {
            self.turn_to(if self.reader.as_ref().is_some_and(|one| one.minds) { "Masterminding" } else { "Calls" });
        }
        if let Some(path) = asked {
            self.agent.brief(Some(path));
        }
    }
}

fn pair(ui: &mut Ui, left: &str, one: Type, right: &str, other: Type) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
    words_at(ui, rect.left_center(), Align2::LEFT_CENTER, left, one, 300.0);
    words_at(ui, rect.right_center(), Align2::RIGHT_CENTER, right, other, 300.0);
}

fn nothing(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.add_space(13.0);
    words(ui, text, kind(13.0, plain, theme.muted));
    ui.add_space(13.0);
}

fn entry(ui: &mut Ui, theme: &Theme, text: &str, below: &str, note: &str, button: Option<Press>) -> bool {
    line(ui, theme);
    let (look, small) = (kind(14.0, plain, theme.text), kind(13.0, plain, theme.muted));
    let wide = ui.available_width();
    let press = button.map_or(0.0, |one| one.needed(ui) + 12.0);
    let noted = if note.is_empty() { 0.0 } else { super::widgets::text_width(ui, note, small).ceil() + 14.0 };
    let room = (wide - press - noted).max(80.0);
    let block = tall(ui, text, look, room) + if below.is_empty() { 0.0 } else { 3.0 + tall(ui, below, small, room) };
    let (rect, _) = ui.allocate_exact_size(vec2(wide, block.max(if button.is_some() { 30.0 } else { 0.0 }) + 16.0), Sense::hover());
    let mut side = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(pos2(rect.min.x, rect.center().y - block / 2.0), vec2(room, block))));
    words(&mut side, text, look);
    if !below.is_empty() {
        side.add_space(3.0);
        words(&mut side, below, small);
    }
    let middle = if below.is_empty() { rect.center().y } else { rect.min.y + 23.0 };
    if !note.is_empty() {
        words_at(ui, pos2(rect.max.x - press, middle), Align2::RIGHT_CENTER, note, small, noted);
    }
    button.is_some_and(|one| one.show_in(ui, Rect::from_center_size(pos2(rect.max.x - (press - 12.0) / 2.0, middle), vec2(press - 12.0, 30.0)), theme))
}

pub fn refresh_later() -> Instant {
    Instant::now() + Duration::from_millis(150)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_days_are_short() {
        assert_eq!(["7", "1.5k", "12k"].map(String::from), [7.0, 1500.0, 12000.0].map(short));
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let at = |day| today.with_day(day).unwrap().and_hms_opt(21, 5, 0).unwrap();
        assert_eq!([29, 28, 20].map(|day| day_of(at(day), today)), ["Today", "Yesterday", "Sunday, December 20"]);
        assert_eq!(clock(at(3)), "9:05 PM");
        assert_eq!(when(&json!(5)), "");
    }

    #[test]
    fn bold_parts_are_split_and_lone_stars_stay() {
        let look = kind(14.0, plain, Color32::WHITE);
        let made = rich("a **b** c", look, 100.0);
        assert_eq!(made.text, "a b c");
        assert_eq!(made.sections[1].format.font_id.family, bold());
        assert_eq!(rich("2 ** 3", look, 100.0).text, "2 ** 3");
    }
}
