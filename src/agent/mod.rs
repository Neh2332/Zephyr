use std::collections::{HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, Weak};
use std::time::{Duration, Instant};

use parking_lot::ReentrantMutex;

use crate::alerts::{Alerts, Watch};
use crate::brain::{Brain, Halter, Job, Link, Past};
use crate::commands;
use crate::fault::Res;
use crate::flow::{Flow, Hands, Preview, Work};
use crate::history::{History, Kind};
use crate::intent::{Ear, Skipped};
use crate::intent::Around;
use crate::later::{Later, Worker};
use crate::mem::Mem;
use crate::memory::Memory;
use crate::os::Machine;
use crate::pc::{Eyes, Note, Pc, Shared, Show, Speech, Stop, clock};
use crate::store::{self, Settings};
use crate::tables::app::{MIC_TROUBLE, SPEEDS};
use crate::tell::{Tell, Teller};
use crate::tone;
use crate::tongues;
use crate::speak::Mouth;
use crate::updates::Release;
use crate::voice::Voice;

mod calling;
mod life;
mod speaking;
#[cfg(test)]
pub(crate) mod tests;

pub use calling::Calling;

pub type Run = Arc<dyn Fn(&mut Brain, &str, &str, &Arc<Job>) -> Res<String> + Send + Sync>;

#[derive(Default)]
struct Question {
    reply: String,
    options: Vec<String>,
    about: String,
    at: f64,
}

#[derive(Default)]
struct Now {
    job: Option<Arc<Job>>,
    task: Option<Arc<Stop>>,
    waiting: VecDeque<String>,
    flow: Option<Arc<Flow>>,
    preview: Option<Arc<Preview>>,
    speech_start: Option<Speech>,
    last_reply: String,
    reading: String,
    last_esc: f64,
}

#[derive(Default)]
struct Start {
    spoken: bool,
    voiced: bool,
    direct: bool,
    other: String,
    earlier: Option<Arc<Job>>,
    undo: String,
    flow: Option<Arc<Flow>>,
}

pub struct Agent {
    me: Weak<Agent>,
    tell: Teller,
    run: Run,
    pub shared: Arc<Shared>,
    pub eyes: Eyes,
    pub hands: Hands,
    link: Link,
    halter: Halter,
    pub history: Past,
    pub ear: Mutex<Ear>,
    pub alerts: Arc<Alerts>,
    pub memory: Arc<Memory>,
    pub taste: Arc<Memory>,
    pub mem: Arc<Mutex<Mem>>,
    settings: RwLock<Settings>,
    voice: RwLock<Option<Arc<Voice>>>,
    names: Mutex<Vec<String>>,
    turn: ReentrantMutex<()>,
    now: Mutex<Now>,
    listening: AtomicBool,
    hearing: AtomicBool,
    asleep: AtomicBool,
    shut: AtomicBool,
    testing: AtomicBool,
    deciding: AtomicBool,
    off: Stop,
    ear_off: Stop,
    asking: Mutex<()>,
    question: AtomicBool,
    answered: Stop,
    asked: Mutex<Question>,
    observer: Worker,
    pub watches: Mutex<Vec<Watch>>,
    calling: Mutex<Calling>,
    company: Mutex<speaking::Company>,
    mouth: Mutex<Option<Arc<Mouth>>>,
    speaker: Mutex<String>,
    opening: Mutex<()>,
    named_at: Mutex<Option<Instant>>,
    dictating: Mutex<Option<Vec<usize>>>,
    briefing: Mutex<HashSet<PathBuf>>,
    sharpening: Mutex<()>,
    newer: Mutex<Option<Release>>,
    updating: Mutex<()>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|held| held.into_inner())
}

struct Done(Arc<Stop>);

impl Drop for Done {
    fn drop(&mut self) {
        self.0.set();
    }
}

fn start_hands(brain: impl FnOnce() -> Brain + Send + 'static, work: std::sync::mpsc::Receiver<Work>) {
    std::thread::Builder::new().name("hands".into()).stack_size(8 << 20).spawn(move || {
        let mut brain = brain();
        for one in work {
            if catch_unwind(AssertUnwindSafe(|| one(&mut brain))).is_err() {
                eprintln!("A task crashed");
            }
        }
    }).expect("a thread");
}

impl Agent {
    pub fn new(os: Machine, tell: Teller, settings: Settings) -> Arc<Self> {
        Self::with(os, tell, settings, Arc::new(|brain: &mut Brain, text: &str, other: &str, job: &Arc<Job>| brain.run(text, other, job)))
    }

