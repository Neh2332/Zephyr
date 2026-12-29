use std::time::Duration;

use crate::alongside::{self, Bit, Word};
use crate::fault::{Res, refused, wrong};
use crate::history::Kind;
use crate::marks::{Handle, dot, inside, meet};
use crate::os::{Key, Role, Window};
use crate::py::{cut, squish};
use crate::rx;
use crate::shield;
use crate::steps::{Step, last_key, normal_combo, parse_keys, risk_of_keys};
use crate::switches;

use super::*;

const ENTER: [Key; 2] = [Key::Down(13), Key::Up(13)];

fn title_case(combo: &str) -> String {
    crate::py::title(combo)
}

fn lines_alike(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

impl Pc {
    pub fn text_box(&self) -> Option<Handle> {
        let node = self.os.focus()?;
        (node.kind() == "edit" && node.writable() && !node.password() && node.value().chars().count() < 100_000).then_some(node)
    }

    fn refill(&self, field: &Handle, before: &str, after: &str, text: &str) -> Res<()> {
        let now = lines_alike(&field.value());
        let (before, after, text) = (lines_alike(before), lines_alike(after), lines_alike(text));
        if now == before {
            return Ok(());
        }
        let wanted = if now == after {
            before
        } else if !text.is_empty() && now.matches(&text).count() == 1 {
            now.replace(&text, "")
        } else {
            return wrong("The text has changed since");
        };
        field.set_value(&wanted);
        self.pause(0.05)?;
        if lines_alike(&field.value()) != wanted { wrong("The text can't be put back") } else { Ok(()) }
    }

    fn sort_of(&self, window: Window) -> &'static str {
        if self.is_terminal(window) {
            "terminal"
        } else if self.os.role(window) == Role::Dialog {
            "files"
        } else {
            ""
        }
    }

    pub fn field_name(&self, window: Window) -> String {
        if self.front() == window { self.os.focus().and_then(|node| node.name()).unwrap_or_default() } else { String::new() }
    }

    pub fn weigh_text(&mut self, text: &str, window: Window, field: Option<&str>) -> Res<()> {
        if self.sure {
            return Ok(());
        }
        let field = field.map_or_else(|| self.field_name(window), String::from);
        if self.destination == "discord" && self.exe(window) == "discord.exe" && field.to_lowercase().starts_with("message #") {
            self.refuse("That's a Discord server channel. Open the person's direct message instead".into())?;
        }
        let (place, so_far) = (self.place(window, true), self.typed.get(&window).cloned().unwrap_or_default());
        let why = self.shield.typing(text, &place, &field, self.outside(window), self.sort_of(window), &so_far);
        self.refuse(why)?;
        self.shield.wrote(text);
        Ok(())
    }

    pub fn weigh_paste(&mut self, window: Window) -> Res<()> {
        let pasted = self.os.clipboard();
        if let Some((source, _)) = self.shield.copied.clone().filter(|_| !pasted.is_empty() && !self.sure) {
            self.shield.saw(&source, &pasted);
        }
        self.weigh_text(&pasted, window, None)
    }

    pub fn selection(&mut self) -> Res<String> {
        let window = self.guard()?;
        if self.is_terminal(window) {
            return wrong("That can't be read from a terminal");
        }
        let before = self.os.clipboard();
        self.os.set_clipboard("");
        let copied = self.press(&[17, 67]);
        let until = clock() + 0.6;
        let mut found = String::new();
        while copied.is_ok() && found.is_empty() && clock() < until {
            self.pause(0.02)?;
            found = self.os.clipboard();
        }
        self.os.set_clipboard(&before);
        copied.map(|()| found)
    }

    fn go_to_box(&self, node: &Handle) -> Res<()> {
        let Some((left, top, right, bottom)) = node.rect() else { return Ok(()) };
        let pointer = *self.shared.pointer.lock().unwrap();
        if right - left < 3 || bottom - top < 3 || pointer.is_some_and(|spot| inside(dot(spot), (left, top, right, bottom)) && left <= spot.0 && spot.0 <= right) {
            return Ok(());
        }
        let spot = (left + 80.min((right - left) / 2), top + 60.min((bottom - top) / 2));
        self.glide(spot, false)?;
        self.show(Show::Press(spot));
        Ok(())
    }

    fn await_focus(&self, node: Option<&Handle>) -> Res<()> {
        let until = clock() + 0.4;
        while let Some(node) = node.filter(|_| self.front() == self.window && clock() < until) {
            if node.focused() {
                break;
            }
            self.pause(0.02)?;
        }
        Ok(())
    }

    pub fn do_fill(&mut self, action: &Step) -> Res<()> {
        let aimed = self.target(action)?;
        let (window, text) = (self.guard()?, text_of(action).to_string());
        self.weigh_text(&text, window, Some(aimed.name.as_str()).filter(|name| !name.is_empty()))?;
        if self.set_value(action, &text)? {
            return Ok(());
        }
        let place: Step = action.iter().filter(|(key, _)| ["id", "x", "y"].contains(&key.as_str())).map(|(key, value)| (key.clone(), value.clone())).collect();
        self.do_click(&place)?;
        self.await_focus(aimed.node.as_ref())?;
        self.guard()?;
        self.press(&[17, 65])?;
        self.typed.remove(&self.window);
        if text.is_empty() { self.press(&[8]) } else { self.do_type(&text) }
    }

    fn find_box(&mut self, window: Window) -> Res<()> {
        if !self.chats(window) || self.os.focus().is_some_and(|node| matches!(node.kind(), "combobox" | "edit")) {
            return Ok(());
        }
        let boxes: Vec<_> = self.scan_of(window).into_iter().map(|one| one.1).filter(|one| one.kind == "edit" && !SEARCHES.found(&one.name)).collect();
        if let [only] = boxes.as_slice() {
            self.glide(only.middle(), false)?;
            self.show(Show::Press(only.middle()));
            if let Some(node) = &only.node {
                node.focus();
            }
            self.await_focus(only.node.as_ref())?;
        }
        Ok(())
    }

    fn safe_box(&self) -> Res<Option<Handle>> {
        let focused = self.os.focus();
        if focused.as_ref().is_some_and(|node| node.password()) { refused("That is a password box. Ask the user to type it.") } else { Ok(focused) }
    }

    pub fn do_type(&mut self, text: &str) -> Res<()> {
        let text = text.replace("\r\n", "\n");
        let window = self.guard()?;
        self.weigh_text(&text, window, None)?;
        let (exe, title) = (self.exe(window), self.os.title(window));
        let (terminal, sends) = (self.is_terminal(window), risk_of_keys("enter", &exe, &title));
        let softly = sends && !terminal;
        if sends && if softly { text.ends_with('\n') } else { text.contains('\n') } {
            let whole = self.typed.remove(&window).unwrap_or_default() + &text;
            self.approve(&format!("{} in {}", if terminal { "Type and run" } else { "Type and send" }, cut(&title, 60)), whole.trim())?;
        } else {
            let typed = self.typed.entry(window).or_default();
            typed.push_str(&text);
            self.wrote = (window, typed.clone(), clock());
            self.shared.drafted(true);
        }
        let ending = softly && text.ends_with('\n') && !EDITORS.contains(&exe.as_str());
        let text = if ending { text[..text.len() - 1].to_string() } else { text };
        let mut events: Vec<Vec<Key>> = Vec::new();
        let lines: Vec<&str> = text.split('\n').collect();
        for (at, line) in lines.iter().enumerate() {
            if at > 0 {
                let last = at == lines.len() - 1 && line.is_empty();
                events.push(if softly && !last { [&[Key::Down(16)], &ENTER[..], &[Key::Up(16)]].concat() } else { ENTER.to_vec() });
            }
            events.extend(line.chars().map(|letter| vec![Key::Letter(letter)]));
        }
        let mut field: Option<(Handle, String)> = None;
        for (round, part) in events.chunks(400).enumerate() {
            let held = self.borrow(|pc| {
                let mut held = None;
                if round == 0 {
                    pc.find_box(window)?;
                    held = pc.text_box().map(|node| (node.clone(), node.value()));
                }
                if let Some(focused) = pc.safe_box()?.filter(|_| round == 0) {
                    pc.go_to_box(&focused)?;
                }
                let mut sent = 0;
                for upto in pc.frames(part.len(), true) {
                    pc.check()?;
                    if pc.front() != window {
                        return wrong("Another window came to the front, so I stopped typing");
                    }
                    pc.sent();
                    pc.os.keys(&part[sent..upto].concat());
                    sent = upto;
                    pc.sent();
                    std::thread::sleep(Duration::from_secs_f64(FRAME));
                }
                std::thread::sleep(Duration::from_millis(40));
                Ok(held)
            })?;
            field = field.or(held);
        }
        if ending {
            self.enter_and_check(window)?;
        }
        if let Some((node, before)) = field.filter(|_| self.note.lock().unwrap().kind == Kind::Unsure) {
            let after = node.value();
            self.note_sure(false, move |pc| pc.refill(&node, &before, &after, &text));
        }
        Ok(())
    }

    fn words_shown(&self) -> Vec<Vec<Word>> {
        let edge = self.os.rect(self.window).unwrap_or_default();
        let shown = |rect: crate::monitors::Rect| {
            let both = meet(rect, edge);
            both.2 > both.0 && both.3 > both.1
        };
        let bits: Vec<Bit> = self.os.bits(self.window).into_iter().filter(|one| shown(one.1)).map(|(text, rect)| Bit { text, rect }).collect();
        alongside::blocks(&bits)
    }

    pub fn do_typealong(&mut self, text: &str) -> Res<()> {
        let owner = self.guard()?;
        self.refuse(if self.is_terminal(owner) { "You didn't ask for a command to be run".into() } else { String::new() })?;
        let mut left = alongside::start_of(&self.words_shown(), text);
        if left.is_empty() {
            return wrong("Those words aren't on the page as text");
        }
        let (mut typed, began): (Vec<String>, f64) = (Vec::new(), clock());
        while !left.is_empty() && clock() - began < 600.0 {
            let some: Vec<String> = left.into_iter().take(6).collect();
            self.send_letters(&format!("{}{}", if typed.is_empty() { "" } else { " " }, some.join(" ")), owner)?;
            typed.extend(some);
            self.act(format!("Typing along, {} words", typed.len()));
            let waited = clock();
            left = alongside::rest_of(&self.words_shown(), &typed).unwrap_or_default();
            while left.is_empty() && clock() - waited < 1.2 {
                self.pause(0.08)?;
                left = alongside::rest_of(&self.words_shown(), &typed).unwrap_or_default();
            }
        }
        self.typed.remove(&owner);
        Ok(())
    }

    fn send_letters(&mut self, text: &str, owner: Window) -> Res<()> {
        self.borrow(|pc| {
            if let Some(focused) = pc.safe_box()? {
                pc.go_to_box(&focused)?;
            }
            for letter in text.chars() {
                pc.check()?;
                if pc.front() != owner {
                    return wrong("Another window came to the front, so I stopped typing");
                }
                pc.sent();
                pc.os.keys(&[Key::Letter(letter)]);
                std::thread::sleep(Duration::from_millis(4));
            }
            std::thread::sleep(Duration::from_millis(30));
            Ok(())
        })
    }

    fn set_value(&mut self, action: &Step, text: &str) -> Res<bool> {
        let users = self.front();
        if users == self.here() || id_of(action).is_none() {
            return Ok(false);
        }
        let aimed = self.target(action)?;
        let Some(node) = aimed.node.filter(|_| aimed.kind == "edit") else { return Ok(false) };
        if node.password() {
            return refused("That is a password box. Ask the user to type it.");
        }
        self.glide(aimed.spot, false)?;
        self.show(Show::Press(aimed.spot));
        let (before, letters) = (node.value(), text.char_indices().map(|one| one.0).chain([text.len()]).collect::<Vec<_>>());
        let mut worked = node.writable();
        if worked {
            for upto in self.frames(letters.len() - 1, false) {
                worked = node.set_value(&text[..letters[upto.min(letters.len() - 1)]]);
                if !worked {
                    break;
                }
                self.pause(FRAME)?;
            }
            self.pause(0.05)?;
            worked = worked && node.value() == text;
        }
        if worked {
            let after = text.to_string();
            self.typed.insert(self.window, after.clone());
            self.wrote = (self.window, after.clone(), clock());
            self.shared.drafted(true);
            self.note_sure(false, move |pc| pc.refill(&node, &before, &after, ""));
        }
        self.hand_back(users);
        Ok(worked)
    }

    fn asked_to_close(&self, window: Window) -> bool {
        let asked = self.shield.asked.to_lowercase();
        if !rx!(r"\b(?:close|quit|exit)\b").found(&asked) || rx!(r"\b(?:don['’]?t|do not|never|without|unless|should i)\b").found(&asked) {
            return false;
        }
        let names = [self.called(window), self.app_of(window)];
        rx!(r"\b(?:close|quit|exit) (?:this|that|the|it)(?: (?:window|app|program))?(?:$|[.,!]| and\b)").found(&asked) || names.iter().any(|name| !name.is_empty() && asked.contains(&name.to_lowercase()))
    }

    fn routine_key(&mut self, window: Window, combo: &str) -> bool {
        if self.careful() || self.shield.only_looking() || self.shield.tricky || self.shield.blocks > 0 {
            return false;
        }
        if combo == "alt+f4" && self.asked_to_close(window) {
            return true;
        }
        if self.routine.is_empty() {
            return false;
        }
        let exe = self.exe(window);
        if self.routine == "save" && combo == "ctrl+s" && (EDITORS.contains(&exe.as_str()) || UNDOABLE_KEYS.contains(&exe.as_str())) {
            return true;
        }
        if !self.is_browser(window) {
            return false;
        }
        match (combo, self.routine.as_str()) {
            ("ctrl+w", "tab") => {
                self.routine.clear();
                true
            }
            ("ctrl+w", "tabs") | ("ctrl+d", "bookmark") | ("alt+f4", "window") | ("ctrl+s", "save") => true,
            ("enter", "navigate") => {
                let field = self.field_name(window);
                shield::ADDRESS_BAR.found(&field) || rx!(r"^search\b", "i").found(&field)
            }
            _ => false,
        }
    }

    pub fn do_key(&mut self, text: &str) -> Res<()> {
        let window = self.guard()?;
        let combo = normal_combo(text);
        let exe = self.exe(window);
        if exe == PAINT && matches!(combo.as_str(), "ctrl+a" | "ctrl+v") {
            self.tool.clear();
        }
        if combo == "ctrl+w" && matches!(self.routine.as_str(), "tab" | "tabs") && !self.is_browser(window) && self.sure {
            return refused("No browser tab is focused.");
        }
        parse_keys(&combo)?;
        let what = switches::KEYS.iter().find(|(name, _)| *name == combo).map(|one| one.1);
        let typing = combo.chars().count() == 1 || combo == "space";
        if let Some((what, on)) = what.and_then(|what| Some((what, *self.turned.get(what)?)))
            && !(typing && self.text_box().is_some()) && (what == "playing" || self.is_full() == on) {
                self.note_kind(Kind::Safe);
                self.remarks.push(format!("{}, so {combo} wasn't pressed.", switches::words_for(switches::NOW, what, on)));
                return Ok(());
            }
        self.shield_key(&combo, window)?;
        self.weigh_key(&combo, window);
        let title = self.os.title(window);
        if risk_of_keys(&combo, &exe, &title) && !self.routine_key(window, &combo) {
            if combo == "enter" && self.direct_send(window, None)? {
                return Ok(());
            }
            let sending = last_key(&combo) == "enter";
            let detail = if sending { self.written() } else { String::new() };
            let unseen = if sending && detail.is_empty() { ". I can't read what is in the box" } else { "" };
            self.approve(&format!("Press {} in {}{unseen}", title_case(&combo), cut(&title, 60)), &detail)?;
            if sending {
                self.typed.remove(&window);
            }
            if combo == "enter" && !self.is_terminal(window) && !EDITORS.contains(&exe.as_str()) {
                return self.enter_and_check(window);
            }
        }
        self.press_or_click(&combo, window)?;
        self.pause(0.12)?;
        self.follow();
        if what == Some("full") && !typing {
            let before = self.turned.get("full").copied().unwrap_or(false);
            self.pause(0.6)?;
            if self.is_full() && !before {
                self.turned.insert("full", true);
            }
        }
        Ok(())
    }

    pub fn press_or_click(&mut self, combo: &str, window: Window) -> Res<()> {
        if self.front() == window && self.is_browser(window) && !self.in_use() {
            let label = match combo {
                "ctrl+t" => Some(rx!(r"(?:Open a )?new tab(?: \([^)]*T\))?", "i")),
                "ctrl+r" => Some(rx!(r"Reload(?: this page)?(?: \([^)]*R\))?", "i")),
                "alt+left" => Some(rx!(r"Back(?: \([^)]*\))?", "i")),
                "alt+right" => Some(rx!(r"Forward(?: \([^)]*\))?", "i")),
                _ => None,
            };
            if let Some(label) = label
                && self.browser_button(window, label)? {
                    return Ok(());
                }
            if combo == "ctrl+w" {
                let tabs: Vec<Handle> = self.os.chrome(window, "tab").into_iter().filter(|tab| tab.selected()).collect();
                if let [tab] = tabs.as_slice() {
                    let shape = rx!(r"Close(?: tab)?(?: \([^)]*W\))?", "i");
                    if let Some(button) = tab.buttons().into_iter().find(|button| button.name().is_some_and(|name| shape.is(&name)) && button.ready()) {
                        return if self.tap_control(&button, window, "", |pc| tab.selected() && !pc.in_use())? { Ok(()) } else { wrong("The selected tab changed before I could close it") };
                    }
                }
            }
        }
        if self.plays(window) || self.os.covers_screen(window) && !self.is_browser(window) {
            let long = if self.plays(window) && ["w", "a", "s", "d"].contains(&combo) { 0.5 } else { 0.08 };
            let Value::Object(held) = json!({ "text": combo, "amount": long }) else { return Ok(()) };
            if combo.contains("esc") {
                self.shared.own_esc.store(clock().to_bits(), std::sync::atomic::Ordering::Relaxed);
            }
            return self.do_hold(&held);
        }
        self.press(&parse_keys(combo)?)
    }

    pub fn shield_key(&mut self, combo: &str, window: Window) -> Res<()> {
        if self.sure {
            return Ok(());
        }
        let last = last_key(combo);
        let modifiers = combo.strip_suffix(last).unwrap_or("");
        match combo {
            "ctrl+c" | "ctrl+x" | "ctrl+insert" => {
                self.shield.copied = Some((self.place(window, true), combo.into()));
            }
            "ctrl+v" | "ctrl+shift+v" | "shift+insert" => self.weigh_paste(window)?,
            _ if combo == "space" || last.chars().count() == 1 && matches!(modifiers, "" | "shift+") => {
                let letter = if combo == "space" { " " } else { last };
                self.weigh_text(letter, window, None)?;
                self.typed.entry(window).or_default().push_str(letter);
            }
            _ if last == "enter" => {
                let exe = self.exe(window);
                if self.is_terminal(window) {
                    let typed = self.typed.remove(&window).unwrap_or_default();
                    let why = self.shield.command(&typed);
                    self.refuse(why)?;
                } else if self.is_browser(window) && shield::ADDRESS_BAR.found(&self.field_name(window)) {
                    let typed = self.typed.remove(&window).unwrap_or_default();
                    let why = self.shield.address(&self.text_box().map_or(typed, |node| node.value()));
                    self.refuse(why)?;
                }
                if risk_of_keys(combo, &exe, &self.os.title(window)) {
                    let why = self.shield.sending();
                    self.refuse(why)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn weigh_key(&mut self, combo: &str, window: Window) {
        let exe = self.exe(window);
        self.note.lock().unwrap().inside = UNDOABLE_KEYS.contains(&exe.as_str());
        if HARMLESS_KEYS.contains(&combo) {
            self.note_kind(Kind::Safe);
        } else if SNAPS.contains(&combo) {
            let spots = self.spots_of(&[window]);
            self.note_sure(false, move |pc| {
                pc.put_back(&spots);
                Ok(())
            });
        } else if let Some((_, back)) = OPPOSITE.iter().find(|one| one.0 == combo) {
            self.note_sure(false, move |pc| pc.press_in(window, back));
        } else if combo == "ctrl+w" && self.is_browser(window) {
            self.note_sure(false, move |pc| pc.press_in(window, "ctrl+shift+t"));
        } else if combo == "ctrl+s" {
            self.note_kind(Kind::Final);
        }
    }

    pub fn press(&mut self, codes: &[u16]) -> Res<()> {
        self.press_if(codes, |_| true)
    }

    pub fn press_if(&mut self, codes: &[u16], verify: impl FnOnce(&Pc) -> bool) -> Res<()> {
        self.check()?;
        if codes.contains(&27) {
            self.shared.own_esc.store(clock().to_bits(), std::sync::atomic::Ordering::Relaxed);
        }
        let events: Vec<Key> = codes.iter().map(|code| Key::Down(*code)).chain(codes.iter().rev().map(|code| Key::Up(*code))).collect();
        if codes.contains(&91) || codes.iter().all(|code| *code >= 173 && *code <= 179) {
            self.sent();
            self.os.keys(&events);
            return Ok(());
        }
        self.borrow(|pc| {
            if !verify(pc) {
                return refused("The chat changed. I stopped before pressing Enter.");
            }
            pc.sent();
            pc.os.keys(&events);
            std::thread::sleep(Duration::from_millis(50));
            Ok(())
        })
    }

    pub fn press_in(&mut self, window: Window, combo: &str) -> Res<()> {
        if !self.alive(window) {
            return Ok(());
        }
        self.aim(window);
        self.press(&parse_keys(combo)?)?;
        self.pause(0.1)
    }

    fn written(&mut self) -> String {
        let typed = self.typed.get(&self.window).cloned().unwrap_or_default();
        let shown = self.scan().into_iter().map(|one| one.1).find(|one| one.kind == "edit" && !one.value.is_empty() && one.state.contains("focused")).map_or(String::new(), |one| one.value);
        let (flat, seen) = (squish(&typed), squish(&shown));
        let long = |text: &str| text.chars().count() as f64;
        if !flat.is_empty() && (shown.is_empty() || flat.contains(cut(&seen, 1900)) || seen.contains(&flat) && long(&shown) < long(&flat) * 1.1) {
            return typed;
        }
        if shown.is_empty() { typed } else { shown }
    }

}
