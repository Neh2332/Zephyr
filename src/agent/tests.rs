use std::sync::atomic::AtomicUsize;

use super::*;
use crate::alerts::Alert;
use crate::calls::Call;
use crate::os::fake::{Did, Fake, Thing};
use crate::voice::{Detector, Ears, Reader};

struct Quiet;

impl Ears for Quiet {}

impl Detector for Quiet {
    fn reset(&mut self) {}
    fn feed(&mut self, _: &[f32]) -> Vec<f32> {
        vec![0.0]
    }
}

impl Reader for Quiet {
    fn quick(&self, _: &[f32], _: &[String]) -> String {
        String::new()
    }
    fn detector(&self) -> Res<Box<dyn Detector>> {
        Ok(Box::new(Quiet))
    }
}

struct Room {
    agent: Arc<Agent>,
    os: Arc<Fake>,
    window: u64,
    ran: Arc<Mutex<Vec<(String, bool)>>>,
    busy: Arc<AtomicBool>,
    opened: Arc<AtomicUsize>,
    shown: Arc<Mutex<Vec<String>>>,
}

fn settings(changes: &[(&str, serde_json::Value)]) -> Settings {
    let mut made = Settings(store::defaults().as_object().unwrap().clone());
    changes.iter().for_each(|(key, value)| made.set(key, value.clone()));
    made
}

fn room() -> Room {
    room_with(&[])
}

fn room_with(changes: &[(&str, serde_json::Value)]) -> Room {
    let os = Fake::new();
    let window = os.open("chrome.exe", "Video - Google Chrome");
    let (ran, busy, opened, shown): (Arc<Mutex<Vec<_>>>, Arc<AtomicBool>, Arc<AtomicUsize>, Arc<Mutex<Vec<_>>>) = Default::default();
    let (runs, gate) = (ran.clone(), busy.clone());
    let run: Run = Arc::new(move |brain, text, _, job| {
        held(&runs).push((text.to_string(), job.flow.is_some()));
        while gate.load(Ordering::Relaxed) && !brain.pc.shared.stop.is_set() {
            std::thread::sleep(Duration::from_millis(2));
        }
        brain.pc.shared.stop.clear();
        Ok(format!("Did {text}"))
    });
    let told = shown.clone();
    let tell: Teller = Arc::new(move |what| {
        let line = match what {
            Tell::Pc(Show::Hide(done)) => return done.send(()).unwrap_or(()),
            Tell::Aside(done) => return done.send(()).unwrap_or(()),
            Tell::Heard(text) => format!("heard {text}"),
            Tell::Say(text) => format!("say {text}"),
            Tell::News(text) => format!("news {text}"),
            Tell::Alarm(text) => format!("alarm {text}"),
            Tell::Notice(text) => format!("notice {text}"),
            Tell::Notes { said, .. } => format!("notes {said}"),
            _ => return,
        };
        held(&told).push(line);
    });
    let agent = Agent::with(os.clone(), tell, settings(changes), run);
    *held(&agent.shared.apps) = ["Notepad", "Paint", "Firefox"].map(|name| (name.into(), name.into())).into();
    *held(&agent.shared.tempo) = 0.01;
    *held(&agent.ear) = Ear::new(std::env::temp_dir().join(format!("zephyr-ear-{}.json", crate::alerts::short_id())));
    let mut voice = Voice::with(Arc::new(Quiet), Arc::new(Quiet)).unwrap();
    let count = opened.clone();
    voice.source = Box::new(move |_| {
        count.fetch_add(1, Ordering::Relaxed);
        Ok(Box::new(|| {
            std::thread::sleep(Duration::from_millis(1));
            Ok(vec![0.0; 512])
        }))
    });
    *agent.voice.write().unwrap() = Some(Arc::new(voice));
    Room { agent, os, window, ran, busy, opened, shown }
}

