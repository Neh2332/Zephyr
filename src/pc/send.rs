use std::time::Duration;

use crate::fault::{Res, refused, wrong};
use crate::marks::{Element, Spot, dot, gap, inside};
use crate::os::{Key, Window};
use crate::py::{cut, squish, trim_end};
use crate::re::{Re, escape};
use crate::rx;
use crate::shield;
use crate::steps::matches_message;

use super::*;

pub fn chat_url<'e>(items: impl IntoIterator<Item = &'e Element>) -> String {
    let mut pages = items.into_iter().filter(|one| one.kind == "document" && one.value.contains("://"));
    match (pages.next(), pages.next()) {
        (Some(only), None) => only.value.clone(),
        _ => String::new(),
    }
}

fn site_of(host: &str) -> &str {
    host.rsplit('.').nth(1).unwrap_or("")
}

fn chat_path(host: &str) -> Option<&'static str> {
    CHAT_SITES.iter().find(|one| one.0 == host).map(|one| one.1)
}

pub fn chat_identity(exe: &str, items: &[Element]) -> (String, String) {
    let (url, host) = shield::split_address(&chat_url(items));
    let known = chat_path(&host).is_some();
    let first = exe.split('.').next().unwrap_or("");
    let app = if !BROWSERS.contains(&exe) { first.strip_prefix("ms-").unwrap_or(first) } else if known { site_of(&host) } else { "" }.to_string();
    let Some(url) = url.filter(|url| url.scheme == "https" && known && site_of(&host) == app) else { return (app, String::new()) };
    let path = rx!(r"/(?:channels/@me|direct/t|t)/([\w.-]{1,80})/?").full(&url.path);
    let thread = path.filter(|_| ["discord.com", "www.instagram.com", "www.messenger.com"].contains(&host.as_str())).map_or(String::new(), |found| found.at(1).into());
    (app, thread)
}

pub fn chat_recipient(exe: &str, title: &str, items: &[Element], field: Option<&Element>) -> String {
    let mut host = String::new();
    if BROWSERS.contains(&exe) {
        let (url, found) = shield::split_address(&chat_url(items));
        if !url.is_some_and(|url| url.scheme == "https" && chat_path(&found).is_some_and(|start| url.path.starts_with(start))) {
            return String::new();
        }
        host = found;
    } else if !CHAT_APPS.contains(&exe) {
        return String::new();
    }
    let Some(field) = field.filter(|one| !SEARCHES.found(&one.name) && !rx!(r"\b(?:channel|group|thread|comment|reply)\b|#", "i").found(&one.name)) else { return String::new() };
    if (exe == "discord.exe" || host == "discord.com") && !field.name.to_lowercase().starts_with("message @") {
        return String::new();
    }
    let label = rx!("(?:message|chat with|send (?:a )?message to) @?(.+)", "i").full(&field.name).map(|found| found.at(1).to_string());
    let heading = rx!(r"@?(.+?) (?:-|–|\|) (?:Discord|Slack|WhatsApp|Telegram|Signal|Messenger|Microsoft Teams|Instagram)(?: - .+)?", "i").full(title).map(|found| found.at(1).to_string());
    match (label, heading) {
        (Some(label), Some(heading)) if label.to_lowercase() != heading.to_lowercase() => String::new(),
        (Some(label), _) => label,
        (None, Some(heading)) if WRITES.found(&field.name) => heading,
        _ => String::new(),
    }
}

fn live_message(field: &Element) -> Option<String> {
    let node = field.node.as_ref()?;
    let value = squish(&node.value());
    if value.is_empty() && field.name.to_lowercase().starts_with("message @") { Some(squish(cut(&node.text(), 501))) } else { Some(value) }
}

fn matches_reel(request: &str, who: &str) -> bool {
    if !rx!(r"[\w.]{1,30}").is(who) || ["everyone", "all", "him", "her", "them"].contains(&who.to_lowercase().as_str()) {
        return false;
    }
    let name = format!("@?{}", escape(who));
    Re::of(format!("(?:send|share) (?:(?:this|that|the) reel (?:to|with) {name}|{name} (?:this|that|the) reel)"), "i").is(request)
}

fn reel_in(text: &str) -> Option<String> {
    REEL.full(text).map(|found| found.at(1).to_string())
}

fn risky_words(body: &str) -> bool {
    crate::memory::SECRET.found(body) || shield::SECRET_ASKED.found(body) || shield::SECRET_VALUE.found(body) || shield::CONTACT.found(body) || rx!(r"\d{4,}|@everyone|@here", "i").found(body)
}

