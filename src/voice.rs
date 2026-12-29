use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use transcribe_cpp::{Model, RunOptions, Session, TimestampKind, TurnOptions, TurnSession, VadSession};

use crate::echo::Cleaner;
use crate::fault::{Fault, Res};
use crate::fetch::{self, missing};
use crate::later::{Later, Worker};
use crate::media::Heard;
use crate::rx;
use crate::sound::{Desktop, Microphone, RATE, kept_awake, loudness};
use crate::store::at;
use crate::tone::measure;
use crate::wording::{settle_on, tidy};

pub const FIRST: [fetch::Source; 3] = [
    fetch::Source {
        name: "parakeet-unified-en-0.6b-Q8_0.gguf",
        from: "https://huggingface.co/handy-computer/parakeet-unified-en-0.6b-gguf/resolve/main/parakeet-unified-en-0.6b-Q8_0.gguf",
        size: 731_357_568,
        sha256: "4b50b6dd862bf6e346929aaf4f5eaacec003bfa3f56462d6c874b41ef2f38795",
    },
    fetch::Source {
        name: "silero-vad-v6.2-F32.gguf",
        from: "https://huggingface.co/handy-computer/silero-vad-v6.2-gguf/resolve/main/silero-vad-v6.2-F32.gguf",
        size: 1_241_056,
        sha256: "0d871a800c420fdd5d1b17a3aea4296d1c39608f0ff4a9295eb76457eb1c88e6",
    },
    fetch::Source {
        name: "smart-turn-v3.2-F32.gguf",
        from: "https://huggingface.co/handy-computer/smart-turn-v3.2-gguf/resolve/main/smart-turn-v3.2-F32.gguf",
        size: 32_075_328,
        sha256: "7c3d8410ed81d11380e47eb8bde21b8277573f36827f09ed841b62cce9e4135d",
    },
];
pub const SHARP: [fetch::Source; 1] = [fetch::Source {
    name: "cohere-transcribe-2.0-Q5_K_M.gguf",
    from: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/main/cohere-transcribe-2.0-Q5_K_M.gguf",
    size: 1_660_023_168,
    sha256: "dc4636fdfaee6f073eedc9f596277571b0d8ae978d5cb350aea1b68f9b1d6c72",
}];

const TOO_SLOW: f64 = 1.2;
const GRACE: Duration = Duration::from_millis(450);
const SOONER: f64 = 0.6;
const LATER: f64 = 1.8;
const NO_SPEECH: f64 = 6.0;
const LONGEST: f64 = 60.0;
const HEAD_START: f64 = 0.2;
const LEAD_IN: usize = 20;
const SURE: usize = 4;
const PARTLY: f64 = 0.4;
const PARTLY_UNTIL: f64 = 20.0;
const HURRIED: f64 = 0.35;

type Sound = Arc<[f32]>;
type Next<'n> = &'n mut dyn FnMut() -> Res<Vec<f32>>;

pub fn models() -> PathBuf {
    std::env::var_os("ZEPHYR_MODELS").map_or_else(|| at("models"), PathBuf::from)
}

pub trait Ears: Send + Sync {
    fn level(&self, _: f32) {}
    fn talking(&self, _: bool) {}
    fn partly(&self, _: String) {}
    fn follows(&self) -> bool {
        true
    }
    fn urgent(&self, _: &str) -> bool {
        false
    }
    fn simple(&self, _: &str) -> bool {
        false
    }
}

pub trait Detector: Send {
    fn reset(&mut self);
    fn feed(&mut self, chunk: &[f32]) -> Vec<f32>;
}

impl Detector for VadSession {
    fn reset(&mut self) {
        self.stream_reset();
    }

    fn feed(&mut self, chunk: &[f32]) -> Vec<f32> {
        self.stream_feed(chunk).map(|held| held.probs).unwrap_or_default()
    }
}

pub trait Reader: Send + Sync {
    fn quick(&self, audio: &[f32], names: &[String]) -> String;
    fn sharp(&self) -> bool {
        false
    }
    fn sharpen(&self, _on: bool, _language: &str) {}
    fn closely(&self, _audio: &[f32], _language: &str) -> String {
        String::new()
    }
    fn judges(&self) -> bool {
        false
    }
    fn ended(&self, _audio: &[f32]) -> Option<bool> {
        None
    }
    fn timed(&self, _audio: &[f32], _language: &str) -> Vec<Heard> {
        Vec::new()
    }
    fn detector(&self) -> Res<Box<dyn Detector>>;
}

