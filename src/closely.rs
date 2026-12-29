use crate::commands::{Found, Order, plain};
use crate::re::Re;
use crate::steps::{last_key, parse_keys};
use crate::tables::commands::*;
use crate::tables::pc::OPPOSITE;

fn done(steps: Vec<String>, reply: impl Into<String>) -> Option<Found> {
    Some(Found { order: Order::Steps(steps), reply: reply.into() })
}

pub fn repeats(steps: &[String]) -> bool {
    !steps.is_empty() && steps.iter().all(|step| step.starts_with("scroll ") || step.starts_with("volume ") || step.strip_prefix("key ").is_some_and(|combo| !matches!(last_key(combo), "f4" | "delete")))
}

pub fn once_more(said: &str, last: &[String]) -> Option<Found> {
    let (again, more, less) = (AGAIN.is(said), MORE.is(said), LESS.is(said));
    if !(again || more || less) || !repeats(last) {
        return None;
    }
    if again {
        return done(last.to_vec(), "Done");
    }
    let first = last.first()?;
    if let Some(level) = first.strip_prefix("volume ") {
        let level: i32 = level.parse().ok()?;
        let to = (level + if more { 10 } else { -10 }).clamp(0, 100);
        return done(vec![format!("volume {to}")], format!("The volume is at {to}%"));
    }
    if let Some(by) = first.strip_prefix("scroll ") {
        let by: f64 = by.split(' ').next()?.parse().ok()?;
        let some = (by.abs() / 2.0).ceil().clamp(1.0, 4.0) * by.signum() * if more { 1.0 } else { -1.0 };
        return done(vec![format!("scroll {some}")], "Done");
    }
    let combo = first.strip_prefix("key ")?;
    let combo = if more { combo } else { OPPOSITE.iter().chain(&[("ctrl+plus", "ctrl+minus"), ("ctrl+minus", "ctrl+plus")]).find(|one| one.0 == combo)?.1 };
    done(vec![format!("key {combo}"); last.len().div_ceil(2)], "Done")
}

pub fn combo_of(said: &str) -> Option<String> {
    let said = KEY_NAMES.iter().fold(format!(" {} ", said.replace(['+', '-'], " ")), |held, (name, key)| held.replace(&format!(" {name} "), &format!(" {key} ")));
    let mut words: Vec<&str> = said.split_whitespace().filter(|word| *word != "and").collect();
    let held = words.iter().take_while(|word| matches!(**word, "ctrl" | "shift" | "alt" | "win")).count();
    if words.is_empty() || words.len() > held + 1 || held > 0 && words.len() == held && !matches!(words[..], ["win"]) {
        return None;
    }
    if held == 0 && words[0] == "delete" {
        return None;
    }
    words.dedup();
    let combo = words.join("+");
    parse_keys(&combo).is_ok().then_some(combo)
}

fn pressed(said: &str) -> Option<Found> {
    let found = PRESS.full(said)?;
    let combo = combo_of(found.name("keys"))?;
    let counted = found.name("times").trim().trim_end_matches(" times");
    let times = ["", "", "twice", "three", "four", "five", "six", "seven", "eight", "nine", "ten"].iter().skip(2).position(|word| *word == counted).map(|at| at + 2);
    let times = times.or_else(|| if counted == "two" { Some(2) } else { counted.parse().ok() }).unwrap_or(1).min(30);
    done(vec![format!("key {combo}"); times], "Done")
}

fn typed(text: &str) -> Option<Found> {
    let found = TYPE_THIS.full(text.trim())?;
    let words = found.name("text");
    let marked = found.name("mark").starts_with([':', ',']) || words.starts_with(['"', '\u{201c}']);
    if THEN.found(words) || !marked && (NOT_TYPED.starts(words) || words.split_whitespace().count() > 25) {
        return None;
    }
    let words = words.trim_matches(['"', '\u{201c}', '\u{201d}']);
    let words = if words.split_whitespace().count() < 4 { words.trim_end_matches(['.', ',']) } else { words };
    done(vec![format!("type {words}")], "Done")
}

