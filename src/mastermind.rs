use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::alerts;
use crate::brain::Link;
use crate::calls::{Call, read_notes, recent as recent_notes, spell_start};
use crate::claude::Client;
use crate::fault::{Fault, Res, wrong};
use crate::memory::Memory;
use crate::py::{capital, cut, trim as strip};
use crate::rx;
use crate::store::at;
use crate::tables::mastermind::*;
use crate::tell::{Tell, Teller};

pub trait Chat: Send {
    fn say(&mut self, text: &str, within: Duration) -> Res<(String, u64)>;
}

pub trait Talks: Send + Sync {
    fn open(&self, prompt: &str, turns: u32) -> Res<Box<dyn Chat>>;
}

struct Line {
    link: Link,
    client: Client,
}

impl Chat for Line {
    fn say(&mut self, text: &str, within: Duration) -> Res<(String, u64)> {
        self.link.converse(&self.client, text, Some(within))
    }
}

impl Talks for Link {
    fn open(&self, prompt: &str, turns: u32) -> Res<Box<dyn Chat>> {
        Ok(Box::new(Line { link: self.clone(), client: Link::open(self, &self.talker(prompt, turns)?)? }))
    }
}

fn head(kind: &str) -> Option<&'static str> {
    HEADS.iter().find(|one| one.0 == kind).map(|one| one.1)
}

fn heard(who: &str) -> Option<&'static str> {
    HEARD.iter().find(|one| one.0 == who).map(|one| one.1)
}

fn trim(text: &str, most: usize) -> String {
    let plain = text.replace('*', "").split_whitespace().collect::<Vec<_>>().join(" ");
    cut(strip(&plain, " .-|"), most).to_string()
}

pub fn split(text: &str) -> (String, String) {
    let (what, why) = text.split_once('|').unwrap_or((text, ""));
    (trim(what, 240), trim(&rx!(r"\s*\.?\s*\|\s*").sub(". ", strip(why, " |")), 240))
}

pub fn recent(most: usize) -> Vec<PathBuf> {
    recent_notes(&at("masterminds"), "Mastermind", most)
}

pub fn topic(path: &Path) -> String {
    let held = std::fs::read_to_string(path).unwrap_or_default();
    held.lines().next().unwrap_or("").trim_start_matches(['#', ' ']).trim().to_string()
}

fn last<T>(items: &[T], most: i64) -> &[T] {
    &items[items.len().saturating_sub(most as usize)..]
}

pub fn earlier(skip: Option<&Path>) -> String {
    let (mut found, mut size) = (Vec::new(), 0);
    for path in recent(12) {
        if Some(path.as_path()) == skip {
            continue;
        }
        let Ok(notes) = read_notes(&path) else { continue };
        let lines: Vec<String> = notes.parts.iter().filter(|part| Some(part.0.as_str()) != head("suggested")).map(|(name, items)| format!("{name}: {}", items.iter().map(|one| one.1.replace("**", "")).collect::<Vec<_>>().join("; "))).collect();
        let text = format!("{}, {}\n{}", spell_start(&path), topic(&path), lines.join("\n"));
        size += text.chars().count();
        if !found.is_empty() && size > PAST as usize {
            break;
        }
        found.push(cut(&text, PAST as usize).to_string());
    }
    found.join("\n\n")
}

pub fn brief_of(path: &Path) -> String {
    let kept = path.with_extension("txt");
    let when = |path: &Path| std::fs::metadata(path).and_then(|held| held.modified()).ok();
    if when(&kept).zip(when(path)).is_some_and(|(brief, notes)| brief >= notes) { std::fs::read_to_string(kept).unwrap_or_default() } else { String::new() }
}

