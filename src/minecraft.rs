use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::{Value, json};

use crate::fault::{Fault, Res, wrong};
use crate::history::Kind;
use crate::marks::Spot;
use crate::os::{Button, Window};
use crate::pc::{Pc, clock};
use crate::py::cut;
use crate::{commands, kit, rx, store};

const WAIT: f64 = 6.0;
pub const AWAY: &str = "I can't reach Minecraft. Open it with the Zephyr Minecraft pack, then load your world";
pub const HINT: &str = "Never click or press keys to play Minecraft. As a `do` step, tool minecraft | JOB; JOB plays it: get 3 ITEM (finds, crafts and smelts everything needed), mine ITEM, go to X Y Z or a saved place, follow NAME, explore, farm, kill 3 MOB, eat, equip ITEM, place ITEM, sleep, store, take, drop, save PLACE, look, state, stop. Long jobs keep going by themselves.";

fn note() -> Option<Value> {
    serde_json::from_slice(&std::fs::read(store::at("minecraft.json")).ok()?).ok()
}

fn talk(mut body: Value) -> Option<Value> {
    let note = note()?;
    body["token"] = note["token"].clone();
    let port = u16::try_from(note["port"].as_u64()?).ok()?;
    let mut line = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(700)).ok()?;
    line.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    line.write_all(format!("{body}\n").as_bytes()).ok()?;
    let mut said = String::new();
    BufReader::new(line).read_line(&mut said).ok()?;
    serde_json::from_str(&said).ok()
}

pub fn in_front(pc: &Pc) -> bool {
    let window = pc.window();
    ["javaw.exe", "java.exe"].contains(&pc.exe(window).as_str()) && pc.os.title(window).starts_with("Minecraft") && note().is_some()
}

pub fn about(pc: &Pc, request: &str) -> bool {
    in_front(pc) || rx!(r"\bminecraft\b", "i").found(request) && note().is_some() || about_sound(pc, request)
}

pub fn jobs(words: &str) -> Option<String> {
    let words = kit::bare(words);
    if rx!(r"(?:what(?:'s| is) (?:happening|going on)|what are you doing|how(?:'s| is) it going|how am i doing|status)", "i").full(&words).is_some() {
        return Some("state".into());
    }
    let parts: Vec<&str> = rx!(r"\s*(?:,|;|\band then\b|\bthen\b)\s*(?:and )?").split(&words).into_iter().filter(|part| !part.is_empty()).collect();
    let known = |part: &&str| {
        rx!(r"(?:get|make|craft|smelt|mine|gather|collect|dig|chop|kill|fight|attack|hunt|go (?:to|home|forward|back|left|right|north|south|east|west)|walk|follow|come to|explore|farm|harvest|eat|equip|wear|hold|place|sleep|store|take|drop|jump|sneak|look (?:at|(?:up|down|left|right|north|south|east|west|around)$)|turn (?:left|right|around)|stop|save this (?:place|spot))\b", "i").starts(part)
    };
    (!parts.is_empty() && parts.iter().all(known)).then(|| parts.join("; "))
}

pub const SOUND_HINT: &str = "Minecraft's sound sliders: as a `do` step, tool minecraft | sound music 20 (a percent, or -20 or +20 from where it is). Also master, hostile, blocks, weather, players, friendly, ambient. It opens the menu, checks the slider and goes back by itself.";

const SLIDERS: [(&str, &str); 9] = [
    ("music", "music"),
    ("master", "master|minecraft|game|in-game|overall|everything|all"),
    ("jukebox", "jukebox|note blocks?"),
    ("weather", "weather|rain"),
    ("blocks", "blocks?"),
    ("hostile", "hostile|monsters?|mobs?|zombies?"),
    ("friendly", "friendly|animals?"),
    ("players", "players?"),
    ("ambient", "ambient|environment"),
];

