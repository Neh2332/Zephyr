use std::time::Duration;

use super::{Agent, held};
use crate::alerts::{self, Watch};
use crate::commands;
use crate::fault::Res;
use crate::later::Later;
use crate::pc::clock;
use crate::safe;
use crate::store::{self, TALK_KEYS};
use crate::tables::app::ESC;
use crate::tables::updates::{BETWEEN, FIRST_CHECK};
use crate::tell::Tell;
use crate::updates;
use crate::voice::{self, Ears, Voice};

struct AgentEars(std::sync::Weak<Agent>);

impl AgentEars {
    fn with<T: Default>(&self, work: impl FnOnce(&Agent) -> T) -> T {
        self.0.upgrade().map(|agent| work(&agent)).unwrap_or_default()
    }
}

impl Ears for AgentEars {
    fn level(&self, level: f32) {
        self.with(|agent| agent.show(Tell::Level(level)));
    }
    fn talking(&self, on: bool) {
        self.with(|agent| agent.on_talking(on));
    }
    fn partly(&self, text: String) {
        self.with(|agent| agent.on_partly(&text));
    }
    fn follows(&self) -> bool {
        self.with(|agent| agent.can_start() || agent.mouth().is_some_and(|mouth| mouth.speaking()))
    }
    fn urgent(&self, text: &str) -> bool {
        self.with(|agent| agent.urgent(text))
    }
    fn simple(&self, text: &str) -> bool {
        self.with(|agent| agent.is_simple(text))
    }
}

impl Agent {
    pub fn start(&self) {
        if updates::installed() {
            self.aside(|agent| {
                std::thread::sleep(Duration::from_secs(FIRST_CHECK as u64));
                loop {
                    agent.check_updates(true);
                    std::thread::sleep(Duration::from_secs(BETWEEN as u64));
                }
            });
        }
        self.aside(|agent| agent.watch_keys());
        self.aside(|agent| agent.watch_taps());
        self.aside(|agent| agent.prepare());
        self.aside(|agent| agent.keep_time());
        self.aside(|agent| agent.keep_company());
        self.aside(|_| {
            safe::trim_log();
            if store::DATA.exists() && !crate::os::lock_folder(&store::DATA) {
                eprintln!("The data folder couldn't be locked to this account");
            }
        });
    }

    pub(super) fn sharpen(&self) {
        let _one = held(&self.sharpening);
        let Some(voice) = self.voice() else { return };
        let wanted = self.hears_closely();
        if let Err(error) = self.better_words(&voice, wanted) {
            eprintln!("The better speech model did not load: {error}");
        }
    }

    fn better_words(&self, voice: &Voice, wanted: bool) -> Res<()> {
        if wanted && !crate::fetch::missing(&voice::models(), &voice::SHARP).is_empty() {
            crate::fetch::fetch(&voice::models(), &voice::SHARP, &|share| self.show(Tell::Fetching(share)))?;
            self.show(Tell::Fetching(1.0));
        }
        if !voice.sharpen(wanted) && wanted {
            self.notice("Your graphics card is busy, so I'm using light understanding for now");
        }
        Ok(())
    }

    fn open_voice(&self) -> Res<Voice> {
        let folder = voice::models();
        if !crate::fetch::missing(&folder, &voice::FIRST).is_empty() {
            self.show(Tell::Starting("Downloading speech".into()));
            crate::fetch::fetch(&folder, &voice::FIRST, &|share| self.show(Tell::Starting(format!("Downloading speech, {:.0}%", share * 100.0))))?;
        }
        Voice::new(std::sync::Arc::new(AgentEars(self.me.clone())))
    }

    pub(super) fn take_voice(&self, voice: Voice) {
        *self.voice.write().unwrap_or_else(|held| held.into_inner()) = Some(voice.into());
        self.apply(self.settings());
    }