struct Machine {
    words: Mutex<Session>,
    sharp: Mutex<Option<Session>>,
    sharpened: AtomicBool,
    turn: Option<Mutex<TurnSession>>,
    quiet: Model,
}

fn engine(error: transcribe_cpp::Error) -> Fault {
    Fault::Wrong(format!("The speech engine didn't start: {error}"))
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|held| held.into_inner())
}

fn spoken_in(language: &str) -> RunOptions {
    RunOptions { language: Some(language.into()), ..Default::default() }
}

impl Machine {
    fn new() -> Res<Self> {
        transcribe_cpp::disable_logging();
        transcribe_cpp::init_backends_default().map_err(engine)?;
        let load = |source: &fetch::Source| Model::load(models().join(source.name)).map_err(engine);
        let turn = if missing(&models(), &FIRST[2..]).is_empty() { load(&FIRST[2])?.turn_session().ok().map(Mutex::new) } else { None };
        let made = Self { words: Mutex::new(load(&FIRST[0])?.session().map_err(engine)?), sharp: Mutex::new(None), sharpened: AtomicBool::new(false), turn, quiet: load(&FIRST[1])? };
        made.quick(&vec![0.0; RATE * 3], &[]);
        Ok(made)
    }
}

impl Reader for Machine {
    fn quick(&self, audio: &[f32], names: &[String]) -> String {
        held(&self.words).run(audio, &RunOptions { vocabulary: names.to_vec(), ..Default::default() }).map(|told| told.text.trim().to_string()).unwrap_or_default()
    }

    fn sharp(&self) -> bool {
        self.sharpened.load(Ordering::Relaxed)
    }

    fn sharpen(&self, on: bool, language: &str) {
        if !on {
            self.sharpened.store(false, Ordering::Relaxed);
            *held(&self.sharp) = None;
            return;
        }
        if self.sharp() || !missing(&models(), &SHARP).is_empty() {
            return;
        }
        let Some(mut session) = Model::load(models().join(SHARP[0].name)).and_then(|model| model.session()).ok() else { return };
        let (silence, how) = (vec![0.0; RATE * 3], spoken_in(language));
        let _ = session.run(&silence, &how);
        let began = Instant::now();
        let _ = session.run(&silence, &how);
        if began.elapsed().as_secs_f64() < TOO_SLOW || language != "en" {
            *held(&self.sharp) = Some(session);
            self.sharpened.store(true, Ordering::Relaxed);
        }
    }

    fn closely(&self, audio: &[f32], language: &str) -> String {
        held(&self.sharp).as_mut().and_then(|session| session.run(audio, &spoken_in(language)).ok()).map(|told| told.text.trim().to_string()).unwrap_or_default()
    }

    fn judges(&self) -> bool {
        self.turn.is_some()
    }

    fn ended(&self, audio: &[f32]) -> Option<bool> {
        let audio = &audio[audio.len().saturating_sub(RATE * 8)..];
        held(self.turn.as_ref()?).run(audio, &TurnOptions::default()).ok().map(|told| told.ended)
    }

    fn timed(&self, audio: &[f32], language: &str) -> Vec<Heard> {
        let read = |session: &mut Session, how: RunOptions| {
            let told = session.run(audio, &RunOptions { timestamps: TimestampKind::Word, ..how }).ok()?;
            Some(told.words.into_iter().map(|word| (word.text, word.t0_ms as f64 / 1000.0, word.t1_ms as f64 / 1000.0)).collect())
        };
        let sharp = held(&self.sharp).as_mut().and_then(|session| read(session, spoken_in(language)));
        sharp.or_else(|| read(&mut held(&self.words), RunOptions::default())).unwrap_or_default()
    }

    fn detector(&self) -> Res<Box<dyn Detector>> {
        Ok(Box::new(self.quiet.vad_session().map_err(engine)?))
    }
}

