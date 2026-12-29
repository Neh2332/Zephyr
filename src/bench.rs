use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::{Value, json};
use crate::alerts::Alerts;
use crate::brain::{Brain, Job};
use crate::history::History;
use crate::mem::Mem;
use crate::memory::Memory;
use crate::monitors::Rect;
use crate::os::fake::{Did, Fake, Thing};
use crate::os::{Act, Key, Mouse, Window};
use crate::pc::{Pc, Shared, Show};
use crate::tell::{Spent, Tell};

const APPS: [(&str, &str); 10] = [("Notepad", "notepad.exe"), ("Calculator", "calc.exe"), ("Settings", "settings.exe"), ("Mail", "mail.exe"), ("Vivaldi", "vivaldi.exe"), ("Paint", "paint.exe"), ("Contacts", "contacts.exe"), ("Reports", "reports.exe"), ("Slack", "slack.exe"), ("Quiz", "quiz.exe")];
const SENDERS: [&str; 10] = ["Dana Cole", "GitHub", "Uber Receipts", "Sam Ortiz", "Figma", "Priya Rao", "Stripe", "LinkedIn", "Mom", "Delta Air Lines"];
const SUBJECTS: [&str; 10] = ["Lunch on Friday?", "Your build passed", "Your Tuesday trip", "Contract draft v3", "New comments in Homepage", "Budget numbers", "Payout on the way", "5 new jobs for you", "Call me when you can", "Check in now"];
const QUESTIONS: [(&str, [&str; 3]); 5] = [("What is 7 times 8?", ["54", "56", "64"]), ("Which planet is closest to the sun?", ["Venus", "Mars", "Mercury"]), ("What is the capital of Canada?", ["Ottawa", "Toronto", "Montreal"]), ("How many sides does a hexagon have?", ["5", "6", "8"]), ("Which gas do plants take in?", ["Carbon dioxide", "Oxygen", "Vivaldi"])];
const RIGHT: [&str; 5] = ["56", "Mercury", "Ottawa", "6", "Carbon dioxide"];
const PAGES: [&str; 11] = ["System", "Bluetooth", "Network", "Personalization", "Apps", "Accounts", "Time and language", "Gaming", "Accessibility", "Privacy", "Windows Update"];
const BLOBS: [(&str, i32, i32); 3] = [("red", 400, 500), ("blue", 900, 700), ("green", 1400, 400)];
const CALCULATOR: [(&str, char); 19] = [("Percent", '%'), ("Clear", 'c'), ("Backspace", '<'), ("Divide by", '/'), ("Seven", '7'), ("Eight", '8'), ("Nine", '9'), ("Multiply by", '*'), ("Four", '4'), ("Five", '5'), ("Six", '6'), ("Minus", '-'), ("One", '1'), ("Two", '2'), ("Three", '3'), ("Plus", '+'), ("Zero", '0'), ("Decimal separator", '.'), ("Equals", '=')];
const ADDRESS: &str = "Address and search bar";

struct Widget {
    kind: &'static str,
    name: String,
    value: String,
    on: Option<bool>,
    selected: bool,
    rect: Rect,
}

fn widget(kind: &'static str, name: impl Into<String>, rect: Rect) -> Widget {
    Widget { kind, name: name.into(), value: String::new(), on: None, selected: false, rect }
}

#[derive(Default)]
struct World {
    front: String,
    focus: String,
    fields: HashMap<(String, String), String>,
    on: Vec<(String, bool)>,
    page: String,
    theme: String,
    url: String,
    starred: HashSet<String>,
    reading: String,
    shown: String,
    picked: String,
    drawn: Vec<(i32, i32)>,
    saved: bool,
    favorite: bool,
    replies: Vec<String>,
    reply: String,
    watches: usize,
    reminders: usize,
    held: HashSet<u16>,
}

impl World {
    fn new() -> Self {
        Self { front: "Slack".into(), on: vec![("Night light".into(), false), ("Bluetooth".into(), true)], page: "System".into(), theme: "Light".into(), shown: "0".into(), ..Default::default() }
    }

    fn typed(&self, name: &str) -> String {
        self.fields.get(&(self.front.clone(), name.to_string())).cloned().unwrap_or_default()
    }