    fn prepare(&self) {
        let (send, opened) = std::sync::mpsc::channel();
        self.hands.submit(move |brain| {
            let _ = send.send(brain.opener());
        });
        let teller = self.tell.clone();
        let connecting: Later<Option<String>> = crate::later::Worker::new("connecting").give(move || {
            if crate::claude::find().is_none()
                && let Err(error) = crate::parts::get("claude", &|share| teller(Tell::Starting(format!("Downloading Claude, {:.0}%", share * 100.0)))) {
                    return Some(error.to_string());
                }
            let Ok(open) = opened.recv() else { return Some("Zephyr didn't start".into()) };
            open().err().map(|error| error.to_string())
        });
        let me = self.arc();
        let apps = std::thread::spawn(move || {
            let apps = me.eyes.os.apps();
            *held(&me.shared.apps) = apps;
            *held(&me.names) = commands::names_to_hear(&me.apps()).into_iter().filter(|name| !name.starts_with("Open ")).collect();
        });
        let os = self.eyes.os.clone();
        std::thread::spawn(move || os.read_words(&crate::frame::Frame::filled(64, 64, [255; 3])));
        let opened = self.open_voice();
        let _ = apps.join();
        match opened {
            Ok(voice) => self.take_voice(voice),
            Err(error) => {
                eprintln!("Speech did not start: {error}");
                self.notice(format!("Talking isn't available, but you can type. {error}"));
            }
        }
        match Some(connecting.get()) {
            Some(None) => {
                self.hands.submit(|brain| {
                    if let Err(error) = brain.connect() {
                        eprintln!("Claude did not connect: {error}");
                    }
                });
                self.show(Tell::Ready);
            }
            trouble => {
                let why = trouble.flatten().unwrap_or_else(|| "Couldn't reach Claude. Check your internet".into());
                eprintln!("Claude did not connect: {why}");
                self.show(Tell::Account(why, false));
                self.show(Tell::SignIn);
            }
        }
    }

    pub(super) fn add_watch(&self, watch: Watch) {
        let mut watches = held(&self.watches);
        watches.retain(|one| (one.hwnd, &one.kind, &one.target) != (watch.hwnd, &watch.kind, &watch.target));
        let extra = watches.len().saturating_sub(9);
        watches.drain(..extra);
        watches.push(watch);
        drop(watches);
        self.show(Tell::Kept);
    }

    pub fn stop_watch(&self, id: &str) {
        held(&self.watches).retain(|one| one.id != id);
        self.show(Tell::Kept);
    }

    fn check_watches(&self) {
        let mut seen: std::collections::HashMap<isize, Option<Vec<String>>> = Default::default();
        for mut watch in held(&self.watches).clone() {
            let names = seen.entry(watch.hwnd).or_insert_with(|| self.eyes.os.names(watch.hwnd as u64, false)).clone();
            let words = watch.check(names, clock());
            let (id, action, whole) = (watch.id.clone(), watch.action.clone(), words == watch.text);
            if let Some(kept) = held(&self.watches).iter_mut().find(|one| one.id == id) {
                *kept = watch;
            }
            if !words.is_empty() {
                self.stop_watch(&id);
                self.fire(if whole { &action } else { "tell" }, &words, false);
            }
        }
    }

    pub(super) fn ring(&self) {
        let now = alerts::now();
        for (alert, late) in self.alerts.due(now) {
            let text = if late && alert.kind != "do" { format!("{} (was {})", alert.text, alerts::spell(alert.at, now)) } else { alert.text };
            self.fire(&alert.kind, &text, true);
        }
    }