    pub fn with(os: Machine, tell: Teller, settings: Settings, run: Run) -> Arc<Self> {
        let kept = |tell: &Teller| -> Box<dyn Fn() + Send + Sync> {
            let tell = tell.clone();
            Box::new(move || tell(Tell::Kept))
        };
        let agent = Arc::new_cyclic(|me: &Weak<Self>| {
            let quietly = {
                let me = me.clone();
                Arc::new(move |what: Tell| {
                    if let Some(agent) = me.upgrade() {
                        agent.pass_on(what);
                    }
                }) as Teller
            };
            let shared = Arc::new(Shared::default());
            let (alerts, memory, mem) = (Arc::new(Alerts::new(store::at("reminders.json"), kept(&tell))), Arc::new(Memory::new(store::at("memory.json"))), Arc::new(Mutex::new(Mem::new(store::at("zephyr-mem.json")))));
            let shower = {
                let quietly = quietly.clone();
                Arc::new(move |what: Show| quietly(Tell::Pc(what)))
            };
            let (asker, questioner, on_call, watcher, unwatcher, hearer) = (me.clone(), me.clone(), me.clone(), me.clone(), me.clone(), me.clone());
            let confirm = Arc::new(move |what: &str, detail: &str| asker.upgrade().is_some_and(|agent| agent.confirm(what, detail)));
            let mut pc = Pc::new(os, shared.clone(), shower, confirm);
            (pc.alerts, pc.memory, pc.mem) = (Some(alerts.clone()), Some(memory.clone()), Some(mem.clone()));
            pc.watch = Arc::new(move |watch| {
                if let Some(agent) = watcher.upgrade() {
                    agent.add_watch(watch);
                }
            });
            pc.unwatch = Arc::new(move |id| {
                if let Some(agent) = unwatcher.upgrade() {
                    agent.stop_watch(id);
                }
            });
            pc.kit.hear = Some(Arc::new(move |sound| Ok(hearer.upgrade().and_then(|agent| agent.voice()).map(|voice| voice.timed(sound)).unwrap_or_default())));
            let history: Past = Arc::new(Mutex::new(History::new(Some(store::at("history.json")))));
            let ask = Arc::new(move |question: &str, options: &[String]| questioner.upgrade().map(|agent| agent.ask(question, options, "")).unwrap_or_default());
            let eyes = pc.eyes();
            let mut brain = Brain::new(pc, quietly, ask, None, history.clone());
            brain.on_call = Arc::new(move || on_call.upgrade().and_then(|agent| agent.call()).map(|call| call.recent(1500)).unwrap_or_default());
            let (link, halter) = (brain.link.clone(), brain.halter.clone());
            let (send, work) = channel::<Work>();
            start_hands(move || brain, work);
            Self {
                me: me.clone(),
                taste: Arc::new(Memory::new(store::at("taste.json"))),
                tell,
                run,
                shared,
                eyes,
                hands: Hands(send),
                link,
                halter,
                history,
                ear: Mutex::new(Ear::new(store::at("heard.json"))),
                alerts,
                memory,
                mem,
                settings: RwLock::default(),
                voice: RwLock::new(None),
                names: Mutex::default(),
                turn: ReentrantMutex::new(()),
                now: Mutex::default(),
                listening: AtomicBool::new(false),
                hearing: AtomicBool::new(false),
                asleep: AtomicBool::new(false),
                shut: AtomicBool::new(false),
                testing: AtomicBool::new(false),
                deciding: AtomicBool::new(false),
                off: Stop::new(),
                ear_off: Stop::new(),
                asking: Mutex::default(),
                question: AtomicBool::new(false),
                answered: Stop::new(),
                asked: Mutex::default(),
                observer: Worker::new("observer"),
                watches: Mutex::default(),
                calling: Mutex::default(),
                company: Mutex::default(),
                mouth: Mutex::default(),
                speaker: Mutex::default(),
                opening: Mutex::default(),
                named_at: Mutex::default(),
                dictating: Mutex::default(),
                briefing: Mutex::default(),
                sharpening: Mutex::default(),
                newer: Mutex::default(),
                updating: Mutex::default(),
            }
        });
        agent.apply(settings);
        agent
    }

    fn arc(&self) -> Arc<Self> {
        self.me.upgrade().expect("the agent is alive")
    }

    fn aside(&self, work: impl FnOnce(Arc<Self>) + Send + 'static) {
        let me = self.arc();
        std::thread::spawn(move || work(me));
    }

    pub fn show(&self, what: Tell) {
        (self.tell)(what);
    }

    fn notice(&self, text: impl Into<String>) {
        self.show(Tell::Notice(text.into()));
    }

    fn pass_on(&self, what: Tell) {
        if matches!(&what, Tell::Pc(Show::Act(_) | Show::Shapes(_)))
            && let Some(job) = self.job() {
                self.wake(&job);
            }
        if let Tell::Written(text) = what {
            self.speak_early(&text);
            return;
        }
        if let Tell::Aloud(text) = what {
            self.read_out(text);
            return;
        }
        self.show(what);
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(|held| held.into_inner()).clone()
    }

    #[cfg(test)]
    pub fn settings_mut(&self, key: &str, value: serde_json::Value) {
        self.settings.write().unwrap().set(key, value);
    }

    fn on(&self, key: &str) -> bool {
        self.settings.read().unwrap_or_else(|held| held.into_inner()).on(key)
    }

