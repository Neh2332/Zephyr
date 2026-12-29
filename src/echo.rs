use std::collections::VecDeque;

use sonora::config::{EchoCanceller, EchoCanceller3Config};
use sonora::{AudioProcessing, Config, StreamConfig};

use crate::sound::{RATE, Tap, loudness};

const FRAME: usize = RATE / 100;
const LAG: usize = FRAME * 2 + FRAME / 5;
const DRIFT: usize = FRAME * 3;
const LOOK: usize = 64;
const WINDOW: usize = RATE / 2;
const LATEST: usize = RATE / 8;
const LEAKS: f32 = 0.16;
const SEALED: f32 = 0.09;
const AUDIBLE: f32 = 0.003;

fn leak(mine: &[f32], played: &[f32]) -> f32 {
    let sharper = |sound: &[f32]| sound.windows(2).map(|pair| pair[1] - pair[0]).collect::<Vec<_>>();
    let (mine, played) = (sharper(mine), sharper(played));
    let long = mine.len().min(played.len());
    let heard = &mine[LATEST..long];
    let power = |sound: &[f32]| sound.iter().map(|one| one * one).sum::<f32>();
    let whole = (power(heard) * power(&played[..long])).sqrt();
    if whole == 0.0 {
        return 0.0;
    }
    let product = |late: usize| {
        let other = &played[LATEST - late..long - late];
        heard.as_chunks::<8>().0.iter().zip(other.as_chunks::<8>().0).fold([0.0; 8], |mut sum, (one, two)| {
            (0..8).for_each(|at| sum[at] += one[at] * two[at]);
            sum
        }).iter().sum::<f32>()
    };
    (0..LATEST).map(|late| product(late).abs()).fold(0.0, f32::max) / whole
}

pub struct Canceller {
    engine: AudioProcessing,
    mine: VecDeque<f32>,
    played: VecDeque<f32>,
    clean: VecDeque<f32>,
    silent: bool,
    past: (Vec<f32>, Vec<f32>),
    leaks: Option<bool>,
}

fn engine() -> AudioProcessing {
    let mut tuned = EchoCanceller3Config::default();
    let near = &mut tuned.suppressor;
    (near.nearend_tuning.mask_lf.enr_transparent, near.nearend_tuning.mask_lf.enr_suppress) = (2.0, 3.0);
    (near.nearend_tuning.mask_hf.enr_transparent, near.nearend_tuning.mask_hf.enr_suppress) = (0.6, 1.2);
    (near.dominant_nearend_detection.enr_threshold, near.dominant_nearend_detection.trigger_threshold) = (0.6, 3);
    let how = StreamConfig::new(RATE as u32, 1);
    AudioProcessing::builder().config(Config { echo_canceller: Some(EchoCanceller::default()), ..Default::default() }).echo_canceller3_config(tuned).capture_config(how).render_config(how).build()
}

impl Canceller {
    pub fn new() -> Self {
        Self { engine: engine(), mine: vec![0.0; LAG].into(), played: VecDeque::new(), clean: VecDeque::new(), silent: true, past: Default::default(), leaks: None }
    }

    fn line_up(&mut self) {
        let (mine, played) = (self.mine.len(), self.played.len());
        if played > 0 && (self.silent || mine.abs_diff(played) > DRIFT) {
            if played > mine {
                self.played.drain(..played - mine);
            } else {
                (played..mine).for_each(|_| self.played.push_front(0.0));
            }
        }
        self.silent = played == 0;
    }

    fn measure(&mut self, mine: &[f32], played: &[f32]) {
        let (heard, sent) = &mut self.past;
        heard.extend(mine);
        sent.extend(played);
        if heard.len() < WINDOW + LATEST {
            return;
        }
        if loudness(sent) > AUDIBLE {
            let found = leak(heard, sent);
            if found > LEAKS {
                self.leaks = Some(true);
            } else if found < SEALED {
                self.leaks = Some(false);
            }
        }
        for one in [heard, sent] {
            one.drain(..WINDOW);
        }
    }

    pub fn feed(&mut self, mine: &[f32], played: &[f32]) -> Vec<f32> {
        self.mine.extend(mine);
        self.played.extend(played);
        self.line_up();
        let (mut out, mut unused) = ([0.0; FRAME], [0.0; FRAME]);
        while self.mine.len() >= FRAME {
            let heard: Vec<f32> = self.mine.drain(..FRAME).collect();
            let played: Vec<f32> = (0..FRAME).map(|_| self.played.pop_front().unwrap_or(0.0)).collect();
            self.measure(&heard, &played);
            let worked = self.engine.process_render_f32(&[&played], &mut [&mut unused]).is_ok() && self.engine.process_capture_f32(&[&heard], &mut [&mut out]).is_ok();
            self.clean.extend(if worked && self.leaks != Some(false) { &out[..] } else { &heard[..] });
        }
        self.clean.drain(..mine.len().min(self.clean.len())).collect()
    }
}

pub struct Cleaner {
    canceller: Canceller,
    tap: Option<Tap>,
    fed: usize,
}

impl Cleaner {
    pub fn new() -> Self {
        Self { canceller: Canceller::new(), tap: Tap::open().ok(), fed: 0 }
    }