struct Bound {
    window: Window,
    title: String,
    page: Option<Element>,
    field: Option<Element>,
    body: String,
    by_button: bool,
}

impl Pc {
    pub fn prepare_send(&mut self, text: &str) {
        let recent = self.last_contact.take();
        if !self.shared.direct_sends.load(std::sync::atomic::Ordering::Relaxed) || self.careful() {
            return;
        }
        let said = squish(text);
        let unsure = rx!(r"\b(?:don['’]?t send|do not send|not yet|schedule|unless|before sending|instead|cancel|draft|preview|everyone|all of|ask first|and then)\b", "i");
        let Some(found) = DIRECT.full(trim_end(&said, ".")).filter(|_| !unsure.found(text)) else { return };
        self.request = found.at(1).into();
        let mem = self.mem.clone();
        if let Some(mem) = mem.filter(|mem| mem.lock().unwrap().on) {
            self.resolve_contact(&mem.lock().unwrap(), recent.as_ref());
        }
        if let Some(site) = rx!(r"((?:message|text|dm|send) @?[\w.'-]+(?: [\w.'-]+){0,2}) (?:on|via|in) (discord|slack|whatsapp|telegram|signal|messenger)[:,]? (.+)", "i").full(&self.request.clone()) {
            self.request = format!("{} {}", site.at(1), site.at(3));
            self.destination = site.at(2).to_lowercase();
        }
        if rx!(r"\b(?:reel|this message|that message|the message|it to)\b", "i").found(&self.request) {
            let items: Vec<Element> = self.scan_of(self.window).into_iter().map(|one| one.1).collect();
            if let Some(reel) = Some(self.is_browser(self.window)).filter(|is| *is).and_then(|_| reel_in(&chat_url(&items))) {
                self.reel = reel;
            }
            let focused: Vec<&Element> = items.iter().filter(|one| one.kind == "edit" && one.state.contains("focused") && WRITES.found(&one.name)).collect();
            if let [only] = focused.as_slice() {
                self.original = only.value.clone();
            }
        }
        let same_reel = || self.reel.is_empty() || recent.as_ref().is_some_and(|recent| recent.2 == self.reel);
        if self.follow_contact.is_some() && self.request.to_lowercase().contains("reel") && same_reel() {
            self.request.clear();
            self.contact_hint = "The previous Reel is unchanged or unavailable. Clarify which item before sending.".into();
        }
    }

    fn resolve_contact(&mut self, mem: &Mem, recent: Option<&(f64, Contact, String)>) {
        let word = |person: &Contact, key: &str| person[key].as_str().unwrap_or("").to_string();
        let follow = rx!("(?:send|share) (?:him|her|them) (?:this|that) (?:one|reel)(?: too)?", "i").is(&self.request);
        let message = rx!("(?:text|message|dm) (?:him|her|them)[:,]? (.+)", "i").full(&self.request).map(|found| found.at(1).to_string());
        if follow || message.is_some() {
            if let Some((_, person, _)) = recent.filter(|recent| clock() - recent.0 < 120.0) {
                let (app, name) = (word(person, "app"), word(person, "name"));
                if mem.contact(&app, &name).as_ref() == Some(person) {
                    self.contact_hint = format!("Last direct recipient: {name} on {app}. Verify the current target.");
                    self.request = message.map_or_else(|| format!("Send this reel to {name}"), |message| format!("Message {name}: {message}"));
                    (self.follow_contact, self.destination) = (Some(person.clone()), app);
                    return;
                }
            }
            self.request.clear();
            self.contact_hint = "No recent recipient is established. Clarify who they mean.".into();
            return;
        }
        let matches: Vec<&Contact> = mem.contacts.iter().filter(|held| Re::of(format!(r"(?<!\w){}(?!\w)", escape(&word(held, "name"))), "i").found(&self.request)).collect();
        match matches.as_slice() {
            [] => {}
            [person] => self.contact_hint = format!("Previously messaged {} on {}. Use only if consistent with their request.", word(person, "name"), word(person, "app")),
            _ => self.contact_hint = "Multiple saved contacts match. Resolve the app and person first.".into(),
        }
    }

    fn unchanged(&self, held: &Bound) -> bool {
        let direct = self.shared.direct_sends.load(std::sync::atomic::Ordering::Relaxed);
        if !direct || self.careful() || self.front() != held.window || self.os.title(held.window) != held.title {
            return false;
        }
        if held.page.as_ref().is_some_and(|page| page.node.as_ref().is_none_or(|node| node.value() != page.value)) {
            return false;
        }
        let Some(field) = &held.field else { return held.by_button };
        let Some(node) = &field.node else { return false };
        live_message(field).as_deref() == Some(held.body.as_str()) && node.name().is_some_and(|name| squish(&name) == field.name) && (held.by_button || node.focused())
    }

