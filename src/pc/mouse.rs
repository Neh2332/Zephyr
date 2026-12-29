use std::time::Duration;

use crate::commands;
use crate::fault::{Fault, Res, refused, wrong};
use crate::frame::Frame;
use crate::history::Kind;
use crate::marks::{Element, Handle, Spot, dot, inside, middle_of, nearest_mark};
use crate::monitors::Rect;
use crate::os::{Button, Kept, Key, Mouse, Role, Target, Window};
use crate::py::cut;
use crate::rx;
use crate::shield;
use crate::steps::{Step, landing, risk_of_click};
use crate::switches;

use super::*;

pub struct Aimed {
    pub spot: Spot,
    pub node: Option<Handle>,
    pub kind: &'static str,
    pub name: String,
}

fn at(spot: Spot) -> Aimed {
    Aimed { spot, node: None, kind: "", name: String::new() }
}

pub fn count_of(action: &Step) -> u64 {
    action.get("count").and_then(serde_json::Value::as_u64).filter(|count| *count > 0).unwrap_or(1)
}

pub fn has_spot(action: &Step) -> bool {
    id_of(action).is_some() || action.contains_key("x")
}

impl Pc {
    pub fn point(&self, action: &Step) -> Res<Spot> {
        let Some((left, top, wide, tall)) = self.view else { return wrong("Ask for a shot before using x,y.") };
        let side = |key: &str| action.get(key).and_then(serde_json::Value::as_i64).unwrap_or(-1);
        let (x, y) = (side("x"), side("y"));
        if !(0..self.shot.0 as i64).contains(&x) || !(0..self.shot.1 as i64).contains(&y) {
            return wrong(format!("{x},{y} is outside the {}x{} shot", self.shot.0, self.shot.1));
        }
        let scaled = |edge: i32, at: i64, long: i32, shot: i32| (edge as f64 + (at as f64 + 0.5) * long as f64 / shot as f64) as i32;
        Ok((scaled(left, x, wide, self.shot.0), scaled(top, y, tall, self.shot.1)))
    }

    pub fn element(&mut self, id: u32) -> Res<Element> {
        if !self.elements.contains_key(&id) {
            self.elements = self.scan().into_iter().map(|(key, one)| (self.number(&key), one)).collect();
        }
        match self.elements.get(&id) {
            Some(one) => Ok(one.clone()),
            None => wrong(format!("Element {id} is not on the screen now.")),
        }
    }

    pub fn target(&mut self, action: &Step) -> Res<Aimed> {
        if let Some(id) = id_of(action) {
            let one = self.element(id)?;
            self.guard()?;
            return Ok(Aimed { spot: one.middle(), node: one.node, kind: one.kind, name: one.name });
        }
        let spot = self.point(action)?;
        if self.covered(spot) || self.os.at(spot).0.page {
            let best = self.scan().into_iter().map(|one| one.1).filter(|one| !FLAT.contains(&one.kind) && inside(dot(spot), one.rect));
            let best = best.min_by_key(|one| (one.rect.2 - one.rect.0) as i64 * (one.rect.3 - one.rect.1) as i64);
            return Ok(best.map_or_else(|| self.read_spot(spot), |one| Aimed { spot, node: one.node, kind: one.kind, name: one.name }));
        }
        Ok(self.named_at(spot).unwrap_or_else(|| self.read_spot(spot)))
    }

    pub fn named_at(&self, spot: Spot) -> Option<Aimed> {
        let node = self.os.node_at(spot)?;
        let kind = node.kind();
        let name = node.name().unwrap_or_default();
        (!kind.is_empty() && !FLAT.contains(&kind)).then_some(Aimed { spot, node: Some(node), kind, name })
    }

    fn settle_on(&self, spot: Spot) -> Spot {
        let exe = self.exe(self.window);
        if UNDOABLE.contains(&exe.as_str()) || ["resolve.exe", "acad.exe", "blender.exe"].contains(&exe.as_str()) || !self.whole.is_empty() {
            return spot;
        }
        let (Some(picture), Some(edge)) = (self.portrait(self.window), self.os.rect(self.window)) else { return spot };
        let (left, top) = (spot.0 - 45, spot.1 - 45);
        if left < edge.0 || top < edge.1 || left + 91 > edge.2 || top + 91 > edge.3 {
            return spot;
        }
        let near = picture.crop((left - edge.0, top - edge.1, left - edge.0 + 91, top - edge.1 + 91));
        nearest_mark(&near, 14.0, 44).map_or(spot, |by| (spot.0 + by.0, spot.1 + by.1))
    }

