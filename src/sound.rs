use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, ErrorKind, FromSample, Host, SampleFormat, SizedSample, Stream, StreamConfig};

use crate::fault::{Fault, Res, wrong};

pub const RATE: usize = 16_000;
pub const BLOCK: usize = 512;
const KEPT: usize = 90;
const AWAKE_TONE: f32 = 20.0;
const AWAKE_LEVEL: f32 = 0.001;

fn trouble(error: cpal::Error) -> Fault {
    match error.kind() {
        ErrorKind::PermissionDenied => Fault::Wrong("I'm not allowed to use the microphone. Allow it in your privacy settings".into()),
        _ => Fault::Wrong(format!("The sound device isn't working: {error}")),
    }
}

fn host() -> Host {
    #[cfg(target_os = "linux")]
    if let Ok(host) = cpal::host_from_id(cpal::HostId::PulseAudio)
        && host.default_input_device().or_else(|| host.default_output_device()).is_some()
    {
        return host;
    }
    cpal::default_host()
}

fn name_of(device: &Device) -> String {
    device.description().map(|held| held.name().to_string()).unwrap_or_default()
}

fn is_monitor(device: &Device) -> bool {
    cfg!(target_os = "linux") && device.id().is_ok_and(|held| held.id().ends_with(".monitor"))
}

pub fn microphones() -> Vec<String> {
    let found = host().input_devices().map(|all| all.filter(|one| !is_monitor(one)).map(|one| name_of(&one)).collect::<Vec<_>>());
    crate::py::unique(found.unwrap_or_default().into_iter().filter(|name| !name.is_empty()))
}

pub fn speaker() -> String {
    host().default_output_device().and_then(|one| one.id().ok()).map(|held| held.to_string()).unwrap_or_default()
}

pub struct Slower {
    step: f64,
    spot: f64,
    filter: Vec<f32>,
    tail: Vec<f32>,
    last: f32,
}

impl Slower {
    pub fn new(rate: usize) -> Self {
        let taps = if rate > RATE { 63 } else { 1 };
        let cut = (RATE as f64 * 0.9 / rate as f64).min(1.0);
        let sinc = |x: f64| if x == 0.0 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
        let shape = |at: usize| if taps == 1 { 1.0 } else { 0.54 - 0.46 * (2.0 * std::f64::consts::PI * at as f64 / (taps - 1) as f64).cos() };
        let made: Vec<f64> = (0..taps).map(|at| sinc((at as f64 - (taps / 2) as f64) * cut) * shape(at)).collect();
        let whole: f64 = made.iter().sum();
        Self { step: rate as f64 / RATE as f64, spot: 0.0, filter: made.iter().map(|one| (one / whole) as f32).collect(), tail: vec![0.0; taps - 1], last: 0.0 }
    }

    pub fn feed(&mut self, sound: &[f32]) -> Vec<f32> {
        if self.step == 1.0 {
            return sound.to_vec();
        }
        let mut joined = std::mem::take(&mut self.tail);
        let kept = joined.len();
        joined.extend_from_slice(sound);
        let mut smooth = Vec::with_capacity(sound.len() + 1);
        smooth.push(self.last);
        smooth.extend(joined.windows(self.filter.len()).map(|part| part.iter().zip(&self.filter).map(|(one, share)| one * share).sum::<f32>()));
        self.tail = joined[joined.len() - kept..].to_vec();
        let end = (smooth.len() - 1) as f64;
        let mut out = Vec::with_capacity((end / self.step) as usize + 1);
        while self.spot < end {
            let low = self.spot as usize;
            let part = (self.spot - low as f64) as f32;
            out.push(smooth[low] + (smooth[low + 1] - smooth[low]) * part);
            self.spot += self.step;
        }
        self.spot -= end;
        self.last = *smooth.last().unwrap();
        out
    }
}

pub fn loudness(block: &[f32]) -> f32 {
    (block.iter().map(|one| one * one).sum::<f32>() / block.len().max(1) as f32).sqrt()
}

fn record(device: &Device, mut take: impl FnMut(Vec<f32>) + Send + 'static) -> Res<(Stream, Arc<AtomicBool>)> {
    let held = if device.supports_input() { device.default_input_config() } else { device.default_output_config() }.map_err(trouble)?;
    let (config, format): (StreamConfig, SampleFormat) = (held.config(), held.sample_format());
    let (channels, mut slower) = (config.channels.max(1) as usize, Slower::new(config.sample_rate as usize));
    let gone = Arc::new(AtomicBool::new(false));
    let told = gone.clone();
    let failed = move |error: cpal::Error| {
        if !matches!(error.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged) {
            told.store(true, Ordering::Relaxed);
        }
    };
    let mut mixed = move |all: &mut dyn Iterator<Item = f32>| {
        let all: Vec<f32> = all.collect();
        take(slower.feed(&all.chunks_exact(channels).map(|one| one.iter().sum::<f32>() / channels as f32).collect::<Vec<_>>()));
    };
    macro_rules! open {
        ($($kind:ident $sample:ty),*) => {
            match format {
                $(SampleFormat::$kind => device.build_input_stream(config, move |data: &[$sample], _: &_| mixed(&mut data.iter().map(|one| f32::from_sample_(*one))), failed, None),)*
                _ => return wrong("This microphone uses a sound format I don't know"),
            }
        };
    }
    let stream = open!(F32 f32, I16 i16, I32 i32, U16 u16, U8 u8, I8 i8, F64 f64, I24 cpal::I24).map_err(trouble)?;
    stream.play().map_err(trouble)?;
    Ok((stream, gone))
}