    pub fn direct_send(&mut self, window: Window, spot: Option<Spot>) -> Res<bool> {
        let request = std::mem::take(&mut self.request);
        let direct = self.shared.direct_sends.load(std::sync::atomic::Ordering::Relaxed);
        if request.is_empty() || !direct || self.careful() || self.shield.tricky || self.shield.blocks > 0 || self.shield.only_looking() {
            return Ok(false);
        }
        if window != self.window || window != self.front() || clock() - self.began_at > 90.0 {
            return Ok(false);
        }
        let (exe, title) = (self.exe(window), self.os.title(window));
        let browser = BROWSERS.contains(&exe.as_str());
        if !browser && !CHAT_APPS.contains(&exe.as_str()) {
            return Ok(false);
        }
        let items: Vec<Element> = self.scan_of(window).into_iter().map(|one| one.1).collect();
        if !self.destination.is_empty() && exe.split('.').next() != Some(&self.destination) {
            let host = if browser { shield::split_address(&chat_url(&items)).1 } else { String::new() };
            let name = &self.destination;
            if ![format!("{name}.com"), format!("web.{name}.com"), format!("www.{name}.com"), format!("web.{name}.org")].contains(&host) {
                return Ok(false);
            }
        }
        if items.iter().any(|one| one.kind == "button" && rx!(r"\b(?:remove attachment|remove file|remove photo|send money|send payment)\b", "i").found(&one.name)) {
            return Ok(false);
        }
        let buttons: Vec<&Element> = items.iter().filter(|one| one.kind == "button" && SEND_BUTTON.is(&one.name)).collect();
        if spot.is_some_and(|spot| buttons.len() != 1 || !inside(dot(spot), buttons[0].rect)) {
            return Ok(false);
        }
        let fields: Vec<&Element> = items.iter().filter(|one| one.kind == "edit" && (!one.value.is_empty() || one.name.to_lowercase().starts_with("message @")) && !SEARCHES.found(&one.name)).collect();
        let field = if let [only] = fields.as_slice() { Some(*only) } else { None };
        let mut who = chat_recipient(&exe, &title, &items, field);
        let mut body = String::new();
        if let Some(field) = field.filter(|_| !who.is_empty()) {
            body = squish(&field.value);
            if body.is_empty() {
                body = live_message(field).unwrap_or_default();
            }
            let far = spot.is_some() && gap(field.rect, buttons[0].rect) >= 200;
            if body.is_empty() || body.chars().count() > 500 || spot.is_none() && !field.state.contains("focused") || far {
                return Ok(false);
            }
            let is_reel = !self.reel.is_empty() && !body.contains('?') && reel_in(&body).as_ref() == Some(&self.reel);
            let fine = if is_reel { matches_reel(&request, &who) } else { !risky_words(&body) && matches_message(&request, &who, &body, &self.original) };
            if !fine {
                return Ok(false);
            }
        } else if !self.reel.is_empty() && spot.is_some() && fields.is_empty() && browser {
            let sharing = items.iter().any(|one| ["send to", "share to", "send to:"].contains(&one.name.to_lowercase().as_str()));
            if reel_in(&chat_url(&items)).as_ref() != Some(&self.reel) || !sharing {
                return Ok(false);
            }
            let chosen: Vec<&Element> = items.iter().filter(|one| matches!(one.state, " (selected)" | " (on)") && matches!(one.kind, "item" | "row" | "checkbox" | "radio")).collect();
            let [only] = chosen.as_slice() else { return Ok(false) };
            who = only.name.trim_start_matches('@').into();
            if !matches_reel(&request, &who) {
                return Ok(false);
            }
        } else {
            return Ok(false);
        }
        let field = field.filter(|_| !body.is_empty()).cloned();
        let (app, thread) = chat_identity(&exe, &items);
        let known = self.mem.as_ref().and_then(|mem| mem.lock().unwrap().contact(&app, &who));
        let kept = known.as_ref().and_then(|one| one["thread"].as_str()).unwrap_or("");
        if !kept.is_empty() && kept != thread {
            return Ok(false);
        }
        if self.follow_contact.is_some() && (known != self.follow_contact || thread.is_empty() || thread != kept) {
            return Ok(false);
        }
        let address = chat_url(&items);
        let page = if thread.is_empty() { None } else { items.iter().find(|one| one.kind == "document" && one.value == address).cloned() };
        let mut held = Bound { window, title, page, field, body, by_button: spot.is_some() };
        self.check()?;
        if !self.unchanged(&held) {
            return Ok(false);
        }
        let mut by_button = spot.is_some();
        if let (None, Some(field), [button]) = (spot, &held.field, buttons.as_slice())
            && let Some(node) = button.node.as_ref().filter(|_| gap(field.rect, button.rect) < 200)
                && let Some(point) = self.point_control(node, window)? {
                    if !self.unchanged(&held) || node.name().is_none_or(|name| squish(&name) != button.name) || !inside(dot(point), button.rect) {
                        return refused("The chat changed. I stopped before sending.");
                    }
                    self.show(Show::Press(point));
                    by_button = true;
                }
        if by_button {
            if !buttons[0].node.as_ref().is_some_and(|node| use_node(node, "button", 1)) {
                return Ok(false);
            }
        } else {
            held.by_button = false;
            self.press_if(&[13], |pc| pc.unchanged(&held))?;
        }
        self.commit(&format!("Send to {who}"));
        self.typed.remove(&window);
        if let Some(field) = &held.field {
            let sent = Element { value: held.body.clone(), ..field.clone() };
            if !self.went(&sent, 1.2)? {
                return wrong("Couldn't verify the send. Don't send it again.");
            }
        }
        self.pause(0.12)?;
        if let Some(mem) = self.mem.clone().filter(|_| !self.careful()) {
            let person = mem.lock().unwrap().remember_contact(&app, &who, &thread);
            if let Some(person) = person {
                self.last_contact = Some((clock(), person, self.reel.clone()));
            }
        }
        self.follow();
        Ok(true)
    }

