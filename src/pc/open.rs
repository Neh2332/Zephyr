use std::path::Path;

use crate::commands;
use crate::fault::{Fault, Res, refused, wrong};
use crate::history::Kind;
use crate::marks::{Handle, Spot, along, middle_of};
use crate::monitors::{self, Monitor, Rect};
use crate::os::{Act, Key, Placement, Role, Window};
use crate::py::{close_names, cut};
use crate::re::{Re, escape};
use crate::rx;
use crate::shield;
use crate::steps::{Step, useful_words};

use super::*;

fn plain_name(text: &str) -> String {
    rx!("[^a-z0-9]").sub("", &text.to_lowercase())
}

impl Pc {
    pub fn shut(&mut self, window: Window, before: &[Window]) -> Res<()> {
        if before.contains(&window) || !self.os.exists(window) {
            return Ok(());
        }
        let (name, end) = (self.os.title(window), clock() + 2.0);
        self.os.close(window);
        while self.alive(window) {
            self.pause(0.03)?;
            if clock() > end {
                return Err(Fault::StillOpen(format!("{} is still open. It may be asking whether to save", cut(&name, 60))));
            }
        }
        Ok(())
    }

    fn settle(&self, spot: &Placement) {
        if self.os.exists(spot.window) {
            self.os.settle(spot);
        }
    }

    pub fn spots_of(&self, chosen: &[Window]) -> Vec<Placement> {
        chosen.iter().filter_map(|window| self.os.placement(*window)).collect()
    }

    pub fn put_back(&self, spots: &[Placement]) {
        spots.iter().for_each(|spot| self.settle(spot));
    }

    pub fn browser_button(&self, window: Window, label: &Re) -> Res<bool> {
        let buttons: Vec<Handle> = self.os.chrome(window, "button").into_iter().filter(|item| item.ready() && item.name().is_some_and(|name| label.is(&name))).collect();
        let [only] = buttons.as_slice() else { return Ok(false) };
        self.tap_control(only, window, "", |_| only.name().is_some_and(|name| label.is(&name)))
    }

    fn visit(&mut self, window: Window, url: &str) -> Res<()> {
        self.aim(window);
        if self.in_use() || !self.activate_window(window)? {
            return wrong("Wait for the browser to be available");
        }
        if !self.browser_button(window, rx!(r"(?:Open a )?new tab(?: \((?:Ctrl|\u{2318}|Cmd)\+?T\))?", "i"))? {
            return wrong("Find the browser's new tab button on screen");
        }
        let (until, mut field) = (clock() + 0.8, None);
        while clock() < until && self.front() == window {
            self.pause(0.035)?;
            let fields: Vec<Handle> = self.os.chrome(window, "edit").into_iter().filter(|item| item.name().is_some_and(|name| shield::ADDRESS_BAR.found(&name)) && item.focused() && !item.password()).collect();
            if let [only] = fields.as_slice() {
                field = Some(only.clone());
                break;
            }
        }
        let Some(field) = field else { return wrong("Check the new tab and locate its address bar") };
        let ready = |pc: &Pc| pc.front() == window && !pc.in_use() && field.focused() && !field.password();
        if !self.tap_control(&field, window, "edit", ready)? || !ready(self) {
            return wrong("The address bar lost focus");
        }
        field.set_value(url);
        self.check()?;
        if !ready(self) || field.value() != url {
            return wrong("Check the address bar before navigating");
        }
        self.press_if(&[13], |pc| ready(pc) && field.value() == url)?;
        self.note_kind(Kind::Unsure);
        self.pause(0.15)
    }