#[derive(Default)]
struct Blocks(Vec<f32>);

impl Blocks {
    fn feed(&mut self, sound: Vec<f32>, mut each: impl FnMut(Vec<f32>)) {
        self.0.extend(sound);
        while self.0.len() >= BLOCK {
            let rest = self.0.split_off(BLOCK);
            each(std::mem::replace(&mut self.0, rest));
        }
    }
}

pub struct Microphone {
    heard: Receiver<Vec<f32>>,
    gone: Arc<AtomicBool>,
    _stream: Stream,
}

impl Microphone {
    pub fn open(name: &str) -> Res<Self> {
        let host = host();
        let named = if name.is_empty() { None } else { host.input_devices().map_err(trouble)?.find(|one| name_of(one) == name) };
        let Some(device) = named.or_else(|| host.default_input_device()) else {
            return wrong("I can't find a microphone");
        };
        let (sender, heard) = channel();
        let mut blocks = Blocks::default();
        let (stream, gone) = record(&device, move |sound| blocks.feed(sound, |block| {
            let _ = sender.send(block);
        }))?;
        Ok(Self { heard, gone, _stream: stream })
    }

    pub fn next(&self) -> Res<Vec<f32>> {
        for _ in 0..12 {
            if self.gone.load(Ordering::Relaxed) {
                break;
            }
            if let Ok(block) = self.heard.recv_timeout(Duration::from_millis(250)) {
                return Ok(block);
            }
        }
        wrong("The microphone stopped sending sound")
    }
}

#[derive(Default)]
struct Past {
    blocks: VecDeque<(Instant, Vec<f32>, f32)>,
    loudest: f32,
}

pub struct Desktop {
    heard: Mutex<Receiver<Vec<f32>>>,
    silence: Mutex<usize>,
    past: Arc<Mutex<Past>>,
    gone: Arc<AtomicBool>,
}

pub struct Loop {
    pub desktop: Arc<Desktop>,
    pub speaker: String,
    _stream: Stream,
}

fn loop_device(host: &Host) -> Option<Device> {
    let speaker = host.default_output_device()?;
    if cfg!(target_os = "linux") {
        let wanted = format!("{}.monitor", speaker.id().ok()?.id());
        return host.input_devices().ok()?.find(|one| one.id().is_ok_and(|held| held.id() == wanted));
    }
    Some(speaker)
}

impl Desktop {
    fn made() -> (Sender<Vec<f32>>, Self) {
        let (sender, heard) = channel();
        (sender, Self { heard: Mutex::new(heard), silence: Mutex::new(0), past: Arc::default(), gone: Arc::default() })
    }

    fn feeder(&self, sender: Sender<Vec<f32>>) -> impl FnMut(Vec<f32>) + Send + 'static {
        let (past, mut blocks) = (self.past.clone(), Blocks::default());
        move |sound| blocks.feed(sound, |block| {
            let level = loudness(&block);
            let mut held = past.lock().unwrap_or_else(|held| held.into_inner());
            held.loudest = held.loudest.max(level);
            held.blocks.push_back((Instant::now(), block.clone(), level));
            if held.blocks.len() > KEPT * RATE / BLOCK {
                held.blocks.pop_front();
            }
            drop(held);
            let _ = sender.send(block);
        })
    }

    pub fn open() -> Res<Loop> {
        let host = host();
        let Some(device) = loop_device(&host) else { return wrong("I can't hear what this computer plays") };
        let (sender, mut desktop) = Self::made();
        let (stream, gone) = record(&device, desktop.feeder(sender))?;
        desktop.gone = gone;
        Ok(Loop { desktop: Arc::new(desktop), speaker: speaker(), _stream: stream })
    }

    pub fn next(&self) -> Res<Vec<f32>> {
        let mut silence = self.silence.lock().unwrap_or_else(|held| held.into_inner());
        if *silence > 0 {
            *silence -= 1;
            return Ok(vec![0.0; BLOCK]);
        }
        let heard = self.heard.lock().unwrap_or_else(|held| held.into_inner());
        Ok(heard.recv_timeout(Duration::from_millis(300)).unwrap_or_else(|_| {
            *silence = 7;
            vec![0.0; BLOCK]
        }))
    }

    pub fn working(&self) -> bool {
        !self.gone.load(Ordering::Relaxed)
    }

    pub fn loudest(&self) -> f32 {
        self.past.lock().unwrap_or_else(|held| held.into_inner()).loudest
    }

    pub fn between(&self, start: Instant, end: Instant) -> Option<Vec<f32>> {
        let past = self.past.lock().unwrap_or_else(|held| held.into_inner());
        let blocks: Vec<_> = past.blocks.iter().filter(|one| start <= one.0 && one.0 <= end).collect();
        (blocks.iter().filter(|one| one.2 > 0.003).count() >= 5).then(|| blocks.iter().flat_map(|one| one.1.iter().copied()).collect())
    }
}