#[derive(Clone)]
pub struct Manner {
    pub microphone: String,
    pub silence: f64,
    pub tidy: bool,
    pub names: Vec<String>,
    pub language: String,
    pub clean: bool,
}

#[derive(Clone)]
struct Reading {
    quick: Later<String>,
    sharp: Option<Later<String>>,
    turn: Option<Later<Option<bool>>>,
}

pub type Source = Box<dyn Fn(&str) -> Res<Box<dyn Fn() -> Res<Vec<f32>>>> + Send + Sync>;

fn microphone(name: &str) -> Res<Box<dyn Fn() -> Res<Vec<f32>>>> {
    let (ear, awake) = (Microphone::open(name)?, kept_awake(name));
    Ok(Box::new(move || {
        let _ = &awake;
        ear.next()
    }))
}

pub struct Voice {
    pub manner: Mutex<Manner>,
    pub changed: AtomicBool,
    pub span: Mutex<Option<(Instant, Instant)>>,
    pub tone: Mutex<Option<Later<Option<Vec<f64>>>>>,
    pub other: Mutex<String>,
    ears: Arc<dyn Ears>,
    reader: Arc<dyn Reader>,
    detector: Mutex<Box<dyn Detector>>,
    pub source: Source,
    writer: Worker,
    thinker: Worker,
    judge: Worker,
    behind: Arc<AtomicUsize>,
    hurried: f64,
}

struct Follow<'f> {
    level: &'f dyn Fn(f32),
    silence: f64,
    longest: f64,
    closely: bool,
}

impl Voice {
    pub fn new(ears: Arc<dyn Ears>) -> Res<Self> {
        Self::with(ears, Arc::new(Machine::new()?))
    }

    pub fn with(ears: Arc<dyn Ears>, reader: Arc<dyn Reader>) -> Res<Self> {
        let detector = reader.detector()?;
        Ok(Self {
            manner: Mutex::new(Manner { microphone: String::new(), silence: 0.8, tidy: true, names: Vec::new(), language: "en".into(), clean: false }),
            changed: AtomicBool::new(false),
            span: Mutex::new(None),
            tone: Mutex::new(None),
            other: Mutex::new(String::new()),
            ears,
            reader,
            detector: Mutex::new(detector),
            source: Box::new(microphone),
            writer: Worker::new("writer"),
            thinker: Worker::new("thinker"),
            judge: Worker::new("judge"),
            behind: Arc::default(),
            hurried: HURRIED,
        })
    }

    pub fn manner(&self) -> Manner {
        held(&self.manner).clone()
    }

    pub fn sharp(&self) -> bool {
        self.reader.sharp()
    }

    pub fn sharpen(&self, on: bool) -> bool {
        self.reader.sharpen(on, &self.manner().language);
        self.sharp()
    }

    fn foreign(&self, manner: &Manner) -> bool {
        manner.language != "en" && self.sharp()
    }

    fn start_reading(&self, audio: Sound, manner: &Manner) -> Reading {
        let (reader, heard) = (self.reader.clone(), audio.clone());
        let turn = self.reader.judges().then(|| self.judge.give(move || reader.ended(&heard)));
        let (reader, heard, language) = (self.reader.clone(), audio.clone(), manner.language.clone());
        if self.foreign(manner) {
            return Reading { quick: self.thinker.give(move || reader.closely(&heard, &language)), sharp: None, turn };
        }
        let (writer, names) = (self.reader.clone(), manner.names.clone());
        let quick = self.writer.give(move || writer.quick(&audio, &names));
        let (first, ears) = (quick.clone(), self.ears.clone());
        let sharp = self.sharp().then(|| self.thinker.give(move || {
            let text = first.get();
            if ears.urgent(&text) || ears.simple(&text) { String::new() } else { reader.closely(&heard, &language) }
        }));
        Reading { quick, sharp, turn }
    }

    fn read_partly(&self, audio: Sound, manner: &Manner) -> Later<()> {
        let (reader, ears, behind, names, tidied, hurried) = (self.reader.clone(), self.ears.clone(), self.behind.clone(), manner.names.clone(), manner.tidy, self.hurried);
        self.writer.give(move || {
            let began = Instant::now();
            let text = reader.quick(&audio, &names);
            if began.elapsed().as_secs_f64() > hurried {
                behind.fetch_add(1, Ordering::Relaxed);
            } else {
                behind.store(0, Ordering::Relaxed);
            }
            if !text.is_empty() {
                ears.partly(if tidied { tidy(&text) } else { text });
            }
        })
    }

