use std::collections::VecDeque;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use ptts::checkpoint::{Checkpoint, ResolveOptions};
use ptts::preprocess::Lang;
use ptts::synth::{DeviceKind, Quant, Session, SpeechOptions, Synth};

use crate::calls::same_words;
use crate::commands;
use crate::fault::{Fault, Res};
use crate::fetch::Source;
use crate::py::squish;
use crate::rx;
use crate::sound::{self, Player};

pub const VOICES: [&str; 5] = ["Easton", "Micah", "Zoey", "Juniper", "Maeve"];
const FOLDER: &str = "phonon-31m-en";
const RATE: usize = 24_000;
const HEARD: f32 = 0.012;
const LONGEST_LEAD: usize = RATE * 3 / 10;
const KEPT_OPEN: Duration = Duration::from_secs(30);
const RINGS: Duration = Duration::from_millis(900);
const WAIT_FOR_GAP: Duration = Duration::from_secs(3);
const LONGEST: usize = 420;

macro_rules! part {
    ($name:literal, $from:literal, $size:literal, $sha256:literal) => {
        Source { name: $name, from: concat!("https://huggingface.co/gradium/", $from), size: $size, sha256: $sha256 }
    };
}

pub const MODEL: [Source; 9] = [
    part!("config.json", "phonon-31m-en/resolve/a924866d9e6e2ad91fc3c797d3ef28587f021026/config.json", 4_634, "b5d0f88353638370d94035b7d73d7d6577c0554d78f8d7ecfd40490aae39ae85"),
    part!("tokenizer.json", "phonon-31m-en/resolve/a924866d9e6e2ad91fc3c797d3ef28587f021026/tokenizer.json", 277_967, "691a00068fa7b989f2f3e5ae5daa2d1a5bb319f2d5360deafcfb19a8bb6e7936"),
    part!("default-voice.safetensors", "phonon-31m-en/resolve/a924866d9e6e2ad91fc3c797d3ef28587f021026/default-voice.safetensors", 256_136, "dc537478eaadc1a5257fcda2e3501ab81e14c111a5d95a5838f350db2afd0f1a"),
    part!("Easton.safetensors", "phonon-voices/resolve/6eb682034a8b7ddf8b0cc14664975b93f1bcb403/voices/LMDIYE0Oa377Qh6Z.safetensors", 256_136, "45c582673cb20edb04ddcca2b5a8865ddfb0a82599efadb269021e87d20fbdd4"),
    part!("Micah.safetensors", "phonon-voices/resolve/6eb682034a8b7ddf8b0cc14664975b93f1bcb403/voices/40QrMVgAxFiUnP9f.safetensors", 256_136, "0de1098d1051686a138d068e83ff09deb5053328bc74ec9541a1fdb90bfc24da"),
    part!("Zoey.safetensors", "phonon-voices/resolve/6eb682034a8b7ddf8b0cc14664975b93f1bcb403/voices/NbpkqMVS3CJeq2j8.safetensors", 256_136, "97c7f8c253413574406ab80dd23f49c3ebb2517163b00a9bf86b9c4cf43e7e23"),
    part!("Juniper.safetensors", "phonon-voices/resolve/6eb682034a8b7ddf8b0cc14664975b93f1bcb403/voices/NIWIOv5vTi5eRMj8.safetensors", 256_136, "444378eb06b7c492b86e8fc7d13e4db1a3c0cf3e68891a960bf6f0a41a13ef35"),
    part!("Maeve.safetensors", "phonon-voices/resolve/6eb682034a8b7ddf8b0cc14664975b93f1bcb403/voices/6PWnV0Nq4wu7RVBT.safetensors", 256_136, "56494ee67d533ad227ff0dfd0b1c13ff5aa91f1ad6e596e66c2986ba3005e844"),
    part!("model.q8.gguf", "phonon-31m-en/resolve/a924866d9e6e2ad91fc3c797d3ef28587f021026/model.q8.gguf", 64_512_352, "a7d9aad2cd6dc66473f24a08bc6d2939030ef4d751ef82349361fbef3272dbae"),
];

pub fn folder() -> std::path::PathBuf {
    crate::voice::models().join(FOLDER)
}