fn play_on(device: &Device, rate: Option<u32>, mut fill: impl FnMut(&mut [f32], usize, u32) + Send + 'static) -> Res<(Stream, u32)> {
    fn fitted<T: SizedSample + FromSample<f32>>(device: &Device, config: StreamConfig, mut fill: impl FnMut(&mut [f32], usize, u32) + Send + 'static) -> Result<Stream, cpal::Error> {
        let mut plain = Vec::new();
        device.build_output_stream(config, move |out: &mut [T], _: &_| {
            plain.clear();
            plain.resize(out.len(), 0.0);
            fill(&mut plain, config.channels as usize, config.sample_rate);
            for (into, one) in out.iter_mut().zip(&plain) {
                *into = T::from_sample_(*one);
            }
        }, |_| {}, None)
    }
    let held = device.default_output_config().map_err(trouble)?;
    let mut config = held.config();
    config.sample_rate = rate.unwrap_or(config.sample_rate);
    let (config, each) = (config, move |out: &mut [f32], channels: usize, rate: u32| fill(out, channels, rate));
    let stream = match held.sample_format() {
        SampleFormat::F32 => fitted::<f32>(device, config, each),
        SampleFormat::I16 => fitted::<i16>(device, config, each),
        SampleFormat::I32 => fitted::<i32>(device, config, each),
        SampleFormat::I24 => fitted::<cpal::I24>(device, config, each),
        SampleFormat::U8 => fitted::<u8>(device, config, each),
        _ => return wrong("This speaker uses a sound format I don't know"),
    }.map_err(trouble)?;
    stream.play().map_err(trouble)?;
    Ok((stream, config.sample_rate))
}

pub const REACH: usize = 8;

static PULSE: LazyLock<Vec<f32>> = LazyLock::new(|| {
    (0..=REACH * 256).map(|at| {
        let far = at as f64 / 256.0;
        let turn = std::f64::consts::PI * far;
        if far == 0.0 { 1.0 } else { (turn.sin() / turn * (0.5 + 0.5 * (turn / REACH as f64).cos())) as f32 }
    }).collect()
});

pub fn between(sound: &VecDeque<f32>, spot: f64) -> f32 {
    let low = spot as usize;
    (low.saturating_sub(REACH - 1)..(low + REACH + 1).min(sound.len())).map(|at| sound[at] * PULSE[((at as f64 - spot).abs() * 256.0).round().min(PULSE.len() as f64 - 1.0) as usize]).sum()
}

pub struct Player {
    speaker: String,
    _stream: Option<Stream>,
}

impl Player {
    pub fn open(fill: impl FnMut(&mut [f32], usize, u32) + Send + 'static) -> Res<Self> {
        let Some(device) = host().default_output_device() else { return wrong("I can't find a speaker") };
        let (stream, _) = play_on(&device, None, fill)?;
        Ok(Self { speaker: speaker(), _stream: Some(stream) })
    }

    pub fn fits(&self) -> bool {
        self._stream.is_none() || self.speaker == speaker()
    }

    #[cfg(test)]
    pub fn silent() -> Self {
        Self { speaker: String::new(), _stream: None }
    }
}

pub struct Tap {
    heard: Arc<Mutex<VecDeque<f32>>>,
    gone: Arc<AtomicBool>,
    speaker: String,
    _stream: Stream,
}

impl Tap {
    pub fn open() -> Res<Self> {
        let host = host();
        let Some(device) = loop_device(&host) else { return wrong("I can't hear what this computer plays") };
        let heard: Arc<Mutex<VecDeque<f32>>> = Arc::default();
        let into = heard.clone();
        let (stream, gone) = record(&device, move |sound| {
            let mut held = into.lock().unwrap_or_else(|held| held.into_inner());
            held.extend(sound);
            let extra = held.len().saturating_sub(RATE);
            held.drain(..extra);
        })?;
        Ok(Self { heard, gone, speaker: speaker(), _stream: stream })
    }