fn game(pc: &Pc) -> Option<Window> {
    let plays = |window: &Window| ["javaw.exe", "java.exe"].contains(&pc.exe(*window).as_str()) && rx!("(?:Minecraft|Lunar Client|Badlion|Feather)").starts(&pc.os.title(*window));
    Some(pc.front()).filter(plays).or_else(|| pc.os.windows().into_iter().find(plays))
}

pub fn about_sound(pc: &Pc, request: &str) -> bool {
    rx!(r"\b(?:music|volume|sounds?|loud|quiet|louder|quieter)\b", "i").found(request) && game(pc).is_some_and(|window| window == pc.front() || rx!(r"\b(?:minecraft|game)\b", "i").found(request))
}

pub fn sound_job(pc: &Pc, request: &str) -> Option<String> {
    let (job, named) = sounds(request)?;
    let window = game(pc)?;
    (named || window == pc.front()).then_some(job)
}

fn sounds(request: &str) -> Option<(String, bool)> {
    let said = commands::plain(&commands::FILLER.sub("", &commands::plain(request)));
    let shape = rx!(r"(?:(?:go (?:back )?(?:in)?to|open) [\w ]{3,40}? and (?:then )?)?(?P<verb>turn|put|set|bring|change|make|lower|raise|reduce|increase|decrease|mute|drop|crank)(?: (?P<way>up|down|off))?(?: the| my)?(?P<named> minecraft(?:'s)?| game(?:'s)?| in-game)?(?: (?P<which>music|jukebox|weather|rain|blocks?|hostile|monsters?|mobs?|friendly|animals?|players?|ambient|master))?(?: (?P<word>volume|sounds?|audio|music|slider))?(?: (?:in|on|for|of) (?P<place>minecraft|the game|my game))?(?: (?P<after>up|down|off|quieter|louder|lower|higher|all the way (?:up|down)))?(?: (?P<much>a (?:little )?bit|a little|a lot|way down))?(?: (?P<how>to|by|at) (?P<amount>\d{1,3}|half|zero|max|maximum|full)(?: percent)?)?(?: (?:in|on) (?P<last>minecraft|the game|my game))?(?: first(?: of all)?)?").full(&said)?;
    let named = ["named", "place", "last"].iter().any(|one| shape.has(one));
    let which = match shape.name("which") {
        "" if shape.name("word") == "music" => "music",
        "" if named && shape.has("word") => "master",
        "" => return None,
        word => SLIDERS.iter().find(|one| crate::re::Re::of(format!("(?:{})", one.1), "").is(word))?.0,
    };
    let (verb, turned) = (shape.name("verb"), shape.first_of(&["way", "after"]));
    let down = ["lower", "reduce", "decrease", "drop"].contains(&verb) || ["down", "quieter", "lower"].contains(&turned) || shape.name("much") == "way down";
    let up = ["raise", "increase", "crank"].contains(&verb) || ["up", "louder", "higher"].contains(&turned);
    let amount = match shape.name("amount") {
        "" => None,
        "half" => Some(50),
        "zero" => Some(0),
        "max" | "maximum" | "full" => Some(100),
        number => Some(number.parse::<i32>().ok().filter(|one| *one <= 100)?),
    };
    let step = match (amount, shape.name("how")) {
        (Some(by), "by") if down => format!("-{by}"),
        (Some(by), "by") if up => format!("+{by}"),
        (Some(to), "to" | "at") => to.to_string(),
        (Some(_), _) => return None,
        _ if verb == "mute" || ["off", "all the way down"].contains(&turned) => "0".into(),
        _ if turned == "all the way up" => "100".into(),
        _ if down || up => {
            let by = if shape.name("much").contains("lot") || shape.name("much") == "way down" { 40 } else if shape.name("much").is_empty() { 20 } else { 10 };
            format!("{}{by}", if down { '-' } else { '+' })
        }
        _ => return None,
    };
    Some((format!("sound {which} {step}"), named))
}

struct Label {
    text: String,
    middle: (f64, f64),
    tall: f64,
}

