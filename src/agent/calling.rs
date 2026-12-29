use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::{Agent, Start, held};
use crate::brain::Link;
use crate::calls::{Call, same_words};
use crate::commands;
use crate::later::{Later, Worker};
use crate::mastermind::{self, Door, Partner, Session};
use crate::pc::Stop;
use crate::sound::{self, Desktop};
use crate::tables::mastermind::HEADS;
use crate::tell::Tell;

const QUIET: usize = 40;

struct Mind {
    session: Arc<Session>,
    door: Door,
    over: Later<bool>,
}

#[derive(Default)]
pub struct Calling {
    call: Option<Arc<Call>>,
    mind: Option<Mind>,
    desktop: Option<Arc<Desktop>>,
    ended: Option<Arc<Stop>>,
    called_at: Option<Instant>,
    pub(super) opened_mic: bool,
}

#[cfg(test)]
impl Calling {
    pub fn on(call: Arc<Call>) -> Self {
        Self { call: Some(call), ended: Some(Arc::default()), ..Default::default() }
    }
}

fn notes(said: impl Into<String>, path: Option<&Path>, about: &'static str) -> Tell {
    Tell::Notes { said: said.into(), path: path.map(Path::to_path_buf), about }
}

impl Agent {
    pub fn call(&self) -> Option<Arc<Call>> {
        held(&self.calling).call.clone()
    }

    pub fn minding(&self) -> bool {
        held(&self.calling).mind.is_some()
    }

    pub fn toggle_call(&self) {
        self.set_call(self.call().is_none(), "call");
    }

    pub fn toggle_mind(&self) {
        self.set_call(!self.minding(), "mastermind");
    }

    pub fn set_call(&self, on: bool, kind: &str) {
        let (going, minding) = (self.call().is_some(), self.minding());
        let same = minding == (kind == "mastermind");
        if on && going {
            let running = if minding { "Masterminding" } else { "Call mode" };
            self.notice(if same { format!("{running} is already on") } else { format!("{running} is on. End it first") });
        } else if !on && going && !same {
            self.notice(if minding { "Call mode isn't on" } else { "Masterminding isn't on" });
        } else if on && self.voice().is_none() {
            self.notice("Speech is still getting ready. Try again in a moment");
        } else if on {
            if let Err(error) = self.start_call(kind) {
                self.notice(format!("The notes couldn't be started. {error}"));
            }
        } else if going {
            self.end_call();
        }
    }

    fn start_call(&self, kind: &str) -> crate::fault::Res<()> {
        let (call, mind) = if kind == "mastermind" {
            let session = Arc::new(Session::new()?);
            let me = self.arc();
            let (partner, door) = Partner::new(session.clone(), Arc::new(self.link.clone()), self.taste.clone(), self.tell.clone(), move |text| me.run_for_partner(&text));
            let over = Worker::new("partner").give(move || partner.attend().map_err(|error| eprintln!("The masterminding session did not end cleanly: {error}")).is_ok());
            (session.call.clone(), Some(Mind { session, door, over }))
        } else {
            (Arc::new(Call::new()?), None)
        };
        let ended = Arc::new(Stop::new());
        let hearing = self.is_hearing();
        *held(&self.calling) = Calling { call: Some(call.clone()), mind, desktop: None, ended: Some(ended.clone()), called_at: None, opened_mic: !hearing };
        let followed = call.clone();
        self.aside(move |agent| agent.follow_call(&followed, &ended));
        if !hearing {
            self.open_mic(Self::hear);
        }
        self.show(Tell::Call(Some(call)));
        Ok(())
    }

    fn follow_call(&self, call: &Call, ended: &Arc<Stop>) {
        let Some(voice) = self.voice() else { return };
        let mut failed = 0;
        while !ended.is_set() && failed < 4 {
            let worked = Desktop::open().and_then(|heard| {
                if ended.is_set() {
                    return Ok(());
                }
                held(&self.calling).desktop = Some(heard.desktop.clone());
                let moved = Arc::new(AtomicBool::new(false));
                let (over, gone, desktop, using) = (ended.clone(), moved.clone(), heard.desktop.clone(), heard.speaker.clone());
                std::thread::spawn(move || {
                    while !gone.load(Ordering::Relaxed) && !over.wait(1.0) {
                        if !desktop.working() || sound::speaker() != using {
                            gone.store(true, Ordering::Relaxed);
                        }
                    }
                });
                let followed = voice.follow(&heard.desktop, &|| ended.is_set() || moved.load(Ordering::Relaxed), &|text| call.add("Them", &text), &|level| self.show(Tell::Them(level)));
                moved.store(true, Ordering::Relaxed);
                followed
            });
            match worked {
                Ok(()) => failed = 0,
                Err(error) => {
                    eprintln!("Desktop audio failed: {error}");
                    failed += 1;
                    ended.wait(1.0);
                }
            }
        }
        if failed > 0 {
            self.notice("I can't hear your desktop audio, so the notes will only have your side");
        }
    }

    pub(super) fn end_call(&self) {
        let calling = std::mem::take(&mut *held(&self.calling));
        let Some(call) = calling.call else { return };
        if let Some(ended) = calling.ended {
            ended.set();
        }
        self.show(Tell::Call(None));
        if calling.opened_mic && self.is_hearing() {
            self.off.set();
        }
        self.aside(move |agent| match calling.mind {
            Some(mind) => agent.wrap_up(mind),
            None => agent.write_notes(&call, &agent.link),
        });
    }