    fn enough(&self, reading: Option<&Reading>, quiet: f64, longest: f64) -> bool {
        let Some(reading) = reading else { return quiet >= longest };
        if reading.quick.done() && self.ears.urgent(&reading.quick.get()) {
            return true;
        }
        let ended = reading.turn.as_ref().filter(|turn| turn.done() && reading.quick.done()).and_then(|turn| turn.get());
        let Some(ended) = ended else { return quiet >= longest };
        let text = reading.quick.get();
        if ended && self.ears.simple(&text) {
            return true;
        }
        if !ended || rx!(r"\b(?:and|then|to|the|a|an|my|your|of|at|with|from|into|or|but|because|if|when|called|named|saying|says|it's|i|can|could|also|um|uh)\W*$", "i").found(&text) {
            return quiet >= longest * LATER;
        }
        quiet >= longest * SOONER && reading.sharp.as_ref().is_none_or(Later::done) || quiet >= longest
    }

    fn settle(&self, reading: &Reading, names: &[String]) -> String {
        let (quick, mut other) = (reading.quick.get(), String::new());
        let clear = |text: &str| self.ears.urgent(text) || self.ears.simple(text);
        let closely = if clear(&quick) { None } else { reading.sharp.as_ref().and_then(|sharp| sharp.within(GRACE)).filter(|text| !text.is_empty()) };
        let text = match closely {
            Some(closely) if self.ears.urgent(&closely) => closely,
            Some(closely) => {
                let (text, rest) = settle_on(&closely, &quick, names);
                other = rest;
                text
            }
            None => quick,
        };
        *held(&self.other) = other;
        text
    }

    pub fn words_in(&self, audio: Vec<f32>, closely: bool) -> String {
        let (manner, audio) = (self.manner(), Sound::from(audio));
        let foreign = self.foreign(&manner);
        if (closely || foreign) && self.sharp() {
            let (reader, heard, language) = (self.reader.clone(), audio.clone(), manner.language);
            let found = self.thinker.give(move || reader.closely(&heard, &language)).get();
            if foreign || !found.is_empty() {
                return found;
            }
        }
        let reader = self.reader.clone();
        self.writer.give(move || reader.quick(&audio, &[])).get()
    }

    pub fn timed(&self, audio: &[f32]) -> Vec<Heard> {
        let (reader, audio, language) = (self.reader.clone(), Sound::from(audio), self.manner().language);
        self.writer.give(move || reader.timed(&audio, &language)).get()
    }

    pub fn follow(&self, desktop: &Desktop, closely: bool, off: &dyn Fn() -> bool, said: &dyn Fn(String), level: &dyn Fn(f32)) -> Res<()> {
        let mut detector = self.reader.detector()?;
        while !off() {
            let text = self.follow_once(&mut || desktop.next(), closely, off, detector.as_mut(), level)?;
            if !text.is_empty() && !off() {
                said(tidy(&text));
            }
        }
        Ok(())
    }

    fn follow_once(&self, next: Next, closely: bool, off: &dyn Fn() -> bool, detector: &mut dyn Detector, level: &dyn Fn(f32)) -> Res<String> {
        self.take_in(next, off, true, detector, Some(Follow { level, silence: if closely { 0.6 } else { 0.35 }, longest: 25.0, closely }))
    }

    fn clean(&self, text: String) -> String {
        if held(&self.manner).tidy { tidy(&text) } else { text }
    }

    fn ear(&self) -> Res<impl FnMut() -> Res<Vec<f32>>> {
        let manner = self.manner();
        let (ear, mut cleaner) = ((self.source)(&manner.microphone)?, manner.clean.then(Cleaner::new));
        Ok(move || {
            let block = ear()?;
            Ok(cleaner.as_mut().map(|cleaner| cleaner.clean(&block)).unwrap_or(block))
        })
    }