pub fn write_brief(path: &Path, link: &dyn Talks, taste: &Memory) -> Res<String> {
    let notes = read_notes(path)?;
    if notes.said.is_empty() {
        return wrong("Nothing was said in this session");
    }
    let board = notes.parts.iter().map(|(name, lines)| format!("{name}:\n{}", lines.iter().map(|one| format!("- {}", one.1)).collect::<Vec<_>>().join("\n"))).collect::<Vec<_>>().join("\n\n");
    let talk = notes.said.iter().map(|(_, who, text)| format!("{}: {text}", heard(who).unwrap_or(who))).collect::<Vec<_>>().join("\n\n");
    let known = last(&taste.facts(), TASTES).iter().map(|line| format!("- {line}")).collect::<Vec<_>>().join("\n");
    let mut asked = vec![format!("Subject: {}", topic(path))];
    asked.extend((!board.is_empty()).then(|| format!("The board\n{board}")));
    asked.extend((!known.is_empty()).then(|| format!("How they think, from this and earlier sessions\n{known}")));
    asked.push(format!("The conversation\n{talk}"));
    let (brief, _) = link.open(BRIEF, 1)?.say(&asked.join("\n\n"), Duration::from_secs(180))?;
    if brief.is_empty() {
        return wrong("Claude sent nothing back");
    }
    let whole = format!("{HANDOVER}\n\n{brief}\n\n{WHOLE}\nWritten down by software, so some words may be wrong. Here is people in the room, Call is people on a call, Zephyr is the AI that took part.\n\n{talk}\n");
    std::fs::write(path.with_extension("txt"), &whole)?;
    Ok(whole)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub number: usize,
    pub kind: String,
    pub what: String,
    pub why: String,
}

#[derive(Default)]
struct Told {
    say: String,
    task: bool,
    fresh: Vec<usize>,
}

#[derive(Default, Clone)]
pub struct Board {
    pub items: Vec<Item>,
    count: usize,
    pub about: String,
    pub picture: String,
}

fn learn(taste: &Memory, text: &str) {
    let (what, why) = split(text);
    let _ = taste.keep(&if why.is_empty() || NO_REASON.starts(&why) { what } else { format!("{what}, because {why}") });
}

fn listed<'i>(items: impl IntoIterator<Item = &'i Item>) -> String {
    items.into_iter().map(|one| format!("{} {}: {}{}", one.number, one.kind, one.what, if one.why.is_empty() { String::new() } else { format!(" | {}", one.why) })).collect::<Vec<_>>().join("\n")
}

impl Board {
    fn put(&mut self, kind: &str, text: &str) -> Option<usize> {
        let (what, why) = split(text);
        let why = if NO_REASON.starts(&why) { String::new() } else { why };
        if what.is_empty() {
            return None;
        }
        if let Some(same) = self.items.iter_mut().find(|one| one.what.to_lowercase() == what.to_lowercase()) {
            same.kind = kind.into();
            if !why.is_empty() {
                same.why = why;
            }
            return Some(same.number);
        }
        self.count += 1;
        self.items.push(Item { number: self.count, kind: kind.into(), what, why });
        Some(self.count)
    }

    fn alter(&mut self, number: usize, text: &str) {
        let Some(place) = self.items.iter().position(|one| one.number == number) else { return };
        let (first, rest) = text.split_once(':').unwrap_or((text, ""));
        let (what, why) = split(if head(&first.trim().to_lowercase()).is_some() { rest } else { text });
        let kind = split(first).0.to_lowercase();
        if kind == "gone" {
            self.items.remove(place);
            return;
        }
        let item = &mut self.items[place];
        if head(&kind).is_some() {
            item.kind = kind;
            if !rest.is_empty() && !what.is_empty() {
                item.what = what;
            }
        } else if !what.is_empty() {
            item.what = what;
        } else {
            return;
        }
        if !why.is_empty() {
            item.why = why;
        }
    }