    fn is(&self, key: &str, value: &str) -> bool {
        self.settings.read().unwrap_or_else(|held| held.into_inner()).word(key) == value
    }

    pub fn voice(&self) -> Option<Arc<Voice>> {
        self.voice.read().unwrap_or_else(|held| held.into_inner()).clone()
    }

    fn job(&self) -> Option<Arc<Job>> {
        held(&self.now).job.clone()
    }

    fn last_reply_asks(&self) -> bool {
        held(&self.now).last_reply.ends_with('?')
    }

    fn apps(&self) -> Vec<String> {
        self.shared.app_names()
    }

    pub fn is_hearing(&self) -> bool {
        self.hearing.load(Ordering::Relaxed)
    }

    pub fn is_testing(&self) -> bool {
        self.testing.load(Ordering::Relaxed)
    }

    fn asleep(&self) -> bool {
        self.asleep.load(Ordering::Relaxed)
    }

    fn questioned(&self) -> bool {
        self.question.load(Ordering::Relaxed)
    }

    fn deciding(&self) -> bool {
        self.deciding.load(Ordering::Relaxed)
    }

    pub fn set_reading(&self, text: String) {
        held(&self.now).reading = text;
    }

    pub fn apply(&self, settings: Settings) {
        *self.settings.write().unwrap_or_else(|held| held.into_inner()) = settings.clone();
        *held(&self.shared.tempo) = SPEEDS.iter().find(|one| one.0 == settings.word("speed")).map_or(1.0, |one| one.1);
        let careful = settings.on("careful");
        self.shared.careful.store(careful, Ordering::Relaxed);
        self.shared.free.store(!settings.on("ask_first"), Ordering::Relaxed);
        self.shared.direct_sends.store(settings.on("direct_sends"), Ordering::Relaxed);
        held(&self.link.mask).on = careful;
        *held(&self.link.way) = settings.word("claude").into();
        held(&self.mem).on = settings.on("learn");
        held(&self.ear).on = settings.on("only_mine");
        if careful || !settings.on("live_context") {
            self.drop_preview();
        }
        self.talk_back();
        tongues::speak(settings.word("language"));
        let held_settings = settings.clone();
        self.hands.submit(move |brain| {
            let settings = held_settings;
            brain.set_instructions(settings.word("instructions"));
            (brain.always_shot, brain.use_instant, brain.keep_log) = (settings.word("screenshots") == "Always", settings.on("instant"), settings.on("log"));
            brain.pc.kit.mail = settings.word("mail").into();
            if settings.on("careful") || !settings.on("learn") {
                brain.pc.last_contact = None;
            }
        });
        if let Some(voice) = self.voice() {
            {
                let mut manner = held(&voice.manner);
                let clean = !cfg!(test) && (settings.on("speak") || !cfg!(target_os = "macos"));
                if manner.microphone != settings.word("microphone") || manner.clean != clean {
                    voice.changed.store(true, Ordering::Relaxed);
                }
                manner.microphone = settings.word("microphone").into();
                manner.clean = clean;
                manner.tidy = settings.on("tidy_speech");
                manner.silence = store::SILENCE.iter().find(|one| one.0 == settings.word("silence")).map_or(0.8, |one| one.1);
                manner.language = tongues::code(settings.word("language")).into();
                manner.names = [store::own_words(settings.word("words")), held(&self.names).clone()].concat();
            }
            if voice.sharp() != self.hears_closely() && self.sharpening.try_lock().is_ok() {
                self.aside(|agent| agent.sharpen());
            }
        }
    }

    fn hears_closely(&self) -> bool {
        self.is("hearing", "Best") || !self.is("language", "English")
    }

    pub fn is_busy(&self) -> bool {
        held(&self.now).task.as_ref().is_some_and(|task| !task.is_set())
    }

    pub fn put_down(&self, on: bool) {
        self.asleep.store(on, Ordering::Relaxed);
        if !on {
            return;
        }
        self.shut.store(true, Ordering::Relaxed);
        self.ear_off.set();
        if self.call().is_some() {
            held(&self.calling).opened_mic = true;
        } else if !self.is_testing() {
            self.off.set();
        }
        self.drop_flow();
    }

    pub fn talk(&self) {
        if self.is_testing() || self.asleep() {
            return;
        }
        self.shut.store(false, Ordering::Relaxed);
        if self.is_hearing() {
            self.stop_listening();
        } else if self.voice().is_none() {
            self.notice("Speech is still getting ready. You can type for now");
        } else {
            self.open_mic(Self::hear);
        }
    }

    fn stop_listening(&self) {
        *held(&self.dictating) = None;
        self.off.set();
        self.hush();
        self.drop_preview();
        self.drop_flow();
        self.halt("Stopping");
    }

    pub fn test(&self) {
        if self.voice().is_some() && !self.listening.load(Ordering::Relaxed) && !self.is_busy() {
            self.testing.store(true, Ordering::Relaxed);
            self.open_mic(Self::try_mic);
        }
    }

    pub fn stop_test(&self) {
        self.off.set();
    }

