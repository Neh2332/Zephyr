use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::alerts;
use crate::brain::Brain;
use crate::commands;
use crate::history::{self, Held};
use crate::os::Window;
use crate::pc::{Eyes, Pc, Plan, Shared, Stop, clock};
use crate::py::trim;
use crate::shield::Place;

pub type Work = Box<dyn FnOnce(&mut Brain) + Send>;

#[derive(Clone)]
pub struct Hands(pub Sender<Work>);

impl Hands {
    pub fn submit(&self, work: impl FnOnce(&mut Brain) + Send + 'static) {
        let _ = self.0.send(Box::new(work));
    }
}

#[derive(Default)]
struct Watched {
    changes: Vec<String>,
    words: String,
    plan: Option<Plan>,
    clicked: String,
}

#[derive(Default)]
pub struct Preview {
    pub stopped: Stop,
    pub attempted: AtomicBool,
    held: Mutex<Watched>,
}

impl Preview {
    pub fn observe(&self, eyes: &Eyes) {
        let (deadline, mut previous) = (clock() + 60.0, String::new());
        while !self.stopped.is_set() && clock() < deadline {
            let state = eyes.observe();
            let words = {
                let mut held = self.held.lock().unwrap();
                if state.is_empty() {
                    held.changes.clear();
                } else if held.changes.last() != Some(&state) {
                    held.changes.push(state);
                    let extra = held.changes.len().saturating_sub(3);
                    held.changes.drain(..extra);
                }
                held.words.clone()
            };
            if !words.is_empty() && words != previous && !self.stopped.is_set() {
                let plan = eyes.predict(&words);
                self.held.lock().unwrap().plan = plan;
                previous = words;
            }
            self.stopped.wait(0.35);
        }
    }

    pub fn words(&self) -> String {
        self.held.lock().unwrap().words.clone()
    }

    pub fn hear(&self, words: String) {
        self.held.lock().unwrap().words = words;
    }

    pub fn clicked(&self) -> String {
        self.held.lock().unwrap().clicked.clone()
    }

    pub fn click(&self, target: &str) {
        self.held.lock().unwrap().clicked = target.into();
    }

    pub fn finish(&self, text: &str) -> (Vec<String>, Option<Plan>) {
        self.stopped.set();
        let held = self.held.lock().unwrap();
        let low = text.to_lowercase();
        (held.changes.clone(), held.plan.clone().filter(|plan| plan.words == trim(&low, " .") && clock() - plan.at <= 5.0))
    }
}

pub struct Part {
    pub said: String,
    pub steps: Vec<String>,
    worked: bool,
    ended: bool,
}

#[derive(Default)]
struct State {
    heard: Vec<String>,
    done: Vec<Part>,
    notes: Vec<Held<Pc>>,
    begun: bool,
    place: Option<Place>,
    front: Window,
}

pub struct Flow {
    hands: Hands,
    shared: Arc<Shared>,
    dropped: AtomicBool,
    state: Mutex<State>,
}

impl Flow {
    pub fn new(hands: Hands, shared: Arc<Shared>) -> Arc<Self> {
        Arc::new(Self { hands, shared, dropped: AtomicBool::new(false), state: Mutex::default() })
    }

    pub fn started(&self) -> bool {
        !self.state.lock().unwrap().done.is_empty()
    }

    pub fn notes(&self) -> Vec<Held<Pc>> {
        self.state.lock().unwrap().notes.clone()
    }

    pub fn place(&self) -> Option<Place> {
        self.state.lock().unwrap().place.clone()
    }

    pub fn hear(self: &Arc<Self>, text: &str) {
        let mut clauses = commands::clauses(text);
        clauses.pop();
        let mut state = self.state.lock().unwrap();
        let heard: Vec<String> = clauses.iter().map(|clause| commands::plain(clause)).collect();
        let before = std::mem::replace(&mut state.heard, heard.clone());
        for (at, said) in heard.into_iter().enumerate() {
            if let Some(done) = state.done.get(at) {
                if done.said != said {
                    return;
                }
                continue;
            }
            let steps = commands::early(&said, &self.shared.app_names(), alerts::now());
            let Some(steps) = steps.filter(|_| before.get(at) == Some(&said)) else { return };
            state.done.push(Part { said, steps, worked: false, ended: false });
            let (flow, words) = (self.clone(), text.to_string());
            self.hands.submit(move |brain| flow.act(&mut brain.pc, at, &words));
        }
    }