fn labels(pc: &Pc, window: Window) -> Res<Vec<Label>> {
    let (Some(picture), Some(rect)) = (pc.portrait(window), pc.os.rect(window)) else { return wrong("I can't see Minecraft") };
    let mut found = Vec::new();
    for line in pc.os.read_words(&picture) {
        let mut piece: Vec<(String, (f64, f64, f64, f64))> = Vec::new();
        let mut close = |piece: &mut Vec<(String, (f64, f64, f64, f64))>| {
            if let (Some(first), Some(last)) = (piece.first(), piece.last()) {
                let (top, bottom) = piece.iter().fold((f64::MAX, f64::MIN), |held, one| (held.0.min(one.1.1), held.1.max(one.1.3)));
                let middle = ((first.1.0 + last.1.2) / 2.0 + rect.0 as f64, (top + bottom) / 2.0 + rect.1 as f64);
                found.push(Label { text: piece.iter().map(|one| one.0.as_str()).collect::<Vec<_>>().join(" ").to_lowercase(), middle, tall: bottom - top });
            }
            piece.clear();
        };
        for word in line {
            if piece.last().is_some_and(|last| word.1.0 - last.1.2 > 1.5 * (word.1.3 - word.1.1)) {
                close(&mut piece);
            }
            piece.push(word);
        }
        close(&mut piece);
    }
    Ok(found)
}

fn level(text: &str) -> Option<(&str, i32)> {
    let (name, value) = text.split_once(':')?;
    let shown = rx!(r"\s*(?:(off)|(\d{1,3}))").front(value)?;
    let number = shown.at(2).parse().unwrap_or(0);
    Some((name.trim(), if number > 100 { number / 10 } else { number }))
}

fn tap(pc: &mut Pc, spot: Spot) -> Res<()> {
    pc.glide(spot, false)?;
    let target = pc.window_at(spot)?.0;
    pc.show(crate::pc::Show::Press(spot));
    pc.post_click(target, spot, Button::Left, 1)
}

fn sound(pc: &mut Pc, words: &str) -> Res<String> {
    let Some((which, wish)) = words.trim().split_once(' ').filter(|one| SLIDERS.iter().any(|slider| slider.0 == one.0)) else { return wrong("Say it like sound music 20") };
    let Ok(amount) = wish.trim().trim_end_matches('%').parse::<i32>() else { return wrong("Say it like sound music 20") };
    let Some(window) = game(pc) else { return wrong("Minecraft isn't open") };
    if pc.front() != window && !pc.activate_window(window)? {
        return wrong("Minecraft would not come to the front");
    }
    pc.aim(window);
    pc.note_kind(Kind::Safe);
    let mut back = 0;
    let done = set_slider(pc, window, which, wish.starts_with(['+', '-']), amount, &mut back);
    if matches!(done, Err(Fault::Stopped)) {
        return done;
    }
    for _ in 0..back {
        pc.press(&[27])?;
        pc.pause(0.08)?;
    }
    done
}

