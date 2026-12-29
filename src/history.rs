use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use chrono::TimeDelta;
use serde_json::{Map, Value, json};

use crate::alerts;
use crate::commands;
use crate::fault::{Fault, Res};
use crate::memory::SECRET;
use crate::py::cut;
use crate::store;
pub use crate::tables::history::*;

pub type Back<H> = Arc<dyn Fn(&mut H) -> Res<()> + Send + Sync>;
pub type Item = Map<String, Value>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Safe,
    Final,
    Unsure,
    Sure,
    Undone,
}

pub struct Note<H> {
    pub what: String,
    pub window: u64,
    pub kind: Kind,
    pub inside: bool,
    pub back: Option<Back<H>>,
    pub loose: bool,
    pub fresh: bool,
    pub sent: bool,
}

pub type Held<H> = Arc<Mutex<Note<H>>>;

impl<H> Note<H> {
    pub fn new(what: &str, window: u64, does: &str) -> Self {
        let (first, rest) = what.split_once(' ').unwrap_or((what, ""));
        let first = PAST.iter().find(|(now, _)| *now == first).map_or(first, |(_, then)| then);
        Self {
            what: format!("{first} {rest}").trim().to_string(),
            window,
            kind: if HARMLESS.contains(&does) { Kind::Safe } else if FINAL.contains(&does) { Kind::Final } else { Kind::Unsure },
            inside: IN_WINDOW.contains(&does),
            back: None,
            loose: false,
            fresh: false,
            sent: false,
        }
    }

    pub fn sure(&mut self, loose: bool, back: impl Fn(&mut H) -> Res<()> + Send + Sync + 'static) {
        if self.kind != Kind::Final {
            (self.kind, self.back, self.loose) = (Kind::Sure, Some(Arc::new(back) as Back<H>), loose);
        }
    }

    pub fn held(self) -> Held<H> {
        Arc::new(Mutex::new(self))
    }
}

pub struct Undone<H> {
    pub left: Vec<Held<H>>,
    pub last: Vec<Held<H>>,
    pub asking: Vec<String>,
}

pub fn take_back<H>(notes: &[Held<H>], hand: &mut H) -> Res<Undone<H>> {
    for (place, note) in notes.iter().enumerate() {
        let (sent, window) = { let note = note.lock().unwrap(); (note.sent, note.window) };
        for typed in notes[..place].iter().filter(|_| sent) {
            let mut typed = typed.lock().unwrap();
            if typed.inside && typed.window == window {
                typed.kind = Kind::Safe;
            }
        }
    }
    let fresh: Vec<u64> = notes.iter().map(|note| note.lock().unwrap()).filter(|note| note.fresh).map(|note| note.window).collect();
    let covered = |note: &Note<H>| note.inside && fresh.contains(&note.window);
    let mut unsure: Vec<bool> = notes.iter().map(|note| note.lock().unwrap()).map(|note| note.kind == Kind::Unsure && !covered(&note)).collect();
    let mut asking = Vec::new();
    for (place, note) in notes.iter().enumerate().rev() {
        let back = {
            let note = note.lock().unwrap();
            if note.kind != Kind::Sure || unsure.contains(&true) && !note.loose {
                continue;
            }
            note.back.clone()
        };
        let result = back.map_or(Ok(()), |back| back(hand));
        let mut note = note.lock().unwrap();
        match result {
            Ok(()) => note.kind = Kind::Undone,
            Err(Fault::StillOpen(why)) => {
                asking.push(why);
                note.kind = Kind::Undone;
            }
            Err(Fault::Stopped) => return Err(Fault::Stopped),
            Err(_) => unsure[place] = !covered(&note),
        }
    }
    let any = unsure.contains(&true);
    let kept = |place: usize, note: &Note<H>| unsure[place] || any && note.kind == Kind::Sure && !covered(note);
    Ok(Undone {
        left: notes.iter().enumerate().filter(|(place, note)| kept(*place, &note.lock().unwrap())).map(|(_, note)| note.clone()).collect(),
        last: notes.iter().filter(|note| note.lock().unwrap().kind == Kind::Final).cloned().collect(),
        asking,
    })
}

fn clean(text: &str) -> String {
    if SECRET.found(text) { PRIVATE.into() } else { text.into() }
}

pub struct History<H> {
    pub items: Vec<Item>,
    pub live: Vec<(String, Vec<Held<H>>)>,
    pub version: u64,
    place: Option<PathBuf>,
}

impl<H> History<H> {
    pub fn new(place: Option<PathBuf>) -> Self {
        let kept = place.as_ref().map(|place| store::read_json(place)).unwrap_or_default();
        let whole = |item: &Item| ["id", "at", "request", "steps"].iter().all(|key| item.contains_key(*key));
        let items = kept["items"].as_array().into_iter().flatten().filter_map(|item| item.as_object().cloned()).filter(whole).collect();
        Self { items, live: Vec::new(), version: 0, place }
    }

    fn save(&mut self) {
        let oldest = (alerts::now() - TimeDelta::days(DAYS)).format("%Y-%m-%dT%H:%M:%S").to_string();
        self.items.retain(|item| item["at"].as_str().is_some_and(|at| at > oldest.as_str()));
        self.items.drain(..self.items.len().saturating_sub(MOST as usize));
        self.live.drain(..self.live.len().saturating_sub(20));
        if let Some(place) = &self.place {
            store::write_json(place, &json!({ "items": self.items }));
        }
        self.version += 1;
    }