pub trait Talker {
    fn voice(&mut self, name: &str) -> Res<()>;
    fn say(&mut self, text: &str, each: &mut dyn FnMut(&[f32]) -> bool) -> Res<()>;
}

struct Phonon {
    synth: Synth,
    session: Option<Session>,
}

fn engine(error: ptts::Error) -> Fault {
    Fault::Wrong(format!("The speaking voice didn't work: {error}"))
}

impl Phonon {
    fn open() -> Res<Self> {
        let cores = std::thread::available_parallelism().map_or(4, usize::from);
        xn::set_num_threads((cores / 2).clamp(2, 6));
        let found = Checkpoint::resolve(folder(), ResolveOptions { quant: Quant::Q80, weights: None }).map_err(engine)?;
        let mut synth = found.builder(Lang::En).device(DeviceKind::Cpu).build().map_err(engine)?;
        for name in VOICES {
            synth.add_voice_file(name, &folder().join(format!("{name}.safetensors"))).map_err(engine)?;
        }
        Ok(Self { synth, session: None })
    }
}

impl Talker for Phonon {
    fn voice(&mut self, name: &str) -> Res<()> {
        self.session = Some(self.synth.session_default(&SpeechOptions::default().voice(name)).map_err(engine)?);
        self.say("Ready.", &mut |_| false)
    }

    fn say(&mut self, text: &str, each: &mut dyn FnMut(&[f32]) -> bool) -> Res<()> {
        let Some(session) = &self.session else { return Ok(()) };
        for block in session.stream(text).map_err(engine)? {
            if !each(&block.map_err(engine)?) {
                break;
            }
        }
        Ok(())
    }
}

struct Words {
    text: String,
    from: Instant,
    until: Option<Instant>,
}

#[derive(Default)]
pub struct Line {
    waiting: VecDeque<f32>,
    turn: u64,
    making: usize,
    stopped: bool,
    quieter: bool,
    level: f32,
    spot: f64,
    said: VecDeque<Words>,
    asked: Option<Instant>,
    pub first_sound: Option<Duration>,
}

impl Line {
    fn busy(&self) -> bool {
        self.making > 0 || !self.waiting.is_empty()
    }

    fn ended(&mut self) {
        let now = Instant::now();
        self.said.iter_mut().filter(|one| one.until.is_none()).for_each(|one| one.until = Some(now));
    }

    fn stop(&mut self) {
        self.turn += 1;
        self.making = 0;
        self.stopped = !self.waiting.is_empty();
        self.ended();
    }

    pub fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32) {
        let step = RATE as f64 / rate as f64;
        let ease = 1.0 / (0.012 * rate as f32);
        for frame in out.chunks_mut(channels) {
            let target = if self.stopped { 0.0 } else if self.quieter { 0.25 } else { 1.0 };
            self.level += (target - self.level).clamp(-ease, ease);
            if self.stopped && self.level <= 0.0 {
                (self.stopped, self.spot) = (false, 0.0);
                self.waiting.clear();
            }
            if self.waiting.is_empty() {
                break;
            }
            if let Some(asked) = self.asked.take() {
                self.first_sound = Some(asked.elapsed());
            }
            frame.fill(sound::between(&self.waiting, self.spot) * self.level);
            self.spot += step;
            let passed = (self.spot as usize).saturating_sub(sound::REACH).min(self.waiting.len());
            if passed > 0 {
                self.waiting.drain(..passed);
                self.spot -= passed as f64;
            }
            if self.spot >= self.waiting.len() as f64 {
                self.waiting.clear();
                self.spot = 0.0;
                if self.making == 0 {
                    self.ended();
                }
            }
        }
    }
}

enum Do {
    Ready,
    Say(u64, String),
    Voice(String),
}

pub struct Mouth {
    line: Arc<Mutex<Line>>,
    orders: Sender<Do>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|held| held.into_inner())
}

type Clear = Box<dyn Fn() -> bool + Send>;
type Out = Box<dyn Fn(Arc<Mutex<Line>>) -> Res<Player>>;

fn speaker(line: Arc<Mutex<Line>>) -> Res<Player> {
    Player::open(move |out, channels, rate| held(&line).fill(out, channels, rate))
}