fn set_slider(pc: &mut Pc, window: Window, which: &str, relative: bool, amount: i32, back: &mut i32) -> Res<String> {
    let (mut goal, mut pressed) = (None, String::new());
    let (mut waited, mut tries, mut nudge, mut escapes) = (0, 0, 0, 0);
    let end = clock() + 12.0;
    while clock() < end {
        let seen = labels(pc, window)?;
        let sliders: Vec<(&Label, &str, i32)> = seen.iter().filter_map(|one| level(&one.text).map(|(name, value)| (one, name, value))).collect();
        if let Some((label, name, now)) = sliders.iter().find(|one| one.1.starts_with(which)) {
            let goal = *goal.get_or_insert(if relative { now + amount } else { amount }.clamp(0, 100));
            if (now - goal).abs() <= 1 || tries == 4 {
                return if (now - goal).abs() <= 5 { Ok(format!("Minecraft's {name} is at {now}%")) } else { wrong(format!("Minecraft's {name} stayed at {now}%")) };
            }
            let apart = sliders.iter().flat_map(|one| sliders.iter().map(move |other| (one.0, other.0))).filter(|(one, other)| (one.middle.1 - other.middle.1).abs() < one.tall).map(|(one, other)| other.middle.0 - one.middle.0).find(|wide| *wide > 40.0);
            let Some(apart) = apart else { return wrong("I can't tell how wide Minecraft's sliders are") };
            if tries > 0 {
                nudge += goal - now;
            }
            let long = if which == "master" { 302.0 } else { 142.0 } * apart / 160.0;
            let along = (goal + nudge).clamp(0, 100) as f64 / 100.0 - 0.5;
            tap(pc, ((label.middle.0 + along * long).round() as i32, label.middle.1.round() as i32))?;
            tries += 1;
            pc.pause(0.12)?;
            continue;
        }
        let button = |shape: &crate::re::Re| seen.iter().find(|one| shape.is(&one.text)).map(|one| (one.text.clone(), (one.middle.0 as i32, one.middle.1 as i32)));
        let next = button(rx!(r"music .{1,3} ?sounds?\W*")).or_else(|| button(rx!(r"options\W*")));
        match next {
            Some((name, spot)) if name != pressed || waited > 4 => {
                tap(pc, spot)?;
                *back += i32::from(name != pressed);
                (pressed, waited) = (name, 0);
            }
            None if pressed.is_empty() && (escapes == 0 || waited > 2) => {
                if escapes == 2 {
                    return wrong("I couldn't find Minecraft's options");
                }
                pc.press(&[27])?;
                (*back, escapes, waited) = (1, escapes + 1, 0);
            }
            _ => waited += 1,
        }
        pc.pause(0.15)?;
    }
    wrong("I couldn't reach Minecraft's sound sliders")
}

pub fn play(pc: &mut Pc, words: &str) -> Res<String> {
    if let Some(rest) = words.trim().strip_prefix("sound ") {
        return sound(pc, rest);
    }
    pc.note_kind(Kind::Safe);
    let mut waiting = Vec::new();
    let mut said = Vec::new();
    for (at, job) in words.split(';').map(str::trim).filter(|job| !job.is_empty()).enumerate() {
        let Some(got) = talk(json!({ "say": job, "fresh": at == 0 })) else { return Ok(AWAY.into()) };
        match got["job"].as_i64() {
            Some(id) => waiting.push(id),
            None => said.push(told(&got)?),
        }
    }
    let end = clock() + WAIT;
    let mut doing = String::new();
    while let Some(&id) = waiting.first() {
        let Some(got) = talk(json!({ "job": id })) else { return Ok("Minecraft closed".into()) };
        if got["done"] == true {
            said.push(told(&got)?);
            waiting.remove(0);
            continue;
        }
        doing = got["say"].as_str().unwrap_or("").into();
        if clock() > end {
            break;
        }
        if let Err(error) = pc.pause(0.2) {
            talk(json!({ "say": "stop" }));
            return Err(error);
        }
    }
    if !waiting.is_empty() {
        said.push(format!("Working on it in Minecraft: {}", cut(&doing, 80)));
    }
    Ok(said.join(". "))
}