fn until(what: &str, good: impl Fn() -> bool) {
    let start = Instant::now();
    while !good() {
        assert!(start.elapsed() < Duration::from_secs(5), "waited for {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

impl Room {
    fn settle(&self) {
        until("quiet hands", || {
            let (send, done) = channel();
            self.agent.hands.submit(move |_| send.send(()).unwrap_or(()));
            done.recv_timeout(Duration::from_secs(5)).unwrap();
            !self.agent.is_busy() && held(&self.agent.now).waiting.is_empty()
        });
    }

    fn began(&self) -> Vec<String> {
        self.settle();
        held(&self.ran).iter().map(|one| one.0.clone()).collect()
    }

    fn work_on(&self, text: &str) {
        self.busy.store(true, Ordering::Relaxed);
        self.agent.begin(text, Start::default());
        until("the work", || held(&self.ran).last().is_some_and(|one| one.0 == text));
    }

    fn free(&self) {
        self.busy.store(false, Ordering::Relaxed);
        self.settle();
    }

    fn waiting(&self) -> Vec<String> {
        held(&self.agent.now).waiting.iter().cloned().collect()
    }

    fn asked(&self, work: impl FnOnce(&Agent) -> bool + Send + 'static) -> std::thread::JoinHandle<bool> {
        let agent = self.agent.clone();
        let asking = std::thread::spawn(move || work(&agent));
        until("the question", || self.agent.questioned());
        asking
    }

    fn called(&self) -> Arc<Call> {
        let call = Arc::new(Call::begin(&std::env::temp_dir().join(format!("zephyr-calls-{}", crate::alerts::short_id())), "call", "Call".into()).unwrap());
        *held(&self.agent.calling) = Calling::on(call.clone());
        call
    }

    fn cancel_button(&self) {
        self.os.put(self.window, Thing { kind: "button", name: "Cancel".into(), rect: (100, 100, 200, 140), ..Default::default() });
        self.agent.hearing.store(true, Ordering::Relaxed);
        held(&self.agent.now).preview = Some(Arc::new(Preview::default()));
        held(&self.agent.now).speech_start = self.agent.eyes.speech_context();
    }

    fn clicks(&self) -> usize {
        self.settle();
        self.os.told().iter().filter(|did| matches!(did, Did::Act(name, _) if name == "Cancel")).count()
    }
}

#[test]
fn speech_starts_queues_and_stops_work() {
    let room = room();
    room.agent.on_speech("Open Notepad.");
    room.agent.on_speech("Okay.");
    assert_eq!(room.began(), ["Open Notepad."]);
    room.work_on("write a poem");
    room.agent.on_speech("Then open Paint.");
    assert_eq!(room.waiting(), ["Then open Paint."]);
    room.free();
    assert_eq!(room.began().last().unwrap(), "Then open Paint.");
    room.work_on("write a poem");
    room.agent.on_speech("Stop doing the sequence test.");
    room.settle();
    assert!(!room.agent.off.is_set());
    room.work_on("write a poem");
    room.agent.on_speech("Stop. Open Notepad instead.");
    until("the next one", || held(&room.ran).last().unwrap().0 == "Open Notepad instead");
    room.free();
    room.agent.on_speech("Stop listening.");
    assert!(room.agent.off.is_set());
}

#[test]
fn a_short_answer_counts_after_a_question() {
    let room = room();
    held(&room.agent.now).last_reply = "Should I open it?".into();
    held(&room.agent.ear).used();
    room.agent.on_speech("Yes.");
    assert_eq!(room.began(), ["Yes."]);
}

#[test]
fn overheard_talk_never_answers_an_approval() {
    let room = room();
    let asking = room.asked(|agent| agent.confirm("Press Send", ""));
    std::thread::sleep(Duration::from_millis(1150));
    room.agent.on_speech("So I told her we could meet on Tuesday.");
    assert!(!room.agent.answered.is_set() && room.waiting().is_empty());
    room.agent.on_speech("Yes.");
    assert!(asking.join().unwrap());
}

#[test]
fn talk_that_is_not_for_zephyr_is_dropped() {
    let room = room();
    for said in ["can you pass me the charger", "I don't think that's how it works", "Man, I'm so tired.", "we should probably order more of those"] {
        room.agent.on_speech(said);
    }
    assert!(room.began().is_empty());
    for said in ["yeah fill in this form", "it's too loud", "the second one", "reply to Sam and say I'll be there at five", "can you look through this page to find the price"] {
        room.agent.on_speech(said);
        room.settle();
    }
    assert_eq!(room.began().len(), 5);
    let skipped = held(&room.agent.ear).skipped.back().unwrap().clone();
    room.agent.was_mine(&skipped);
    assert_eq!(room.began().last(), Some(&skipped.text));
}

#[test]
fn a_correction_changes_course_and_keeps_the_queue() {
    let room = room();
    room.work_on("Open the report");
    let earlier = room.agent.job().unwrap();
    room.agent.on_speech("Then open Paint.");
    room.agent.on_speech("No, the other one.");
    until("the change", || held(&room.ran).len() == 2);
    room.free();
    assert_eq!(room.began(), ["Open the report", "No, the other one.", "Then open Paint."]);
    assert!(earlier.replaced.load(Ordering::Relaxed) && !held(&room.shown).iter().any(|line| line == "say Did Open the report"));
}

#[test]
fn spoken_words_are_not_shown_back_and_typed_ones_are() {
    let room = room();
    room.agent.on_speech("Open the red folder.");
    room.settle();
    room.agent.submit("open the blue folder");
    room.settle();
    let heard: Vec<String> = held(&room.shown).iter().filter(|line| line.starts_with("heard")).cloned().collect();
    assert_eq!(heard, ["heard ", "heard open the blue folder"]);
}

#[test]
fn the_talk_key_turns_listening_on_and_off() {
    let room = room();
    room.agent.talk();
    until("listening", || room.agent.is_hearing());
    room.agent.talk();
    until("quiet", || !room.agent.is_hearing() && !room.agent.listening.load(Ordering::Relaxed));
}

#[test]
fn minimizing_closes_the_microphone_without_stopping_the_work() {
    let room = room();
    room.work_on("write a poem");
    room.agent.open_mic(Agent::hear);
    until("listening", || room.agent.is_hearing());
    room.agent.put_down(true);
    until("quiet", || !room.agent.is_hearing() && !room.agent.listening.load(Ordering::Relaxed));
    assert!(room.agent.is_busy());
    let opened = room.opened.load(Ordering::Relaxed);
    room.agent.talk();
    room.agent.on_speech("Open Notepad.");
    assert_eq!((room.opened.load(Ordering::Relaxed), room.waiting().len()), (opened, 0));
    room.free();
    room.agent.put_down(false);
    assert!(!room.agent.listening.load(Ordering::Relaxed));
    let asking = room.asked(|agent| agent.confirm("Press Send", ""));
    room.agent.answer("Yes");
    assert!(asking.join().unwrap() && room.opened.load(Ordering::Relaxed) == opened);
}

#[test]
fn a_question_opens_the_microphone_until_it_is_answered_or_put_away() {
    let room = room();
    let asking = room.asked(|agent| agent.confirm("Press Send", ""));
    until("the microphone", || room.opened.load(Ordering::Relaxed) == 1);
    room.agent.put_down(true);
    until("it to close", || !room.agent.listening.load(Ordering::Relaxed));
    assert!(room.agent.questioned());
    room.agent.answer("No");
    assert!(!asking.join().unwrap());
}

#[test]
fn a_call_takes_requests_only_with_the_name() {
    let room = room();
    let call = room.called();
    room.agent.on_speech("Open Notepad.");
    assert!(room.began().is_empty() && call.recent(500).contains("Open Notepad."));
    room.agent.on_speech("Zephyr, open Notepad.");
    assert!(room.began().len() == 1 && room.began()[0].contains("otepad"));
    room.agent.put_down(true);
    room.agent.on_speech("Zephyr, open Paint.");
    assert!(room.began().len() == 1 && call.recent(500).contains("Zephyr, open Paint."));
}

#[test]
fn a_call_with_nothing_said_leaves_no_notes() {
    let room = room();
    let call = room.called();
    room.agent.end_call();
    until("the end", || held(&room.shown).iter().any(|line| line.contains("Nothing was said")));
    assert!(room.agent.call().is_none() && !call.path.exists());
}

#[test]
fn an_early_click_happens_once() {
    let room = room();
    room.cancel_button();
    room.agent.on_partly("Click cancel on the new");
    room.agent.on_partly("Click cancel on the new video");
    assert_eq!(room.clicks(), 1);
    room.agent.on_talking(false);
    room.agent.on_speech("Click cancel on the new video playing.");
    assert!(room.began().is_empty());
}

#[test]
fn what_follows_an_early_click_still_runs() {
    let room = room();
    room.cancel_button();
    room.agent.on_partly("Click cancel");
    assert_eq!(room.clicks(), 1);
    room.agent.on_speech("Click cancel and then open Notepad");
    assert_eq!(room.began(), ["open Notepad"]);
}

#[test]
fn a_changed_or_read_out_line_is_never_clicked() {
    let room = room();
    room.cancel_button();
    let turn = room.agent.turn.lock();
    room.agent.on_partly("Click cancel");
    room.agent.on_partly("Click cancel subscription");
    drop(turn);
    assert_eq!(room.clicks(), 0);
    held(&room.agent.now).preview = Some(Arc::new(Preview::default()));
    room.agent.set_reading("Click Cancel to prevent the next video from starting.".into());
    room.agent.on_partly("Click cancel");
    assert_eq!(room.clicks(), 0);
    room.agent.on_speech("Click cancel to prevent the next video from playing.");
    assert!(room.began().is_empty());
}

#[test]
fn early_clicks_follow_the_settings() {
    for change in [("instant", false), ("flow", false), ("careful", true)] {
        let room = room_with(&[(change.0, change.1.into())]);
        room.cancel_button();
        room.agent.on_partly("Click cancel");
        assert!(room.clicks() == 0 && !room.agent.urgent("click cancel"), "{}", change.0);
    }
}

#[test]
fn an_early_start_is_carried_on_or_taken_back() {
    let said = "Open Notepad and then write";
    let early = |room: &Room| {
        room.agent.hearing.store(true, Ordering::Relaxed);
        room.agent.on_partly(said);
        room.agent.on_partly(said);
    };
    let one = room();
    early(&one);
    assert!(held(&one.agent.now).flow.as_ref().is_some_and(|flow| flow.started()));
    one.agent.on_speech("Open Notepad and then write a poem.");
    one.settle();
    assert_eq!(*held(&one.ran), [("Open Notepad and then write a poem.".to_string(), true)]);
    assert!(held(&one.agent.now).flow.is_none());
    let two = room();
    early(&two);
    two.agent.on_speech("Open Notepad and then write, no wait, open Paint.");
    two.settle();
    assert_eq!(*held(&two.ran), [("Open Notepad and then write, no wait, open Paint.".to_string(), false)]);
    let three = room();
    held(&three.agent.now).last_reply = "Which one?".into();
    early(&three);
    assert!(held(&three.agent.now).flow.is_none());
}

#[test]
fn only_a_reminder_offers_ten_more_minutes() {
    let room = room();
    room.agent.fire("tell", "The build is done", false);
    room.agent.fire("do", "open Notepad", false);
    assert_eq!(room.began(), ["open Notepad"]);
    assert_eq!(held(&room.shown)[..2], ["news The build is done", "news Doing it now: open Notepad"]);
    let now = crate::alerts::now();
    room.agent.alerts.add(Alert { at: now - chrono::Duration::seconds(1), kind: "tell".into(), text: "Call Sam".into(), ..Default::default() });
    room.agent.ring();
    assert_eq!(held(&room.shown).last().unwrap(), "alarm Call Sam");
}

pub(crate) fn spare(changes: &[(&str, serde_json::Value)]) -> Arc<Agent> {
    room_with(changes).agent
}

impl Room {
    fn talks(&self) -> (Arc<Mouth>, Arc<Mutex<Vec<String>>>) {
        let (mouth, said) = crate::speak::tests::mouth();
        let mouth = Arc::new(mouth);
        *held(&self.agent.mouth) = Some(mouth.clone());
        self.agent.settings_mut("speak", true.into());
        (mouth, said)
    }

    fn just_now(&self, mouth: &Mouth) {
        crate::speak::tests::playing(mouth);
        let now = Instant::now();
        *held(&self.agent.voice().unwrap().span) = Some((now - Duration::from_millis(50), now));
    }

    fn friend(&self, text: &str) {
        self.os.shared.store(true, Ordering::Relaxed);
        held(&self.agent.company).shared = true;
        self.agent.friend_said(text);
    }
}

#[test]
fn answers_are_read_out_and_quiet_work_is_not() {
    let room = room();
    let (_mouth, said) = room.talks();
    room.agent.on_speech("What time is it in Tokyo?");
    room.settle();
    until("the answer", || !held(&said).is_empty());
    assert_eq!(held(&said).join(" "), "Did What time is it in Tokyo?");
    room.agent.on_speech("Open Paint.");
    room.settle();
    assert_eq!(held(&said).len(), 1);
}

#[test]
fn its_own_voice_is_never_a_request_and_talking_over_it_stops_it() {
    let room = room();
    let (mouth, _) = room.talks();
    mouth.say("You can open Paint and pick the second brush.");
    room.just_now(&mouth);
    room.agent.on_partly("open Paint and pick");
    assert!(mouth.speaking());
    room.agent.on_speech("Open Paint and pick the second brush.");
    assert!(room.began().is_empty());
    room.agent.on_partly("close the browser");
    crate::speak::tests::play(&mouth, 4800);
    assert!(!mouth.speaking());
    mouth.say("Here is a long answer.");
    room.just_now(&mouth);
    room.agent.on_speech("Okay, that's enough.");
    crate::speak::tests::play(&mouth, 4800);
    assert!(room.began().is_empty() && !mouth.speaking());
    room.agent.on_speech("Open Notepad.");
    assert_eq!(room.began(), ["Open Notepad."]);
}

#[test]
fn on_a_call_only_what_is_meant_for_zephyr_gets_through() {
    let room = room();
    for (friend, said) in [
        ("are you still coming over tonight", "Yeah, I'll be there around seven."),
        ("which one do you want", "The second one."),
        ("did you see the game last night", "Bro, that last goal was insane."),
        ("can you send me the notes", "Yeah, I'll send them to you later."),
        ("what time is it over there", "It's like almost midnight."),
    ] {
        room.friend(friend);
        room.agent.on_speech(said);
    }
    assert!(room.began().is_empty(), "{:?}", room.began());
    for said in ["Open Notepad.", "Turn the volume down a bit.", "What's the weather tomorrow in Toronto?", "Zephyr, the second one."] {
        room.friend("yeah I was thinking the same thing");
        room.agent.on_speech(said);
        room.settle();
    }
    assert_eq!(room.began().len(), 4);
}

#[test]
fn its_name_alone_makes_the_next_line_a_request() {
    let room = room();
    room.friend("which one do you want");
    room.agent.on_speech("Zephyr.");
    assert!(room.began().is_empty());
    room.agent.on_speech("The second one.");
    assert_eq!(room.began(), ["The second one."]);
}

#[test]
fn dictation_types_every_word_until_it_is_told_to_stop() {
    let room = room();
    room.agent.on_speech("Start dictating.");
    room.agent.on_speech("Open the door for the cat.");
    room.agent.on_speech("We should leave by seven.");
    room.agent.on_speech("Scratch that.");
    room.agent.on_speech("Stop dictating.");
    room.settle();
    assert!(room.began().is_empty());
    assert_eq!(room.os.typed(), "Open the door for the cat. ");
    room.agent.on_speech("Open Notepad.");
    assert_eq!(room.began(), ["Open Notepad."]);
}

#[test]
#[ignore = "needs the speech models"]
fn a_whole_call_with_real_voices() {
    let talk = [
        ("Hey, are you coming over later?", "Yeah, I should be there around eight.", false),
        ("Nice, bring some snacks.", "Zephyr, remind me at seven to buy snacks.", true),
        ("Did you finish that essay?", "Not yet, I still have two pages left.", false),
        ("What are you writing about?", "Open my essay in Word.", true),
        ("That sounds rough.", "It's fine, I work better at night anyway.", false),
        ("Want to play something?", "Sure, which game?", false),
        ("Maybe Minecraft.", "Turn the music down a little.", true),
        ("Can you hear me okay?", "Yeah, you sound fine.", false),
        ("My laptop keeps freezing.", "Did you try restarting it?", false),
        ("I did, twice.", "What's the best way to fix a laptop that keeps freezing?", true),
        ("Okay, I have to go eat.", "Alright, talk to you later.", false),
        ("See you.", "Close Discord.", true),
    ];
    let mut voice = Voice::new(Arc::new(Quiet)).unwrap();
    let room = room();
    let mut wrong = Vec::new();
    for (friend, mine, for_zephyr) in talk {
        let sound = Mutex::new(crate::speak::spoken_by("Micah", mine).chunks_exact(512).map(<[f32]>::to_vec).collect::<VecDeque<_>>());
        let sound = Arc::new(sound);
        voice.source = Box::new(move |_| {
            let sound = sound.clone();
            Ok(Box::new(move || Ok(held(&sound).pop_front().unwrap_or(vec![0.0; 512]))))
        });
        let began = Instant::now();
        let heard = voice.listen(&|| false).unwrap();
        let took = began.elapsed();
        room.friend(friend);
        let before = held(&room.ran).len();
        room.agent.on_speech(&heard);
        room.settle();
        let done = held(&room.ran).len() > before;
        println!("{} {heard:?} after {friend:?}, heard in {took:?}", if done { "DOES   " } else { "ignores" });
        if done != for_zephyr {
            wrong.push(mine);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn send_is_never_dropped_while_a_draft_waits() {
    for said in ["Send.", "Send it.", "Submit it. Why won't you submit it?", "Dude, send it.", "Send it, send it.", "Why didn't you send it?", "Okay, now send that message."] {
        let room = room();
        room.friend("which one do you want");
        room.agent.shared.drafted(true);
        assert!(commands::sends(said), "{said}");
        room.agent.on_speech(said);
        room.settle();
        assert_eq!(room.began().len(), 1, "{said}");
    }
    for said in ["Send it to Sam.", "Don't send it.", "I'll send it later.", "No.", "Why don't you ask them?"] {
        assert!(!commands::sends(said), "{said}");
    }
}