struct Work {
    talker: Box<dyn Talker>,
    line: Arc<Mutex<Line>>,
    clear: Clear,
    open: Out,
    player: Option<Player>,
}

impl Work {
    fn ready(&mut self) {
        if self.player.as_ref().is_none_or(|player| !player.fits()) {
            self.player = None;
            match (self.open)(self.line.clone()) {
                Ok(player) => self.player = Some(player),
                Err(error) => eprintln!("The speaker didn't open: {error}"),
            }
        }
    }

    fn say(&mut self, turn: u64, text: &str) {
        let began = Instant::now();
        while !(self.clear)() && began.elapsed() < WAIT_FOR_GAP && held(&self.line).turn == turn {
            std::thread::sleep(Duration::from_millis(40));
        }
        if held(&self.line).turn != turn {
            return;
        }
        self.ready();
        let (line, mut lead) = (self.line.clone(), Some(0));
        let made = self.talker.say(text, &mut |block| {
            let block = match lead {
                Some(passed) => {
                    let loud = block.iter().position(|one| one.abs() > HEARD);
                    if loud.is_none() && passed + block.len() < LONGEST_LEAD {
                        lead = Some(passed + block.len());
                        return held(&line).turn == turn;
                    }
                    lead = None;
                    &block[loud.unwrap_or(0).saturating_sub(RATE / 125)..]
                }
                None => block,
            };
            let mut held = held(&line);
            if held.turn == turn {
                held.waiting.extend(block);
            }
            held.turn == turn
        });
        if let Err(error) = made {
            eprintln!("{error}");
        }
        let mut line = held(&self.line);
        if line.turn == turn {
            line.making = line.making.saturating_sub(1);
            if line.making == 0 && line.waiting.is_empty() {
                line.ended();
            }
        }
    }

