use crate::py::{cut, squish};
use crate::re::Re;
use crate::rx;
pub use crate::tables::switches::*;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Session {
    pub place: usize,
    pub app: String,
    pub title: String,
    pub playing: bool,
    pub current: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Flip {
    pub what: &'static str,
    pub on: bool,
    pub about: &'static str,
}

pub fn words_for(among: &[((&'static str, bool), &'static str)], what: &str, on: bool) -> &'static str {
    among.iter().find(|(key, _)| *key == (what, on)).map_or("", |(_, words)| words)
}

pub fn spoken(said: &str) -> Option<(String, &'static str)> {
    let shapes: [(&Re, &str, &'static str); 7] = [
        (&UNFULL, "exit full screen", "Out of full screen"),
        (&FULL, "full screen", "Full screen"),
        (&PAUSE, "pause", "Paused"),
        (&PLAY, "play", "Playing"),
        (&UNMUTE, "unmute", "Sound is on"),
        (&MUTE, "mute", "Muted"),
        (&DESKTOP, "show desktop", "Done"),
    ];
    shapes.iter().find_map(|(shape, name, reply)| {
        let found = shape.full(said)?;
        let what = found.name("what");
        let sort = if ["music", "song", "track", "playlist"].contains(&what) { "music" } else if what.is_empty() { "" } else { "video" };
        Some((format!("{name} {sort}").trim().to_string(), *reply))
    })
}

pub fn parse(step: &str) -> Option<Flip> {
    let said = squish(&step.to_lowercase());
    let mut names: Vec<_> = STEPS.iter().collect();
    names.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    let (_, (what, on)) = names.into_iter().find(|(name, _)| {
        said == *name || ["play", "pause", "resume"].contains(name) && said.strip_prefix(name).is_some_and(|rest| rx!("(?: the)? (?:music|video|song|it)").is(rest))
    })?;
    Some(Flip { what, on: *on, about: if rx!("music|song").found(&said) { "music" } else { "" } })
}

pub fn plain(name: &str) -> String {
    rx!(r"\s*\([^)]*\)|\s+keyboard shortcut.*").sub("", name).trim().to_lowercase()
}

pub fn named(name: &str) -> Option<(&'static str, bool)> {
    let said = plain(name);
    let found = BUTTON.full(&said)?;
    Some(if found.has("play") || found.has("pause") { ("playing", found.has("play")) } else { ("full", found.has("full")) })
}

pub fn turned_over(before: &str, now: &str) -> bool {
    let (before, now) = (plain(before), plain(now));
    let leads = |words: &str, name: &str| Re::of(format!(r"(?:{words})\b"), "").starts(name);
    before != now
        && PAIRS.iter().any(|pair| {
            let (one, other) = (pair[0], pair[1]);
            leads(one, &before) && !leads(other, &before) && leads(other, &now) || leads(other, &before) && leads(one, &now) && !leads(other, &now)
        })
}

pub fn claim(say: &str, request: &str, title: &str) -> Option<(&'static str, bool)> {
    let whole = r"(?:full ?-?screen|fullscreen)";
    if rx!(r"(?:full ?-?screen|fullscreen)", "i").found(request) && Re::of(format!(r"^{whole}|\b(?:is|it's|'s|now|went|made|put|set|in|exited|left|out of)\b[^.]*\b{whole}"), "i").found(say) {
        return Some(("full", !rx!(r"\b(?:exit(?:ed)?|left|leaving|out of|no longer|not|isn't|off)\b", "i").found(say)));
    }
    if !WATCHED.found(&format!("{request} {title}")) {
        return None;
    }
    if rx!(r"\bpaused\b", "i").found(say) && rx!(r"\b(?:pause|stop)\b", "i").found(request) {
        return Some(("playing", false));
    }
    (rx!(r"\b(?:play|playing|watch|resume|unpause|listen|put on)\b", "i").found(request)
        && rx!(r"^(?:now )?(?:playing|resumed|pressed play)\b|\b(?:is|it's|'s|now|started|resumed|pressed)\b[^.]*\bplay(?:ing)?\b", "i").found(say)
        && !rx!(r"\b(?:not|isn't|won't|can't)\b", "i").found(say))
    .then_some(("playing", true))
}

pub fn fits(session: &Session, program: &str, window: &str) -> (bool, bool) {
    let stem = program.strip_suffix(".exe").unwrap_or(program).to_lowercase();
    let title = session.title.to_lowercase();
    (!stem.is_empty() && session.app.contains(&stem), !title.is_empty() && window.to_lowercase().contains(cut(&title, 60)))
}

pub fn pick(found: &[Session], on: bool, program: &str, window: &str, about: &str, browsers: &[&str]) -> Option<Session> {
    let online = |session: &Session| browsers.iter().any(|name| session.app.contains(name.strip_suffix(".exe").unwrap_or(name)));
    let rank = |session: &Session| {
        let (app, title) = fits(session, program, window);
        (about == "music" && !online(session), title, app, session.playing != on, session.current)
    };
    found.iter().rev().max_by_key(|session| rank(session)).cloned()
}