    fn draft(&mut self, window: Window, wrote: &str) -> (Option<Element>, Option<Element>) {
        self.aim(window);
        let found: Vec<Element> = self.scan_of(window).into_iter().map(|one| one.1).collect();
        let sends: Vec<&Element> = found.iter().filter(|one| one.kind == "button" && SENDS.is(&rx!(r"\w+").all(&one.name.to_lowercase()).join(" "))).collect();
        let beside = |field: &Element| sends.iter().copied().filter(|one| gap(one.rect, field.rect) < 200).min_by_key(|one| gap(one.rect, field.rect)).cloned();
        let exe = self.exe(window);
        let known = SENDS_ON_ENTER.contains(&exe.as_str()) && !EDITORS.contains(&exe.as_str()) || exe.starts_with("t3");
        let typed = self.typed.get(&window).map_or("", String::as_str);
        let words = squish(if wrote.is_empty() { typed } else { wrote });
        let words = cut(&words, 1900);
        let fields = found.iter().filter(|one| one.kind == "edit" && !squish(&one.value).is_empty() && !SEARCHES.found(&one.name)).filter(|one| known || WRITES.found(&one.name) || beside(one).is_some());
        let rank = |one: &Element| (one.state.contains("focused"), !words.is_empty() && squish(&one.value).contains(words), beside(one).is_some());
        let mut best: Option<&Element> = None;
        for one in fields {
            if best.is_none_or(|held| rank(one) > rank(held)) {
                best = Some(one);
            }
        }
        (best.cloned(), best.and_then(beside))
    }

    fn still_there(&self, field: &Element) -> bool {
        let wanted = squish(&field.value);
        match live_message(field) {
            Some(now) if field.node.as_ref().is_some_and(|node| node.name().is_some()) => squish(&shield::clean(&now)).contains(&wanted),
            _ => self.scan_of(self.window).iter().any(|one| one.1.kind == "edit" && squish(&one.1.value) == wanted),
        }
    }

    fn went(&self, field: &Element, longest: f64) -> Res<bool> {
        let until = clock() + longest;
        while self.still_there(field) {
            if clock() > until {
                return Ok(false);
            }
            self.pause(0.05)?;
        }
        Ok(true)
    }

    fn click_send(&mut self, field: &Element, button: &Element) -> Res<bool> {
        let (users, spot) = (self.front(), button.middle());
        self.glide(spot, false)?;
        if !self.still_there(field) {
            return Ok(true);
        }
        self.show(Show::Press(spot));
        if !button.node.as_ref().is_some_and(|node| use_node(node, "button", 1)) {
            let target = self.window_at(spot)?.0;
            self.post_click(target, spot, crate::os::Button::Left, 1)?;
        }
        self.pause(0.12)?;
        self.hand_back(users);
        self.went(field, 2.5)
    }