    fn keep_time(&self) {
        let (mut looked, mut noticed) = (clock(), clock());
        loop {
            self.ring();
            if clock() - looked > 1.5 && !held(&self.watches).is_empty() {
                self.check_watches();
                looked = clock();
            }
            let gone = clock() - noticed;
            if gone > 10.0 {
                noticed = clock();
                if held(&self.mem).on && !self.is_busy()
                    && let Some((app, screen)) = self.eyes.in_front() {
                        held(&self.mem).saw(&app, &screen, gone.min(20.0) / 60.0);
                    }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    pub(super) fn fire(&self, kind: &str, text: &str, alarm: bool) {
        if kind == "tell" {
            self.speak(text);
            self.show(if alarm { Tell::Alarm(text.into()) } else { Tell::News(text.into()) });
            return;
        }
        self.show(Tell::News(format!("Doing it now: {text}")));
        let _turn = self.turn.lock();
        if self.is_busy() {
            held(&self.now).waiting.push_back(text.into());
        } else {
            self.begin(text, Default::default());
        }
    }

    fn watch_taps(&self) {
        loop {
            let settings = self.settings();
            let talk = match settings.word("talk_key") {
                "Right Alt" => "Alt_R",
                "Right Ctrl" => "Control_R",
                plain => plain,
            };
            let summon = settings.word("shortcut").split('+').map(|part| if part == "Space" { "space".into() } else { format!("<{}>", part.replace("Ctrl", "Control")) }).collect::<String>();
            match self.eyes.os.tapped(&[talk, &summon]) {
                None => return,
                Some(tap) if tap.is_empty() => {}
                Some(tap) if tap == summon => self.show(Tell::Summon),
                Some(_) => self.talk(),
            }
        }
    }

    fn watch_keys(&self) {
        let os = self.eyes.os.clone();
        let mut was = [true; 2];
        loop {
            let settings = self.settings();
            let talk = TALK_KEYS.iter().find(|one| one.0 == settings.word("talk_key")).map_or(TALK_KEYS[0].1, |one| one.1);
            if self.is_busy() {
                self.shared.notice_user(os.typing());
            }
            for (was, key) in was.iter_mut().zip([talk, ESC]) {
                let now = os.held(key as u16);
                if now && !*was {
                    if key == ESC { self.escape() } else { self.talk() }
                }
                *was = now;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
    }

    pub(super) fn escape(&self) {
        let now = clock();
        if now - self.shared.own_esc() < 0.3 || self.eyes.os.pid(self.eyes.os.front()) == std::process::id() {
            return;
        }
        let last = std::mem::replace(&mut held(&self.now).last_esc, now);
        if now - last < 1.0 {
            self.halt("Stopping");
        }
    }

    pub fn check_updates(&self, quietly: bool) {
        let Ok(_one) = self.updating.try_lock() else { return };
        if !quietly {
            self.show(Tell::Update("Checking".into()));
        }
        match updates::waiting() {
            Ok(found) => {
                let known = std::mem::replace(&mut *held(&self.newer), found).is_some();
                self.show(Tell::Update(String::new()));
                if self.newer() && !known && quietly {
                    self.notice("A new version of Zephyr is ready. Say \"update yourself\", or press Update in settings");
                }
            }
            Err(error) => {
                eprintln!("Checking for updates failed: {error}");
                if !quietly {
                    self.show(Tell::Update(format!("Couldn't check. {error}")));
                }
            }
        }
    }

    pub fn update(&self) {
        self.aside(|agent| if agent.newer() { agent.get_update(false) } else { agent.check_updates(false) });
    }

    pub fn ask_update(&self) {
        self.aside(|agent| agent.get_update(true));
    }

    fn get_update(&self, asked: bool) {
        if !updates::installed() {
            self.notice("Only the installed app can update itself");
            return;
        }
        if asked {
            self.check_updates(false);
        }
        let Some(release) = held(&self.newer).clone() else {
            self.notice("You already have the newest version");
            return;
        };
        if self.call().is_some() {
            self.notice("I'll wait until you're done here. Try again after it");
            return;
        }
        let Ok(_one) = self.updating.try_lock() else { return };
        self.show(Tell::Update("Updating".into()));
        self.notice("Updating. Zephyr restarts by itself when it's done");
        match updates::install(&release) {
            Ok(()) => self.show(Tell::Quit),
            Err(error) => {
                eprintln!("The update failed: {error}");
                self.show(Tell::Update(format!("Didn't update. {error}")));
                self.notice(format!("The update didn't work, so nothing changed. {error}"));
            }
        }
    }
}