    fn reuse_tab(&mut self, url: &str, browser: &str) -> Res<bool> {
        let Some(shape) = site_title(url) else { return Ok(false) };
        if rx!(r"\b(?:new|another|separate|fresh) (?:tab|window)\b", "i").found(&self.shield.asked) {
            return Ok(false);
        }
        let host = shield::split_address(url).1;
        let host = host.strip_prefix("www.").unwrap_or(&host);
        let mut candidates = self.os.windows();
        if let Some(plan) = &self.plan {
            candidates.sort_by_key(|window| *window != plan.tab);
        }
        for window in candidates {
            let exe = self.exe(window);
            if !BROWSERS.contains(&exe.as_str()) || !browser.is_empty() && browser != exe {
                continue;
            }
            let named = |tab: &Handle| tab.name().is_some_and(|name| shape.found(&name));
            let mut tabs = self.os.chrome(window, "tab");
            let current = tabs.iter().position(|tab| tab.selected()).map(|at| tabs.remove(at));
            for (first, tab) in current.iter().map(|tab| (true, tab)).chain(tabs.iter().map(|tab| (false, tab))) {
                if !named(tab) {
                    continue;
                }
                self.check()?;
                if !self.activate_window(window)? || !first && !self.tap_control(tab, window, "tab", |_| named(tab))? {
                    continue;
                }
                self.pause(0.08)?;
                let address = chat_url(self.scan_of(window).iter().map(|one| &one.1));
                let (page, domain) = shield::split_address(&address);
                if page.is_some_and(|page| page.scheme == "https") && domain.strip_prefix("www.").unwrap_or(&domain) == host {
                    if !self.in_use() && self.front() != window {
                        self.reach(window);
                    }
                    self.aim(window);
                    {
                        let mut note = self.note.lock().unwrap();
                        (note.window, note.kind) = (window, Kind::Safe);
                    }
                    if first {
                        self.point_control(tab, window)?;
                    }
                    return Ok(true);
                }
                if let Some(current) = current.as_ref().filter(|_| !first) {
                    self.tap_control(current, window, "tab", |_| true)?;
                }
            }
        }
        Ok(false)
    }

    pub fn activate_window(&mut self, window: Window) -> Res<bool> {
        let before = self.front();
        if before == window {
            return Ok(true);
        }
        if self.in_use() || !self.alive(window) {
            return Ok(false);
        }
        let app = self.app_of(window);
        let name = if app.is_empty() { self.exe(window).trim_end_matches(".exe").to_string() } else { app };
        if let Some(button) = (!name.is_empty()).then(|| self.os.taskbar_button(&name)).flatten()
            && self.tap_control(&button, before, "", |pc| !pc.in_use())? {
                for _ in 0..12 {
                    self.pause(0.02)?;
                    if self.front() == window {
                        return Ok(true);
                    }
                }
            }
        if self.in_use() {
            return Ok(false);
        }
        if self.minimized(window) {
            self.os.reveal(window);
        }
        let (left, top, right, bottom) = self.os.rect(window).unwrap_or_default();
        let point = ((left + right) / 2, top + 14.min((bottom - top) / 2));
        self.glide(point, false)?;
        self.show(Show::Press(point));
        Ok(self.reach(window))
    }