    fn read_spot(&self, spot: Spot) -> Aimed {
        let near = |rect: Rect| rect.0 - 12 <= spot.0 && spot.0 <= rect.2 + 12 && rect.1 - 12 <= spot.1 && spot.1 <= rect.3 + 12;
        let found = self.seen.iter().chain(&self.extra).map(|one| &one.1).find(|one| one.kind == "word" && near(one.rect));
        found.map_or_else(|| at(spot), |one| Aimed { spot, node: None, kind: one.kind, name: one.name.clone() })
    }

    pub fn do_draw(&mut self, action: &Step) -> Res<()> {
        let (left, top, right, bottom) = match id_of(action) {
            Some(id) => self.element(id)?.rect,
            None => {
                let (x, y) = self.point(action)?;
                (x - 24, y - 24, x + 24, y + 24)
            }
        };
        let middle = middle_of((left, top, right, bottom));
        let (a, b, size, kind) = match action["kind"].as_str().unwrap_or("") {
            "circle" => (middle, middle, ((right - left).max(bottom - top) / 2 + 10).min(160), "circle"),
            "box" => ((left - 6, top - 6), (right + 6, bottom + 6), 0, "box"),
            "arrow" => {
                let screen = monitor_among(Some((middle.0, middle.1, middle.0 + 1, middle.1 + 1)), &self.os.monitors()).rect;
                let side = if middle.0 > (screen.0 + screen.2) / 2 { -1 } else { 1 };
                let rise = if middle.1 > (screen.1 + screen.3) / 2 { -1 } else { 1 };
                ((middle.0 + side * 130, middle.1 + rise * 110), (middle.0 + side * 10, middle.1 + rise * 10), 0, "arrow")
            }
            _ => (middle, middle, 0, "text"),
        };
        self.shapes.push(Shape { kind, a, b, size, text: cut(text_of(action), 120).into() });
        Ok(())
    }

    pub fn covered(&self, spot: Spot) -> bool {
        let top = self.os.at(spot).1;
        if !self.whole.is_empty() || !self.alive(self.window) || top == self.window || self.os.popups(self.window).contains(&top) || self.os.role(top) == Role::Taskbar {
            return false;
        }
        self.os.rect(self.window).is_some_and(|rect| inside(dot(spot), rect))
    }

    pub fn window_at(&mut self, spot: Spot) -> Res<(Target, Window)> {
        if self.elements.values().any(|one| one.kind == "document" && shield::HUMAN.is(&one.name) && inside(dot(spot), one.rect)) {
            return refused("That check makes sure a person is here, so only the user may do it. Ask them to");
        }
        if self.covered(spot) {
            self.guard()?;
            return Ok((self.os.beneath(self.window, spot), self.window));
        }
        let (target, top) = self.os.at(spot);
        if !self.foreign(top) {
            return refused("That is the agent's own window.");
        }
        if self.is_vault(top) {
            return refused("Password managers are off limits.");
        }
        Ok((target, top))
    }