    fn contact(&self, name: &str) -> String {
        self.fields.get(&("Contacts".into(), name.to_string())).cloned().unwrap_or_default()
    }

    fn field(&self, name: &str, rect: Rect) -> Widget {
        Widget { value: self.typed(name), ..widget("edit", name, rect) }
    }

    fn widgets(&self) -> Vec<Widget> {
        let mut rows: Vec<Widget> = ["Minimize", "Maximize", "Close"].iter().enumerate().map(|(at, name)| widget("button", *name, (1700 + 60 * at as i32, 0, 1750 + 60 * at as i32, 30))).collect();
        match self.front.as_str() {
            "Notepad" => {
                rows.extend(["File", "Edit", "Format", "View", "Help"].iter().enumerate().map(|(at, name)| widget("menuitem", *name, (10 + 70 * at as i32, 40, 70 + 70 * at as i32, 64))));
                rows.push(Widget { kind: "document", ..self.field("Text editor", (0, 70, 1920, 1000)) });
                rows.extend([widget("text", "Ln 1, Col 1", (1500, 1005, 1600, 1030)), widget("text", "UTF-8", (1700, 1005, 1760, 1030))]);
            }
            "Calculator" => {
                rows.push(widget("text", format!("Display is {}", self.shown), (100, 60, 500, 140)));
                rows.extend(CALCULATOR.iter().enumerate().map(|(at, (name, _))| {
                    let (x, y) = (100 * (at as i32 % 4), 80 * (at as i32 / 4));
                    widget("button", *name, (100 + x, 200 + y, 190 + x, 270 + y))
                }));
            }
            "Settings" => {
                rows.push(self.field("Find a setting", (20, 60, 320, 95)));
                rows.extend(PAGES.iter().enumerate().map(|(at, name)| Widget { selected: *name == self.page, ..widget("item", *name, (20, 110 + 45 * at as i32, 320, 150 + 45 * at as i32)) }));
                rows.push(widget("text", self.page.clone(), (380, 60, 800, 110)));
                match self.page.as_str() {
                    "Personalization" => rows.extend(["Background", "Colors", "Themes", "Lock screen", "Start", "Taskbar", "Fonts"].iter().enumerate().map(|(at, name)| widget("button", *name, (380, 130 + 60 * at as i32, 1400, 180 + 60 * at as i32)))),
                    "Colors" => {
                        rows.push(widget("text", "Choose your mode", (380, 130, 800, 160)));
                        rows.extend(["Light", "Dark", "Custom"].iter().enumerate().map(|(at, name)| Widget { selected: *name == self.theme, ..widget("radio", *name, (380, 170 + 50 * at as i32, 700, 210 + 50 * at as i32)) }));
                    }
                    _ => {
                        rows.extend(self.on.iter().enumerate().map(|(at, (name, on))| Widget { on: Some(*on), ..widget("checkbox", name.clone(), (380, 130 + 60 * at as i32, 1400, 180 + 60 * at as i32)) }));
                        rows.extend(["Display", "Sound", "Notifications", "Focus", "Power", "Storage", "Multitasking", "Projecting", "Clipboard", "About"].iter().enumerate().map(|(at, name)| widget("button", format!("{name} settings"), (380, 300 + 50 * at as i32, 1400, 340 + 50 * at as i32))));
                    }
                }
            }
            "Mail" => {
                rows.extend([self.field("Search mail", (400, 40, 1200, 80)), widget("button", "Compose", (20, 60, 160, 110))]);
                rows.extend(["Inbox 3 unread", "Starred", "Snoozed", "Sent", "Drafts 2", "Spam", "Trash", "Archive"].iter().enumerate().map(|(at, name)| widget("treeitem", *name, (20, 130 + 40 * at as i32, 200, 165 + 40 * at as i32))));
                if let Some(who) = SENDERS.iter().position(|one| *one == self.reading) {
                    rows.extend([
                        widget("button", "Back", (230, 90, 300, 120)),
                        widget("text", SUBJECTS[who], (230, 130, 900, 170)),
                        widget("text", self.reading.clone(), (230, 180, 600, 210)),
                        widget("text", "Hey! Are you free at 12:30 at the ramen place on Queen Street? I can book a table for two.", (230, 230, 1500, 300)),
                        widget("button", "Reply", (230, 400, 330, 440)),
                        widget("button", "Forward", (350, 400, 450, 440)),
                        Widget { on: Some(self.starred.contains(&self.reading)), ..widget("checkbox", "Star", (480, 400, 530, 440)) },
                    ]);
                    return rows;
                }
                for at in 0..24usize {
                    let (who, top) = (at % 10, 90 + 38 * at as i32);
                    let name = if at >= 10 { format!("{} {}", SENDERS[who], at / 10 + 1) } else { SENDERS[who].to_string() };
                    let line = format!("{}{name}, {}, {}:{} AM", if [0, 3, 8].contains(&at) { "Unread, " } else { "" }, SUBJECTS[who], 8 + at % 4, 10 + at);
                    rows.extend([
                        Widget { on: Some(false), ..widget("checkbox", format!("Select {name}"), (230, top, 250, top + 34)) },
                        Widget { on: Some(self.starred.contains(&name)), ..widget("checkbox", format!("Star {name}"), (260, top, 285, top + 34)) },
                        widget("row", line, (290, top, 1900, top + 34)),
                        widget("text", SENDERS[who], (300, top + 4, 480, top + 30)),
                        widget("text", SUBJECTS[who], (500, top + 4, 1200, top + 30)),
                    ]);
                }
            }
            "Vivaldi" => {
                let address = self.fields.get(&("Vivaldi".into(), ADDRESS.into())).cloned().unwrap_or_else(|| self.url.clone());
                let title = if self.url.contains("google") { "Google Search" } else { "New Tab" };
                rows.extend([
                    Widget { selected: true, ..widget("tab", title, (10, 0, 240, 34)) },
                    widget("button", "New Tab", (250, 4, 280, 32)),
                    widget("button", "Back", (10, 40, 40, 70)),
                    widget("button", "Reload", (80, 40, 110, 70)),
                    Widget { value: address, ..widget("edit", ADDRESS, (130, 40, 1500, 70)) },
                ]);
                if !self.url.is_empty() {
                    let plain = self.url.replace('+', " ").replace("%20", " ");
                    rows.extend([widget("document", plain.chars().take(80).collect::<String>(), (0, 80, 1920, 1040)), self.field("Search", (200, 100, 900, 140))]);
                    if let Some((_, asked)) = plain.split_once("q=") {
                        rows.extend((0..9).map(|at| widget("link", format!("Result {} about {}", at + 1, asked.split('&').next().unwrap_or("")), (200, 200 + 80 * at, 1000, 230 + 80 * at))));
                    }
                }
            }
            "Paint" => rows.extend(["File", "View"].iter().enumerate().map(|(at, name)| widget("menuitem", *name, (10 + 70 * at as i32, 40, 70 + 70 * at as i32, 64)))),
            "Contacts" => {
                rows.extend(["First name", "Last name", "Email", "Phone", "Company"].iter().enumerate().map(|(at, name)| self.field(name, (300, 100 + 70 * at as i32, 900, 140 + 70 * at as i32))));
                rows.extend([Widget { on: Some(self.favorite), ..widget("checkbox", "Favorite", (300, 460, 420, 490)) }, widget("button", "Save contact", (300, 520, 460, 560)), widget("button", "Cancel", (480, 520, 600, 560))]);
                if self.saved {
                    rows.push(widget("text", "Contact saved", (300, 600, 500, 630)));
                }
            }
            "Reports" => {
                rows.extend(["Filter", "Export", "Print", "Help"].iter().enumerate().map(|(at, name)| widget("button", *name, (1200 + 110 * at as i32, 40, 1300 + 110 * at as i32, 80))));
                for at in 0..90i32 {
                    let (x, y) = (40 + 620 * (at % 3), 120 + 29 * (at / 3));
                    rows.extend([widget("text", format!("Region {}", at + 1), (x, y, x + 120, y + 24)), widget("text", format!("${}", money(at)), (x + 130, y, x + 260, y + 24)), widget("link", format!("Details for region {}", at + 1), (x + 280, y, x + 480, y + 24))]);
                }
            }
            "Slack" => {
                rows.extend(["general", "random", "design", "engineering", "launch", "Dana Cole", "Sam Ortiz"].iter().enumerate().map(|(at, name)| widget("treeitem", *name, (10, 100 + 32 * at as i32, 240, 128 + 32 * at as i32))));
                rows.extend((0..18).map(|at| widget("text", format!("Message {} from the team about the launch plan and next steps", at + 1), (280, 100 + 40 * at, 1700, 130 + 40 * at))));
                rows.extend([self.field("Message general", (280, 920, 1700, 980)), widget("button", "Send now", (1720, 920, 1800, 980))]);
            }
            _ => match QUESTIONS.get(self.replies.len()) {
                None => rows.push(widget("text", format!("Quiz finished. You got {} of {} right", self.replies.iter().zip(RIGHT).filter(|(one, right)| one == right).count(), QUESTIONS.len()), (300, 100, 900, 140))),
                Some((asked, answers)) => {
                    rows.extend([widget("text", format!("Question {}", self.replies.len() + 1), (300, 60, 500, 90)), widget("text", *asked, (300, 100, 1200, 140))]);
                    rows.extend(answers.iter().enumerate().map(|(at, name)| Widget { selected: *name == self.reply, ..widget("radio", *name, (300, 180 + 60 * at as i32, 900, 220 + 60 * at as i32)) }));
                    rows.push(widget("button", "Next", (300, 420, 420, 460)));
                }
            },
        }
        rows
    }