    fn take_live(&mut self, id: &str) -> Vec<Held<H>> {
        self.live.iter().position(|(key, _)| key == id).map(|at| self.live.remove(at).1).unwrap_or_default()
    }

    pub fn live(&self, id: &str) -> Vec<Held<H>> {
        self.live.iter().find(|(key, _)| key == id).map(|(_, notes)| notes.clone()).unwrap_or_default()
    }

    pub fn record(&mut self, request: &str, notes: &[Held<H>], reply: &str, state: &str, joined: &str) -> String {
        if notes.is_empty() {
            return joined.into();
        }
        let (mut request, mut notes) = (request.to_string(), notes.to_vec());
        if let Some(at) = self.items.iter().position(|item| !joined.is_empty() && item["id"] == joined) {
            let earlier = self.items.remove(at);
            notes.splice(0..0, self.take_live(joined));
            request = format!("{} {request}", earlier["request"].as_str().unwrap_or(""));
        }
        let mut steps: Vec<String> = notes.iter().map(|note| clean(&note.lock().unwrap().what)).collect();
        steps.dedup();
        steps.truncate(STEPS as usize);
        let id = alerts::short_id();
        let item = json!({
            "id": id, "at": alerts::now().format("%Y-%m-%dT%H:%M:%S").to_string(), "request": clean(cut(&request, 300)), "steps": steps,
            "reply": clean(cut(reply, 300)), "state": state, "changed": commands::undoing(&request).is_empty() && notes.iter().any(|note| note.lock().unwrap().kind != Kind::Safe),
        });
        self.items.extend(item.as_object().cloned());
        self.live.push((id.clone(), notes));
        self.save();
        id
    }

    pub fn find(&self, chosen: &str) -> Option<&Item> {
        self.items.iter().find(|item| !chosen.is_empty() && item["id"] == chosen)
    }

    pub fn latest(&self, within: i64) -> Option<&Item> {
        let item = self.items.iter().rev().find(|item| item.get("changed") == Some(&json!(true)) && item.get("state") != Some(&json!("undone")))?;
        let at = alerts::from_iso(item["at"].as_str()?)?;
        (within == 0 || alerts::now() - at <= TimeDelta::seconds(within)).then_some(item)
    }

    pub fn can_undo(&self, item: &Item) -> bool {
        if item.get("changed") != Some(&json!(true)) || item.get("state") == Some(&json!("undone")) {
            return false;
        }
        let latest = self.latest(0).is_some_and(|last| last["id"] == item["id"]);
        let notes = self.live(item["id"].as_str().unwrap_or(""));
        let has = |kind: Kind| notes.iter().any(|note| note.lock().unwrap().kind == kind);
        latest || has(Kind::Sure) && !has(Kind::Unsure)
    }

    pub fn undone(&mut self, id: &str) {
        for item in self.items.iter_mut().filter(|item| item["id"] == id) {
            item.insert("state".into(), json!("undone"));
        }
        self.take_live(id);
        self.save();
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.live.clear();
        self.save();
    }

    pub fn told(&self) -> String {
        let Some(item) = self.items.last() else { return "I haven't done anything yet".into() };
        let steps: Vec<&str> = item["steps"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let undone = if item.get("state") == Some(&json!("undone")) { ". It has been undone" } else { "" };
        format!("You asked: {}\n{}{undone}", item["request"].as_str().unwrap_or(""), steps[steps.len().saturating_sub(6)..].join(". "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(order: &Arc<Mutex<Vec<&'static str>>>, name: &'static str, loose: bool) -> Held<()> {
        let (mut note, order) = (Note::new(&format!("Opening {name}"), 1, "click"), order.clone());
        note.sure(loose, move |_| {
            order.lock().unwrap().push(name);
            Ok(())
        });
        note.held()
    }

    #[test]
    fn steps_go_back_newest_first() {
        let order = Arc::new(Mutex::new(Vec::new()));
        let notes = [steps(&order, "a", false), steps(&order, "b", false)];
        let undone = take_back(&notes, &mut ()).unwrap();
        assert!(undone.left.is_empty() && undone.asking.is_empty());
        assert_eq!(*order.lock().unwrap(), ["b", "a"]);
    }

    #[test]
    fn an_unsure_step_holds_back_the_rest() {
        let order = Arc::new(Mutex::new(Vec::new()));
        let notes = [steps(&order, "a", false), Note::new("Clicking Save", 1, "click").held(), steps(&order, "b", true)];
        let undone = take_back(&notes, &mut ()).unwrap();
        assert_eq!(undone.left.len(), 2);
        assert_eq!(*order.lock().unwrap(), ["b"]);
    }

    #[test]
    fn joined_requests_become_one_entry() {
        let mut history: History<()> = History::new(None);
        let first = history.record("open notes", &[Note::new("Opening Notes", 1, "click").held()], "", "done", "");
        history.record("and write hi", &[Note::new("Typing hi", 1, "type").held()], "Done", "done", &first);
        assert_eq!(history.items.len(), 1);
        assert_eq!(history.told(), "You asked: open notes and write hi\nOpened Notes. Typed hi");
        let id = history.latest(60).unwrap()["id"].as_str().unwrap().to_string();
        assert!(history.can_undo(history.find(&id).unwrap()));
        history.undone(&id);
        assert!(history.latest(0).is_none());
    }
}
