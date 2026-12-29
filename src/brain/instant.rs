use super::*;
use crate::alerts::Watch;
use crate::mem::Mem;

type Recipe = (Vec<String>, String);

impl Brain {
    pub(super) fn plainly(&self, other: &str) -> bool {
        self.use_instant && commands::matching(other, &self.pc.shared.app_names(), alerts::now()).is_some_and(|found| found.steps().is_some())
    }

    fn quick_way(&mut self, request: &str, said: &str, before: &(String, f64)) -> Option<(Found, bool)> {
        let (apps, now) = (self.pc.shared.app_names(), alerts::now());
        let words = request.to_lowercase();
        let planned = self.pc.plan.as_ref().filter(|plan| plan.words == crate::py::trim(&words, " .") && clock() - plan.at < 5.0).map(|plan| plan.found.clone());
        let mut found = planned.or_else(|| commands::matching(request, &apps, now));
        if found.is_none() && clock() - self.last_quick.1 < 60.0 {
            found = crate::closely::once_more(said, &self.last_quick.0);
        }
        if found.is_none() && self.pc.routine == "tab" && BROWSERS.contains(&self.pc.exe(self.pc.window()).as_str()) {
            let bare = commands::plain(&commands::FILLER.sub("", said));
            if rx!(r"(?:close|remove|delete|get rid of) (?:(?:this|that|the|my|current|active) )?tab").is(&bare) {
                found = Some(Found { order: Order::Steps(vec!["key ctrl+w".into()]), reply: "Closed the tab".into() });
            }
        }
        if found.is_none() {
            found = self.to_close(said).map(|(title, name)| Found { order: Order::Steps(vec![format!("focus {title}"), "key alt+f4".into()]), reply: format!("Closed {name}") });
        }
        if found.as_ref().is_none_or(|found| matches!(found.order, Order::Nothing)) && crate::minecraft::in_front(&self.pc) && let Some(jobs) = crate::minecraft::jobs(request) {
            found = Some(Found { order: Order::Steps(vec![format!("tool minecraft | {jobs}")]), reply: "Done".into() });
        }
        if let Some(sound) = crate::minecraft::sound_job(&self.pc, request) {
            found = Some(Found { order: Order::Steps(vec![format!("tool minecraft | {sound}")]), reply: "Done".into() });
        }
        if clock() - self.pc.boxed_at < 60.0 {
            let moved = commands::matching(&commands::still_the_box(request), &[], now).filter(|moved| matches!(moved.order, Order::Place(_)));
            found = moved.or(found);
        }
        if before.0 == said && clock() - before.1 < 120.0 {
            self.unlearn(said);
        }
        if found.is_none()
            && let Some((steps, say)) = self.recipe(said) {
                return Some((self.favored(said, Some(Found { order: Order::Steps(steps), reply: say }))?, false));
            }
        if found.is_none() && let Some(found) = self.named_click(said) {
            return Some((found, false));
        }
        self.favored(said, found).or_else(|| commands::chain(&commands::clauses(request), &apps, now)).map(|found| (found, true))
    }

    fn to_close(&self, said: &str) -> Option<(String, String)> {
        let named = rx!("(?:close|quit|exit)(?: the| my)? (.+?)(?: app| window)?").full(said)?.at(1).to_string();
        let names = |window| [self.pc.called(window), self.pc.app_of(window)];
        let fits: Vec<_> = self.pc.os.windows().into_iter().filter(|window| names(*window).iter().any(|name| commands::plain(name) == named)).collect();
        let [only] = fits.as_slice() else { return None };
        let title = self.pc.os.title(*only);
        (self.pc.windows_named(&title).first() == Some(only)).then(|| (title, names(*only).into_iter().find(|name| commands::plain(name) == named).unwrap_or(named)))
    }

    fn named_click(&mut self, said: &str) -> Option<Found> {
        let named = rx!("(?:click|press|tap|hit)(?: on)?(?: the)? (.+?)(?: (?:button|menu|tab|link|icon))?").full(said)?.at(1).to_string();
        let window = self.pc.front();
        if self.pc.is_vault(window) {
            return None;
        }
        self.pc.aim(window);
        let clickable = ["button", "menuitem", "tab", "link", "radio", "checkbox", "treeitem", "item"];
        let mut fits = self.pc.numbered(window).into_iter().filter(|(_, one)| clickable.contains(&one.kind) && commands::plain(&one.name) == named);
        let (Some((id, one)), None) = (fits.next(), fits.next()) else { return None };
        let reply = format!("Clicked {}", cut(&one.name, 60));
        self.pc.elements.insert(id, one);
        Some(Found { order: Order::Steps(vec![format!("click {id}")]), reply })
    }

