use std::sync::mpsc::channel;

use super::*;

#[derive(Default)]
struct Told {
    talking: Mutex<Vec<bool>>,
    parts: Mutex<Vec<String>>,
    follows: bool,
    simple: bool,
}

impl Ears for Told {
    fn talking(&self, on: bool) {
        held(&self.talking).push(on);
    }
    fn partly(&self, text: String) {
        held(&self.parts).push(text);
    }
    fn follows(&self) -> bool {
        self.follows
    }
    fn simple(&self, text: &str) -> bool {
        self.simple && text == "Open Notepad."
    }
}

struct Chances;

impl Detector for Chances {
    fn reset(&mut self) {}
    fn feed(&mut self, chunk: &[f32]) -> Vec<f32> {
        vec![chunk[0]]
    }
}

#[derive(Default)]
struct Script {
    sizes: Mutex<Vec<usize>>,
    slow: u64,
    french: bool,
}

impl Reader for Script {
    fn quick(&self, audio: &[f32], _: &[String]) -> String {
        std::thread::sleep(Duration::from_millis(self.slow));
        let many = audio.len() / 512;
        held(&self.sizes).push(many);
        format!("{many}")
    }
    fn sharp(&self) -> bool {
        self.french
    }
    fn closely(&self, _: &[f32], language: &str) -> String {
        format!("ouvre Paint {language}")
    }
    fn detector(&self) -> Res<Box<dyn Detector>> {
        Ok(Box::new(Chances))
    }
}

fn made(ears: Told, reader: Script) -> (Voice, Arc<Told>, Arc<Script>) {
    let (ears, reader) = (Arc::new(ears), Arc::new(reader));
    let voice = Voice::with(ears.clone(), reader.clone()).unwrap();
    held(&voice.manner).tidy = false;
    (voice, ears, reader)
}

fn spoken(voice: &Voice, parts: &[(f32, usize)], forever: bool, pace: u64) -> (String, usize) {
    let mut fed = parts.iter().flat_map(|(chance, count)| std::iter::repeat_n(*chance, *count));
    let mut used = 0;
    let text = voice.until_quiet(&mut || {
        std::thread::sleep(Duration::from_micros(pace));
        used += 1;
        Ok(vec![fed.next().expect("more sound"); 512])
    }, &|| false, forever).unwrap();
    (text, used)
}

#[test]
fn listening_ends_after_silence_and_starts_writing_early() {
    for (parts, forever, used, sizes) in [
        (vec![(0.9, 30), (0.0, 100)], false, 55, vec![37]),
        (vec![(0.9, 30), (0.0, 15), (0.9, 30), (0.0, 100)], false, 100, vec![37, 82]),
        (vec![(0.0, 3000), (0.9, 30), (0.0, 100)], true, 3055, vec![57]),
    ] {
        let (voice, _, reader) = made(Told::default(), Script::default());
        let (text, many) = spoken(&voice, &parts, forever, 0);
        assert_eq!((many, &*held(&reader.sizes)), (used, &sizes));
        assert_eq!(text, sizes.last().unwrap().to_string());
    }
    let (voice, ..) = made(Told::default(), Script::default());
    assert_eq!(spoken(&voice, &[(0.0, 400)], false, 0).0, "");
}

#[test]
fn the_talking_view_follows_your_voice() {
    let (voice, told, _) = made(Told::default(), Script::default());
    spoken(&voice, &[(0.9, 2), (0.0, 100)], false, 0);
    assert_eq!(std::mem::take(&mut *held(&told.talking)), [false]);
    spoken(&voice, &[(0.0, 20), (0.9, 30), (0.0, 100)], false, 0);
    assert_eq!(*held(&told.talking), [true, false]);
}

#[test]
fn words_are_passed_on_while_talking() {
    let (voice, told, _) = made(Told { follows: true, ..Default::default() }, Script::default());
    spoken(&voice, &[(0.9, 100), (0.0, 60)], false, 500);
    let sizes: Vec<usize> = held(&told.parts).iter().map(|one| one.parse().unwrap()).collect();
    assert!(sizes.len() >= 6 && sizes.is_sorted() && *sizes.last().unwrap() <= 104, "{sizes:?}");
    let (voice, told, _) = made(Told::default(), Script::default());
    spoken(&voice, &[(0.9, 100), (0.0, 60)], false, 500);
    assert!(held(&told.parts).is_empty());
}

#[test]
fn a_slow_pc_stops_reading_early() {
    let (mut voice, told, _) = made(Told { follows: true, ..Default::default() }, Script { slow: 30, ..Default::default() });
    voice.hurried = 0.01;
    spoken(&voice, &[(0.9, 200), (0.0, 60)], false, 500);
    assert_eq!(held(&told.parts).len(), 2);
}