fn told(got: &Value) -> Res<String> {
    let say = cut(got["say"].as_str().unwrap_or("Done"), 900).to_string();
    if got["ok"] == false && rx!("Minecraft has no|I can get, mine").starts(&say) { wrong(say) } else { Ok::<_, Fault>(say) }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::frame::Frame;
    use crate::os::Key;
    use crate::os::fake::{Did, Fake};

    #[test]
    fn game_words_become_jobs() {
        for (said, meant) in [
            ("get an iron pickaxe", Some("get an iron pickaxe")),
            ("please mine 10 oak logs and then make a crafting table.", Some("mine 10 oak logs; make a crafting table")),
            ("go to -120 64 300", Some("go to -120 64 300")),
            ("what's happening", Some("state")),
            ("stop", Some("stop")),
            ("what's the weather", None),
            ("get wood then open youtube", None),
            ("look up a wiki page", None),
        ] {
            assert_eq!(jobs(said).as_deref(), meant, "{said}");
        }
    }

    #[test]
    fn sound_words_become_one_slider_move() {
        for (said, meant) in [
            ("make the music quieter in Minecraft", Some(("sound music -20", true))),
            ("put the music at 20%", Some(("sound music 20", false))),
            ("Yeah, turn the music down a bit", Some(("sound music -10", false))),
            ("turn the Minecraft volume up to 80%", Some(("sound master 80", true))),
            ("lower the Minecraft volume", Some(("sound master -20", true))),
            ("open the settings and make the music quieter", Some(("sound music -20", false))),
            ("mute the music", Some(("sound music 0", false))),
            ("raise the hostile sounds by 30 in the game", Some(("sound hostile +30", true))),
            ("turn down the volume", None),
            ("turn on the music", None),
            ("set the music to 400%", None),
            ("make the game faster", None),
            ("play some music", None),
        ] {
            assert_eq!(sounds(said), meant.map(|(job, named)| (job.to_string(), named)), "{said}");
        }
    }

    #[test]
    fn a_slider_is_found_set_checked_and_the_menu_closed() {
        for (start, job, end) in [(48, "sound music 20", 20), (48, "sound music -20", 28), (5, "sound music +20", 25), (30, "sound music 0", 0)] {
            let os = Fake::new();
            let window = os.open("javaw.exe", "Lunar Client 26.3");
            os.pane_of(window, |pane| pane.picture = Some(Frame::filled(1000, 800, [30, 30, 30])));
            let state = Arc::new(Mutex::new((0, start)));
            let (held, desk) = (state.clone(), Arc::downgrade(&os));
            let draw = move |screen: i32, music: i32| {
                let label = |text: &str, x: f64, y: f64| text.split(' ').enumerate().map(|(at, word)| (word.to_string(), (x - 60.0 + 40.0 * at as f64, y, x - 24.0 + 40.0 * at as f64, y + 16.0))).collect::<Vec<_>>();
                let level = if music == 0 { "Music: OFF".to_string() } else { format!("Music: {music}%") };
                match screen {
                    0 => vec![label("cave", 500.0, 40.0)],
                    1 => vec![label("Options...", 340.0, 300.0)],
                    2 => vec![label("Options", 500.0, 40.0), label("Music & Sounds...", 340.0, 200.0)],
                    _ => vec![[label(&level, 340.0, 200.0), label("Weather: 50%", 660.0, 200.0)].concat()],
                }
            };
            *os.words.lock().unwrap() = draw(0, start);
            *os.react.lock().unwrap() = Some(Arc::new(move |did: &Did| {
                let mut now = held.lock().unwrap();
                match did {
                    Did::Keys(keys) if keys.contains(&Key::Down(27)) => now.0 = if now.0 == 0 { 1 } else { now.0 - 1 },
                    Did::Mouse(_, crate::os::Mouse::Down { .. }, _) if now.0 < 3 => now.0 += 1,
                    Did::Mouse(_, crate::os::Mouse::Down { .. }, spot) => now.1 = (((spot.0 as f64 - 318.0) / 284.0 + 0.5) * 100.0).round().clamp(0.0, 100.0) as i32,
                    _ => {}
                }
                if let Some(os) = desk.upgrade() {
                    *os.words.lock().unwrap() = draw(now.0, now.1);
                }
            }));
            let mut pc = Pc::new(os.clone(), Arc::default(), Arc::new(|_| {}), Arc::new(|_, _| false));
            *pc.shared.tempo.lock().unwrap() = 0.01;
            pc.begin(false, false).unwrap();
            let said = play(&mut pc, job).unwrap();
            let last = *state.lock().unwrap();
            assert!(last.0 == 0 && (last.1 - end).abs() <= 1, "{job}: {last:?} {said}");
        }
    }
}
