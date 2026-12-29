use crate::rx;
use crate::tables::monitors::SPOT;

pub type Rect = (i32, i32, i32, i32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Monitor {
    pub rect: Rect,
    pub work: Rect,
    pub main: bool,
    pub side: &'static str,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Spot {
    Home,
    Screen(String),
    At(String, String),
}

pub fn arranged(mut found: Vec<(Rect, Rect, bool)>) -> Vec<Monitor> {
    found.sort_by_key(|one| one.0.0);
    let last = found.len().saturating_sub(1);
    let side = |at| if last == 0 { "" } else if at == 0 { "left" } else if at == last { "right" } else { "middle" };
    found.into_iter().enumerate().map(|(at, (rect, work, main))| Monitor { rect, work, main, side: side(at) }).collect()
}

pub fn spot_of(text: &str) -> Option<Spot> {
    let found = SPOT.full(text.trim())?;
    let words = rx!("cent(?:er|re)").sub("middle", &found.name("spot").to_lowercase()).replace('-', " ");
    let of = found.name("of").to_lowercase().trim().to_string();
    if let Some(shown) = rx!(r"(?:((?:non[- ]?main|not main|secondary|second|other|side|main|primary|left|right)) )?(?:screen|monitor|display)").full(&of) {
        return Some(Spot::At(words, shown.get(1).unwrap_or("screen").to_string()));
    }
    if rx!(r"\b(?:screen|monitor|display)\b").found(&of) {
        return None;
    }
    Some(Spot::At(words, if ["window", "app", "page"].contains(&of.as_str()) { "window".into() } else { of }))
}

pub fn spot_in(spot: &str, area: Rect, tall: i32, half: i32) -> (i32, i32) {
    let (left, top, right, bottom) = area;
    let across = if spot.contains("left") { left + half } else if spot.contains("right") { right - half } else { (left + right).div_euclid(2) };
    let down = if spot.contains("top") { top } else if spot.contains("bottom") { bottom } else { (top + bottom - tall).div_euclid(2) };
    (across, down)
}

pub fn inside_of(rect: Rect, area: Rect) -> bool {
    let (x, y) = ((rect.0 + rect.2).div_euclid(2), (rect.1 + rect.3).div_euclid(2));
    area.0 <= x && x < area.2 && area.1 <= y && y < area.3
}

pub fn holding(rect: Rect, among: &[Monitor]) -> Option<Monitor> {
    let shared = |one: &Monitor| {
        let wide = (rect.2.min(one.rect.2) - rect.0.max(one.rect.0)).max(0) as i64;
        wide * (rect.3.min(one.rect.3) - rect.1.max(one.rect.1)).max(0) as i64
    };
    among.iter().max_by_key(|one| (shared(one), one.main)).copied()
}

pub fn label(monitor: &Monitor) -> String {
    if monitor.side.is_empty() { String::new() } else { format!("{}, {}", monitor.side, if monitor.main { "main" } else { "non-main" }) }
}

pub fn pick(name: &str, current: Option<Monitor>, among: &[Monitor]) -> Result<Monitor, String> {
    let name = name.to_lowercase().replace(['-', ' '], "");
    if among.len() < 2 {
        return Err("Only one monitor is connected.".into());
    }
    let found = match name.as_str() {
        "main" | "primary" => among.iter().find(|one| one.main),
        "left" => among.first(),
        "right" => among.last(),
        "other" | "side" if current.is_some() => among.iter().find(|one| Some(**one) != current),
        _ => among.iter().find(|one| !one.main),
    };
    found.copied().ok_or_else(|| "That monitor isn't connected.".into())
}

pub fn tile(spot: &str, area: Rect, now: Rect) -> Rect {
    let (left, top, right, bottom) = area;
    let (wide, tall) = (right - left, bottom - top);
    if spot == "center" {
        let (across, down) = ((now.2 - now.0).min(wide), (now.3 - now.1).min(tall));
        let (x, y) = (left + (wide - across) / 2, top + (tall - down) / 2);
        return (x, y, x + across, y + down);
    }
    let has = |word: &str| spot.split(' ').any(|one| one == word);
    let share = if has("third") { 3 } else { 2 };
    let across = if has("left") { (left, left + wide / share) } else if has("right") { (right - wide / share, right) } else if has("third") { (left + wide / 3, right - wide / 3) } else { (left, right) };
    let down = if has("top") { (top, top + tall / 2) } else if has("bottom") { (bottom - tall / 2, bottom) } else { (top, bottom) };
    (across.0, down.0, across.1, down.1)
}

pub fn even(value: f64) -> i32 {
    value.round_ties_even() as i32
}

pub fn new_rect(rect: Rect, start: &Monitor, end: &Monitor) -> Rect {
    if rect == start.rect {
        return end.rect;
    }
    let (left, top, right, bottom) = rect;
    let (wide, tall) = ((right - left).min(end.work.2 - end.work.0), (bottom - top).min(end.work.3 - end.work.1));
    let spare = [(start.work.2 - start.work.0 - (right - left)).max(0), (start.work.3 - start.work.1 - (bottom - top)).max(0)];
    let room = [end.work.2 - end.work.0 - wide, end.work.3 - end.work.1 - tall];
    let share = |gone: i32, spare: i32| if spare > 0 { (gone as f64 / spare as f64).clamp(0.0, 1.0) } else { 0.0 };
    let x = even(end.work.0 as f64 + room[0] as f64 * share(left - start.work.0, spare[0]));
    let y = even(end.work.1 as f64 + room[1] as f64 * share(top - start.work.1, spare[1]));
    (x, y, x + wide, y + tall)
}