fn window(what: &str) -> Option<String> {
    static EXTRA: Re = Re::new("^(?:the|my) | (?:window|app)$", "");
    if matches!(what, "this window" | "the window" | "that window" | "the current window" | "my window" | "this app" | "this") {
        return Some("this".into());
    }
    let name = EXTRA.sub("", what);
    (!matches!(name.as_str(), "it" | "that" | "them" | "everything" | "all" | "" | "all windows") && name.split_whitespace().count() < 5).then_some(name)
}

pub fn tiled(said: &str) -> Option<Found> {
    if let Some(found) = BESIDE.full(said) {
        let (one, two) = (window(found.first_of(&["one", "three"]))?, window(found.first_of(&["two", "four"]))?);
        let mut steps = if found.name("how") == "open" { vec![format!("open {one}"), format!("open {two}")] } else { Vec::new() };
        steps.extend([format!("move {one} to left half"), format!("move {two} to right half")]);
        return done(steps, "Side by side");
    }
    if let Some(found) = CENTER.full(said) {
        return done(vec![format!("move {} to center", window(found.name("what"))?)], "Moved");
    }
    if let Some(found) = BIGGEST.full(said).filter(|found| said.starts_with("max") || found.has("full")) {
        return done(vec![format!("move {} to full", window(found.name("what"))?)], "Moved");
    }
    let found = TILE.full(said)?;
    let spot = found.name("spot").replace('-', " ");
    if !found.has("shown") && !spot.ends_with("half") && !spot.ends_with("third") && !found.name("what").ends_with("window") {
        return None;
    }
    let words: Vec<&str> = spot.split(' ').filter(|word| !matches!(*word, "hand" | "corner" | "quarter")).map(|word| match word {
        "upper" => "top",
        "lower" => "bottom",
        "centre" | "middle" => "center",
        "side" => "half",
        word => word,
    }).collect();
    let on = if found.has("named") { format!(" on {}", found.name("named")) } else { String::new() };
    done(vec![format!("move {} to {}{on}", window(found.name("what"))?, words.join(" "))], "Moved")
}

pub fn meant(text: &str) -> Option<Found> {
    let said = plain(text);
    let set = |key: &'static str, value: serde_json::Value, reply: &str| Some(Found { order: Order::Set(key, value), reply: reply.into() });
    if TALK_BACK.is(&said) {
        return set("speak", true.into(), "I'll read my answers out loud");
    }
    if NO_TALK_BACK.is(&said) {
        return set("speak", false.into(), "I'll answer in text only");
    }
    if let Some(found) = SPEAKER.full(&said) {
        let name = found.first_of(&["name", "other"]);
        return set("speaker", format!("{}{}", name[..1].to_uppercase(), &name[1..]).into(), "Changed my voice");
    }
    if READ_THIS.is(&said) {
        return Some(Found { order: Order::Aloud, reply: "Reading it".into() });
    }
    tiled(&said).or_else(|| pressed(&said)).or_else(|| typed(text))
}

