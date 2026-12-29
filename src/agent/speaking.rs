use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::{Agent, held};
use crate::brain::Job;
use crate::closely::dictated;
use crate::commands;
use crate::pc::Stop;
use crate::rx;
use crate::sound::{self, Desktop};
use crate::speak::{self, Mouth, whole_sentences};
use crate::tables::commands::{DICTATE, DICTATED, SCRATCH};
use crate::tell::Tell;

const JUST_SAID: Duration = Duration::from_secs(15);
const TALKING_WITH: Duration = Duration::from_secs(180);
const GAP: Duration = Duration::from_millis(500);
const AUDIBLE: f32 = 0.008;

#[derive(Default)]
pub struct Company {
    pub shared: bool,
    ended: Option<Arc<Stop>>,
    lines: VecDeque<(Instant, String)>,
    loud_at: Option<Instant>,
}

impl Company {
    pub fn said(&mut self, text: &str) {
        self.lines.push_back((Instant::now(), text.into()));
        if self.lines.len() > 4 {
            self.lines.pop_front();
        }
    }

    pub fn last(&self) -> Option<&(Instant, String)> {
        self.lines.back()
    }

    pub fn here(&self) -> bool {
        self.last().is_some_and(|(at, _)| at.elapsed() < TALKING_WITH)
    }
}

impl Agent {
    pub(super) fn mouth(&self) -> Option<Arc<Mouth>> {
        held(&self.mouth).clone()
    }

    pub(super) fn talk_back(&self) {
        if !self.on("speak") {
            if let Some(mouth) = held(&self.mouth).take() {
                mouth.hush();
            }
            return;
        }
        let name = self.settings().word("speaker").to_string();
        let known = std::mem::replace(&mut *held(&self.speaker), name.clone()) == name;
        match self.mouth() {
            Some(mouth) if !known => {
                mouth.voice(&name);
                mouth.say(&format!("Hi, I'm {name}. I'll read my answers to you."));
            }
            Some(_) => {}
            None => self.aside(move |agent| {
                let Ok(_one) = agent.opening.try_lock() else { return };
                if agent.mouth().is_some() {
                    return;
                }
                match agent.open_mouth() {
                    Ok(mouth) => {
                        mouth.voice(&held(&agent.speaker).clone());
                        *held(&agent.mouth) = Some(Arc::new(mouth));
                    }
                    Err(error) => {
                        eprintln!("The speaking voice did not start: {error}");
                        agent.notice(format!("I can't read answers aloud yet. {error}"));
                    }
                }
            }),
        }
    }

    fn open_mouth(&self) -> crate::fault::Res<Mouth> {
        if !crate::fetch::missing(&speak::folder(), &speak::MODEL).is_empty() {
            self.notice("Getting my speaking voice, about 66 MB");
            crate::fetch::fetch(&speak::folder(), &speak::MODEL, &|_| {})?;
        }
        let me = self.me.clone();
        Mouth::open(Box::new(move || me.upgrade().is_none_or(|agent| agent.is_gap())))
    }

    fn is_gap(&self) -> bool {
        held(&self.company).loud_at.is_none_or(|at| at.elapsed() > GAP)
    }

    pub(super) fn speak(&self, text: &str) {
        if let Some(mouth) = self.mouth() {
            mouth.say(text);
        }
    }

    pub(super) fn read_out(&self, text: String) {
        self.aside(move |agent| {
            let mouth = agent.mouth().map_or_else(|| {
                let _one = held(&agent.opening);
                if agent.mouth().is_none() {
                    let mouth = agent.open_mouth()?;
                    mouth.voice(agent.settings().word("speaker"));
                    *held(&agent.mouth) = Some(Arc::new(mouth));
                }
                agent.mouth().ok_or(crate::fault::Fault::Stopped)
            }, Ok);
            match mouth {
                Ok(mouth) => mouth.read(&text),
                Err(error) => agent.notice(format!("I can't read aloud yet. {error}")),
            }
        });
    }

    pub(super) fn is_dictating(&self) -> bool {
        held(&self.dictating).is_some()
    }