    pub(super) fn instant(&mut self, request: &str) -> Res<String> {
        let said = commands::plain(request);
        let before = std::mem::replace(&mut self.last_said, (said.clone(), clock()));
        if !self.use_instant {
            return Ok(String::new());
        }
        let Some((found, sure)) = self.quick_way(request, &said, &before) else { return Ok(String::new()) };
        let mut reply = found.reply.clone();
        if matches!(found.order, Order::Say | Order::Alert(_) | Order::Alerts | Order::Facts | Order::Keep(_) | Order::Drop(_) | Order::Rule(_) | Order::Cancel { .. } | Order::Left | Order::Snooze(_) | Order::Agent | Order::Did) {
            reply = self.keep_track(&found.order, reply);
            if reply.is_empty() {
                self.pc.journal.clear();
                return Ok(reply);
            }
        }
        let started = clock();
        let front = self.pc.front();
        self.pc.aim(front);
        let tell = self.link.tell.clone();
        match found.order {
            Order::Place(to) => {
                let was = store::load_settings().get("place").cloned().unwrap_or_default();
                self.pc.jot("Moving the bar", "").lock().unwrap().sure(true, move |_| {
                    tell(Tell::Pc(Show::PutBack(was.clone())));
                    Ok(())
                });
                match self.pc.place_box(&to) {
                    Ok(other) if !other.is_empty() => reply = other,
                    Ok(_) => {}
                    Err(_) => return Ok(String::new()),
                }
            }
            Order::Theme(name) => {
                let was = store::load_settings()["theme"].as_str().unwrap_or("Dark").to_string();
                let back = tell.clone();
                self.pc.jot("Changing the theme", "").lock().unwrap().sure(true, move |_| {
                    back(Tell::Theme(was.clone()));
                    Ok(())
                });
                tell(Tell::Theme(name));
            }
            Order::Set(key, value) => {
                let was = store::load_settings()[key].clone();
                let back = tell.clone();
                self.pc.jot("Changing a setting", "").lock().unwrap().sure(true, move |_| {
                    back(Tell::Set(key, was.clone()));
                    Ok(())
                });
                tell(Tell::Set(key, value));
            }
            Order::Aloud => match self.pc.selection() {
                Ok(text) if !text.trim().is_empty() => tell(Tell::Aloud(text)),
                _ => return Ok(String::new()),
            },
            Order::Call(on) => tell(Tell::CallMode(on)),
            Order::Mind(on) => tell(Tell::MindMode(on)),
            Order::History => tell(Tell::History),
            Order::Brief => tell(Tell::GetBrief),
            Order::Notes(which) => tell(Tell::ReadNotes(which)),
            Order::Clear => tell(Tell::Clear),
            Order::Settings => tell(Tell::Settings),
            Order::GetUpdate => tell(Tell::GetUpdate),
            Order::Steps(steps) => {
                let closing = steps.last().filter(|step| *step == "key alt+f4").map(|_| match steps[0].strip_prefix("focus ") {
                    Some(title) => self.pc.windows_named(title).first().copied().unwrap_or(front),
                    None => front,
                });
                let Ok(trouble) = self.pc.quick(&steps, sure) else {
                    let why = self.pc.kit.why.clone();
                    return Ok(if why.is_empty() { "Stopped.".into() } else { why });
                };
                if !trouble.is_empty() || closing.is_some_and(|window| !self.pc.has_closed(window)) {
                    self.unlearn(&said);
                    return Ok(String::new());
                }
                self.last_quick = (steps.clone(), clock());
                if steps.iter().any(|step| step.starts_with("tool ")) {
                    reply = kit::told(&self.pc.remarks);
                }
            }
            _ => {}
        }
        self.spent(started);
        self.remember(cut(request, 160), &reply);
        self.untold.push(format!("{} ({reply})", cut(request, 80)));
        Ok(reply)
    }

    pub fn dictate(&mut self, steps: &[String]) -> String {
        let front = self.pc.front();
        self.pc.aim(front);
        self.pc.quick(steps, true).unwrap_or_else(|_| "I couldn't type that here".into())
    }