pub fn dictated(text: &str) -> String {
    let text = NEW_LINE.swap(text.trim(), |found| if found.at(2).eq_ignore_ascii_case("line") { "\n".into() } else { "\n\n".into() });
    let mut made = String::new();
    let mut fresh = false;
    for one in text.chars() {
        made.extend(if fresh && one.is_alphabetic() { one.to_uppercase().collect::<Vec<_>>() } else { vec![one] });
        fresh = one == '\n' || fresh && one.is_whitespace();
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(text: &str) -> Vec<String> {
        meant(text).and_then(|found| found.steps().map(<[String]>::to_vec)).unwrap_or_default()
    }

    #[test]
    fn keys_words_and_windows_are_done_at_once() {
        for (said, wanted) in [
            ("Press Ctrl+Shift+T.", &["key ctrl+shift+t"][..]),
            ("press control t", &["key ctrl+t"]),
            ("hit the down arrow three times", &["key down", "key down", "key down"]),
            ("press page down twice", &["key pagedown", "key pagedown"]),
            ("press alt f4", &["key alt+f4"]),
            ("press the windows key", &["key win"]),
            ("press play", &[]),
            ("press delete", &[]),
            ("press the second one", &[]),
            ("Type hello world.", &["type hello world"]),
            ("type: The meeting is at 5.", &["type The meeting is at 5."]),
            ("type \"see you soon\"", &["type see you soon"]),
            ("type an email to Sam", &[]),
            ("type hello and press enter", &[]),
            ("type this in the box", &[]),
            ("put Chrome on the left half", &["move chrome to left half"]),
            ("snap this window to the top right corner", &["move this to top right"]),
            ("move Notepad to the right side of the screen", &["move notepad to right half"]),
            ("put Spotify in the bottom left corner of my second monitor", &["move spotify to bottom left on second"]),
            ("put the picture in the top right corner", &[]),
            ("put chrome and notepad side by side", &["move chrome to left half", "move notepad to right half"]),
            ("open Chrome and Notepad side by side", &["open chrome", "open notepad", "move chrome to left half", "move notepad to right half"]),
            ("center this window", &["move this to center"]),
            ("maximize Chrome", &["move chrome to full"]),
            ("make it shorter", &[]),
        ] {
            assert_eq!(steps(said), wanted, "{said}");
        }
    }

    #[test]
    fn a_little_more_goes_on_from_the_last_thing() {
        let next = |said: &str, last: &[&str]| once_more(said, &last.iter().map(|one| one.to_string()).collect::<Vec<_>>()).and_then(|found| found.steps().map(<[String]>::to_vec)).unwrap_or_default();
        assert_eq!(next("again", &["scroll 6"]), ["scroll 6"]);
        assert_eq!(next("a little more", &["scroll 6"]), ["scroll 3"]);
        assert_eq!(next("too far", &["scroll 6"]), ["scroll -3"]);
        assert_eq!(next("a bit more", &["key volumeup"; 5]), ["key volumeup"; 3]);
        assert_eq!(next("too much", &["key volumeup"; 5]), ["key volumedown"; 3]);
        assert_eq!(next("a bit more", &["volume 40"]), ["volume 50"]);
        assert!(next("again", &["key alt+f4"]).is_empty() && next("again", &["open Notepad"]).is_empty() && next("open it again", &["scroll 6"]).is_empty());
    }

    #[test]
    fn dictation_knows_its_own_words() {
        assert_eq!(dictated("Dear Sam, new paragraph thank you for the notes. New line. see you soon."), "Dear Sam\n\nThank you for the notes\nSee you soon.");
        for said in ["start dictating", "dictation mode", "type what I say", "let me dictate"] {
            assert!(DICTATE.is(&plain(said)), "{said}");
        }
        assert!(DICTATED.is("stop dictating") && DICTATED.is("stop dictation") && !DICTATED.is("stop typing so loud") && SCRATCH.is("scratch that"));
    }

    #[test]
    fn its_voice_can_be_changed_by_voice() {
        let order = |text: &str| meant(text).map(|found| found.order);
        for said in ["Read your answers out loud.", "talk back to me", "turn on spoken replies"] {
            assert_eq!(order(said), Some(Order::Set("speak", true.into())), "{said}");
        }
        for said in ["Stop reading your answers out loud.", "turn off your voice", "mute yourself"] {
            assert_eq!(order(said), Some(Order::Set("speak", false.into())), "{said}");
        }
        assert_eq!(order("use the Zoey voice"), Some(Order::Set("speaker", "Zoey".into())));
        assert_eq!(order("read this to me"), Some(Order::Aloud));
        assert_eq!(order("read this email and reply"), None);
    }
}