    pub fn do_open(&mut self, text: &str) -> Res<()> {
        let mut name = crate::py::trim(text.trim(), "\"'").to_string();
        let (before, existing) = (self.front(), self.os.windows());
        if let Some(page) = rx!(r"((?:https?://|www\.)\S+)(?:\s+in\s+(.+))?$", "i").full(&name) {
            let url = if page.at(1).contains("://") { page.at(1).to_string() } else { format!("https://{}", page.at(1)) };
            let why = self.shield.link(&url);
            self.refuse(why)?;
            let exe = match page.get(2) {
                Some(named) => match self.os.browser_named(named) {
                    Some(exe) => exe,
                    None => return wrong(format!("No installed browser called {named}")),
                },
                None => self.os.default_browser(),
            };
            if self.reuse_tab(&url, if page.get(2).is_some() { &exe } else { "" })? {
                return Ok(());
            }
            let mut candidates: Vec<Window> = existing.iter().copied().filter(|window| self.exe(*window) == exe).collect();
            if candidates.is_empty() {
                let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
                let known = KNOWN_AS.iter().find(|(name, _)| *name == stem || *name == exe).map_or(stem, |(_, known)| known).to_string();
                self.do_open(&known)?;
                candidates = vec![self.window];
            }
            let window = if candidates.contains(&before) { before } else { candidates[0] };
            if !BROWSERS.contains(&exe.as_str()) || self.exe(window) != exe {
                return wrong("Check the browser window before navigating");
            }
            return self.visit(window, &url);
        }
        if rx!(r"ms-settings:[\w-]*", "i").is(&name) {
            name = "Settings".into();
        }
        let apps = self.shared.app_names();
        if !(self.plan.as_ref().is_some_and(|plan| plan.app == name) && apps.contains(&name)) {
            name = self.find_app(&name)?;
        }
        let why = self.shield.app(&name);
        self.refuse(why)?;
        let short = commands::short_name(&name).to_lowercase();
        let same: Vec<Window> = existing.iter().copied().filter(|window| self.app_of(*window).to_lowercase() == short).collect();
        if !same.is_empty() && !rx!(r"\b(?:new|another|separate)\b").found(&self.shield.asked) {
            let chosen = if same.contains(&before) { before } else { same[0] };
            if self.activate_window(chosen)? {
                self.aim(chosen);
                {
                    let mut note = self.note.lock().unwrap();
                    (note.window, note.kind) = (chosen, Kind::Safe);
                }
                if before == chosen {
                    self.glide_to(chosen);
                }
                return Ok(());
            }
        }
        let id = self.shared.apps.lock().unwrap().iter().find(|one| one.0 == name).map_or(String::new(), |one| one.1.clone());
        let os = self.os.clone();
        if self.in_use() || !os.open_app(&name, &id, self)? {
            return wrong("No exact Search result. Inspect the taskbar or Start menu and click the installed app.");
        }
        let start = clock();
        let found = loop {
            if clock() >= start + 5.0 {
                return wrong(format!("{} did not come to the front", if name.is_empty() { "The page" } else { &name }));
            }
            self.pause(0.05)?;
            let now = self.front();
            if now == 0 || self.os.is_search(&self.exe(now)) {
                continue;
            }
            if self.app_of(now).to_lowercase() == short || !existing.contains(&now) && self.os.title(now).to_lowercase().contains(&short) {
                break now;
            }
        };
        self.aim(found);
        self.note.lock().unwrap().window = found;
        self.opened.insert(found, self.exe(found));
        if !existing.contains(&found) {
            self.note.lock().unwrap().fresh = true;
            self.note_sure(false, move |pc| pc.shut(found, &existing));
        }
        self.pause(0.08)
    }

    pub fn has_closed(&mut self, window: Window) -> bool {
        for _ in 0..16 {
            if !self.os.exists(window) || self.pause(0.05).is_err() {
                break;
            }
        }
        !self.os.exists(window) || !self.os.windows().contains(&window)
    }

    pub fn showing_file(&self) -> bool {
        OFFICE.contains(&self.exe(self.front()).as_str())
    }

    pub fn names_other_app(&self, request: &str) -> bool {
        let said = format!(" {} ", rx!("[a-z0-9]+").all(&request.to_lowercase()).join(" "));
        let title = self.os.title(self.window).to_lowercase();
        self.shared.app_names().iter().map(|app| app.to_lowercase()).any(|app| app.chars().count() > 3 && said.contains(&format!(" {app} ")) && !title.contains(&app))
    }

    pub fn find_app(&self, name: &str) -> Res<String> {
        let (wanted, apps) = (name.to_lowercase(), self.shared.app_names());
        let rank = |app: &&String| {
            let low = app.to_lowercase();
            (low != wanted, !low.starts_with(&wanted), app.chars().count())
        };
        if let Some(best) = apps.iter().filter(|app| app.to_lowercase().contains(&wanted)).min_by_key(rank) {
            return Ok(best.clone());
        }
        let heard = commands::sounds_like(name, &apps);
        if let Some(best) = apps.iter().find(|app| !heard.is_empty() && commands::short_name(app) == heard) {
            return Ok(best.clone());
        }
        let low: Vec<String> = apps.iter().map(|app| app.to_lowercase()).collect();
        let named: Vec<String> = apps.iter().filter(|app| {
            let words = useful_words(app);
            !words.is_empty() && words.is_subset(&self.wanted)
        }).take(3).map(|app| app.to_lowercase()).collect();
        let close = if named.is_empty() { close_names(&wanted, &low, 3, 0.6) } else { named };
        wrong(format!("{name} isn't installed on this PC.{}", if close.is_empty() { String::new() } else { format!(" Similar names: {}.", close.join(", ")) }))
    }