    pub(super) fn keep_track(&mut self, order: &Order, reply: String) -> String {
        let (Some(waiting), Some(memory), now) = (self.pc.alerts.clone(), self.pc.memory.clone(), alerts::now()) else { return String::new() };
        match order {
            Order::Did => self.history.lock().unwrap().told(),
            Order::Alert(alert) => {
                self.pc.jot("Setting a reminder", "");
                let before = waiting.items();
                let said = waiting.add(alert.clone());
                self.pc.keep_alerts(before);
                said
            }
            Order::Alerts => waiting.listed(now),
            Order::Facts => {
                let lines: Vec<String> = self.pc.mem.iter().flat_map(|mem| mem.lock().unwrap().lines(5)).map(|line| line.1).collect();
                let kept = if memory.facts().is_empty() && !lines.is_empty() { Vec::new() } else { vec![memory.listed()] };
                [kept, lines].concat().join("\n")
            }
            Order::Rule(text) => {
                let Some(mem) = self.pc.mem.clone().filter(|mem| mem.lock().unwrap().on) else { return String::new() };
                self.pc.jot("Remembering that", "");
                let before = mem.lock().unwrap().notes.clone();
                let heard = mem.lock().unwrap().listen(text);
                self.pc.keep_notes(before);
                self.outdated(&heard);
                let low = text.to_lowercase();
                let kept = mem.lock().unwrap().notes.iter().any(|note| note.kind == "rule" && low.contains(&note.text.to_lowercase()));
                if kept { reply } else { String::new() }
            }
            Order::Keep(fact) => {
                self.pc.jot("Remembering that", "");
                let before = memory.facts();
                if let Err(why) = memory.keep(fact) {
                    self.pc.journal.clear();
                    return why;
                }
                self.pc.keep_facts(before);
                "I'll remember that".into()
            }
            Order::Drop(words) => {
                self.pc.jot("Forgetting that", "");
                let before = memory.facts();
                let mut gone = crate::memory::Memory::drop(&memory, words).unwrap_or_default();
                self.pc.keep_facts(before);
                if gone.is_empty()
                    && let Some(mem) = self.pc.mem.clone() {
                        let before = mem.lock().unwrap().notes.clone();
                        gone = Mem::drop(&mut mem.lock().unwrap(), words);
                        self.pc.keep_notes(before);
                    }
                if gone.is_empty() { gone } else { format!("Forgot: {gone}") }
            }
            Order::Cancel { sort, all, words } => {
                let before = waiting.items();
                let fits = |item: &alerts::Alert| item.sort == *sort && (words.is_empty() || commands::plain(&item.text).contains(&commands::plain(words)));
                let chosen: Vec<_> = before.iter().filter(|item| fits(item)).cloned().collect();
                let many = chosen.len();
                if many == 0 {
                    return if words.is_empty() { format!("You have no {sort}s") } else { String::new() };
                }
                if many > 1 && !all {
                    return format!("You have {many} {sort}s. Say which one, or say cancel all {sort}s");
                }
                self.pc.jot(&format!("Cancelling {many} {sort}{}", if many > 1 { "s" } else { "" }), "");
                waiting.remove(|item| chosen.iter().any(|one| one.id == item.id));
                self.pc.keep_alerts(before);
                if many > 1 { format!("Cancelled {many} {sort}s") } else { format!("Cancelled: {}", chosen[0].text) }
            }
            Order::Left => waiting.items().iter().find(|item| item.sort == "timer").map_or(String::new(), |timer| format!("{} left", alerts::left_over(timer.at, now))),
            Order::Snooze(length) => {
                let long = alerts::seconds(length);
                self.tell(Tell::Snooze(if long > 0.0 { long.max(60.0) } else { 600.0 }));
                "Snoozed".into()
            }
            Order::Agent => self.watch_agents(),
            _ => reply,
        }
    }

    fn watch_agents(&mut self) -> String {
        let (window, busy, showing) = self.pc.agent_threads();
        if window == 0 {
            return "T3 Code isn't open".into();
        }
        if busy.is_empty() {
            return "No agent is working in T3 Code right now".into();
        }
        let chosen = if showing.is_empty() { busy.clone() } else { vec![showing.clone()] };
        let mut ids = Vec::new();
        for thread in &chosen {
            let watch = Watch::new(window as isize, "thread", thread, "tell", "", "T3 Code");
            ids.push(watch.id.clone());
            (self.pc.watch)(watch);
        }
        let unwatch = self.pc.unwatch.clone();
        self.pc.jot("Keeping an eye on T3 Code", "").lock().unwrap().sure(true, move |_| {
            ids.iter().for_each(|id| unwatch(id));
            Ok(())
        });
        if chosen.len() == 1 { format!("I'll tell you when {} is done", chosen[0]) } else { format!("I'll tell you as each of the {} agents finishes", busy.len()) }
    }