    fn act(&self, pc: &mut Pc, at: usize, words: &str) {
        let (steps, begun) = {
            let mut state = self.state.lock().unwrap();
            if self.dropped.load(Ordering::Relaxed) || state.done[..at].iter().any(|part| !part.worked) {
                state.done[at].ended = true;
                return;
            }
            (state.done[at].steps.clone(), std::mem::replace(&mut state.begun, true))
        };
        if !begun {
            pc.shared.stop.clear();
            let _ = pc.begin(false, true);
            let window = pc.window();
            let place = pc.place(window, false);
            pc.shield.begin(words, place.clone());
            let mut state = self.state.lock().unwrap();
            (state.place, state.front) = (Some(place), window);
        }
        let worked = pc.quick(&steps, true).is_ok_and(|trouble| trouble.is_empty());
        let mut state = self.state.lock().unwrap();
        (state.done[at].worked, state.done[at].ended, state.notes) = (worked, true, pc.journal.clone());
    }

    pub fn agrees(&self, text: &str) -> bool {
        if commands::stopping(text).is_some() || commands::changed_mind(text) {
            return false;
        }
        let (apps, now, state) = (self.shared.app_names(), alerts::now(), self.state.lock().unwrap());
        let clauses: Vec<String> = commands::clauses(text).iter().map(|clause| commands::plain(clause)).collect();
        clauses.len() >= state.done.len() && clauses.iter().zip(&state.done).all(|(said, part)| *said == part.said || commands::early(said, &apps, now).as_ref() == Some(&part.steps))
    }

    pub fn worked(&self) -> Vec<(String, Vec<String>)> {
        self.state.lock().unwrap().done.iter().take_while(|part| part.worked).map(|part| (part.said.clone(), part.steps.clone())).collect()
    }

    pub fn drop(self: &Arc<Self>) {
        self.dropped.store(true, Ordering::Relaxed);
        if self.state.lock().unwrap().done.iter().any(|part| !part.ended) {
            self.shared.stop.set();
        }
        let flow = self.clone();
        self.hands.submit(move |brain| flow.take_back(&mut brain.pc));
    }

    fn take_back(&self, pc: &mut Pc) {
        pc.shared.stop.clear();
        let (begun, notes, front) = {
            let state = self.state.lock().unwrap();
            (state.begun, state.notes.clone(), state.front)
        };
        if !begun {
            return;
        }
        if let Err(error) = history::take_back(&notes, pc) {
            eprintln!("What was started early couldn't be taken back: {error}");
        }
        if front != 0 && pc.alive(front) && pc.front() != front {
            pc.os.raise(front);
        }
    }
}

pub fn wait_for(hands: &Hands, longest: Duration) -> bool {
    let (tell, told) = std::sync::mpsc::channel();
    hands.submit(move |_| {
        let _ = tell.send(());
    });
    told.recv_timeout(longest).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::tests::{Room, room};

    fn hear(room: &Room, flow: &Arc<Flow>, partials: &[&str]) {
        partials.iter().for_each(|text| flow.hear(text));
        assert!(wait_for(&room.hands, Duration::from_secs(20)));
    }

    #[test]
    fn the_first_part_runs_while_the_rest_is_said() {
        let room = room("notepad.exe", "Notes");
        let flow = Flow::new(room.hands.clone(), room.shared.clone());
        hear(&room, &flow, &["Open Note", "Open Notepad", "Open Notepad and then", "Open Notepad and then write"]);
        assert!(!flow.started());
        hear(&room, &flow, &["Open Notepad and then write a short"]);
        assert!(flow.agrees("Open Notepad and then write a short list of groceries."));
        assert_eq!(flow.worked(), [("open notepad".to_string(), vec!["open Notepad".to_string()])]);
    }

    #[test]
    fn nothing_risky_or_after_a_harder_part_starts_early() {
        let room = room("notepad.exe", "Notes");
        let flow = Flow::new(room.hands.clone(), room.shared.clone());
        for said in ["Send it and then open Calculator", "Close this window and open Notepad", "Write hello and then open Calculator and scroll down"] {
            hear(&room, &flow, &[said, said, said]);
        }
        assert!(!flow.started());
    }

    #[test]
    fn a_change_of_mind_is_not_carried_on() {
        let room = room("notepad.exe", "Notes");
        let flow = Flow::new(room.hands.clone(), room.shared.clone());
        hear(&room, &flow, &["Open Notepad and write", "Open Notepad and write"]);
        for last in ["Open Notepad and then, no wait, open Paint instead", "Open Notepad and write a list, never mind", "Open Word and then write a list"] {
            assert!(!flow.agrees(last), "{last}");
        }
        flow.drop();
        assert!(wait_for(&room.hands, Duration::from_secs(20)));
        assert!(!room.shared.stop.is_set());
    }
}