    pub fn windows_named(&self, name: &str) -> Vec<Window> {
        let (wanted, flat) = (name.to_lowercase().trim().to_string(), plain_name(name));
        let shown: Vec<Window> = self.os.windows().into_iter().filter(|window| self.os.role(*window) != Role::Taskbar).collect();
        let pick = |fits: &dyn Fn(Window) -> bool| shown.iter().copied().filter(|window| fits(*window)).collect::<Vec<_>>();
        let titled = pick(&|window| self.os.title(window).to_lowercase().contains(&wanted));
        if !titled.is_empty() {
            return titled;
        }
        let programs = pick(&|window| !flat.is_empty() && plain_name(self.exe(window).trim_end_matches(".exe")).contains(&flat));
        if !programs.is_empty() { programs } else { pick(&|window| self.called(window).to_lowercase().contains(&wanted)) }
    }

    pub fn do_move(&mut self, action: &Step) -> Res<()> {
        let word = |key: &str| action.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
        let (among, name) = (self.os.monitors(), word("text").to_lowercase());
        let here = self.monitor_of(self.window);
        let source = if word("from").is_empty() { None } else { Some(monitors::pick(word("from"), Some(here), &among).map_err(Fault::Wrong)?) };
        let mut chosen = match name.as_str() {
            "this" => vec![self.guard()?],
            "all" => self.os.windows().into_iter().filter(|window| self.os.role(*window) == Role::Normal && !self.minimized(*window)).collect(),
            _ => self.windows_named(word("text")),
        };
        if let Some(source) = &source {
            chosen.retain(|window| self.monitor_of(*window) == *source);
        }
        if chosen.is_empty() {
            return wrong(format!("No open window matches {}{}", word("text"), source.map_or(String::new(), |_| format!(" on the {} monitor", word("from")))));
        }
        if name != "all" {
            chosen.truncate(1);
        }
        let (users, spots, mut end) = (self.front(), self.spots_of(&chosen), None);
        self.note_sure(true, move |pc| {
            pc.put_back(&spots);
            Ok(())
        });
        let tile = word("tile");
        for window in chosen.iter().filter(|_| !tile.is_empty()) {
            if self.is_vault(*window) {
                return refused("Password managers are off limits.");
            }
            let here = self.monitor_of(*window);
            let target = if word("to").is_empty() { here } else { monitors::pick(word("to"), Some(here), &among).map_err(Fault::Wrong)? };
            self.fit(*window, tile, &target)?;
        }
        for window in chosen.iter().filter(|_| tile.is_empty()) {
            let start = self.monitor_of(*window);
            let target = match end {
                Some(target) => target,
                None => monitors::pick(word("to"), Some(start), &among).map_err(Fault::Wrong)?,
            };
            end = Some(target);
            if self.is_vault(*window) {
                return refused("Password managers are off limits.");
            }
            if self.minimized(*window) {
                self.os.reveal(*window);
            }
            if start != target {
                self.carry(*window, &start, &target)?;
                if !self.landed(*window, &target)? {
                    self.os.move_maximized(*window, &start, &target);
                    if !self.landed(*window, &target)? {
                        return wrong(format!("{} stayed on its monitor. It may be blocking being moved", cut(&self.os.title(*window), 60)));
                    }
                }
            }
        }
        if name != "all" {
            self.aim(chosen[0]);
            if !self.in_use() {
                self.os.raise(chosen[0]);
            }
        }
        self.pause(0.1)?;
        if self.in_use() && self.front() != users && self.alive(users) && self.used_at() < self.step_at {
            self.reach(users);
        }
        Ok(())
    }