    pub(super) fn dictation(&self, text: &str, said: &str) -> bool {
        if !self.is_dictating() {
            let starts = DICTATE.is(said) && !self.is_busy();
            if starts {
                *held(&self.dictating) = Some(Vec::new());
                self.notice("Typing what you say. Say \"stop dictating\" when you're done");
            }
            return starts;
        }
        if DICTATED.is(said) || commands::STOP.contains(&said) {
            *held(&self.dictating) = None;
            self.notice("Stopped dictating");
            return true;
        }
        if commands::called(text).is_some() || commands::SEND.is(said) || commands::LISTEN_OFF.contains(&said) {
            return false;
        }
        let steps = if SCRATCH.is(said) {
            let Some(many) = held(&self.dictating).as_mut().and_then(Vec::pop) else { return true };
            vec!["key backspace".to_string(); many]
        } else {
            let line = dictated(text);
            let line = if line.ends_with('\n') { line } else { line + " " };
            if let Some(sizes) = held(&self.dictating).as_mut() {
                sizes.push(line.chars().count());
            }
            vec![format!("type {line}")]
        };
        let me = self.arc();
        self.hands.submit(move |brain| {
            let trouble = brain.dictate(&steps);
            if !trouble.is_empty() {
                me.notice(trouble);
            }
        });
        true
    }

    pub(super) fn hush(&self) {
        if let Some(mouth) = self.mouth() {
            mouth.hush();
        }
    }

    fn may_speak(&self, job: &Job) -> bool {
        job.voiced && self.on("speak") && !job.quiet.load(Ordering::Relaxed) && !job.replaced.load(Ordering::Relaxed) && !self.shared.stop.is_set()
    }

    pub(super) fn speak_early(&self, written: &str) {
        let Some(job) = self.job().filter(|job| self.may_speak(job)) else { return };
        let ready = whole_sentences(written);
        let mut spoken = held(&job.spoken);
        if let Some(more) = ready.strip_prefix(spoken.as_str()).filter(|more| !more.trim().is_empty()) {
            self.speak(more);
            *spoken = ready.into();
        }
    }

    pub(super) fn speak_reply(&self, job: &Job, reply: &str, thought: bool) {
        if !self.may_speak(job) || matches!(reply, "" | "Done." | "Stopped.") {
            return;
        }
        let asked = rx!(r"\b(?:what|who|whose|when|where|why|how|which|tell me|do i|did i|am i|is there|are there|can you see|explain|summari[sz]e|read)\b").found(&commands::plain(&job.text)) || job.text.trim_end().ends_with('?');
        if thought || asked || reply.starts_with("That didn't work") {
            let spoken = held(&job.spoken).clone();
            self.speak(reply.strip_prefix(spoken.as_str()).unwrap_or(reply));
        }
    }

    pub(super) fn speak_question(&self, question: &str, options: &[String]) {
        if !self.job().is_some_and(|job| job.voiced) {
            return;
        }
        let choices = match options {
            [one, other] if one != "Yes" => format!(" {one}, or {other}?"),
            [first @ .., last] if (2..5).contains(&first.len()) => format!(" {}, or {last}?", first.join(", ")),
            _ => String::new(),
        };
        self.speak(&format!("{question}{choices}"));
    }

    pub(super) fn is_own_voice(&self, text: &str) -> bool {
        let span = self.voice().and_then(|voice| *held(&voice.span));
        self.mouth().zip(span).is_some_and(|(mouth, (start, end))| mouth.is_own(text, start, end))
    }

    pub(super) fn talked_over(&self, text: &str) -> bool {
        let Some(mouth) = self.mouth().filter(|mouth| mouth.speaking()) else { return false };
        let now = Instant::now();
        let plain = commands::plain(text);
        if plain.is_empty() || mouth.is_own(text, now, now) {
            return true;
        }
        if !commands::NOISE.contains(&plain.as_str()) {
            mouth.hush();
        }
        false
    }