    pub fn clean(&mut self, block: &[f32]) -> Vec<f32> {
        self.fed += 1;
        if self.fed.is_multiple_of(LOOK) && self.tap.as_ref().is_none_or(|tap| !tap.fits()) {
            (self.tap, self.canceller) = (Tap::open().ok(), Canceller::new());
        }
        let played = self.tap.as_ref().map(Tap::take).unwrap_or_default();
        self.canceller.feed(block, &played)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::sound::{BLOCK, loudness};
    use crate::speak::spoken_by;
    use crate::voice::{Ears, Voice};

    fn hiss(at: usize) -> f32 {
        let mut mixed = (at as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        mixed = (mixed ^ mixed >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed >> 40 & 0xffff) as f32 / 65_536.0 - 0.5) * 2.0
    }

    fn in_room(sound: &[f32], loud: f32) -> Vec<f32> {
        let echoes = [(640, 1.0), (811, 0.5), (1203, -0.35), (1999, 0.22), (3011, 0.12), (4507, -0.06)];
        (0..sound.len()).map(|at| echoes.iter().map(|(late, share)| if at >= *late { sound[at - late] * share * loud } else { 0.0 }).sum()).collect()
    }

    fn cleaned(mine: &[f32], played: &[f32]) -> Vec<f32> {
        let mut canceller = Canceller::new();
        mine.chunks_exact(BLOCK).zip(played.chunks_exact(BLOCK)).flat_map(|(mine, played)| {
            let out = canceller.feed(mine, played);
            assert_eq!(out.len(), BLOCK);
            out
        }).collect()
    }

    #[test]
    fn what_the_speakers_play_is_taken_out_of_the_microphone() {
        let noise: Vec<f32> = (0..RATE * 6).map(|at| hiss(at) * 0.3 * (0.6 + 0.4 * (at as f32 / 3000.0).sin())).collect();
        let heard = in_room(&noise, 0.4);
        let clean = cleaned(&heard, &noise);
        let (before, after) = (loudness(&heard[RATE * 4..]), loudness(&clean[RATE * 4..]));
        assert!(after < before * 0.3, "{before} {after}");
        let quiet = vec![0.0; noise.len()];
        let kept = cleaned(&noise, &quiet);
        assert!((loudness(&kept[RATE..]) / loudness(&noise[RATE..]) - 1.0).abs() < 0.15);
    }

    #[test]
    fn a_headset_is_left_alone_and_a_speaker_is_noticed() {
        let voice = |step: usize| (0..RATE * 2).map(|at| hiss(at + step * 700_001) * 0.2).collect::<Vec<f32>>();
        let (reply, mine) = (voice(1), voice(3));
        assert!(leak(&in_room(&reply, 0.3)[..WINDOW + LATEST], &reply[..WINDOW + LATEST]) > 0.5);
        assert!(leak(&mine[..WINDOW + LATEST], &reply[..WINDOW + LATEST]) < SEALED);
        let kept = cleaned(&mine, &reply);
        assert!((loudness(&kept[RATE..]) / loudness(&mine[RATE..]) - 1.0).abs() < 0.01);
    }

    #[test]
    #[ignore = "measures time"]
    fn cleaning_costs_little() {
        let sound: Vec<f32> = (0..RATE * 10).map(|at| hiss(at) * 0.2).collect();
        let began = std::time::Instant::now();
        cleaned(&in_room(&sound, 0.4), &sound);
        println!("{:?} for ten seconds of sound", began.elapsed());
    }

    struct Quiet;
    impl Ears for Quiet {}

    #[test]
    #[ignore = "needs the speech models"]
    fn real_speech_is_understood_over_its_own_voice() {
        let mut voice = Voice::new(Arc::new(Quiet)).unwrap();
        let reply = spoken_by("Easton", "The capital of Australia is Canberra. It was picked in 1908 as a compromise between Sydney and Melbourne, and Parliament moved there in 1927. It has about half a million people.");
        let orders = ["Open Notepad and turn the volume down.", "What about New Zealand?"];
        let mut hear = |sound: Vec<f32>| {
            let left = Arc::new(std::sync::Mutex::new(sound.chunks_exact(BLOCK).map(<[f32]>::to_vec).collect::<VecDeque<_>>()));
            let feed = left.clone();
            voice.source = Box::new(move |_| {
                let feed = feed.clone();
                Ok(Box::new(move || Ok(feed.lock().unwrap().pop_front().unwrap_or(vec![0.0; BLOCK]))))
            });
            let mut all = Vec::new();
            while !left.lock().unwrap().is_empty() {
                all.push(voice.listen(&|| false).unwrap());
            }
            all.retain(|one| !one.is_empty());
            all.join(" / ")
        };
        for loud in [0.15, 0.6] {
            let echo = in_room(&reply, loud);
            println!("speakers at {loud}: alone, before {:?} after {:?}", hear(echo.clone()), hear(cleaned(&echo, &reply)));
            for order in orders {
                let order = spoken_by("Micah", order);
                let mixed: Vec<f32> = echo.iter().enumerate().map(|(at, one)| one + if at >= RATE * 3 { order.get(at - RATE * 3).copied().unwrap_or(0.0) } else { 0.0 }).collect();
                let headphones: Vec<f32> = mixed.iter().zip(&echo).map(|(one, echo)| one - echo).collect();
                println!("  over it: before {:?}\n           after {:?}\n           headphones {:?}", hear(mixed.clone()), hear(cleaned(&mixed, &reply)), hear(cleaned(&headphones, &reply)));
            }
        }
    }
}
