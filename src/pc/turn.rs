use crate::fault::{Fault, Res, wrong};
use crate::history::Kind;
use crate::marks::{Element, Handle};
use crate::os::{Button, Role};
use crate::py::{cut, squish};
use crate::shield;
use crate::steps::Step;
use crate::switches::{self, Session};

use super::*;

enum Way {
    Control(Element),
    Steer(Session),
    SteerNow,
    ControlNow(&'static str),
    Keys(&'static [u16]),
    Mute,
}

impl Pc {
    pub fn already_flipped(&mut self, action: &Step, node: Option<&Handle>, name: &str, flip: Option<(&'static str, bool)>) -> String {
        if let Some(("full", on)) = flip
            && self.is_full() == on {
                self.turned.insert("full", on);
                return format!("{}.", switches::words_for(switches::NOW, "full", on));
            }
        let Some(node) = node else { return String::new() };
        let id = id_of(action).unwrap_or(0);
        let (listed, again) = (self.elements.get(&id).map(|one| one.state), !self.pressed.insert(id));
        let Some(now) = node.name() else { return String::new() };
        let now = squish(&shield::clean(&now));
        if switches::turned_over(name, &now) {
            return format!("\"{}\" already says \"{}\", so it wasn't pressed.", cut(name, 60), cut(&now, 60));
        }
        let state = node.toggled().map_or("", |on| if on { " (on)" } else { " (off)" });
        if again && listed.is_some_and(|listed| matches!(listed, " (on)" | " (off)") && !state.is_empty() && state != listed) {
            return format!("\"{}\" is already{}, so it wasn't pressed again.", cut(name, 60), state.replace(['(', ')'], ""));
        }
        String::new()
    }

    fn holds(&mut self, read: &mut dyn FnMut(&mut Self) -> Option<bool>, on: bool, longest: f64) -> Res<bool> {
        let until = clock() + longest;
        loop {
            if read(self) == Some(on) {
                self.pause(0.25)?;
                if read(self) == Some(on) {
                    return Ok(true);
                }
            }
            if clock() > until {
                return Ok(false);
            }
            self.pause(0.08)?;
        }
    }

    pub fn do_volume(&mut self, percent: u32) -> Res<()> {
        let before = self.os.volume();
        if !self.os.set_volume(percent) {
            return wrong("The volume couldn't be changed");
        }
        if percent > 0 && self.os.muted() {
            self.os.mute(false);
        }
        if let Some(before) = before {
            self.note_sure(true, move |pc| {
                pc.os.set_volume(before);
                Ok(())
            });
        }
        self.remarks.push(format!("The volume is at {percent}%."));
        Ok(())
    }

    pub fn plays(&self, window: Window) -> bool {
        let exe = self.exe(window);
        let place = self.os.program_path(window).map(|path| path.to_string_lossy().to_lowercase()).unwrap_or_default();
        GAMES.is(&exe) || GAME_FOLDERS.found(&place) && !LAUNCHERS.is(&exe)
    }

    pub fn is_full(&self) -> bool {
        let now = self.front();
        self.os.covers_screen(self.window) || now != 0 && self.os.pid(now) == self.pid && self.os.covers_screen(now)
    }

    pub fn confirm_flip(&mut self, what: &'static str, on: bool) -> Res<()> {
        if what == "full" {
            if !self.holds(&mut |pc| Some(pc.is_full()), on, 2.5)? {
                return Ok(());
            }
        } else {
            let Some(playing) = self.session(on, "") else { return Ok(()) };
            let mut read = |pc: &mut Pc| pc.session(on, "").map(|one| one.playing);
            if !self.holds(&mut read, on, 1.5)? && !(self.os.steer(&playing, on) && self.holds(&mut read, on, 1.5)?) {
                return wrong(format!("It was pressed, but {}", if on { "nothing started playing" } else { "it is still playing" }));
            }
        }
        self.turned.insert(what, on);
        self.remarks.push(format!("{}.", switches::words_for(switches::NOW, what, on)));
        Ok(())
    }

    fn session(&self, on: bool, about: &str) -> Option<Session> {
        switches::pick(&self.os.sessions(), on, &self.exe(self.window), &self.os.title(self.window), about, BROWSERS)
    }

    fn control(&mut self, what: &str) -> Option<Element> {
        let window = self.window;
        let mut found: Vec<Element> = self.scan_of(window).into_iter().map(|one| one.1).filter(|one| matches!(one.kind, "button" | "checkbox" | "menuitem") && switches::named(&one.name).is_some_and(|says| says.0 == what)).collect();
        if let Some(marked) = found.iter().position(|one| one.name.contains('(')) {
            return Some(found.swap_remove(marked));
        }
        if found.len() == 1 { found.pop() } else { None }
    }

    fn press_control(&mut self, control: &Element, on: bool) -> Res<()> {
        let (spot, users) = (control.middle(), self.front());
        self.glide(spot, false)?;
        let name = control.node.as_ref().and_then(|node| node.name()).unwrap_or_else(|| control.name.clone());
        if switches::named(&name).is_some_and(|now| now.1 != on) {
            return Ok(());
        }
        self.show(Show::Press(spot));
        if !control.node.as_ref().is_some_and(|node| use_node(node, "button", 1)) {
            let target = self.window_at(spot)?.0;
            self.post_click(target, spot, Button::Left, 1)?;
        }
        self.pause(0.12)?;
        self.hand_back(users);
        self.follow();
        Ok(())
    }

    fn go(&mut self, way: &Way, on: bool, about: &str) -> Res<()> {
        match way {
            Way::Control(control) => return self.press_control(control, on),
            Way::ControlNow(what) => {
                if let Some(seen) = self.control(what) {
                    return self.press_control(&seen, on);
                }
            }
            Way::Steer(chosen) => {
                self.os.steer(chosen, on);
            }
            Way::SteerNow => {
                if let Some(now) = self.session(on, about) {
                    self.os.steer(&now, on);
                }
            }
            Way::Keys(codes) => return self.press(codes),
            Way::Mute => self.os.mute(on),
        }
        Ok(())
    }

    pub fn do_switch(&mut self, action: &Step) -> Res<()> {
        let what = match action["what"].as_str() {
            Some("mute") => "mute",
            Some("desktop") => "desktop",
            Some("full") => "full",
            _ => "playing",
        };
        let (on, about) = (action["on"] == true, action.get("about").and_then(|one| one.as_str()).unwrap_or("").to_string());
        let mut watched: Option<Element> = None;
        let ways = match what {
            "mute" => vec![Way::Mute],
            "desktop" => vec![Way::Keys(&[91, 68])],
            "full" => {
                self.guard()?;
                let seen = self.is_full() != on && self.control("full").is_some();
                let button = || Way::ControlNow("full");
                if seen && on { vec![button(), button()] } else if on { vec![Way::Keys(&[122])] } else { vec![button(), Way::Keys(&[27]), Way::Keys(&[122])] }
            }
            _ => {
                self.guard()?;
                let (control, chosen) = self.playing_now(on, &about)?;
                watched = control.clone();
                match (control, chosen) {
                    (Some(control), _) => vec![Way::Control(control), Way::SteerNow],
                    (None, Some(chosen)) => vec![Way::Steer(chosen), Way::ControlNow("playing")],
                    _ => return wrong(format!("I can't see anything to {}", if on { "play" } else { "pause" })),
                }
            }
        };
        let mut read = |pc: &mut Pc| match what {
            "mute" => Some(pc.os.muted()),
            "desktop" => Some(pc.os.role(pc.front()) == Role::Desktop),
            "full" => Some(pc.is_full()),
            _ => match watched.as_ref().and_then(|control| control.node.as_ref()?.name()).and_then(|name| switches::named(&name)) {
                Some(says) => Some(!says.1),
                None => pc.session(on, &about).map(|one| one.playing),
            },
        };
        let was = read(self);
        let mut done = was == Some(on);
        if !done {
            for way in &ways {
                if read(self) != Some(on) {
                    self.go(way, on, &about)?;
                }
                done = self.holds(&mut read, on, if what == "full" { 2.5 } else { 1.5 })?;
                if done {
                    break;
                }
            }
        }
        self.follow();
        if !done {
            return wrong(match (what, on) {
                ("playing", true) => "It won't start playing",
                ("playing", false) => "It is still playing",
                ("full", true) => "It didn't go full screen",
                ("full", false) => "It is still full screen",
                _ => "It didn't change",
            });
        }
        self.turned.insert(what, on);
        self.remarks.push(format!("{}.", switches::words_for(switches::NOW, what, on)));
        if was == Some(on) {
            self.note_kind(Kind::Safe);
        } else if what == "desktop" {
            self.note_sure(false, |pc| pc.press(&[91, 68]));
        } else {
            let mut back = action.clone();
            back.insert("on".into(), json!(!on));
            self.note_sure(false, move |pc| pc.do_switch(&back));
        }
        Ok(())
    }

    fn playing_now(&mut self, on: bool, about: &str) -> Res<(Option<Element>, Option<Session>)> {
        let earlier = self.journal.len().saturating_sub(1);
        let opening = self.journal[..earlier].iter().any(|note| ["Opened", "Clicked", "Switched"].iter().any(|start| note.lock().unwrap().what.starts_with(start)));
        let until = clock() + if on && opening { 4.0 } else { 0.0 };
        loop {
            let chosen = self.session(on, about);
            let mine = chosen.as_ref().is_some_and(|chosen| switches::fits(chosen, &self.exe(self.window), &self.os.title(self.window)).1);
            let control = if about != "music" && self.is_browser(self.window) && !mine || chosen.is_none() { self.control("playing") } else { None };
            if chosen.is_some() || control.is_some() || clock() > until {
                return Ok((control, chosen));
            }
            self.pause(0.2)?;
        }
    }

    pub fn make_good(&mut self, say: &str, request: &str) -> Res<String> {
        let title = if self.window == 0 { String::new() } else { self.os.title(self.window) };
        let Some((what, on)) = switches::claim(say, request, &title) else { return Ok(String::new()) };
        let action = Step::from_iter([("do".to_string(), json!("switch")), ("what".to_string(), json!(what)), ("on".to_string(), json!(on)), ("about".to_string(), json!(""))]);
        match self.carry_out(&action) {
            Err(Fault::Stopped) => return Err(Fault::Stopped),
            Err(error) => return Ok(error.to_string()),
            Ok(()) => {}
        }
        if self.note.lock().unwrap().kind == Kind::Safe {
            let note = self.note.clone();
            self.journal.retain(|one| !std::sync::Arc::ptr_eq(one, &note));
        }
        Ok(String::new())
    }
}