    fn fit(&self, window: Window, tile: &str, target: &Monitor) -> Res<()> {
        let first = self.os.rect(window).unwrap_or_default();
        self.glide(((first.0 + first.2).div_euclid(2), first.1 + 14), false)?;
        let spot = self.os.placement(window).unwrap_or(Placement { window, rect: first, maximized: false, minimized: false });
        if tile == "full" {
            let rect = if self.monitor_of(window) == *target { first } else { monitors::tile("center", target.work, first) };
            self.settle(&Placement { rect, maximized: true, minimized: false, ..spot });
            return Ok(());
        }
        if spot.maximized || spot.minimized {
            self.settle(&Placement { rect: first, maximized: false, minimized: false, ..spot });
        }
        let (edge, last) = (self.os.margin(window), monitors::tile(tile, target.work, first));
        let last = (last.0 - edge.0, last.1 - edge.1, last.2 + edge.2, last.3 + edge.3);
        let began = clock();
        let result = loop {
            let part = ((clock() - began) / 0.18).min(1.0);
            let eased = 1.0 - (1.0 - part).powi(3);
            let step = |from: i32, to: i32| from + ((to - from) as f64 * eased).round() as i32;
            self.os.place(window, (step(first.0, last.0), step(first.1, last.1), step(first.2, last.2), step(first.3, last.3)));
            if part >= 1.0 {
                break Ok(());
            }
            if let Err(error) = self.pause(0.012) {
                break Err(error);
            }
        };
        self.os.place(window, last);
        result
    }

    fn landed(&self, window: Window, target: &Monitor) -> Res<bool> {
        let until = clock() + 1.0;
        while self.monitor_of(window) != *target {
            if clock() > until {
                return Ok(false);
            }
            self.pause(0.03)?;
        }
        Ok(true)
    }

    fn carry(&self, window: Window, start: &Monitor, end: &Monitor) -> Res<()> {
        let first = self.os.rect(window).unwrap_or_default();
        let last = monitors::new_rect(first, start, end);
        let grip = |rect: Rect| -> Spot { ((rect.0 + rect.2).div_euclid(2), rect.1 + 14) };
        self.glide(grip(first), false)?;
        if self.os.placement(window).is_some_and(|spot| spot.maximized) {
            self.glide(grip(end.work), true)?;
            self.os.move_maximized(window, start, end);
            return Ok(());
        }
        let (seconds, began) = (self.travel(grip(last), true, false).max(0.2), clock());
        let float = |rect: Rect| (rect.0 as f64, rect.1 as f64);
        let result = loop {
            let part = ((clock() - began) / seconds).min(1.0);
            let (left, top) = along(float(first), float(last), part, 0.0);
            let (left, top) = (left.round() as i32, top.round() as i32);
            self.os.place(window, (left, top, left + first.2 - first.0, top + first.3 - first.1));
            if part >= 1.0 {
                break Ok(());
            }
            if let Err(error) = self.pause(0.012) {
                break Err(error);
            }
        };
        self.os.place(window, last);
        result
    }

    pub fn do_focus(&mut self, text: &str) -> Res<()> {
        let Some(found) = self.windows_named(text).first().copied() else { return wrong(format!("No open window matches {text}")) };
        if self.in_use() && self.front() != found {
            self.aim(found);
            self.guard()?;
            self.glide_to(found);
            return Ok(());
        }
        if !self.activate_window(found)? {
            return wrong("That window would not come to the front");
        }
        self.aim(found);
        Ok(())
    }

    pub fn open_path(&self, path: &Path) -> Res<()> {
        self.os.open_file(path)
    }
}

pub fn tap_search_result(hand: &mut dyn crate::os::Hand, item: &Handle, fits: impl Fn() -> bool) -> Res<bool> {
    let Some(rect) = item.rect().filter(|rect| item.ready() && rect.2 > rect.0 && rect.3 > rect.1) else { return Ok(false) };
    let point = middle_of(rect);
    hand.point_at(point)?;
    if hand.busy() || !item.ready() || !fits() {
        return Ok(false);
    }
    hand.tap(point);
    Ok(item.act(Act::Invoke))
}

pub fn letters(text: &str) -> Vec<Key> {
    text.chars().map(Key::Letter).collect()
}

pub fn installed(name: &str) -> Re {
    Re::of(format!(r"{}, (?:App|System|Desktop app)(?:,|$)", escape(name)), "i")
}