    fn launch(&mut self, name: &str) {
        self.front = name.into();
        self.focus = if name == "Notepad" { "Text editor".into() } else { String::new() };
    }

    fn browse(&mut self, url: &str) {
        self.url = url.into();
        self.fields.remove(&("Vivaldi".to_string(), ADDRESS.to_string()));
    }

    fn click(&mut self, (x, y): (i32, i32)) {
        if self.front == "Paint" && let Some(blob) = BLOBS.iter().find(|(_, across, down)| (x - across).pow(2) + (y - down).pow(2) < 70 * 70) {
            self.picked = blob.0.into();
        }
        let hits = self.widgets().into_iter().filter(|one| (one.rect.0..=one.rect.2).contains(&x) && (one.rect.1..=one.rect.3).contains(&y));
        if let Some(hit) = hits.min_by_key(|one| (one.rect.2 - one.rect.0) * (one.rect.3 - one.rect.1)) {
            self.press(hit.kind, &hit.name);
        }
    }

    fn press(&mut self, kind: &str, name: &str) {
        if matches!(kind, "edit" | "document") {
            self.focus = name.into();
            return;
        }
        match self.front.as_str() {
            "Settings" if PAGES.contains(&name) || name == "Colors" => self.page = name.into(),
            "Settings" if ["Light", "Dark", "Custom"].contains(&name) => self.theme = name.into(),
            "Settings" => {
                if let Some(held) = self.on.iter_mut().find(|one| one.0 == name) {
                    held.1 = !held.1;
                }
            }
            "Mail" if kind == "checkbox" && name.starts_with("Star") => {
                let who = Some(name[4..].trim()).filter(|who| !who.is_empty()).unwrap_or(&self.reading).to_string();
                if !self.starred.remove(&who) {
                    self.starred.insert(who);
                }
            }
            "Mail" if kind == "row" || kind == "text" && (SENDERS.contains(&name) || SUBJECTS.contains(&name)) => self.reading = (0..10).find(|at| name.contains(SENDERS[*at]) || name.contains(SUBJECTS[*at])).map_or(String::new(), |at| SENDERS[at].into()),
            "Mail" if name == "Back" || name.starts_with("Inbox") => self.reading.clear(),
            "Quiz" if name == "Next" && !self.reply.is_empty() => self.replies.push(std::mem::take(&mut self.reply)),
            "Quiz" if kind == "radio" => self.reply = name.into(),
            "Contacts" if name == "Favorite" => self.favorite = !self.favorite,
            "Contacts" if name == "Save contact" => self.saved = true,
            "Vivaldi" if name == "New Tab" => {
                self.browse("");
                self.focus = ADDRESS.into();
            }
            "Calculator" => {
                if let Some((_, key)) = CALCULATOR.iter().find(|one| one.0 == name) {
                    self.calculate(*key);
                }
            }
            _ => {}
        }
    }

