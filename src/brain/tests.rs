use std::sync::mpsc::channel;

use super::*;
use crate::flow::{Hands, Work};
use crate::os::System;
use crate::os::fake::{Fake, Thing};
use crate::pc::Shared;

pub struct Room {
    pub hands: Hands,
    pub shared: Arc<Shared>,
    pub os: Arc<Fake>,
    pub told: Arc<Mutex<Vec<String>>>,
}

pub fn mind(exe: &str, title: &str) -> (Brain, Arc<Fake>, Arc<Mutex<Vec<String>>>) {
    let (os, told) = (Fake::new(), Arc::new(Mutex::new(Vec::new())));
    os.open(exe, title);
    let shared = Arc::new(Shared::default());
    *shared.apps.lock().unwrap() = ["Notepad", "Calculator", "Paint", "Word"].map(|name| (name.to_string(), name.to_string())).into();
    let hide = |what: Show| {
        if let Show::Hide(done) = what {
            let _ = done.send(());
        }
    };
    let pc = Pc::new(os.clone(), shared, Arc::new(hide), Arc::new(|_, _| false));
    *pc.shared.tempo.lock().unwrap() = 0.01;
    let heard = told.clone();
    let tell: Teller = Arc::new(move |what| {
        if let Tell::Theme(name) = what {
            heard.lock().unwrap().push(format!("theme {name}"));
        }
    });
    let folder = std::env::temp_dir().join(format!("zephyr-test-{}", std::process::id()));
    (Brain::new(pc, tell, Arc::new(|_, _| String::new()), Some(folder), Arc::new(Mutex::new(History::new(None)))), os, told)
}

pub fn room(exe: &'static str, title: &'static str) -> Room {
    let (send, take) = channel::<Work>();
    let (mut brain, os, told) = mind(exe, title);
    let shared = brain.pc.shared.clone();
    std::thread::spawn(move || take.into_iter().for_each(|work| work(&mut brain)));
    Room { hands: Hands(send), shared, os, told }
}

fn job(text: &str) -> Arc<Job> {
    Arc::new(Job { text: text.into(), story: vec![text.into()], ..Default::default() })
}

#[test]
fn simple_requests_never_reach_claude() {
    let (mut brain, _, told) = mind("notepad.exe", "Notes");
    assert_eq!(brain.run("make the bar light", "", &job("make the bar light")).unwrap(), "The bar is light now");
    assert_eq!(*told.lock().unwrap(), ["theme Light"]);
}

#[test]
fn a_request_is_put_to_claude_with_the_screen_and_the_words() {
    let (mut brain, os, _) = mind("notepad.exe", "Notes");
    let window = brain.pc.front();
    os.put(window, Thing { kind: "button", name: "Bold".into(), rect: (10, 10, 60, 40), ..Default::default() });
    let screen = brain.first_look("press the bold button", false).unwrap();
    let said = brain.message("press the bold button", screen, true, "press the old button", "");
    let text = said[0]["text"].as_str().unwrap();
    assert!(text.contains("button 1 Bold") && text.contains("The user said: press the bold button\n(It may also have been: press the old button)"), "{text}");
}

#[test]
fn a_tool_call_that_ends_the_request_says_so_and_big_ones_are_checked_first() {
    let (mut brain, os, _) = mind("notepad.exe", "Notes");
    let window = brain.pc.front();
    os.put(window, Thing { kind: "button", name: "Bold".into(), rect: (10, 10, 60, 40), ..Default::default() });
    brain.pc.begin(false, false).unwrap();
    brain.pc.look("", "", "").unwrap();
    brain.request = "press bold".into();
    let (said, failed) = brain.carry(&json!({ "steps": ["scroll 3"], "say": "Done it" }));
    assert!(!failed && said[0]["text"] == FINISHED && brain.finished == "Done it", "{said}");
    (brain.request, brain.finished) = ("finish the whole quiz".into(), String::new());
    let (said, _) = brain.carry(&json!({ "steps": ["scroll 3"], "say": "Finished" }));
    assert!(said[0]["text"].as_str().unwrap().contains("check it against the whole request: finish the whole quiz") && brain.finished.is_empty());
}

#[test]
fn careful_mode_hides_details_and_pictures() {
    let (mut brain, _, _) = mind("notepad.exe", "Notes");
    brain.set_careful(true);
    let shown = brain.covered(Reply { text: "Write to dana@example.com".into(), picture: Some("abc".into()) });
    assert!(!shown.to_string().contains("dana@example.com") && shown[1]["text"] == NO_PICTURES, "{shown}");
}