    fn take(&mut self, reply: &str, taste: &Memory) -> Told {
        let (mut told, mut saying) = (Told::default(), false);
        let known = last(&taste.facts(), TASTES).to_vec();
        for line in reply.lines().map(str::trim).filter(|line| !line.is_empty()) {
            if let Some(form) = FORM.full(line) {
                let (kind, text) = (form.at(1).to_lowercase(), form.at(2).trim());
                saying = kind == "say";
                match kind.as_str() {
                    "say" => told.say = format!("{}\n{text}", told.say).trim().into(),
                    "topic" => {
                        let about = capital(&trim(text, 60));
                        if !about.is_empty() {
                            self.about = about;
                        }
                    }
                    "summary" => self.picture = text.replace('*', "").split_whitespace().collect::<Vec<_>>().join(" "),
                    "taste" => learn(taste, text),
                    "task" => told.task = true,
                    "quiet" => {}
                    _ => {
                        if let Some(number) = self.put(&kind, text)
                            && !told.fresh.contains(&number)
                        {
                            told.fresh.push(number);
                        }
                    }
                }
                continue;
            }
            if let Some(change) = CHANGE.full(line) {
                let (number, text) = (change.at(2).parse::<usize>().unwrap_or(0), change.at(3));
                if !change.at(1).is_empty() {
                    if let Some(fact) = number.checked_sub(1).and_then(|place| known.get(place)) {
                        taste.remove(fact);
                        if trim(text, 240).to_lowercase() != "gone" {
                            learn(taste, text);
                        }
                    }
                    continue;
                }
                if self.items.iter().any(|one| one.number == number) && (!saying || MOVED.starts(text)) {
                    self.alter(number, text);
                    continue;
                }
            }
            if saying {
                told.say += &format!("\n{line}");
            }
        }
        told.say = told.say.replace("**", "").trim().into();
        told
    }

    pub fn notes(&self) -> String {
        let mut parts: Vec<String> = (!self.picture.is_empty()).then(|| format!("## {PICTURE}\n{}", self.picture)).into_iter().collect();
        for (kind, name) in HEADS {
            let items: Vec<String> = self.items.iter().filter(|one| one.kind == *kind).map(|one| {
                let why = if one.why.is_empty() { String::new() } else { format!(" {}.", capital(&one.why)) };
                format!("- **{}{}**{why}", one.what, if one.what.ends_with(['?', '!']) { "" } else { "." })
            }).collect();
            if !items.is_empty() {
                parts.push(format!("## {name}\n{}", items.join("\n")));
            }
        }
        parts.join("\n\n")
    }
}

pub struct Session {
    pub call: Arc<Call>,
    board: Mutex<Board>,
}

impl Session {
    pub fn new() -> Res<Self> {
        Ok(Self { call: Arc::new(Call::begin(&at("masterminds"), "Mastermind", "# Masterminding".into())?), board: Mutex::default() })
    }

    pub fn board(&self) -> Board {
        self.board.lock().unwrap().clone()
    }

    fn since(&self, place: usize) -> (Vec<String>, usize) {
        let (lines, end) = self.call.since(place);
        (lines.into_iter().filter_map(|(who, text)| Some(format!("{}: {text}", heard(&who)?))).collect(), end)
    }

    pub fn save(&self) -> Res<()> {
        let board = self.board();
        *self.call.title.lock().unwrap() = format!("# {}", if board.about.is_empty() { "Masterminding" } else { &board.about });
        self.call.finish(&board.notes())
    }
}

pub struct Partner {
    session: Arc<Session>,
    link: Arc<dyn Talks>,
    taste: Arc<Memory>,
    tell: Teller,
    run: Box<dyn Fn(String) + Send>,
    asked: Receiver<String>,
    over: Arc<AtomicBool>,
    chat: Option<Box<dyn Chat>>,
    context: u64,
    seen: usize,
    fresh: Vec<usize>,
    last: Option<Instant>,
    trouble: bool,
}

#[derive(Clone)]
pub struct Door {
    asks: Sender<String>,
    over: Arc<AtomicBool>,
}

impl Door {
    pub fn ask(&self, text: String) {
        let _ = self.asks.send(text);
    }

    pub fn close(&self) {
        self.over.store(true, Ordering::Relaxed);
        self.ask(String::new());
    }
}

impl Partner {
    pub fn new(session: Arc<Session>, link: Arc<dyn Talks>, taste: Arc<Memory>, tell: Teller, run: impl Fn(String) + Send + 'static) -> (Self, Door) {
        let ((asks, asked), over) = (channel(), Arc::new(AtomicBool::new(false)));
        let made = Self { session, link, taste, tell, run: Box::new(run), asked, over: over.clone(), chat: None, context: 0, seen: 0, fresh: Vec::new(), last: None, trouble: false };
        (made, Door { asks, over })
    }