    fn open_mic(&self, work: fn(&Self, &Voice)) {
        let Some(voice) = self.voice() else { return };
        if self.asleep() && !(self.call().is_some() || self.is_testing()) || self.listening.swap(true, Ordering::Relaxed) {
            return;
        }
        self.off.clear();
        self.aside(move |agent| work(&agent, &voice));
    }

    fn try_mic(&self, voice: &Voice) {
        self.show(Tell::Test(true, "Listening".into()));
        let words = match voice.listen(&|| self.off.is_set()) {
            Ok(text) if text.is_empty() => "Nothing heard".into(),
            Ok(text) => format!("Heard: {text}"),
            Err(error) => {
                eprintln!("The microphone failed: {error}");
                mic_trouble()
            }
        };
        self.testing.store(false, Ordering::Relaxed);
        self.listening.store(false, Ordering::Relaxed);
        self.show(Tell::Test(false, words));
    }

    fn hear(&self, voice: &Voice) {
        self.hearing.store(true, Ordering::Relaxed);
        self.show(Tell::Hearing(true, String::new()));
        let (mut trouble, mut failed): (String, Vec<Instant>) = Default::default();
        while !self.off.is_set() {
            if let Err(error) = voice.keep_listening(&|| self.off.is_set(), &|text| self.on_speech(&text)) {
                eprintln!("The microphone failed: {error}");
                failed.retain(|at| at.elapsed().as_secs() < 30);
                failed.push(Instant::now());
                if failed.len() > 2 {
                    trouble = mic_trouble();
                    break;
                }
                self.off.wait(0.5);
            }
        }
        self.hearing.store(false, Ordering::Relaxed);
        self.listening.store(false, Ordering::Relaxed);
        self.show(Tell::Hearing(false, trouble));
    }

    pub fn drop_preview(&self) {
        if let Some(preview) = held(&self.now).preview.take() {
            preview.stopped.set();
        }
    }

    fn on_talking(&self, on: bool) {
        self.show(Tell::Talking(on));
        if let Some(mouth) = self.mouth() {
            mouth.quieter(on);
            if on && !mouth.speaking() {
                mouth.ready();
            }
        }
        if !on {
            if let Some(preview) = held(&self.now).preview.as_ref() {
                preview.stopped.set();
            }
            return;
        }
        if self.is_testing() {
            return;
        }
        let (busy, on_call) = (self.is_busy(), self.in_company());
        if !self.asleep() && !self.is_dictating() {
            self.drop_preview();
            let start = self.eyes.speech_context();
            held(&self.now).speech_start = start;
            if self.on("live_context") && !self.on("careful") && !self.off.is_set() && !on_call && !busy && !self.questioned() {
                let preview = Arc::new(Preview::default());
                held(&self.now).preview = Some(preview.clone());
                let eyes = self.eyes.clone();
                self.observer.give(move || preview.observe(&eyes));
            }
        }
        if !on_call {
            self.drop_flow();
            if !busy {
                self.hands.submit(|brain| brain.get_ready());
            }
        }
    }

    fn urgent(&self, text: &str) -> bool {
        if self.is_busy() {
            return self.call().is_none() && commands::stopping(text).is_some();
        }
        let (preview, reading) = {
            let now = held(&self.now);
            (now.preview.is_some(), now.reading.clone())
        };
        preview && self.can_start() && !commands::quick_button(text, false).is_empty() && !commands::reading_aloud(text, &reading)
    }

    fn is_simple(&self, text: &str) -> bool {
        if !self.on("instant") || !self.is("language", "English") || self.is_busy() || self.in_company() || self.questioned() {
            return false;
        }
        let apps = self.apps();
        commands::simple(&commands::fix_names(text, &apps), &apps, crate::alerts::now())
    }

    fn can_start(&self) -> bool {
        self.on("instant") && self.on("flow") && self.is_hearing()
            && !(self.off.is_set() || self.is_testing() || self.asleep() || self.in_company() || self.is_dictating() || self.questioned() || self.on("careful") || self.is_busy())
            && {
                let now = held(&self.now);
                now.waiting.is_empty() && !now.last_reply.ends_with('?')
            }
    }

    fn click_early(&self, preview: &Arc<Preview>, target: &str, start: Option<&Speech>) {
        let claim = || {
            let _turn = self.turn.lock();
            let current = held(&self.now).preview.as_ref().is_some_and(|held| Arc::ptr_eq(held, preview));
            if !current || preview.stopped.is_set() || !self.can_start() || commands::quick_button(&preview.words(), true) != target {
                return false;
            }
            preview.click(target);
            true
        };
        if self.eyes.quick_click(target, start, claim) {
            held(&self.ear).used();
            let mut note = Note::new(&format!("Clicking {target}"), start.map_or(0, |start| start.1), "click");
            note.kind = Kind::Safe;
            held(&self.history).record(&format!("Click {target}"), &[note.held()], &format!("Clicked {target}"), "done", "");
            self.show(Tell::Past);
        } else if !preview.clicked().is_empty() {
            self.notice(format!("Couldn't verify the click on {target}"));
        }
    }