    pub(super) fn only_quiet(&self, text: &str) -> bool {
        let Some((mouth, (start, end))) = self.mouth().zip(self.voice().and_then(|voice| *held(&voice.span))) else { return false };
        let said = commands::plain(commands::called(text).filter(|rest| !rest.is_empty()).as_deref().unwrap_or(text));
        let quiet = commands::STOP.contains(&said.as_str()) || rx!(r"(?:ok(?:ay)? |alright |thanks |please )*(?:stop|quiet|be quiet|shut up|hush|shush|enough|that's enough|stop talking|stop reading|got it|i got it|that's good|you can stop)(?: now| please| thanks| talking)*").is(&said);
        quiet && !self.is_busy() && mouth.spoke_during(start.checked_sub(Duration::from_secs(1)).unwrap_or(start), end)
    }

    pub(super) fn in_company(&self) -> bool {
        self.call().is_some() || {
            let company = held(&self.company);
            company.shared && company.here()
        }
    }

    pub(super) fn just_said(&self) -> Option<(Instant, String)> {
        held(&self.company).last().filter(|(at, _)| at.elapsed() < JUST_SAID).cloned()
    }

    pub(super) fn friend_said(&self, text: &str) -> bool {
        let now = Instant::now();
        let from = now.checked_sub(Duration::from_secs(25)).unwrap_or(now);
        if self.mouth().is_some_and(|mouth| mouth.is_own(text, from, now)) {
            return false;
        }
        held(&self.company).said(text);
        true
    }

    pub(super) fn friend_level(&self, level: f32) {
        if level > AUDIBLE && !self.mouth().is_some_and(|mouth| mouth.speaking()) {
            held(&self.company).loud_at = Some(Instant::now());
        }
    }

    pub(super) fn keep_company(&self) {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            self.notice_company();
        }
    }

    pub(super) fn notice_company(&self) {
        let shared = self.eyes.os.microphone_shared();
        let wanted = shared && self.is_hearing() && self.on("only_mine") && self.call().is_none();
        let mut company = held(&self.company);
        company.shared = shared;
        if wanted && company.ended.is_none() {
            let ended = Arc::new(Stop::new());
            company.ended = Some(ended.clone());
            drop(company);
            self.aside(move |agent| {
                agent.follow_desktop(&ended, None, &|text| {
                    agent.friend_said(&text);
                }, &|_| {});
            });
        } else if !wanted && let Some(ended) = company.ended.take() {
            ended.set();
            company.lines.clear();
            company.loud_at = None;
        }
    }

    pub(super) fn follow_desktop(&self, ended: &Arc<Stop>, opened: Option<&dyn Fn(&Arc<Desktop>)>, said: &dyn Fn(String), level: &dyn Fn(f32)) -> bool {
        let Some(voice) = self.voice() else { return true };
        let mut failed = 0;
        while !ended.is_set() && failed < 4 {
            let worked = Desktop::open().and_then(|heard| {
                if ended.is_set() {
                    return Ok(());
                }
                if let Some(opened) = opened {
                    opened(&heard.desktop);
                }
                let moved = Arc::new(AtomicBool::new(false));
                let (over, gone, desktop, using) = (ended.clone(), moved.clone(), heard.desktop.clone(), heard.speaker.clone());
                std::thread::spawn(move || {
                    while !gone.load(Ordering::Relaxed) && !over.wait(1.0) {
                        if !desktop.working() || sound::speaker() != using {
                            gone.store(true, Ordering::Relaxed);
                        }
                    }
                });
                let followed = voice.follow(&heard.desktop, opened.is_some(), &|| ended.is_set() || moved.load(Ordering::Relaxed), said, &|loud| {
                    self.friend_level(loud);
                    level(loud);
                });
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
        failed == 0
    }

    pub(super) fn say_again(&self, text: &str) -> bool {
        let last = held(&self.now).last_reply.clone();
        let again = rx!(r"(?:can you |could you |please )*(?:say (?:that|it) again|repeat (?:that|it|yourself)|what did you say|read (?:that|it) (?:out|aloud|to me|again|out loud))(?: please| again)*").is(&commands::plain(text));
        if !again || last.is_empty() || self.mouth().is_none() {
            return false;
        }
        self.speak(&last);
        self.show(Tell::Say(last));
        true
    }
}