    fn due(&self, now: Instant) -> bool {
        let (lines, _) = self.session.since(self.seen);
        if lines.is_empty() || self.trouble || self.last.is_some_and(|last| now.saturating_duration_since(last).as_secs_f64() < GAP as f64) {
            return false;
        }
        let words: i64 = lines.iter().map(|line| line.split_whitespace().count() as i64 - 1).sum();
        let quiet = now.saturating_duration_since(self.session.call.spoke_at()).as_secs_f64();
        words >= MANY || quiet >= PAUSE as f64 && words >= SOME || quiet >= SOON as f64 && words >= FEW && SETTLING.found(&lines.join("\n")) || quiet >= IDLE as f64 && words >= FEW
    }

    fn opening(&self) -> String {
        let (taste, past, board) = (self.taste.facts(), earlier(Some(&self.session.call.path)), self.session.board());
        let mut parts = vec![format!("It is {}.", alerts::now().format("%A, %B %-d, %H:%M"))];
        if !taste.is_empty() {
            parts.push(format!("What you know about how they think:\n{}", last(&taste, TASTES).iter().enumerate().map(|(place, line)| format!("T{} {line}", place + 1)).collect::<Vec<_>>().join("\n")));
        }
        if !past.is_empty() {
            parts.push(format!("Earlier sessions, newest first. Use them when they fit, so nobody has to explain anything twice:\n{past}"));
        }
        if !board.items.is_empty() {
            parts.push(format!("This session is already going. The board:\n{}", listed(&board.items)));
            if self.seen > 0 {
                parts.push(format!("Said lately:\n{}", self.session.call.recent(TALK as usize)));
            }
        }
        parts.join("\n\n")
    }

    pub fn attend(mut self) -> Res<()> {
        if let Err(error) = self.connect() {
            self.failed(&error, "");
        }
        while !self.over.load(Ordering::Relaxed) {
            let mut asked = match self.asked.recv_timeout(Duration::from_millis(500)) {
                Ok(text) => text,
                Err(RecvTimeoutError::Timeout) => String::new(),
                Err(RecvTimeoutError::Disconnected) => break,
            };
            for more in self.asked.try_iter() {
                asked = format!("{asked} {more}").trim().into();
            }
            if !self.over.load(Ordering::Relaxed) && (!asked.is_empty() || self.due(Instant::now())) {
                self.answer(&asked);
            }
        }
        self.turn("", true).map(|_| ())
    }

    fn connect(&mut self) -> Res<()> {
        if self.context > CONTEXT as u64 {
            self.chat = None;
        }
        if self.chat.is_none() {
            self.chat = Some(self.link.open(PROMPT, 0)?);
            self.context = 0;
        }
        Ok(())
    }

    fn answer(&mut self, asked: &str) {
        let tell = |tell: Tell| (self.tell)(tell);
        if !asked.is_empty() {
            tell(Tell::Mind("Thinking".into(), asked.into()));
        }
        match self.turn(asked, false) {
            Err(error) => {
                self.chat = None;
                self.failed(&error, asked);
                return;
            }
            Ok(told) if told.task && !asked.is_empty() => {
                (self.tell)(Tell::Mind(String::new(), asked.into()));
                (self.run)(asked.into());
            }
            Ok(told) if !told.say.is_empty() || !asked.is_empty() => {
                if !told.say.is_empty() {
                    self.session.call.add("Zephyr", &told.say.split_whitespace().collect::<Vec<_>>().join(" "));
                }
                (self.tell)(Tell::Mind(if told.say.is_empty() { "Noted".into() } else { told.say }, asked.into()));
            }
            Ok(_) => {}
        }
        (self.tell)(Tell::Board);
    }

    fn failed(&mut self, error: &Fault, asked: &str) {
        eprintln!("Masterminding couldn't reach Claude: {error}");
        if !asked.is_empty() || !self.trouble {
            (self.tell)(Tell::Notice(format!("I'm still writing everything down, but I can't join in right now. {error}")));
        }
        self.trouble = asked.is_empty();
        self.last = Some(Instant::now());
        if !asked.is_empty() {
            (self.tell)(Tell::Mind(String::new(), asked.into()));
        }
    }