    fn on_partly(&self, text: &str) {
        if self.talked_over(text) || !self.can_start() {
            return;
        }
        let _turn = self.turn.lock();
        let (preview, reading, start) = {
            let now = held(&self.now);
            (now.preview.clone(), now.reading.clone(), now.speech_start.clone())
        };
        let text = if commands::reading_aloud(text, &reading) { "" } else { text };
        let turned = commands::stopping(text).is_some() || commands::changed_mind(text);
        if let Some(preview) = preview {
            preview.hear(if turned { String::new() } else { commands::fix_names(text, &self.apps()) });
            let target = commands::quick_button(&preview.words(), true);
            if !preview.stopped.is_set() && !target.is_empty() && !preview.attempted.load(Ordering::Relaxed) && self.wanted(text) {
                preview.attempted.store(true, Ordering::Relaxed);
                let me = self.arc();
                self.hands.submit(move |_| me.click_early(&preview, &target, start.as_ref()));
            }
            return;
        }
        if text.is_empty() || turned {
            return;
        }
        let flow = {
            let mut now = held(&self.now);
            if now.flow.is_none() {
                (now.flow, now.job) = (Some(Flow::new(self.hands.clone(), self.shared.clone())), None);
            }
            now.flow.clone().unwrap()
        };
        flow.hear(&commands::fix_names(text, &self.apps()));
    }

    fn drop_flow(&self) {
        let flow = held(&self.now).flow.take();
        if let Some(flow) = flow.filter(|flow| flow.started()) {
            flow.drop();
            self.show(Tell::Say(String::new()));
        }
    }