    fn run(mut self, orders: std::sync::mpsc::Receiver<Do>) {
        loop {
            match orders.recv_timeout(KEPT_OPEN) {
                Ok(Do::Ready) => self.ready(),
                Ok(Do::Say(turn, text)) => self.say(turn, &text),
                Ok(Do::Voice(name)) => {
                    if let Err(error) = self.talker.voice(&name) {
                        eprintln!("{error}");
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if !held(&self.line).busy() {
                        self.player = None;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

impl Mouth {
    pub fn open(clear: Clear) -> Res<Self> {
        Self::with(|| Ok(Box::new(Phonon::open()?)), clear, || Box::new(speaker))
    }

    pub fn with(talker: impl FnOnce() -> Res<Box<dyn Talker>> + Send + 'static, clear: Clear, open: impl FnOnce() -> Out + Send + 'static) -> Res<Self> {
        let (line, (orders, work), (opened, wait)) = (Arc::new(Mutex::new(Line::default())), channel(), channel());
        let shared = line.clone();
        std::thread::Builder::new().name("mouth".into()).spawn(move || {
            match talker() {
                Ok(talker) => {
                    let _ = opened.send(Ok(()));
                    Work { talker, line: shared, clear, open: open(), player: None }.run(work);
                }
                Err(error) => {
                    let _ = opened.send(Err(error));
                }
            }
        })?;
        wait.recv().map_err(|_| Fault::Wrong("The speaking voice didn't start".into()))??;
        Ok(Self { line, orders })
    }

    pub fn voice(&self, name: &str) {
        let _ = self.orders.send(Do::Voice(name.into()));
    }

    pub fn ready(&self) {
        let _ = self.orders.send(Do::Ready);
    }

    pub fn say(&self, text: &str) {
        self.queue(aloud(text));
    }

    pub fn read(&self, text: &str) {
        let text = spoken(text);
        let mut rest = text.as_str();
        while !rest.is_empty() {
            let upto = rest.char_indices().nth(LONGEST).map_or(rest.len(), |(at, _)| at);
            let end = if upto == rest.len() { upto } else { Some(whole_sentences(&rest[..upto]).len()).filter(|end| *end > 0).or_else(|| rest[..upto].rfind(' ')).unwrap_or(upto) };
            self.queue(rest[..end].trim().into());
            rest = rest[end..].trim_start();
        }
    }

    fn queue(&self, text: String) {
        if text.is_empty() {
            return;
        }
        let turn = {
            let mut line = held(&self.line);
            if !line.busy() {
                (line.asked, line.quieter, line.first_sound) = (Some(Instant::now()), false, None);
            }
            line.making += 1;
            line.said.push_back(Words { text: text.clone(), from: Instant::now(), until: None });
            if line.said.len() > 400 {
                line.said.pop_front();
            }
            line.turn
        };
        let _ = self.orders.send(Do::Say(turn, text));
    }

    pub fn hush(&self) {
        held(&self.line).stop();
    }

    pub fn quieter(&self, on: bool) {
        held(&self.line).quieter = on;
    }

    pub fn speaking(&self) -> bool {
        held(&self.line).busy()
    }

    pub fn first_sound(&self) -> Option<Duration> {
        held(&self.line).first_sound
    }

    fn during(&self, from: Instant, until: Instant) -> String {
        let line = held(&self.line);
        let over = |one: &&Words| one.from <= until && one.until.is_none_or(|ended| from <= ended + RINGS);
        line.said.iter().filter(over).map(|one| one.text.as_str()).collect::<Vec<_>>().join(" ")
    }

    pub fn spoke_during(&self, from: Instant, until: Instant) -> bool {
        !self.during(from, until).is_empty()
    }

    pub fn is_own(&self, text: &str, from: Instant, until: Instant) -> bool {
        let said = self.during(from, until);
        if said.is_empty() || commands::called(text).is_some_and(|rest| !rest.is_empty()) || commands::stopping(text).is_some() {
            return false;
        }
        commands::reading_aloud(text, &said) || text.split_whitespace().count() > 3 && same_words(text, &said)
    }
}

pub fn aloud(text: &str) -> String {
    let text = spoken(text);
    if text.chars().count() <= LONGEST {
        return text;
    }
    let start: String = text.chars().take(LONGEST).collect();
    let end = whole_sentences(&start).len();
    format!("{} The rest is on your screen.", if end > 0 { start[..end].trim() } else { &start })
}

fn spoken(text: &str) -> String {
    let text = rx!(r"(?s)```.*?(?:```|$)").sub(" ", text);
    let text = rx!(r"\[([^\]]+)\]\([^)]*\)").swap(&text, |found| found.at(1).into());
    let text = rx!(r"https?://(?:www\.)?([^\s/]+)\S*").swap(&text, |found| found.at(1).trim_end_matches(['.', ',']).into());
    let text = rx!(r"(?m)^\s*(?:[-*•#>]+|\d+[.)])\s+").sub("", &text);
    let text = rx!(r"[*_`#|~]+").sub("", &text);
    let text = rx!(r"([^.!?:;,\s])[ \t]*\n+").swap(&text, |found| format!("{}. ", found.at(1)));
    let text = squish(&rx!(r"[^\w\s.,!?;:'’%$€£&+=/()@°-]").sub(" ", &text));
    if rx!(r"\w").found(&text) { text } else { String::new() }
}

pub fn whole_sentences(text: &str) -> &str {
    let mut end = 0;
    for (at, one) in text.char_indices() {
        let next = text[at + one.len_utf8()..].chars().next();
        let before = text[..at].rsplit(|held: char| !held.is_alphanumeric()).next().unwrap_or("");
        if (matches!(one, '!' | '?') || one == '.' && before.chars().count() > 1 && !matches!(before.to_lowercase().as_str(), "mr" | "mrs" | "ms" | "dr" | "vs" | "etc" | "st" | "no")) && next.is_some_and(char::is_whitespace) || one == '\n' {
            end = at + one.len_utf8();
        }
    }
    &text[..end]
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
pub fn spoken_by(name: &str, text: &str) -> Vec<f32> {
    let mut talker = Phonon::open().unwrap();
    talker.voice(name).unwrap();
    let (mut slower, mut out) = (sound::Slower::new(RATE), Vec::new());
    talker.say(text, &mut |block| {
        out.extend(slower.feed(block));
        true
    }).unwrap();
    out
}
