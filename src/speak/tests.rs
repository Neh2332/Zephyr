use super::*;

struct Tone(Arc<Mutex<Vec<String>>>);

impl Talker for Tone {
    fn voice(&mut self, _: &str) -> Res<()> {
        Ok(())
    }
    fn say(&mut self, text: &str, each: &mut dyn FnMut(&[f32]) -> bool) -> Res<()> {
        held(&self.0).push(text.into());
        let lead = vec![0.0; 1920];
        let sound = vec![0.5; 1920];
        let _ = each(&lead) && (0..5).all(|_| each(&sound));
        Ok(())
    }
}

pub(crate) fn mouth() -> (Mouth, Arc<Mutex<Vec<String>>>) {
    let said: Arc<Mutex<Vec<String>>> = Arc::default();
    let talker = Tone(said.clone());
    (Mouth::with(move || Ok(Box::new(talker)), Box::new(|| true), || Box::new(|_| Ok(Player::silent()))).unwrap(), said)
}

pub(crate) fn wait_until(done: impl Fn() -> bool) {
    let began = Instant::now();
    while !done() && began.elapsed().as_secs() < 5 {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(done());
}

pub(crate) fn play(mouth: &Mouth, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames * 2];
    held(&mouth.line).fill(&mut out, 2, 48_000);
    out
}

#[test]
fn speech_starts_at_the_first_sound_and_remembers_its_own_words() {
    let (mouth, said) = mouth();
    let before = Instant::now();
    mouth.say("Your meeting with the design team starts at ten.");
    wait_until(|| held(&mouth.line).making == 0);
    assert_eq!(held(&said).len(), 1);
    let sound = play(&mouth, 4800);
    assert!(sound[1200..8000].iter().all(|one| *one > 0.4), "{:?}", &sound[1200..1210]);
    assert!(mouth.first_sound().is_some());
    let now = Instant::now();
    assert!(mouth.is_own("meeting with the design team", before, now) && mouth.spoke_during(before, now));
    assert!(!mouth.is_own("open notepad", before, now) && !mouth.is_own("Zephyr, start the design meeting", before, now) && !mouth.is_own("stop", before, now));
    while mouth.speaking() {
        play(&mouth, 4800);
    }
    let later = Instant::now() + Duration::from_secs(3);
    assert!(!mouth.is_own("meeting with the design team", later, later));
}

#[test]
fn talking_over_it_fades_it_out_and_the_next_answer_is_whole() {
    let (mouth, _) = mouth();
    mouth.say("One.");
    wait_until(|| held(&mouth.line).making == 0);
    play(&mouth, 1000);
    mouth.hush();
    let sound = play(&mouth, 2000);
    let steps = sound.as_chunks::<2>().0.windows(2).map(|pair| (pair[1][0] - pair[0][0]).abs()).fold(0.0, f32::max);
    assert!(steps < 0.01 && sound[3990] == 0.0 && !mouth.speaking(), "{steps}");
    mouth.say("Two.");
    wait_until(|| held(&mouth.line).making == 0);
    assert!(play(&mouth, 2000)[3000] > 0.4);
}

#[test]
fn only_what_is_worth_hearing_is_said() {
    let long = "This is one sentence of a long answer. ".repeat(20);
    for (text, wanted) in [
        ("**Paris** is the [capital](https://x.com/a).", "Paris is the capital."),
        ("- First thing\n- Second thing", "First thing. Second thing"),
        ("See https://www.example.com/a/b?c=1 now", "See example.com now"),
        ("```\nlet a = 1;\n```", ""),
        ("It costs $5.50 — that's 20% off.", "It costs $5.50 that's 20% off."),
    ] {
        assert_eq!(aloud(text), wanted);
    }
    let short = aloud(&long);
    assert!(short.ends_with("answer. The rest is on your screen.") && short.len() < 470);
    assert_eq!(whole_sentences("Dr. Lee said 3.5 is fine. It is"), "Dr. Lee said 3.5 is fine.");
    assert_eq!(whole_sentences("ignore"), "");
}

#[test]
#[ignore = "speaks aloud with the real voice"]
fn real_voice_answers_at_once() {
    if !crate::fetch::missing(&folder(), &MODEL).is_empty() {
        crate::fetch::fetch(&folder(), &MODEL, &|_| {}).unwrap();
    }
    let began = Instant::now();
    let mouth = Mouth::open(Box::new(|| true)).unwrap();
    println!("loaded in {:?}", began.elapsed());
    mouth.voice("Easton");
    mouth.ready();
    std::thread::sleep(Duration::from_secs(2));
    held(&mouth.line).quieter = true;
    for text in ["The capital of Australia is Canberra.", "You have three meetings today.", "Which folder?", "It's done."] {
        mouth.say(text);
        mouth.quieter(true);
        while mouth.speaking() {
            std::thread::sleep(Duration::from_millis(5));
        }
        println!("{text} first sound {:?}", mouth.first_sound());
        std::thread::sleep(Duration::from_millis(300));
    }
}

pub(crate) fn playing(mouth: &Mouth) {
    wait_until(|| held(&mouth.line).making == 0);
    play(mouth, 4800);
}