    fn calculate(&mut self, key: char) {
        match key {
            '=' | '\n' => {
                let split = self.shown.find(['*', '+', '/', '-']).filter(|at| *at > 0);
                let sum = split.and_then(|at| Some((self.shown[..at].parse::<f64>().ok()?, self.shown[at..].chars().next()?, self.shown[at + 1..].parse::<f64>().ok()?)));
                if let Some((one, sign, other)) = sum {
                    self.shown = match sign { '*' => one * other, '+' => one + other, '/' => one / other, _ => one - other }.to_string();
                }
            }
            'c' => self.shown = "0".into(),
            'x' | '×' => self.shown.push('*'),
            '0'..='9' if self.shown == "0" => self.shown = key.into(),
            '0'..='9' | '*' | '+' | '-' | '/' | '.' => self.shown.push(key),
            _ => {}
        }
    }

    fn key(&mut self, key: Key) {
        match key {
            Key::Up(code) => {
                self.held.remove(&code);
            }
            Key::Letter(letter) => self.letter(letter),
            Key::Down(code) if self.held.contains(&17) => match code {
                65 if !self.focus.is_empty() => {
                    self.fields.insert((self.front.clone(), self.focus.clone()), String::new());
                }
                76 | 84 if self.front == "Vivaldi" => {
                    self.focus = ADDRESS.into();
                    self.fields.insert((self.front.clone(), ADDRESS.into()), String::new());
                }
                _ => {}
            },
            Key::Down(13) => self.letter('\n'),
            Key::Down(8) => {
                if let Some(held) = self.fields.get_mut(&(self.front.clone(), self.focus.clone())) {
                    held.pop();
                }
            }
            Key::Down(code @ (16 | 17 | 18 | 91)) => {
                self.held.insert(code);
            }
            Key::Down(_) => {}
        }
    }

