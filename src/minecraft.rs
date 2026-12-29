use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::{Value, json};

use crate::fault::{Fault, Res, wrong};
use crate::history::Kind;
use crate::pc::{Pc, clock};
use crate::py::cut;
use crate::{kit, rx, store};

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
    in_front(pc) || rx!(r"\bminecraft\b", "i").found(request) && note().is_some()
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

pub fn play(pc: &mut Pc, words: &str) -> Res<String> {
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
    use super::*;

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
}