    pub fn listen(&self, off: &dyn Fn() -> bool) -> Res<String> {
        let mut ear = self.ear()?;
        Ok(self.clean(self.until_quiet(&mut ear, off, false)?))
    }

    pub fn keep_listening(&self, off: &dyn Fn() -> bool, said: &dyn Fn(String)) -> Res<()> {
        while !off() {
            self.changed.store(false, Ordering::Relaxed);
            let mut ear = self.ear()?;
            while !off() && !self.changed.load(Ordering::Relaxed) {
                let text = self.clean(self.until_quiet(&mut ear, off, true)?);
                if !text.is_empty() && !off() {
                    said(text);
                }
            }
        }
        Ok(())
    }

    fn until_quiet(&self, next: Next, off: &dyn Fn() -> bool, forever: bool) -> Res<String> {
        let told = self.take_in(next, off, forever, held(&self.detector).as_mut(), None);
        self.ears.talking(false);
        told
    }

    fn take_in(&self, next: Next, off: &dyn Fn() -> bool, forever: bool, detector: &mut dyn Detector, theirs: Option<Follow>) -> Res<String> {
        detector.reset();
        let mine = theirs.is_none();
        let (longest, closely) = theirs.as_ref().map_or((LONGEST, true), |held| (held.longest, held.closely));
        let (mut chunks, mut spoke, mut quiet, mut total, mut voiced) = (Vec::<Vec<f32>>::new(), false, 0.0, 0.0, 0);
        let (mut early, mut part, mut parted): (Option<Reading>, Option<Later<()>>, f64) = (None, None, 0.0);
        let mut manner = self.manner();
        while !off() && total < longest && !(forever && mine && self.changed.load(Ordering::Relaxed)) {
            let chunk = next()?;
            let loud = loudness(&chunk);
            match &theirs {
                Some(held) => (held.level)(loud),
                None => self.ears.level(loud),
            }
            total += chunk.len() as f64 / RATE as f64;
            let chances = detector.feed(&chunk);
            chunks.push(chunk);
            for chance in chances {
                if chance >= 0.5 {
                    (spoke, quiet, early) = (true, 0.0, None);
                    voiced += 1;
                    if mine && voiced == SURE {
                        self.behind.store(0, Ordering::Relaxed);
                        manner = self.manner();
                        self.ears.talking(true);
                    }
                } else if chance < 0.35 {
                    quiet += 512.0 / RATE as f64;
                }
            }
            if mine && spoke && quiet >= HEAD_START && early.is_none() {
                early = Some(self.start_reading(chunks.concat().into(), &manner));
            }
            let interval = if total < 1.8 { 0.24 } else { PARTLY };
            let due = mine && voiced >= SURE && quiet < 0.1 && parted + interval <= total && total < PARTLY_UNTIL;
            if due && self.behind.load(Ordering::Relaxed) < 2 && part.as_ref().is_none_or(Later::done) && self.ears.follows() && !self.foreign(&manner) {
                part = Some(self.read_partly(chunks.concat().into(), &manner));
                parted = total;
            }
            let ended = match &theirs {
                Some(held) => quiet >= held.silence,
                None => spoke && self.enough(early.as_ref(), quiet, manner.silence),
            };
            if spoke && ended {
                break;
            }
            if forever && !spoke {
                chunks.drain(..chunks.len().saturating_sub(LEAD_IN));
                (total, quiet) = (0.0, 0.0);
            } else if !spoke && total >= NO_SPEECH {
                return Ok(String::new());
            }
        }
        if !spoke || off() {
            return Ok(String::new());
        }
        let audio = chunks.concat();
        if !mine {
            return Ok(self.words_in(audio, closely));
        }
        let now = Instant::now();
        let ago = |seconds: f64| now.checked_sub(Duration::from_secs_f64(seconds)).unwrap_or(now);
        *held(&self.span) = Some((ago(total), ago(quiet)));
        let audio = Sound::from(audio);
        let heard = audio.clone();
        *held(&self.tone) = Some(self.judge.give(move || measure(&heard)));
        let reading = early.unwrap_or_else(|| self.start_reading(audio, &manner));
        Ok(self.settle(&reading, &manner.names))
    }
}

#[cfg(test)]
mod tests;