    fn wrap_up(&self, mind: Mind) {
        let about = "Masterminding";
        std::thread::sleep(Duration::from_secs(1));
        let call = &mind.session.call;
        let nothing = call.transcript().chars().count() < QUIET;
        if !nothing {
            self.show(notes("Writing down where you landed", None, about));
        }
        mind.door.close();
        let ended = mind.over.within(Duration::from_secs(130)).unwrap_or(false);
        if nothing {
            call.discard();
            self.show(notes("Nothing was said, so there are no notes", None, about));
            return;
        }
        let words = if ended {
            let board = mind.session.board();
            let count = |kind: &str| board.items.iter().filter(|item| item.kind == kind).count();
            debug_assert!(HEADS.iter().any(|one| one.0 == "decided"));
            format!("{} decided, {} still open", count("decided"), count("open"))
        } else {
            let _ = mind.session.save();
            "I saved what was said, but couldn't finish the notes".into()
        };
        self.hands.submit(|brain| brain.untold.push("finished a masterminding session, which the user reads on the Masterminding page".into()));
        self.show(notes(words, Some(&call.path), about));
    }

    pub(super) fn write_notes(&self, call: &Call, link: &Link) {
        std::thread::sleep(Duration::from_secs(1));
        let (transcript, about) = (call.transcript(), "Call notes");
        if transcript.chars().count() < QUIET {
            call.discard();
            self.show(notes("Call mode is off. Nothing was said, so there are no notes", None, about));
            return;
        }
        self.show(notes("Writing the call notes", None, about));
        match link.summarize(&transcript).and_then(|written| call.finish(&written)) {
            Ok(()) => {
                self.hands.submit(|brain| brain.untold.push("took notes on a call, which the user reads on the Calls page".into()));
                self.show(notes("Your call notes are ready", Some(&call.path), about));
            }
            Err(error) => {
                eprintln!("The call notes failed: {error}");
                let _ = call.finish("The summary could not be written.");
                self.show(notes(format!("I saved the transcript, but couldn't write the summary. {error}"), Some(&call.path), about));
            }
        }
    }

    pub fn brief(&self, path: Option<PathBuf>) {
        let current = self.call().filter(|_| self.minding()).map(|call| call.path.clone());
        let Some(path) = path.or(current).or_else(|| mastermind::recent(1).into_iter().next()) else {
            self.notice("There's no masterminding session yet");
            return;
        };
        if held(&self.briefing).insert(path.clone()) {
            self.aside(move |agent| {
                agent.get_brief(&path);
                held(&agent.briefing).remove(&path);
            });
        }
    }

    fn get_brief(&self, path: &Path) {
        let show = |state: String, text: String| self.show(Tell::Brief(path.into(), state, text));
        let kept = mastermind::brief_of(path);
        if !kept.is_empty() {
            show("Copied".into(), kept);
            return;
        }
        show("Writing".into(), String::new());
        match mastermind::write_brief(path, &self.link, &self.taste) {
            Ok(text) => show("Copied".into(), text),
            Err(error) => {
                eprintln!("The brief failed: {error}");
                show(format!("That didn't work. {error}"), String::new());
            }
        }
    }

    fn run_for_partner(&self, text: &str) {
        let _turn = self.turn.lock();
        if self.is_busy() {
            held(&self.now).waiting.push_back(text.into());
            self.notice("I'll do that next");
        } else {
            self.begin(text, Start { voiced: true, ..Default::default() });
        }
    }

    pub(super) fn is_echo(&self, text: &str) -> bool {
        let Some(desktop) = held(&self.calling).desktop.clone() else { return false };
        let Some(voice) = self.voice() else { return false };
        let Some((start, end)) = *held(&voice.span) else { return false };
        let near = Duration::from_millis(800);
        let sound = desktop.between(start.checked_sub(near).unwrap_or(start), end + near);
        sound.is_some_and(|sound| same_words(text, &voice.words_in(sound, false)))
    }

    pub(super) fn meant_for_me(&self, text: &str) -> String {
        let Some(call) = self.call() else { return text.into() };
        if self.is_echo(text) {
            return String::new();
        }
        let (minding, mut asked) = (self.minding(), commands::called(text));
        if minding && commands::ends_session(asked.as_deref().filter(|rest| !rest.is_empty()).unwrap_or(text)) {
            self.set_call(false, "mastermind");
            return String::new();
        }
        if minding && asked.is_none() {
            asked = commands::TO_ZEPHYR.full(text).map(|found| found.name("words").into());
        }
        let waited = held(&self.calling).called_at.take().is_some_and(|at| at.elapsed().as_secs() < 8);
        if asked.is_none() && !waited {
            call.add("Me", text);
            return String::new();
        }
        if asked.as_deref() == Some("") {
            held(&self.calling).called_at = Some(Instant::now());
            self.notice("Go ahead");
        }
        let meant = asked.unwrap_or_else(|| text.into());
        if !meant.is_empty() && minding && self.to_partner(&meant) { String::new() } else { meant }
    }

    pub(super) fn to_partner(&self, text: &str) -> bool {
        let Some(door) = held(&self.calling).mind.as_ref().map(|mind| mind.door.clone()) else { return false };
        if self.questioned() || commands::stopping(text).is_some() || commands::LISTEN_OFF.contains(&commands::plain(text).as_str()) || self.is_command(text) {
            return false;
        }
        if let Some(call) = self.call() {
            call.add("Me", text);
        }
        door.ask(text.into());
        true
    }
}