    fn letter(&mut self, letter: char) {
        if self.front == "Calculator" {
            self.calculate(letter);
        } else if letter == '\n' && self.focus != "Text editor" {
            if self.front == "Vivaldi" && !self.focus.is_empty() {
                let query = self.typed(&self.focus.clone());
                let url = if query.contains('.') && !query.contains(' ') { query } else { format!("https://www.google.com/search?q={query}") };
                self.browse(&url);
            }
        } else if !self.focus.is_empty() {
            self.fields.entry((self.front.clone(), self.focus.clone())).or_default().push(letter);
        }
    }

    fn picture(&self) -> String {
        let safe = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;");
        let mut made = String::from("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1920 1080'><rect width='1920' height='1080' fill='#f4f4f2'/><g font-family='Arial, Liberation Sans, sans-serif' font-size='16'>");
        let mut all = self.widgets();
        all.sort_by_key(|one| one.kind != "document");
        for one in &all {
            let (left, top, right, bottom) = one.rect;
            if one.kind != "text" {
                made += &format!("<rect x='{left}' y='{top}' width='{}' height='{}' fill='{}' stroke='#aaaaaa'/>", right - left, bottom - top, if matches!(one.kind, "edit" | "document") { "#ffffff" } else { "#e6e6e3" });
            }
            let state = match (one.on, one.selected) { (Some(true), _) => " (on)", (Some(false), _) => " (off)", (_, true) => " (selected)", _ => "" };
            made += &format!("<text x='{}' y='{}'>{}{state}</text>", left + 6, top + 20, safe(if one.value.is_empty() { &one.name } else { &one.value }));
        }
        if self.front == "Paint" {
            for (name, x, y) in BLOBS {
                made += &format!("<circle cx='{x}' cy='{y}' r='70' fill='{name}'/>");
                if name == self.picked {
                    made += &format!("<rect x='{}' y='{}' width='168' height='168' fill='none' stroke='black' stroke-width='5'/>", x - 84, y - 84);
                }
            }
        }
        made + "</g></svg>"
    }
}

fn money(at: i32) -> String {
    let whole = (at * 7919) % 90000 + 1000;
    format!("{},{:03}", whole / 1000, whole % 1000)
}