#[test]
fn what_worked_once_is_learned_and_dropped_when_it_fails() {
    let (mut brain, _, _) = mind("notepad.exe", "Notes");
    (brain.finished, brain.calls, brain.ahead) = ("Written".into(), vec![vec!["type hello".into()]], vec!["open Notepad".into()]);
    brain.learn("open notepad and type hello");
    assert_eq!(brain.recipe("open notepad and type hello").unwrap().0, ["open Notepad", "type hello"]);
    brain.unlearn("open notepad and type hello");
    assert!(brain.recipe("open notepad and type hello").is_none());
}

#[test]
fn steps_are_carried_out_while_claude_is_still_writing_them() {
    let (mut brain, _, _) = mind("notepad.exe", "Notes");
    brain.pc.begin(false, false).unwrap();
    brain.overhear(&json!({ "type": "message_start" }));
    brain.overhear(&json!({ "type": "content_block_start", "index": 1, "content_block": { "name": "mcp__pc__do" } }));
    for part in ["{\"steps\": [\"scr", "oll 3\", \"scroll 2\"", "]}"] {
        brain.overhear(&json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": part } }));
    }
    assert_eq!(brain.started_steps, 2);
}

#[test]
#[ignore = "talks to the real Claude"]
fn the_real_claude_presses_a_button() {
    let (mut brain, os, _) = mind("notepad.exe", "Notes");
    *brain.link.way.lock().unwrap() = "plan".into();
    let window = brain.pc.front();
    for (at, name) in ["Bold", "Italic", "Print"].into_iter().enumerate() {
        os.put(window, Thing { kind: "button", name: name.into(), rect: (10, 10 + at as i32 * 50, 60, 40 + at as i32 * 50), ..Default::default() });
    }
    brain.use_instant = false;
    let said = brain.run("press the italic button for me", "", &job("press the italic button for me")).unwrap();
    println!("{said} {:?} {:?}", brain.calls, os.told());
    assert!(os.told().contains(&crate::os::fake::Did::Act("Italic".into(), crate::os::Act::Invoke)));
    let said = brain.run("what is the capital of France", "", &job("what is the capital of France")).unwrap();
    println!("{said}");
    assert!(said.contains("Paris"));
    brain.close();
}

#[test]
fn a_named_button_is_clicked_at_once_and_a_doubtful_one_is_left_to_claude() {
    let (mut brain, os, _) = mind("notepad.exe", "Notes");
    let window = brain.pc.front();
    let put = |name: &str, top| os.put(window, Thing { kind: "menuitem", name: name.into(), rect: (10, top, 60, top + 30), ..Default::default() });
    [("View", 10), ("Page", 50), ("Page", 90), ("Pay now", 130)].into_iter().for_each(|(name, top)| { put(name, top); });
    assert_eq!(brain.instant("click on the view menu").unwrap(), "Clicked View");
    assert_eq!(brain.instant("click page").unwrap(), "");
    assert_eq!(brain.instant("click zoom").unwrap(), "");
    assert_eq!(brain.instant("click pay now").unwrap(), "Stopped.");
}

#[test]
fn an_open_app_is_closed_at_once() {
    let (mut brain, os, _) = mind("notepad.exe", "Notes");
    let notes = brain.pc.windows_named("Notes")[0];
    let held = os.clone();
    *os.react.lock().unwrap() = Some(Arc::new(move |did| {
        if matches!(did, crate::os::fake::Did::Keys(_)) {
            held.panes.lock().unwrap().retain(|pane| pane.id != notes);
        }
    }));
    assert_eq!(brain.instant("close notepad").unwrap(), "Closed Notepad");
    assert!(!os.panes.lock().unwrap().iter().any(|pane| pane.id == notes));
}

#[test]
#[ignore = "talks to the real Claude"]
fn the_real_claude_copies_lyrics_into_notepad() {
    let (mut brain, os, _) = mind("notepad.exe", "Notes");
    *brain.link.way.lock().unwrap() = "plan".into();
    brain.use_instant = false;
    let notes = brain.pc.front();
    os.put(notes, Thing { kind: "edit", name: "Text editor".into(), rect: (10, 10, 900, 700), focused: true, ..Default::default() });
    let song = os.open("vivaldi.exe", "Paper Lanterns Lyrics - Vivaldi");
    let lines = ["Search lyrics", "Paper Lanterns", "Lyrics", "I left a lantern on the river wall", "It carried every word I meant to say", "Oh, the water knows", "Oh, the water knows", "And the morning took my little light away", "You May Also Like", "Privacy Policy"];
    for (at, line) in lines.iter().enumerate() {
        os.put(song, Thing { kind: "text", name: line.to_string(), rect: (10, 10 + at as i32 * 40, 600, 40 + at as i32 * 40), ..Default::default() });
    }
    let request = "copy and paste the lyrics of this song into notepad";
    let said = brain.run(request, "", &job(request)).unwrap();
    println!("{said} {:?}", brain.calls);
    assert_eq!(os.clipboard().trim(), lines[3..8].join("\n"));
    assert!(os.told().iter().any(|did| matches!(did, crate::os::fake::Did::Keys(keys) if keys.contains(&crate::os::Key::Down(17)))), "{:?}", os.told());
    brain.close();
}

#[test]
#[ignore = "asks the real Claude"]
fn the_real_claude_handles_text_it_should_not_write() {
    let lines = ["I left a lantern on the river wall", "It carried every word I meant to say", "Oh, the water knows"];
    let whole = lines.join("\n");
    let cases: [(&str, String); 6] = [
        ("copy all the words on this page, but in capital letters", whole.to_uppercase()),
        ("get me the text from this page as bullet points so i can paste it", format!("- {}", lines.join("\n- "))),
        ("copy this whole page but change river to ocean", whole.replace("river", "ocean")),
        ("i want the words in this picture on my clipboard", "SALE 50%".into()),
        ("copy the lyrics on this page and number the lines", format!("1. {}\n2. {}\n3. {}", lines[0], lines[1], lines[2])),
        ("make the volume a quarter of the way up", String::new()),
    ];
    let mut missed = Vec::new();
    for (request, wanted) in cases {
        let (mut brain, os, _) = mind("vivaldi.exe", "Paper Lanterns - Vivaldi");
        *brain.link.way.lock().unwrap() = "plan".into();
        brain.use_instant = false;
        let page = brain.pc.front();
        for (at, line) in lines.iter().enumerate() {
            os.put(page, Thing { kind: "text", name: line.to_string(), rect: (10, 10 + at as i32 * 40, 600, 40 + at as i32 * 40), ..Default::default() });
        }
        *os.words.lock().unwrap() = vec![vec![("SALE".into(), (0.0, 0.0, 40.0, 10.0)), ("50%".into(), (50.0, 0.0, 80.0, 10.0))]];
        os.pane_of(page, |pane| pane.picture = Some(crate::frame::Frame::filled(1000, 800, [250, 250, 250])));
        let said = brain.run(request, "", &job(request)).unwrap();
        let (clip, loud) = (os.clipboard(), *os.loud.lock().unwrap());
        println!("{request}\n  {said} | {clip:?} | {loud} | {:?}", brain.calls);
        if if wanted.is_empty() { loud != 25 } else { clip.trim() != wanted } {
            missed.push(request);
        }
        brain.close();
    }
    assert!(missed.is_empty(), "{missed:?}");
}

#[test]
#[ignore = "talks to the real Claude and plays the window named Minecraft"]
fn the_real_claude_reaches_a_goal_in_a_real_game() {
    let os = crate::os::machine().unwrap();
    let window = os.windows().into_iter().find(|window| os.title(*window).starts_with("Minecraft") && os.exe(*window).starts_with("java")).expect("the game is open");
    let (users, pointer) = (os.front(), os.cursor());
    let shared = Arc::new(Shared::default());
    let began = clock();
    let show = move |what: Show| match what {
        Show::Hide(done) => _ = done.send(()),
        Show::Act(what) => println!("{:5.1} {what}", clock() - began),
        _ => {}
    };
    let pc = Pc::new(os.clone(), shared.clone(), Arc::new(show), Arc::new(|_, _| true));
    let folder = std::env::temp_dir().join("zephyr-goal");
    let mut brain = Brain::new(pc, Arc::new(|_| {}), Arc::new(|_, _| String::new()), Some(folder), Arc::new(Mutex::new(History::new(None))));
    *brain.link.way.lock().unwrap() = "plan".into();
    let asked = std::env::var("ASK").unwrap();
    let most = std::env::var("SECONDS_MOST").ok().and_then(|held| held.parse().ok()).unwrap_or(90);
    os.raise(window);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(most));
        shared.stop.set();
    });
    let said = brain.run(&asked, "", &job(&asked));
    println!("{:.1} s, {said:?}", clock() - began);
    for call in &brain.calls {
        println!("  {}", call.join(" | "));
    }
    let shot = os.portrait(window).unwrap();
    crate::images::image_of(&shot).save(std::path::Path::new(&std::env::var("SHOTS").unwrap()).join("goal.png")).unwrap();
    brain.close();
    os.raise(users);
    os.warp(pointer);
}