    pub fn do_click(&mut self, action: &Step) -> Res<()> {
        let Aimed { mut spot, node, kind, name } = self.target(action)?;
        if id_of(action).is_none() && (node.is_none() || matches!(kind, "" | "document")) && name.is_empty() {
            spot = self.settle_on(spot);
        }
        let (target, top) = self.window_at(spot)?;
        self.glide(spot, false)?;
        let (button, count) = (Button::named(action.get("button").and_then(|one| one.as_str()).unwrap_or("left")), count_of(action).min(3));
        let plainly = button == Button::Left && count == 1;
        let flip = if node.is_some() && matches!(kind, "button" | "checkbox" | "menuitem") && plainly { switches::named(&name) } else { None };
        if plainly {
            let said = self.already_flipped(action, node.as_ref(), &name, flip);
            if !said.is_empty() {
                self.note_kind(Kind::Safe);
                self.remarks.push(said);
                return Ok(());
            }
        }
        let typed = self.typed.get(&top).cloned().unwrap_or_default();
        let exe = self.exe(top);
        let mut risky = risk_of_click(&name, &exe, kind, !typed.is_empty());
        if plainly && kind == "tab" && matches!(self.routine.as_str(), "tab" | "tabs") && self.is_browser(top) && !self.careful() && !self.shield.tricky {
            risky = false;
        }
        let why = self.shield.click(&name, kind, risky);
        self.refuse(why)?;
        if rx!(r"(?:copy|cut)\b.{0,20}", "i").is(&name) {
            self.shield.copied = Some((self.place(top, false), name.clone()));
        } else if rx!(r"paste\b.{0,20}", "i").is(&name) {
            self.weigh_paste(top)?;
        }
        let fields = ROWS.contains(&kind) || matches!(kind, "edit" | "tab" | "combobox");
        if !self.note.lock().unwrap().inside && fields && button == Button::Left {
            self.note_kind(Kind::Safe);
        }
        if risky {
            if plainly && kind == "button" && SEND_BUTTON.is(&name) && self.direct_send(top, Some(spot))? {
                return Ok(());
            }
            self.approve(&format!("Click \"{}\" in {}", cut(&name, 80), cut(&self.os.title(top), 60)), &typed)?;
            self.typed.remove(&top);
        }
        self.show(Show::Press(spot));
        let painting = exe == PAINT;
        if painting && matches!(kind, "button" | "item") {
            self.tool = name.clone();
        }
        let users = self.front();
        let by_mouse = target.page && kind == "edit" || kind == "row" && target.web;
        if top == self.window && users != top && kind == "edit" && !by_mouse && plainly {
            self.borrow(|pc| {
                if !node.as_ref().is_some_and(|node| node.focus()) {
                    pc.post_click(target, spot, button, count)?;
                }
                std::thread::sleep(Duration::from_millis(50));
                Ok(())
            })?;
        } else if let Some(node) = node.as_ref().filter(|_| kind == "treeitem" && plainly && exe == "explorer.exe") {
            let enter = |pc: &mut Pc| {
                if !use_node(node, kind, 1) || !node.focus() {
                    return pc.post_click(target, spot, button, count);
                }
                pc.press(&crate::steps::parse_keys("enter")?)
            };
            if users == top { enter(self)? } else { self.borrow(enter)? }
        } else if painting && kind == "item" || by_mouse || button != Button::Left || !node.as_ref().is_some_and(|node| use_node(node, kind, count)) {
            self.post_click(target, spot, button, count)?;
        } else if let Some(node) = node.clone().filter(|_| kind == "checkbox" && count == 1) {
            self.note_sure(false, move |_| {
                use_node(&node, "checkbox", 1);
                Ok(())
            });
        }
        self.pause(0.12)?;
        self.hand_back(users);
        self.follow();
        match flip {
            Some((what, on)) => self.confirm_flip(what, on),
            None => Ok(()),
        }
    }

    pub fn post_click(&self, target: Target, spot: Spot, button: Button, count: u64) -> Res<()> {
        self.check()?;
        self.sent();
        self.os.mouse(target, Mouse::Move { held: None }, spot, &[]);
        for number in 0..count {
            self.os.mouse(target, Mouse::Down { button, again: number == 1 }, spot, &[]);
            self.os.mouse(target, Mouse::Up { button }, spot, &[]);
        }
        self.sent();
        Ok(())
    }