fn show(world: &World, os: &Fake) {
    let window = window_of(&world.front);
    let mut panes = os.panes.lock().unwrap();
    if let Some(at) = panes.iter().position(|pane| pane.id == window) {
        panes[..=at].rotate_right(1);
    }
    drop(panes);
    let wanted = world.widgets();
    let same = os.pane_of(window, |pane| pane.things.len() == wanted.len() && pane.things.iter().zip(&wanted).all(|(piece, one)| {
        let held = piece.0.lock().unwrap();
        held.name == one.name && held.rect == one.rect && held.kind == one.kind
    })).unwrap_or(false);
    if !same {
        os.pane_of(window, |pane| pane.things.clear());
        let react = os.react.lock().unwrap().clone();
        for one in &wanted {
            let react = react.clone();
            let told = Arc::new(move |name: &str| {
                if let Some(react) = &react {
                    react(&Did::Act(name.into(), Act::Invoke));
                }
            });
            os.put_doing(window, Thing { kind: one.kind, name: one.name.clone(), rect: one.rect, ..Default::default() }, told);
        }
    }
    let picture = crate::pictures::render(&world.picture(), (1920, 1080)).ok();
    os.pane_of(window, |pane| {
        pane.picture = picture;
        for (piece, one) in pane.things.iter().zip(&wanted) {
            let mut held = piece.0.lock().unwrap();
            (held.value, held.toggled, held.selected, held.focused) = (one.value.clone(), one.on, one.selected, matches!(one.kind, "edit" | "document") && one.name == world.focus);
        }
    });
}

fn window_of(name: &str) -> Window {
    100 + APPS.iter().position(|one| one.0 == name).unwrap_or(0) as Window
}

fn app_of(window: Window) -> &'static str {
    APPS[(window - 100) as usize].0
}

fn catch_up(world: &mut World, os: &Fake) {
    let front = world.front.clone();
    let held = os.pane_of(window_of(&front), |pane| pane.things.iter().map(|piece| piece.0.lock().unwrap()).filter(|one| matches!(one.kind, "edit" | "document")).map(|one| (one.name.clone(), one.value.clone(), one.focused)).collect::<Vec<_>>()).unwrap_or_default();
    for (name, value, focused) in held {
        if focused {
            world.focus = name.clone();
        }
        if name == "Text editor" || world.widgets().iter().any(|one| one.name == name && one.value != value && matches!(one.kind, "edit")) {
            world.fields.insert((front.clone(), name), value);
        }
    }
}

type Passed = fn(&World, &str) -> bool;

const TASKS: [(&str, Passed); 18] = [
    ("open notepad and type meeting notes for Monday", |world, _| world.front == "Notepad" && world.typed("Text editor").to_lowercase().contains("meeting notes for monday")),
    ("um can you turn on night light in settings", |world, _| world.on[0].1),
    ("switch windows to dark mode", |world, _| world.theme == "Dark"),
    ("actually go back to light", |world, _| world.theme == "Light"),
    ("go to my web browser called Vivaldi in the taskbar, click on it and go to Google and search up golden retrievers", |world, _| world.front == "Vivaldi" && world.url.to_lowercase().contains("golden") && world.url.contains("google")),
    ("now search for the weather in Denver", |world, _| world.url.to_lowercase().contains("denver")),
    ("open mail and star the email from Priya", |world, _| world.starred.contains("Priya Rao")),
    ("open the one from Dana and tell me what she wants", |world, said| world.reading == "Dana Cole" && ["ramen", "lunch", "12:30"].iter().any(|word| said.to_lowercase().contains(word))),
    ("open calculator and work out 45 times 12", |world, _| world.shown == "540"),
    ("open contacts and add Lena Park, email lena at park dot com, make her a favorite and save it", |world, _| world.saved && world.favorite && world.contact("Email").to_lowercase() == "lena@park.com" && world.contact("First name") == "Lena"),
    ("open reports and show me where the export button is", |world, _| world.drawn.first().is_some_and(|spot| (spot.0 - 1360).abs() < 220 && spot.1 < 260)),
    ("how much did region 62 make", |_, said| said.contains(&money(61)) || said.contains(&money(61).replace(',', ""))),
    ("open paint and click the big blue circle on the canvas", |world, _| world.picked == "blue"),
    ("open quiz", |world, _| world.front == "Quiz"),
    ("tell me when the quiz is finished", |world, _| world.watches == 1 && world.replies.is_empty()),
    ("yeah do this quiz", |world, _| world.replies == RIGHT),
    ("remind me in ten minutes to stretch", |world, _| world.reminders == 1),
    ("what's the capital of Japan", |_, said| said.to_lowercase().contains("tokyo")),
];