    fn after_early_click<'t>(&self, text: &'t str) -> Option<std::borrow::Cow<'t, str>> {
        let preview = held(&self.now).preview.clone();
        let clicked = preview.map(|preview| preview.clicked()).unwrap_or_default();
        if clicked.is_empty() {
            return Some(text.into());
        }
        self.drop_preview();
        let parts = commands::clauses(text);
        let follows = parts.len() > 1 && commands::quick_button(&parts[0], false) == clicked && !commands::changed_mind(text);
        follows.then(|| parts[1..].join(" and then ").into())
    }

    fn on_speech(&self, text: &str) {
        if self.is_own_voice(text) {
            self.drop_preview();
            self.drop_flow();
            return;
        }
        self.talked_over(text);
        let call = self.call();
        if self.asleep() {
            if let Some(call) = call.filter(|_| !self.is_echo(text)) {
                call.add("Me", text);
            }
            return;
        }
        let mut other = if call.is_some() { String::new() } else { self.voice().map(|voice| held(&voice.other).clone()).unwrap_or_default() };
        let meant = self.meant_for_me(text);
        if meant.is_empty() {
            return;
        }
        let apps = self.apps();
        let text = {
            let _turn = self.turn.lock();
            let Some(left) = self.after_early_click(&meant) else { return };
            if left != meant {
                other.clear();
            }
            let reading = held(&self.now).reading.clone();
            if !self.questioned() && commands::reading_aloud(&left, &reading) {
                self.drop_preview();
                self.drop_flow();
                return;
            }
            commands::fix_names(&left, &apps)
        };
        let other = commands::fix_names(&other, &apps);
        if self.only_quiet(&text) || !self.questioned() && self.say_again(&text) {
            self.drop_preview();
            self.drop_flow();
            return;
        }
        let said = commands::plain(&text);
        let said = said.as_str();
        if !self.questioned() && self.dictation(&text, said) {
            self.drop_preview();
            self.drop_flow();
            return;
        }
        if call.is_none() && commands::called(&text).as_deref() == Some("") {
            *held(&self.named_at) = Some(Instant::now());
            self.notice("Go ahead");
            return;
        }
        let flow = held(&self.now).flow.clone().filter(|flow| flow.started());
        if let Some(flow) = flow.filter(|flow| !self.is_busy() && !self.questioned() && flow.agrees(&text)) {
            held(&self.now).flow = None;
            self.begin(&text, Start { spoken: true, other, flow: Some(flow), ..Default::default() });
            return;
        }
        self.drop_flow();
        let (busy, asks) = (self.is_busy(), self.last_reply_asks());
        let decided = self.questioned() && !commands::verdict(&text).is_empty();
        if commands::LISTEN_OFF.contains(&said) {
            self.stop_listening();
        } else if let Some(rest) = commands::stopping(&text).filter(|_| busy && (commands::STOP.contains(&said) || !decided)) {
            let _turn = self.turn.lock();
            self.halt("Stopping");
            let plain = commands::plain(&rest);
            if !plain.is_empty() && !commands::NOISE.contains(&plain.as_str()) {
                held(&self.now).waiting.push_back(rest);
            }
        } else if busy && self.job().is_some() && !(self.questioned() && (decided || !self.deciding())) && commands::correcting(&text) {
            self.redirect(&text, true);
        } else if self.questioned() {
            self.on_answer(&text);
        } else if !said.is_empty() && (asks || !commands::NOISE.contains(&said)) {
            let meant = if asks { "request" } else { commands::meant(&text) };
            let named = held(&self.named_at).take().is_some_and(|at| at.elapsed().as_secs() < 8);
            if !self.is("language", "English") && !named && self.in_company() && commands::called(&text).is_none() {
                return;
            }
            if self.is("language", "English") && !named && (meant == "talk" || !self.wanted(&text)) {
                return;
            }
            let _turn = self.turn.lock();
            if self.is_busy() {
                held(&self.now).waiting.push_back(text);
                if meant == "request" && !self.job().is_some_and(|job| job.quiet.load(Ordering::Relaxed)) {
                    self.notice("I'll do that next");
                }
            } else {
                self.begin(&text, Start { spoken: true, direct: true, other, ..Default::default() });
            }
        }
    }

    fn is_command(&self, text: &str) -> bool {
        self.on("instant") && commands::matching(text, &self.apps(), crate::alerts::now()).is_some()
    }

    fn wanted(&self, text: &str) -> bool {
        if self.shared.has_draft() && commands::sends(text) {
            return true;
        }
        if commands::called(text).is_some() || commands::TO_ZEPHYR.is(text) && !text.contains(['.', '!']) {
            return true;
        }
        let (company, friend) = (self.in_company(), self.just_said());
        let mut ear = held(&self.ear);
        let newest = friend.as_ref().is_none_or(|(at, _)| ear.used_after(*at));
        if self.last_reply_asks() && ear.used_within(if company { 20 } else { 60 }) && newest || !company && self.is_command(text) {
            return true;
        }
        if ear.for_me(text, &Around { company, friend: friend.map(|(_, line)| line).unwrap_or_default(), newest }) {
            return true;
        }
        drop(ear);
        self.show(Tell::Past);
        self.note_tone(self.voice().and_then(|voice| held(&voice.tone).clone()), false);
        false
    }

    fn note_tone(&self, measured: Option<Later<Option<Vec<f64>>>>, for_me: bool) {
        if let Some(measured) = measured.filter(|_| self.on("only_mine")) {
            std::thread::spawn(move || {
                let found = measured.within(Duration::from_secs(5)).flatten();
                tone::note(found.as_deref(), for_me);
            });
        }
    }

    pub fn was_mine(&self, line: &Skipped) {
        held(&self.ear).mine(&line.text);
        self.submit(&line.text);
        self.show(Tell::Past);
    }

    fn on_answer(&self, text: &str) {
        let silence = self.voice().map(|voice| voice.manner().silence);
        let (at, options, about) = {
            let asked = held(&self.asked);
            (asked.at, asked.options.clone(), asked.about.clone())
        };
        if !self.questioned() || silence.is_some_and(|silence| clock() - at < silence + 0.3) {
            return;
        }
        let noise = commands::NOISE.contains(&commands::plain(text).as_str());
        if self.deciding() {
            self.settle_it(text, false);
        } else if let Some(direct) = commands::called(text).filter(|direct| !direct.is_empty()) {
            self.answer(&direct);
        } else if !options.is_empty() {
            let picked = commands::picks(text, &options);
            let chosen = if picked.is_empty() { commands::verdict(text) } else { &picked };
            if !chosen.is_empty() {
                self.answer(chosen);
            } else if !noise && commands::replies(text, &about) {
                self.answer(&format!("{text} (their own words instead of a choice, so go by them. If it wasn't meant for you, ask again)"));
            }
        } else if !noise || !commands::verdict(text).is_empty() {
            self.answer(&format!("{text} (heard by the microphone. If it doesn't answer your question, it wasn't meant for you, so ask again)"));
        }
    }

    fn settle_it(&self, text: &str, typed: bool) {
        let about = held(&self.asked).about.clone();
        let fits = || typed || commands::meant(text) == "request" || commands::correcting(text)
            || commands::replies(text, &about) && commands::long_words(text).intersection(&commands::long_words(&about)).count() > 1;
        if !commands::verdict(text).is_empty() {
            self.answer(text);
        } else if commands::NOISE.contains(&commands::plain(text).as_str()) || self.job().is_none() || !fits() {
        } else if commands::LATER.starts(text) {
            held(&self.now).waiting.push_back(text.into());
            self.notice("I'll do that next");
        } else {
            self.redirect(text, !typed);
        }
    }

    pub fn write_answer(&self, text: &str) {
        if self.deciding() && self.questioned() && !held(&self.asked).options.iter().any(|one| one == text) {
            self.settle_it(text, true);
        } else {
            self.answer(text);
        }
    }

    fn hear_answer(&self, voice: &Voice) {
        self.show(Tell::Ear(true));
        let heard = voice.keep_listening(&|| self.ear_off.is_set(), &|text| {
            let meant = self.meant_for_me(&text);
            if !meant.is_empty() {
                self.on_answer(&meant);
            }
        });
        if let Err(error) = heard {
            eprintln!("The microphone failed: {error}");
            self.notice("Your microphone couldn't be opened, so type or click your answer");
        }
        self.listening.store(false, Ordering::Relaxed);
        self.show(Tell::Ear(false));
    }

    pub fn submit(&self, text: &str) {
        if self.minding() {
            if commands::ends_session(text) {
                self.set_call(false, "mastermind");
                return;
            }
            if self.to_partner(&commands::called(text).filter(|rest| !rest.is_empty()).unwrap_or_else(|| text.into())) {
                return;
            }
        }
        let _turn = self.turn.lock();
        self.drop_flow();
        if self.is_busy() && self.job().is_some() && commands::correcting(text) {
            self.redirect(text, false);
            return;
        }
        if self.is_busy() {
            self.halt("Stopping");
        }
        self.begin(text, Start { direct: true, ..Default::default() });
    }

    fn redirect(&self, text: &str, voiced: bool) {
        let _turn = self.turn.lock();
        let Some(earlier) = self.job() else { return };
        let queued = held(&self.now).waiting.clone();
        earlier.replaced.store(true, Ordering::Relaxed);
        *held(&earlier.pending) = if self.deciding() && self.questioned() { held(&self.asked).about.clone() } else { String::new() };
        self.halt("Changing course");
        held(&self.now).waiting.extend(queued);
        self.begin(text, Start { earlier: Some(earlier), voiced, ..Default::default() });
    }

    pub fn undo(&self, chosen: &str) {
        let _turn = self.turn.lock();
        let request = held(&self.history).find(chosen).map(|item| item["request"].as_str().unwrap_or("").to_string());
        if self.is_busy() {
            self.notice("Zephyr is busy. Try that again when it's done");
        } else if let Some(request) = request {
            self.begin(&format!("Undo: {request}"), Start { undo: chosen.into(), ..Default::default() });
        }
    }

    fn wake(&self, job: &Job) {
        if job.quiet.swap(false, Ordering::Relaxed) {
            self.show(Tell::Heard(if job.voiced { String::new() } else { job.text.clone() }));
        }
    }

    fn begin(&self, text: &str, start: Start) {
        let _turn = self.turn.lock();
        let quiet = start.spoken && start.flow.is_none() && !self.last_reply_asks() && commands::meant(text) == "maybe";
        let quiet = quiet || start.spoken && start.flow.is_none() && self.in_company() && held(&self.ear).unsure(text);
        let direct = start.direct && !quiet;
        let (preview, speech_start) = {
            let now = &mut *held(&self.now);
            (now.preview.clone(), now.speech_start.take())
        };
        let mut job = Job {
            text: text.into(),
            voiced: start.spoken || start.voiced,
            direct,
            quiet: AtomicBool::new(quiet),
            undo: start.undo,
            flow: start.flow,
            story: start.earlier.iter().flat_map(|earlier| earlier.story.clone()).chain([text.to_string()]).collect(),
            speech_start: speech_start.filter(|_| start.direct && start.spoken),
            earlier: start.earlier,
            ..Default::default()
        };
        if let Some(preview) = preview.filter(|_| direct && start.spoken && !self.on("careful")) {
            (job.changes, job.plan) = preview.finish(text);
            job.plan = job.plan.filter(|_| self.on("flow"));
        }
        self.drop_preview();
        if !quiet {
            self.show(Tell::Heard(if job.voiced { String::new() } else { text.into() }));
        }
        let measured = if start.spoken { self.voice().and_then(|voice| held(&voice.tone).clone()) } else { None };
        let (job, task) = (Arc::new(job), Arc::new(Stop::new()));
        {
            let mut now = held(&self.now);
            (now.job, now.task) = (Some(job.clone()), Some(task.clone()));
        }
        let me = self.me.clone();
        self.hands.submit(move |brain| {
            let done = Done(task);
            let Some(agent) = me.upgrade() else { return };
            agent.work(brain, &job, start.spoken, &start.other, measured);
            drop(done);
            agent.next_up();
        });
    }

    fn next_up(&self) {
        let _turn = self.turn.lock();
        if self.is_busy() {
            return;
        }
        let next = held(&self.now).waiting.pop_front();
        if let Some(text) = next {
            self.begin(&text, Start { spoken: true, ..Default::default() });
        }
    }

    fn work(&self, brain: &mut Brain, job: &Arc<Job>, spoken: bool, other: &str, measured: Option<Later<Option<Vec<f64>>>>) {
        if !job.quiet.load(Ordering::Relaxed) {
            self.show(Tell::Pc(Show::Act(if job.earlier.is_some() { "Changing course" } else { "Reading the screen" }.into())));
            let (away, gone) = sync_channel(1);
            self.show(Tell::Aside(away));
            let _ = gone.recv_timeout(Duration::from_millis(500));
        }
        let run = self.run.clone();
        let ran = catch_unwind(AssertUnwindSafe(|| run(brain, &job.text, other, job))).unwrap_or_else(|_| Err("Something broke inside Zephyr".into()));
        let mut result = ran.unwrap_or_else(|error| {
            brain.close();
            if self.shared.stop.is_set() {
                return "Stopped.".into();
            }
            eprintln!("A task failed: {error}");
            format!("That didn't work: {error}")
        });
        let earlier = job.earlier.iter().flat_map(|earlier| held(&earlier.notes).clone()).collect::<Vec<_>>();
        *held(&job.notes) = [earlier, brain.pc.journal.clone()].concat();
        if job.replaced.load(Ordering::Relaxed) {
            return;
        }
        let ignored = commands::plain(&result) == "ignore";
        self.note_tone(measured, !ignored);
        if !ignored {
            held(&self.ear).used_for(&job.text);
        }
        if ignored && (spoken || job.earlier.is_some()) {
            if job.quiet.load(Ordering::Relaxed) {
                return;
            }
            result.clear();
        }
        self.wake(job);
        held(&self.now).last_reply = result.clone();
        self.show(Tell::Say(result.clone()));
        self.speak_reply(job, &result, brain.trips > 0);
        self.show(Tell::Past);
    }

    pub fn halt(&self, words: &str) {
        held(&self.now).waiting.clear();
        self.drop_flow();
        self.hush();
        let task = held(&self.now).task.clone().filter(|task| !task.is_set());
        if let Some(task) = task {
            self.shared.stop.set();
            self.answer("");
            let halter = self.halter.clone();
            std::thread::spawn(move || {
                halter.interrupt();
                if !task.wait(3.0) {
                    halter.end();
                }
            });
            self.show(Tell::Pc(Show::Act(words.into())));
        }
    }

    pub fn leave(&self, longest: Duration) {
        std::thread::spawn(move || {
            std::thread::sleep(longest);
            crate::install::leave(0);
        });
        self.off.set();
        self.drop_preview();
        let task = held(&self.now).task.clone();
        self.halt("Stopping");
        if let Some(task) = task {
            task.wait(2.0);
        }
        self.halter.end();
        crate::flow::wait_for(&self.hands, longest);
    }

    pub fn ask(&self, question: &str, options: &[String], detail: &str) -> String {
        let _asking = held(&self.asking);
        self.answered.clear();
        *held(&self.asked) = Question { reply: String::new(), options: options.to_vec(), about: format!("{question} {detail}").trim().into(), at: clock() };
        self.question.store(true, Ordering::Relaxed);
        if let Some(job) = self.job() {
            self.wake(&job);
        }
        self.show(Tell::Ask { question: question.into(), options: options.to_vec(), detail: detail.into() });
        self.speak_question(question, options);
        self.ear_off.clear();
        let voice = self.voice().filter(|_| self.deciding() && !self.asleep() && !self.shut.load(Ordering::Relaxed));
        let ear = voice.filter(|_| !self.listening.swap(true, Ordering::Relaxed)).map(|voice| {
            let me = self.arc();
            std::thread::spawn(move || me.hear_answer(&voice))
        });
        self.answered.wait(120.0);
        self.question.store(false, Ordering::Relaxed);
        self.answered.set();
        self.ear_off.set();
        if let Some(ear) = ear {
            let _ = ear.join();
        }
        self.hush();
        self.show(Tell::Resume);
        if self.shared.stop.is_set() { String::new() } else { held(&self.asked).reply.clone() }
    }

    pub fn confirm(&self, what: &str, detail: &str) -> bool {
        self.deciding.store(true, Ordering::Relaxed);
        let reply = self.ask(&format!("{what}?"), &["Yes".into(), "No".into()], detail);
        self.deciding.store(false, Ordering::Relaxed);
        commands::verdict(&reply) == "yes"
    }

    pub fn answer(&self, text: &str) {
        held(&self.asked).reply = text.into();
        self.answered.set();
        self.ear_off.set();
    }

    pub fn use_key(&self, key: &str) {
        let key = key.trim().to_string();
        self.aside(move |agent| agent.take_key(&key));
    }

    fn take_key(&self, key: &str) {
        self.show(Tell::Account(if key.is_empty() { "No key saved. Zephyr needs one to think." } else { "Checking your key" }.into(), false));
        if let Err(error) = crate::secret::save(key) {
            self.show(Tell::Account(format!("That didn't work. {error}"), false));
            return;
        }
        let (me, key) = (self.arc(), key.to_string());
        self.hands.submit(move |brain| {
            brain.close();
            if key.is_empty() {
                return;
            }
            match brain.connect() {
                Ok(()) => me.show(Tell::Ready),
                Err(error) => me.show(Tell::Account(format!("That didn't work. {error}"), false)),
            }
        });
    }

    pub fn newer(&self) -> bool {
        held(&self.newer).is_some()
    }
}

fn mic_trouble() -> String {
    if cfg!(windows) {
        MIC_TROUBLE.into()
    } else if cfg!(target_os = "macos") {
        "The microphone didn't work. Pick another one in settings, or check System Settings, Privacy and Security, Microphone".into()
    } else {
        "The microphone didn't work. Pick another one in settings, or check your system's sound settings".into()
    }
}