#[test]
fn call_audio_is_followed_without_the_talking_view() {
    let (voice, told, _) = made(Told::default(), Script { french: true, ..Default::default() });
    for (closely, wanted) in [(true, "ouvre Paint en"), (false, "91")] {
        let mut fed = [0.0, 0.9, 0.9, 0.0].into_iter().flat_map(|chance| std::iter::repeat_n(chance, 30));
        let text = voice.follow_once(&mut || Ok(vec![fed.next().unwrap(); 512]), closely, &|| false, &mut Chances, &|_| {}).unwrap();
        assert_eq!((text.as_str(), held(&told.talking).len()), (wanted, 0));
    }
}

#[test]
fn another_language_only_uses_the_model_that_knows_it() {
    let (voice, _, reader) = made(Told::default(), Script { french: true, ..Default::default() });
    held(&voice.manner).language = "fr".into();
    let manner = voice.manner();
    let reading = voice.start_reading(vec![0.0; 512].into(), &manner);
    assert_eq!(voice.settle(&reading, &[]), "ouvre Paint fr");
    assert!(held(&reader.sizes).is_empty());
}

#[test]
fn an_unfinished_sentence_gets_more_time() {
    let reading = |text: &str, sharp: bool, ended: bool| Reading { quick: Later::ready(text.into()), sharp: sharp.then(|| Later::ready(text.into())), turn: Some(Later::ready(Some(ended))) };
    let (voice, ..) = made(Told::default(), Script::default());
    assert!(voice.enough(Some(&reading("Open Notepad.", true, true)), 0.5, 0.8));
    let (voice, ..) = made(Told { simple: true, ..Default::default() }, Script::default());
    assert!(voice.enough(Some(&reading("Open Notepad.", false, true)), 0.2, 0.8));
    assert!(!voice.enough(Some(&reading("Open Notepad.", false, false)), 0.5, 0.8));
    assert!(!voice.enough(Some(&reading("Type this in", false, true)), 0.3, 0.8));
    assert!(!voice.enough(Some(&reading("Open Notepad and type", false, false)), 1.0, 0.8));
    assert!(!voice.enough(Some(&reading("Open Notepad and", false, true)), 1.0, 0.8));
    assert!(voice.enough(Some(&reading("Open Notepad and", false, true)), 1.5, 0.8));
    let waiting = Reading { quick: Later::never(), sharp: None, turn: Some(Later::ready(Some(true))) };
    assert!(!voice.enough(Some(&waiting), 0.79, 0.8) && voice.enough(Some(&waiting), 0.8, 0.8));
}

#[test]
#[ignore = "needs the speech models and a 16 kHz wav in ZEPHYR_SPEECH"]
fn real_speech_is_understood() {
    let bytes = std::fs::read(std::env::var("ZEPHYR_SPEECH").unwrap()).unwrap();
    let audio: Vec<f32> = bytes[44..].as_chunks::<2>().0.iter().map(|one| i16::from_le_bytes(*one) as f32 / 32768.0).collect();
    let start = Instant::now();
    let voice = Voice::new(Arc::new(Told::default())).unwrap();
    println!("started in {:?} on {:?}", start.elapsed(), transcribe_cpp::devices().iter().map(|one| format!("{one:?}")).collect::<Vec<_>>());
    let start = Instant::now();
    println!("quick {:?} in {:?}", voice.words_in(audio.clone(), false), start.elapsed());
    println!("sharp {}", voice.sharpen(true));
    let start = Instant::now();
    println!("close {:?} in {:?}", voice.words_in(audio.clone(), true), start.elapsed());
    for closely in [false, true] {
        let mut took: Vec<f64> = (0..15).map(|_| {
            let start = Instant::now();
            voice.words_in(audio.clone(), closely);
            start.elapsed().as_secs_f64() * 1000.0
        }).collect();
        took.sort_by(f64::total_cmp);
        println!("closely {closely}: {:.0} ms, worst {:.0} ms", took[7], took[14]);
    }
    println!("timed {:?}", voice.timed(&audio).into_iter().take(3).collect::<Vec<_>>());
    let (sender, sound) = channel();
    for block in audio.as_chunks::<512>().0.iter().map(|one| one.to_vec()).chain(std::iter::repeat_n(vec![0.0; 512], 100)) {
        sender.send(block).unwrap();
    }
    let text = voice.until_quiet(&mut || Ok(sound.recv().unwrap()), &|| false, false).unwrap();
    println!("heard {text:?}, tone {:?}", held(&voice.tone).as_ref().unwrap().get());
    assert!(!text.is_empty());
}