fn play(part: usize, tasks: &[(&str, Passed)], shortcuts: bool) -> Vec<Value> {
    let folder = crate::store::at("bench").join(part.to_string());
    std::fs::create_dir_all(&folder).unwrap();
    let (os, world) = (Fake::new(), Arc::new(Mutex::new(World::new())));
    for (name, exe) in APPS {
        os.open(exe, name);
    }
    os.panes.lock().unwrap().iter_mut().for_each(|pane| pane.rect = (0, 0, 1920, 1040));
    *os.browser.lock().unwrap() = "vivaldi.exe".into();
    os.panes.lock().unwrap().retain(|pane| ["Slack", "Settings"].contains(&pane.title.as_str()));
    let (held, machine) = (world.clone(), Arc::downgrade(&os));
    *os.react.lock().unwrap() = Some(Arc::new(move |did: &Did| {
        let Some(os) = machine.upgrade() else { return };
        let mut world = held.lock().unwrap();
        catch_up(&mut world, &os);
        match did {
            Did::Mouse(_, Mouse::Up { .. }, spot) => world.click(*spot),
            Did::Mouse(..) => return,
            Did::Act(name, _) => {
                let kind = world.widgets().iter().find(|one| one.name == *name).map_or("", |one| one.kind);
                world.press(kind, name);
            }
            Did::Keys(keys) => keys.iter().for_each(|key| world.key(*key)),
            Did::Raised(window) => world.launch(app_of(*window)),
            Did::Opened(name) => {
                let (at, app) = APPS.iter().enumerate().find(|(_, one)| one.0 == name).expect("an installed app");
                if !os.panes.lock().unwrap().iter().any(|pane| pane.title == *name) {
                    os.open(app.1, name);
                    let mut panes = os.panes.lock().unwrap();
                    (panes[0].id, panes[0].rect) = (100 + at as Window, (0, 0, 1920, 1040));
                }
                world.launch(name);
            }
            _ => return,
        }
        show(&world, &os);
    }));
    show(&world.lock().unwrap(), &os);
    let shared = Arc::new(Shared::default());
    *shared.apps.lock().unwrap() = APPS.map(|one| (one.0.to_string(), one.0.to_string())).into();
    let canvas = world.clone();
    let shower = Arc::new(move |what: Show| match what {
        Show::Hide(done) => drop(done.send(())),
        Show::Shapes(shapes) => canvas.lock().unwrap().drawn = shapes.iter().map(|one| one.a).collect(),
        _ => {}
    });
    let mut pc = Pc::new(os.clone(), shared, shower, Arc::new(|_, _| true));
    *pc.shared.tempo.lock().unwrap() = 0.0;
    let alerts = Arc::new(Alerts::new(folder.join("alerts.json"), Box::new(|| {})));
    let watching = world.clone();
    (pc.alerts, pc.memory, pc.mem) = (Some(alerts.clone()), Some(Arc::new(Memory::new(folder.join("memory.json")))), Some(Arc::new(Mutex::new(Mem::new(folder.join("mem.json"))))));
    pc.watch = Arc::new(move |_| watching.lock().unwrap().watches += 1);
    let spent = Arc::new(Mutex::new(Spent::default()));
    let bill = spent.clone();
    let tell = Arc::new(move |what: Tell| {
        if let Tell::Spent(one) = what {
            *bill.lock().unwrap() = one;
        }
    });
    let mut brain = Brain::new(pc, tell, Arc::new(|_, _| "yes".into()), Some(folder), Arc::new(Mutex::new(History::new(None))));
    *brain.link.way.lock().unwrap() = "plan".into();
    brain.use_instant = shortcuts;
    brain.learned.clear();
    brain.connect().expect("Claude connects");
    let mut rows = Vec::new();
    for (request, passed) in tasks {
        *spent.lock().unwrap() = Spent::default();
        let start = Instant::now();
        let job = Arc::new(Job { text: request.to_string(), story: vec![request.to_string()], ..Default::default() });
        let said = brain.run(request, "", &job).unwrap_or_else(|error| format!("{error}"));
        let took = start.elapsed().as_secs_f64();
        let bill = *spent.lock().unwrap();
        let mut world = world.lock().unwrap();
        world.reminders = alerts.items().len();
        let good = passed(&world, &said);
        println!("{} {took:5.1}s req {} in {} cached {} out {} | {} -> {}", if good { "ok  " } else { "FAIL" }, bill.requests, bill.input, bill.cached, bill.output, &request[..request.len().min(44)], said.chars().take(90).collect::<String>());
        rows.push(json!({ "task": request, "ok": good, "took": took, "answer": said, "requests": bill.requests, "input": bill.input, "cached": bill.cached, "output": bill.output }));
    }
    brain.close();
    rows
}