    fn turn(&mut self, asked: &str, ending: bool) -> Res<Told> {
        self.connect()?;
        let mut parts = Vec::new();
        if self.context == 0 {
            parts.push(self.opening());
        } else if !self.fresh.is_empty() {
            let board = self.session.board();
            parts.push(format!("New on the board:\n{}", listed(board.items.iter().filter(|one| self.fresh.contains(&one.number)))));
        }
        let (lines, end) = self.session.since(self.seen);
        if !lines.is_empty() {
            parts.push(format!("Said since then:\n{}", lines.join("\n")));
        }
        if !asked.is_empty() {
            parts.push(format!("This was said to you: {asked}"));
        } else if !ending {
            parts.push("None of this was said to you.".into());
        }
        if ending {
            parts.push(LAST.into());
        }
        let Some(chat) = &mut self.chat else { return wrong("Claude isn't connected") };
        let (reply, context) = chat.say(&parts.join("\n\n"), Duration::from_secs(60))?;
        (self.context, self.seen, self.last, self.trouble) = (context, end, Some(Instant::now()), false);
        let told = self.session.board.lock().unwrap().take(&reply, &self.taste);
        self.fresh = told.fresh.clone();
        self.session.save()?;
        Ok(told)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::child::Spare;

    type Sent = Arc<Mutex<Vec<String>>>;

    struct Script(Sent, Arc<Mutex<Vec<&'static str>>>);

    impl Chat for Script {
        fn say(&mut self, text: &str, _: Duration) -> Res<(String, u64)> {
            self.0.lock().unwrap().push(text.into());
            Ok((self.1.lock().unwrap().remove(0).into(), 500))
        }
    }

    impl Talks for Script {
        fn open(&self, _: &str, _: u32) -> Res<Box<dyn Chat>> {
            Ok(Box::new(Script(self.0.clone(), self.1.clone())))
        }
    }

    fn session(spare: &Spare) -> (Arc<Session>, Arc<Memory>) {
        let call = Call::begin(spare.path(), "Mastermind", "# Masterminding".into()).unwrap();
        (Arc::new(Session { call: Arc::new(call), board: Mutex::default() }), Arc::new(Memory::new(spare.at("taste.json"))))
    }

    #[test]
    fn the_board_keeps_choices_and_suggestions_apart() {
        let spare = Spare::new().unwrap();
        let (_, taste) = session(&spare);
        let mut board = Board::default();
        let told = board.take("topic: Coffee cart\n- **decided:** Three drinks. | long menus feel like an exam\nconsidering: An app | none given\nsuggested: Call it Corner | sounds old\nopen: Where does it park?\ntaste: Prefers plain names | clever ones age badly\nsay: So it's three drinks.\nIs that right?", &taste);
        assert_eq!((told.say.as_str(), told.task, told.fresh.len()), ("So it's three drinks.\nIs that right?", false, 4));
        let kinds = |board: &Board| board.items.iter().map(|one| (one.number, one.kind.clone())).collect::<Vec<_>>();
        assert_eq!(kinds(&board), [(1, "decided"), (2, "considering"), (3, "suggested"), (4, "open")].map(|one| (one.0, one.1.to_string())));
        assert_eq!(board.items[1].why, "");
        let told = board.take("2: gone\n3: decided\n4: Where does it park on weekdays?\n9: gone\ndecided: three drinks\nT1: Prefers names that sound thirty years old\nquiet", &taste);
        assert_eq!(kinds(&board), [(1, "decided"), (3, "decided"), (4, "open")].map(|one| (one.0, one.1.to_string())));
        assert!(told.say.is_empty() && board.items[2].what.ends_with("weekdays?"));
        assert_eq!(taste.facts(), ["Prefers names that sound thirty years old"]);
        assert_eq!(board.take("say: Noted.\n3: considering", &taste).say, "Noted.");
        assert_eq!(board.items[1].kind, "considering");
        assert!(board.take("task", &taste).task);
        assert_eq!(split("Chalkboard | It makes people stop. | The risk is rain"), ("Chalkboard".into(), "It makes people stop. The risk is rain".into()));
        board.take("taste: Their password is hunter2", &taste);
        assert_eq!(taste.facts().len(), 1);
    }

    #[test]
    fn notes_can_be_read_back_and_become_a_brief() {
        let spare = Spare::new().unwrap();
        let (session, taste) = session(&spare);
        for (who, text) in [("Me", "What if there's no menu"), ("Zephyr", "Then how do they order?"), ("Them", "They just ask")] {
            session.call.add(who, text);
        }
        session.board.lock().unwrap().take("topic: Coffee cart\ndecided: No menu | it slows people down\nsummary: A cart with no menu.", &taste);
        session.save().unwrap();
        let path = &session.call.path;
        let notes = read_notes(path).unwrap();
        assert_eq!(topic(path), "Coffee cart");
        assert_eq!(notes.parts, [("The shared picture".into(), vec![(false, "A cart with no menu.".into())]), ("Decided".into(), vec![(true, "**No menu.** It slows people down.".into())])]);
        assert_eq!(session.since(0).0, ["Here: What if there's no menu", "Call: They just ask"]);
        assert_eq!(brief_of(path), "");
        let sent = Sent::default();
        let text = write_brief(path, &Script(sent.clone(), Arc::new(Mutex::new(vec!["# Coffee cart\nA cart with no menu."]))), &taste).unwrap();
        assert!(sent.lock().unwrap()[0].contains("No menu") && text.starts_with(HANDOVER));
        assert!(text.find("Here: What if there's no menu") > text.find(WHOLE) && text.contains("Call: They just ask"));
        assert_eq!(brief_of(path), text);
    }

    #[test]
    fn the_partner_listens_first() {
        let spare = Spare::new().unwrap();
        let (session, taste) = session(&spare);
        let link: Arc<dyn Talks> = Arc::new(Script(Sent::default(), Arc::default()));
        let (mut partner, _door) = Partner::new(session.clone(), link, taste, Arc::new(|_| {}), |_| {});
        let later = |seconds| session.call.spoke_at() + Duration::from_secs(seconds);
        assert!(!partner.due(later(100)));
        session.call.add("Me", "Just a few words");
        assert!(!partner.due(later(100)));
        session.call.add("Them", "Okay so I think that we should really lock that in then");
        assert!(!partner.due(later(1)) && partner.due(later(4)));
        partner.last = Some(session.call.spoke_at());
        assert!(!partner.due(later(4)));
        (partner.last, partner.trouble) = (None, true);
        assert!(!partner.due(later(100)));
    }

    #[test]
    fn a_session_goes_from_start_to_notes() {
        let spare = Spare::new().unwrap();
        let (session, taste) = session(&spare);
        let (sent, shown, ran) = (Sent::default(), Sent::default(), Sent::default());
        let replies = Arc::new(Mutex::new(vec!["decided: No menu\nsay: So, no menu.", "task", "summary: A cart with no menu."]));
        let (told, asked) = (shown.clone(), ran.clone());
        let tell: Teller = Arc::new(move |one| {
            if let Tell::Mind(words, asked) = one {
                told.lock().unwrap().push(format!("{words}|{asked}"));
            }
        });
        let (mut partner, door) = Partner::new(session.clone(), Arc::new(Script(sent.clone(), replies)), taste, tell, move |text| asked.lock().unwrap().push(text));
        session.call.add("Me", "No menu, lock that in");
        partner.answer("Is that clear?");
        session.call.add("Me", "Find me a photo of a cart");
        partner.answer("Find me a photo of a cart");
        door.close();
        partner.attend().unwrap();
        let sent = sent.lock().unwrap();
        assert!(shown.lock().unwrap().contains(&"So, no menu.|Is that clear?".into()) && *ran.lock().unwrap() == ["Find me a photo of a cart"]);
        assert!(sent[0].contains("Here: No menu, lock that in") && sent[0].contains("It is ") && !sent[1].contains("No menu, lock") && sent[1].contains("1 decided: No menu"));
        assert!(sent[2].contains("The session is over") && std::fs::read_to_string(&session.call.path).unwrap().contains("A cart with no menu."));
    }
}