    pub(super) fn recipe(&self, said: &str) -> Option<Recipe> {
        let read = |held: &Value| (words_in(&held["steps"]), held["say"].as_str().unwrap_or("").to_string());
        if let Some(held) = self.learned.get(said) {
            return Some(read(held));
        }
        let wanted = mem::alike(said);
        let close: Vec<&Value> = self.learned.iter().filter(|(asked, _)| !wanted.is_empty() && mem::alike(asked) == wanted).map(|one| one.1).collect();
        let first = close.first()?;
        close.iter().all(|held| held["steps"] == first["steps"]).then(|| read(first))
    }

    fn favored(&self, said: &str, found: Option<Found>) -> Option<Found> {
        let Some(mem) = &self.pc.mem else { return found };
        let (mem, facts) = (mem.lock().unwrap(), self.pc.memory.as_ref().map(|memory| memory.facts()).unwrap_or_default());
        let Some(found) = found else {
            let app = mem.app_for(said, &facts);
            let named: Vec<String> = self.pc.shared.app_names().into_iter().filter(|name| !app.is_empty() && commands::short_name(name).to_lowercase() == app.to_lowercase()).collect();
            return if let [only] = named.as_slice() { Some(Found { order: Order::Steps(vec![format!("open {only}")]), reply: format!("Opened {app}") }) } else { None };
        };
        if let Some([only]) = found.steps().filter(|steps| steps.len() == 1 && rx!(r"open https?://\S+").is(&steps[0])) {
            let browser = mem.browser(&facts);
            if !browser.is_empty() {
                return Some(Found { order: Order::Steps(vec![format!("{only} in {browser}")]), reply: found.reply });
            }
        }
        Some(found)
    }

    fn save_learned(&self) {
        store::write_json(&store::at("learned.json"), &Value::Object(self.learned.clone()));
    }

    pub(super) fn unlearn(&mut self, said: &str) {
        let (wanted, before) = (mem::alike(said).to_string(), self.learned.len());
        self.learned.retain(|asked, _| asked != said && (wanted.is_empty() || mem::alike(asked) != wanted));
        if self.learned.len() < before {
            self.save_learned();
        }
    }

    pub(super) fn outdated(&mut self, heard: &[String]) {
        let about: HashSet<String> = heard.iter().flat_map(|text| mem::gist(text)).collect();
        let old: Vec<String> = self
            .learned
            .iter()
            .filter(|(asked, held)| {
                let steps = words_in(&held["steps"]).join(" ");
                mem::gist(&format!("{asked} {steps}")).iter().any(|word| about.contains(word)) || steps.contains("://") && about.contains("#web")
            })
            .map(|one| one.0.clone())
            .collect();
        old.iter().for_each(|asked| self.unlearn(asked));
    }

    pub(super) fn note_down(&mut self, request: &str, steps: &[String], earlier: Option<&Arc<Job>>) {
        let Some(mem) = self.pc.mem.clone() else { return };
        let (before, asked_at) = earlier.and_then(|earlier| earlier.story.first()).map_or_else(|| self.before.clone(), |first| (first.clone(), clock()));
        let fixing = !before.is_empty() && clock() - asked_at < SOON as f64 && commands::correcting(request);
        if fixing {
            self.unlearn(&commands::plain(&before));
            mem.lock().unwrap().corrected(&before, request);
        }
        self.before = (if fixing { before } else { request.into() }, clock());
        if !steps.iter().any(|step| step.starts_with("Remembered") || step.starts_with("Forgot")) {
            let heard = mem.lock().unwrap().listen(request);
            self.outdated(&heard);
        }
        if !self.finished.is_empty() && self.trips > 1 && !fixing && !ONGOING.found(request) {
            mem.lock().unwrap().worked(request, steps);
        }
    }

    pub(super) fn learn(&mut self, request: &str) {
        let [only] = self.calls.as_slice() else { return };
        let (said, steps) = (commands::plain(request), [self.ahead.clone(), only.clone()].concat());
        let verbs: Vec<String> = steps.iter().filter_map(|step| step.split_whitespace().next()).map(str::to_lowercase).collect();
        if self.finished.is_empty() || !self.use_instant || verbs.first().is_none_or(|first| first != "open") || !verbs.iter().all(|verb| REPEATABLE.contains(&verb.as_str())) || PASSING.found(&said) {
            return;
        }
        self.learned.insert(said, json!({ "steps": steps, "say": self.finished }));
        let extra = self.learned.len().saturating_sub(LEARNED as usize);
        self.learned = std::mem::take(&mut self.learned).into_iter().skip(extra).collect();
        self.save_learned();
    }
}