    pub fn enter_and_check(&mut self, window: Window) -> Res<()> {
        let field = self.draft(window, "").0;
        self.press(&[13])?;
        self.pause(0.12)?;
        self.follow();
        let Some(field) = field.filter(|_| !MAILS.found(&self.os.title(window)) && self.alive(window)) else { return Ok(()) };
        if self.went(&field, 1.2)? {
            return Ok(());
        }
        let (now, button) = self.draft(window, &field.value);
        let Some(now) = now.filter(|now| squish(&now.value) == squish(&field.value)) else { return Ok(()) };
        if let Some(button) = &button
            && self.click_send(&now, button)? {
                return Ok(());
            }
        if button.is_some() || WRITES.found(&now.name) { wrong("It wasn't sent. The message is still in the box") } else { Ok(()) }
    }

    pub fn do_send(&mut self) -> Res<()> {
        self.send_draft()?;
        self.shared.drafted(false);
        Ok(())
    }

    fn send_draft(&mut self) -> Res<()> {
        let mut window = self.guard()?;
        if self.is_terminal(window) {
            return self.do_key("enter");
        }
        let why = self.shield.sending();
        self.refuse(why)?;
        if self.direct_send(window, None)? {
            return Ok(());
        }
        let (mut field, mut button) = self.draft(window, "");
        let (there, words, at) = self.wrote.clone();
        if field.is_none() && there != window && self.alive(there) && !self.is_terminal(there) && !self.is_vault(there) && clock() - at < 600.0 {
            window = there;
            (field, button) = self.draft(window, &words);
            field = field.filter(|one| squish(&one.value).contains(cut(&squish(&words), 1900)));
        }
        let Some(mut field) = field else { return wrong("I can't see a message waiting to be sent") };
        let title = self.os.title(window);
        self.approve(&format!("Send this in {}", cut(&title, 60)), &field.value)?;
        self.typed.remove(&window);
        let by_button = button.as_ref().is_some_and(|button| MAILS.found(&title) || button.name.to_lowercase().contains("ctrl") || SEND_BUTTON.is(&button.name));
        if !by_button {
            if field.state.contains("focused") {
                self.press(&[13])?;
            } else {
                let rect = field.rect;
                let spot = (rect.0 + 80.min((rect.2 - rect.0) / 2), field.middle().1);
                self.glide(spot, false)?;
                self.show(Show::Press(spot));
                let node = field.node.clone();
                self.borrow(|pc| {
                    if let Some(node) = &node {
                        node.focus();
                    }
                    std::thread::sleep(Duration::from_millis(50));
                    pc.os.keys(&[Key::Down(13), Key::Up(13)]);
                    std::thread::sleep(Duration::from_millis(50));
                    Ok(())
                })?;
            }
            if self.went(&field, 1.2)? {
                return Ok(());
            }
            let now;
            (now, button) = self.draft(window, &field.value);
            match now.filter(|now| squish(&now.value) == squish(&field.value)) {
                Some(now) => field = now,
                None => return Ok(()),
            }
        }
        let sent = match &button {
            Some(button) => self.click_send(&field, button)?,
            None => false,
        };
        if sent { Ok(()) } else { wrong("It wasn't sent. The message is still in the box") }
    }

    pub fn chats(&self, window: Window) -> bool {
        let exe = self.exe(window);
        let exe = exe.as_str();
        SENDS_ON_ENTER.contains(&exe) && !TERMINALS.contains(&exe) && !EDITORS.contains(&exe) || exe.starts_with("t3")
    }

    pub fn goes_to(&self, request: &str) -> String {
        let writable = |one: &Element| one.kind == "edit" && !SEARCHES.found(&one.name) || one.kind == "document" && !self.is_browser(self.window);
        if !TYPING.found(request) || self.elements.values().any(writable) {
            return String::new();
        }
        let open_now: Vec<Window> = self.os.windows().into_iter().filter(|window| *window != self.window).collect();
        let named = |window: Window| Some(self.app_of(window)).filter(|name| !name.is_empty()).unwrap_or_else(|| self.called(window));
        let (last, _, at) = &self.wrote;
        if open_now.contains(last) && clock() - at < 1800.0 && !self.is_terminal(*last) {
            return named(*last);
        }
        let chats: Vec<Window> = open_now.into_iter().filter(|window| self.chats(*window)).collect();
        if let [only] = chats.as_slice() { named(*only) } else { String::new() }
    }
}