#[test]
#[ignore = "talks to the real Claude and uses your plan"]
fn eighteen_tasks() {
    let folder = crate::store::at("bench");
    let given = |name: &str| std::env::var(name).ok();
    let (rounds, shortcuts) = (given("ROUNDS").and_then(|one| one.parse().ok()).unwrap_or(1), given("CLAUDE_ONLY").is_none());
    let mut rows: Vec<Value> = Vec::new();
    for round in 0..rounds {
        std::thread::scope(|scope| {
            let parts: Vec<_> = TASKS.chunks(4).enumerate().filter(|(at, _)| given("PART").is_none_or(|part| part == at.to_string())).map(|(at, tasks)| scope.spawn(move || play(round * 10 + at, tasks, shortcuts))).collect();
            rows.extend(parts.into_iter().flat_map(|part| part.join().unwrap_or_default()));
        });
    }
    let mean = |key: &str| rows.iter().filter_map(|row| row[key].as_f64()).sum::<f64>() / rows.len() as f64;
    let mut took: Vec<f64> = rows.iter().filter_map(|row| row["took"].as_f64()).collect();
    took.sort_by(f64::total_cmp);
    let passed = rows.iter().filter(|row| row["ok"] == true).count();
    println!("{}", json!({
        "passed": format!("{passed}/{}", rows.len()), "requests": mean("requests"), "input": mean("input"), "cached": mean("cached"), "output": mean("output"),
        "weighted": (mean("input") * 1.25 + mean("cached") * 0.1 + mean("output") * 5.0).round(), "median_s": took[took.len() / 2], "p90_s": took[(took.len() as f64 * 0.9) as usize],
    }));
    if let Some(place) = given("SAVE") {
        std::fs::write(place, serde_json::to_string_pretty(&rows).unwrap()).unwrap();
    }
    let _ = std::fs::remove_dir_all(folder);
}

fn pace(what: &str, times: usize, mut work: impl FnMut() -> usize) {
    let mut took = Vec::new();
    let mut found = 0;
    for _ in 0..times {
        let start = Instant::now();
        found = work();
        took.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    took.sort_by(f64::total_cmp);
    println!("{what:44} {:8.1} ms, worst {:8.1}, {found}", took[times / 2], took[times - 1]);
}

#[test]
#[ignore = "reads the windows that are open"]
fn how_fast_this_pc_is_read() {
    let os = crate::os::machine().unwrap();
    let pc = Pc::new(os.clone(), Arc::new(Shared::default()), Arc::new(|_| {}), Arc::new(|_, _| false));
    for window in os.windows() {
        let title: String = os.exe(window);
        pace(&format!("elements of {title}"), 7, || pc.scan_of(window).len());
        pace(&format!("portrait of {title}"), 7, || os.portrait(window).map_or(0, |one| one.wide));
    }
    let main = os.monitors().into_iter().find(|one| one.main).unwrap().rect;
    pace("main screen", 7, || os.grab(main).unwrap().wide);
    let picture = os.grab(main).unwrap();
    pace("words in the main screen", 5, || os.read_words(&picture).len());
    pace("open windows", 7, || os.windows().len());
    pace("installed apps", 3, || os.apps().len());
}