    pub fn holding<T>(&mut self, names: &[&'static str], body: impl FnOnce(&mut Self, &[&str]) -> Res<T>) -> Res<T> {
        if names.is_empty() {
            return body(self, &[]);
        }
        let codes: Vec<u16> = names.iter().filter_map(|name| HOLDS.iter().find(|one| one.0 == *name)).map(|one| one.1[0] as u16).collect();
        self.borrow(|pc| {
            pc.os.keys(&codes.iter().map(|code| Key::Down(*code)).collect::<Vec<_>>());
            let os = pc.os.clone();
            let up: Vec<Key> = codes.iter().rev().map(|code| Key::Up(*code)).collect();
            let _kept = Kept::new(move || os.keys(&up));
            std::thread::sleep(Duration::from_millis(30));
            let result = body(pc, names);
            std::thread::sleep(Duration::from_millis(30));
            result
        })
    }

    pub fn do_drag(&mut self, action: &Step) -> Res<()> {
        self.ready_to_paint()?;
        let start = self.target(action)?.spot;
        let end = self.target(&landing(action))?.spot;
        let (target, source) = self.window_at(start)?;
        let there = self.window_at(end)?.1;
        let (one, other) = (self.place(source, false), self.place(there, false));
        let why = self.shield.dragging(&one, &other, self.outside(there));
        self.refuse(why)?;
        let mut points = vec![start];
        for spot in action.get("path").and_then(|path| path.as_array()).into_iter().flatten().filter_map(|spot| spot.as_object()) {
            let between = self.target(spot)?.spot;
            self.window_at(between)?;
            points.push(between);
        }
        points.push(end);
        let button = Button::named(action.get("button").and_then(|one| one.as_str()).unwrap_or("left"));
        self.glide(start, false)?;
        let slow = action.get("slow").is_some();
        self.holding(&holds_of(action), |pc, flags| {
            let os = pc.os.clone();
            os.mouse(target, Mouse::Move { held: None }, start, flags);
            os.mouse(target, Mouse::Down { button, again: false }, start, flags);
            let result = pc.trace(&points, slow, |spot| os.mouse(target, Mouse::Move { held: Some(button) }, spot, flags));
            os.mouse(target, Mouse::Up { button }, if result.is_ok() { end } else { start }, flags);
            pc.sent();
            result
        })?;
        if self.exe(self.window) == PAINT {
            let painted = self.window;
            self.note_sure(false, move |pc| pc.press_in(painted, "ctrl+z"));
        }
        self.follow();
        Ok(())
    }

    fn trace(&self, points: &[Spot], slow: bool, step: impl Fn(Spot)) -> Res<()> {
        let lengths: Vec<f64> = points.windows(2).map(|pair| crate::marks::distance(pair[0], pair[1])).map(|long| if long == 0.0 { 1.0 } else { long }).collect();
        let length: f64 = lengths.iter().sum();
        let mut corners: std::collections::VecDeque<(f64, Spot)> = (1..lengths.len()).map(|at| (lengths[..at].iter().sum(), points[at])).collect();
        let tempo = *self.shared.tempo.lock().unwrap();
        let seconds = (tempo * (0.2 + 0.25 * (length / 1600.0).min(4.0))).max(0.18) * if slow { 5.0 } else { 1.0 };
        let dots: Vec<(f64, f64)> = points.iter().map(|one| (one.0 as f64, one.1 as f64)).collect();
        if points.len() == 2 {
            self.show(Show::Cursor { spot: points[1], seconds, straight: true });
        }
        let (began, mut part) = (clock(), 0.0);
        while part < 1.0 {
            self.pause(0.012)?;
            part = ((clock() - began) / seconds).min(1.0);
            while corners.front().is_some_and(|one| part * part * (3.0 - 2.0 * part) * length > one.0) {
                step(corners.pop_front().unwrap_or_default().1);
            }
            let (x, y) = crate::marks::curve(&dots, part);
            let spot = (x.round() as i32, y.round() as i32);
            if points.len() > 2 {
                self.show(Show::Cursor { spot, seconds: 0.012, straight: true });
            }
            step(spot);
        }
        *self.shared.pointer.lock().unwrap() = points.last().copied();
        Ok(())
    }

    pub fn do_scroll(&mut self, action: &Step, owner: Window) -> Res<()> {
        let spot = if has_spot(action) {
            self.target(action)?.spot
        } else {
            let window = self.guard()?;
            middle_of(self.os.rect(window).unwrap_or_default())
        };
        let (target, top) = self.window_at(spot)?;
        self.glide(spot, false)?;
        if owner != 0 && (self.front() != owner || top != owner || self.in_use()) {
            return Err(Fault::Stopped);
        }
        let notches = action["amount"].as_f64().unwrap_or(5.0).clamp(-30.0, 30.0);
        self.holding(&holds_of(action), |pc, flags| {
            let parts = if cfg!(target_os = "linux") { 1 } else { notches.abs().round().clamp(1.0, 8.0) as usize };
            for part in 0..parts {
                if part > 0 {
                    pc.pause(0.01)?;
                }
                pc.sent();
                pc.os.mouse(target, Mouse::Wheel { notches: notches / parts as f64 }, spot, flags);
            }
            pc.sent();
            Ok(())
        })?;
        self.pause(0.1)
    }

    pub fn do_autoscroll(&mut self) -> Res<()> {
        if self.only_watching || !commands::AUTO_SCROLL.found(&self.shield.asked) || self.shield.tricky || rx!(r"\b(?:don.?t|never|avoid|do not|stop)\s+(?:start\s+)?(?:auto|doom|keep|scroll)", "i").found(&self.shield.asked) {
            return refused("Continuous scrolling needs an explicit request");
        }
        let owner = self.guard()?;
        let browser = self.is_browser(owner);
        let location = |pc: &mut Pc| if browser { shield::split_address(&chat_url(pc.scan_of(owner).iter().map(|one| &one.1))).1 } else { pc.os.title(owner) };
        let start = location(self);
        if start.is_empty() {
            return wrong("Check the destination before starting continuous scrolling");
        }
        self.note_kind(Kind::Safe);
        let action = Step::from_iter([("amount".to_string(), json!(3))]);
        while self.front() == owner && !self.in_use() {
            self.check()?;
            if location(self) != start || self.front() != owner {
                break;
            }
            self.do_scroll(&action, owner)?;
            self.pause(5.0)?;
        }
        Ok(())
    }

    pub fn grab(&self, area: Rect) -> Res<Frame> {
        self.os.grab(area).ok_or_else(|| Fault::Wrong("The screen can't be seen right now".into()))
    }
}

fn holds_of(action: &Step) -> Vec<&'static str> {
    let named = |name: &str| HOLDS.iter().map(|one| one.0).find(|one| *one == name);
    action.get("hold").and_then(|held| held.as_array()).into_iter().flatten().filter_map(|one| named(one.as_str()?)).collect()
}