    pub fn take(&self) -> Vec<f32> {
        self.heard.lock().unwrap_or_else(|held| held.into_inner()).drain(..).collect()
    }

    pub fn fits(&self) -> bool {
        !self.gone.load(Ordering::Relaxed) && self.speaker == speaker()
    }
}

pub fn headset(microphone: &str) -> Option<Device> {
    let host = host();
    let name = if microphone.is_empty() { name_of(&host.default_input_device()?) } else { microphone.to_string() };
    let maker = name.find('(').and_then(|at| name.rfind(')').filter(|end| *end > at).map(|end| name[at..=end].to_string()));
    let fits = maker.and_then(|maker| host.output_devices().ok()?.find(|one| name_of(one).contains(&maker)));
    fits.or_else(|| host.default_output_device())
}

pub struct Awake(#[allow(dead_code)] Option<Stream>);

pub fn kept_awake(microphone: &str) -> Awake {
    let mut played = 0u32;
    Awake(headset(microphone).and_then(|device| play_on(&device, None, move |out, channels, rate| {
        for frame in out.chunks_mut(channels) {
            frame.fill(AWAKE_LEVEL * (2.0 * std::f32::consts::PI * AWAKE_TONE * played as f32 / rate as f32).sin());
            played = (played + 1) % rate;
        }
    }).ok()).map(|made| made.0))
}

pub fn play(sound: Vec<f32>, rate: u32) {
    std::thread::spawn(move || {
        let device = host().default_output_device()?;
        let long = Duration::from_secs_f64(sound.len() as f64 / rate as f64 + 0.4);
        let mut spot = 0.0f64;
        let _made = play_on(&device, None, move |out, channels, own| {
            for frame in out.chunks_mut(channels) {
                let low = spot as usize;
                let at = |place: usize| sound.get(place).copied().unwrap_or(0.0);
                frame.fill(at(low) + (at(low + 1) - at(low)) * (spot - low as f64) as f32);
                spot += rate as f64 / own as f64;
            }
        }).ok()?;
        std::thread::sleep(long);
        Some(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: usize, height: f64, seconds: f64) -> Vec<f32> {
        (0..(rate as f64 * seconds) as usize).map(|at| (2.0 * std::f64::consts::PI * height * at as f64 / rate as f64).sin() as f32).collect()
    }

    #[test]
    fn sound_is_slowed_without_changing_its_pitch() {
        for rate in [48_000, 44_100, 8_000] {
            let mut slower = Slower::new(rate);
            let out: Vec<f32> = tone(rate, 440.0, 1.0).chunks(rate / 30).flat_map(|part| slower.feed(part)).collect();
            assert!((out.len() as i64 - 16_000).abs() < 60, "{rate}: {}", out.len());
            let crossings = out[200..].windows(2).filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0).count();
            assert!((432..=436).contains(&crossings), "{rate}: {crossings}");
            let loud = loudness(&out[200..]);
            assert!((loud - 0.707).abs() < 0.03, "{rate}: {loud}");
        }
        let mut slower = Slower::new(48_000);
        let loud = loudness(&slower.feed(&tone(48_000, 11_000.0, 0.5))[200..]);
        assert!(loud < 0.02, "{loud}");
    }

    #[test]
    fn desktop_sound_comes_in_blocks_with_silence_between() {
        let (sender, desktop) = Desktop::made();
        let mut feed = desktop.feeder(sender);
        let start = Instant::now();
        feed(vec![0.5; 700]);
        assert_eq!(desktop.next().unwrap(), vec![0.5; BLOCK]);
        assert_eq!(desktop.next().unwrap(), vec![0.0; BLOCK]);
        feed(vec![0.5; BLOCK * 5]);
        assert!((0..7).all(|_| desktop.next().unwrap()[0] == 0.0));
        assert_eq!(desktop.next().unwrap()[0], 0.5);
        assert_eq!(desktop.between(start, Instant::now()).unwrap().len(), BLOCK * 6);
        assert!(desktop.between(Instant::now(), Instant::now()).is_none() && desktop.loudest() == 0.5);
    }

    #[test]
    #[ignore = "needs sound devices"]
    fn real_devices_can_be_heard() {
        println!("microphones {:?}\nspeaker {}", microphones(), speaker());
        if let Ok(ear) = Microphone::open("") {
            println!("microphone level {}", loudness(&ear.next().unwrap()));
        }
        let heard = Desktop::open().unwrap();
        play(tone(48_000, 440.0, 0.8).into_iter().map(|one| one * 0.02).collect(), 48_000);
        std::thread::sleep(Duration::from_millis(1500));
        println!("desktop loudest {}", heard.desktop.loudest());
        assert!(heard.desktop.loudest() > 0.001 && heard.desktop.working());
    }
}
