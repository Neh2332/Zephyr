use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::LazyLock;

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use serde_json::{Map, Value, json};

use crate::alerts;
use crate::calls;
use crate::fault::{Fault, Res, wrong};
use crate::files::{self, telling, words_of};
use crate::history::Kind;
use crate::images;
use crate::marks::Element;
use crate::office;
use crate::papers::{self, Cell, Table};
use crate::pc::Pc;
use crate::py::{capital, count, cut, quote_plus, squish, trim, trim_end, unique, unquote_plus};
use crate::re::{Re, escape};
use crate::routines;
use crate::rx;
use crate::safe::{self, ending, name_of, named, stem_of};
use crate::shield::{self, Place, squash};
use crate::steps::Step;
use crate::store;
pub use crate::tables::desk::*;
use crate::tools::names;

pub static STYLE: LazyLock<PathBuf> = LazyLock::new(|| store::at("style.json"));

pub fn step(value: Value) -> Step {
    value.as_object().cloned().unwrap_or_default()
}

fn urlencode(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(name, value)| format!("{name}={}", quote_plus(value).replace('+', "%20"))).collect::<Vec<_>>().join("&")
}

fn go(pc: &mut Pc, address: &str) -> Res<()> {
    let held = std::mem::replace(&mut pc.sure, true);
    let went = pc.do_open(address);
    pc.sure = held;
    went
}

fn weigh(pc: &mut Pc, text: &str, site: &str) -> Res<()> {
    if pc.sure {
        return Ok(());
    }
    let why = pc.shield.typing(text, &Place::new(site, "", "chrome.exe"), "message", true, "", "");
    pc.refuse(why)
}

fn mailer(pc: &Pc) -> (&'static str, &'static str, &'static str, &'static [&'static str]) {
    let one = MAILS.iter().find(|one| one.0 == pc.kit.mail).unwrap_or(&MAILS[0]);
    (one.0, one.1.0, one.1.1, one.1.2)
}

pub fn draft(pc: &mut Pc, to: &str, subject: &str, body: &str) -> Res<String> {
    let (to, body) = (trim(&squish(to), " ,;").to_string(), body.replace("\\n", "\n").trim().to_string());
    let (_, site, start, keys) = mailer(pc);
    let known: Vec<&str> = rx!(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+").all(&to);
    if pc.shield.tricky && known.iter().any(|one| !pc.shield.by_user(one)) {
        pc.refuse("A page wanted an email written to someone you didn't name".into())?;
    }
    weigh(pc, &format!("{subject}\n{body}"), site)?;
    let people = known.join(", ");
    let filled: Vec<(&str, &str)> = keys.iter().copied().zip([people.as_str(), subject, &body]).filter(|one| !one.1.is_empty()).collect();
    let address = format!("{start}{}", urlencode(&filled));
    if address.len() > LONGEST_LINK as usize {
        return wrong("That email is too long to open filled in. Open an empty one and type it");
    }
    go(pc, &address)?;
    pc.shield.wrote(&body);
    let missing = if !known.is_empty() || to.is_empty() { String::new() } else { format!(". Add {to}'s address, I don't have it") };
    Ok(format!("The email is ready to check and send{missing}"))
}

pub fn moment(text: &str, now: NaiveDateTime) -> Res<(NaiveDateTime, bool)> {
    let unknown = || Fault::Wrong(format!("I don't know when {} is. Write it like 2026-05-04 15:00", cut(text, 40)));
    if let Some(found) = rx!(r"(\d{4})-(\d\d)-(\d\d)(?:[ T](\d{1,2}):(\d\d))?").search(text) {
        let part = |at: usize| found.at(at).parse::<u32>().unwrap_or(0);
        let day = NaiveDate::from_ymd_opt(part(1) as i32, part(2), part(3)).ok_or_else(unknown)?;
        return Ok((day.and_time(NaiveTime::from_hms_opt(part(4), part(5), 0).ok_or_else(unknown)?), found.get(4).is_none()));
    }
    let (at, _, _) = alerts::find_time(&text.to_lowercase(), now, false).ok_or_else(unknown)?;
    let minute = at.format("%Y-%m-%d %H:%M").to_string();
    Ok((NaiveDateTime::parse_from_str(&minute, "%Y-%m-%d %H:%M").unwrap_or(at), false))
}

pub fn event_link(way: &str, title: &str, start: NaiveDateTime, whole_day: bool, minutes: i64, place: &str) -> String {
    let end = start + if whole_day { Duration::days(1) } else { Duration::minutes(minutes) };
    let place = if place.is_empty() { String::new() } else { format!("&{}", urlencode(&[("location", place)])) };
    if way == "Gmail" {
        let shape = if whole_day { "%Y%m%d" } else { "%Y%m%dT%H%M%S" };
        let dates = format!("{}/{}", start.format(shape), end.format(shape));
        return format!("https://calendar.google.com/calendar/render?{}{place}", urlencode(&[("action", "TEMPLATE"), ("text", title), ("dates", &dates)]));
    }
    let site = MAILS.iter().find(|one| one.0 == way).map_or("outlook.live.com", |one| one.1.0);
    let (from, to) = (start.format("%Y-%m-%dT%H:%M:%S").to_string(), end.format("%Y-%m-%dT%H:%M:%S").to_string());
    format!("https://{site}/calendar/0/deeplink/compose?{}{place}", urlencode(&[("subject", title), ("startdt", &from), ("enddt", &to), ("allday", if whole_day { "true" } else { "false" })]))
}

pub fn minutes_in(text: &str) -> i64 {
    let text = rx!(r"\bhalf (?:an )?hour\b").sub("30 minutes", &rx!(r"(?<!half )\ban hour\b").sub("1 hour", &text.to_lowercase()));
    let hours = rx!(r"(\d+(?:\.\d+)?)\s*h").search(&text).and_then(|found| found.at(1).parse::<f64>().ok()).unwrap_or(0.0);
    let minutes = rx!(r"(\d+)\s*(?:m|$)").search(&text).and_then(|found| found.at(1).parse::<f64>().ok()).unwrap_or(0.0);
    match ((hours * 60.0).round_ties_even() + minutes).min(1440.0) as i64 {
        0 => 60,
        some => some,
    }
}

pub fn event(pc: &mut Pc, title: &str, when: &str, minutes: &str, place: &str) -> Res<String> {
    let (start, whole_day) = moment(when, alerts::now())?;
    let (way, site, _, _) = mailer(pc);
    weigh(pc, &format!("{title}\n{place}"), site)?;
    go(pc, &event_link(way, title, start, whole_day, minutes_in(minutes), place))?;
    let at = if whole_day { String::new() } else { start.format(" at %H:%M").to_string() };
    Ok(format!("{title} on {}{at} is ready to check and save", start.format("%A %-d %B")))
}

fn todo_place() -> PathBuf {
    store::at("todo.json")
}

pub fn todos() -> Vec<Value> {
    store::read_json(&todo_place())["items"].as_array().cloned().unwrap_or_default()
}

fn done(item: &Value) -> bool {
    item["done"] == true
}

fn words(item: &Value) -> &str {
    item["text"].as_str().unwrap_or("")
}

pub fn left_to_do() -> Vec<String> {
    todos().iter().filter(|item| !done(item)).map(|item| words(item).to_string()).collect()
}

fn save_todos(items: Vec<Value>) {
    store::write_json(&todo_place(), &json!({"items": items}));
}

fn keep_todos(pc: &Pc, items: Vec<Value>) {
    let before = todos();
    let mut spare = items.len().saturating_sub(MOST_TODOS as usize);
    let mut kept: Vec<Value> = Vec::with_capacity(items.len());
    for item in items {
        if spare > 0 && done(&item) {
            spare -= 1;
        } else {
            kept.push(item);
        }
    }
    let first = kept.len().saturating_sub(MOST_TODOS as usize);
    save_todos(kept.split_off(first));
    pc.note_sure(true, move |_| {
        save_todos(before.clone());
        Ok(())
    });
}

fn add_todos(pc: &Pc, things: &[&str]) -> Vec<String> {
    let have: Vec<String> = left_to_do().iter().map(|text| squash(text)).collect();
    let tidy = things.iter().map(|thing| cut(trim(&squish(thing), " .,;"), 300).to_string());
    let fresh: Vec<String> = unique(tidy).into_iter().filter(|thing| !thing.is_empty() && !have.contains(&squash(thing))).map(|thing| raised(&thing)).collect();
    if !fresh.is_empty() {
        let at = chrono::Utc::now().timestamp_micros() as f64 / 1e6;
        keep_todos(pc, todos().into_iter().chain(fresh.iter().map(|text| json!({"text": text, "at": at}))).collect());
    }
    fresh
}

fn raised(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

fn crossed(items: Vec<Value>, chosen: &[String]) -> Vec<Value> {
    items
        .into_iter()
        .map(|mut item| {
            if chosen.iter().any(|one| one == words(&item)) {
                item["done"] = json!(true);
            }
            item
        })
        .collect()
}

pub fn finish_todo(text: &str) {
    save_todos(crossed(todos(), &[text.to_string()]));
}

pub fn todo(pc: &mut Pc, text: &str) -> Res<String> {
    let fresh = add_todos(pc, &text.split(';').collect::<Vec<_>>());
    Ok(if fresh.is_empty() { "That's already on your list".into() } else { format!("Added to your to-do list: {}", fresh.join("; ")) })
}

pub fn list_todos(pc: &mut Pc) -> Res<String> {
    pc.note_kind(Kind::Safe);
    pc.kit.read = true;
    let left = left_to_do();
    if left.is_empty() {
        return Ok("Your to-do list is empty".into());
    }
    let more = if left.len() > 20 { format!("\nand {} more", left.len() - 20) } else { String::new() };
    Ok(left.iter().take(20).map(|text| format!("- {text}")).collect::<Vec<_>>().join("\n") + &more)
}

pub fn todo_done(pc: &mut Pc, text: &str) -> Res<String> {
    let (left, wanted) = (unique(left_to_do()), telling(text));
    let mut chosen: Vec<String> = if rx!(r"(?:all|everything|all of (?:it|them))", "i").is(text.trim()) { left.clone() } else { left.iter().filter(|one| holds(one, &wanted)).cloned().collect() };
    if chosen.is_empty() {
        chosen.extend(papers::closest(text, &left));
    }
    if chosen.is_empty() {
        return wrong(format!("{} isn't on your to-do list", cut(text, 60)));
    }
    if chosen.len() > 1 && chosen.len() < left.len() {
        return wrong(format!("{} things match that: {}. Say which", chosen.len(), chosen[..chosen.len().min(4)].join("; ")));
    }
    keep_todos(pc, crossed(todos(), &chosen));
    Ok(format!("Crossed off {}", if chosen.len() == 1 { chosen[0].clone() } else { count(chosen.len(), "thing") }))
}

fn holds(one: &str, wanted: &[String]) -> bool {
    let have = words_of(one);
    !wanted.is_empty() && wanted.iter().all(|word| have.contains(word))
}

pub fn todo_named(text: &str) -> bool {
    let (left, wanted) = (left_to_do(), telling(text));
    left.iter().any(|one| holds(one, &wanted)) || papers::closest(text, &left).is_some()
}

pub fn call_todo(pc: &mut Pc) -> Res<String> {
    let Some(latest) = calls::recent_calls(1).pop() else { return Ok("There are no call notes yet".into()) };
    let notes = calls::read_notes(&latest)?;
    let things = notes.parts.iter().filter(|part| TITLES.found(&part.0)).flat_map(|part| &part.1).map(|line| line.1.as_str());
    let mine: Vec<String> = things.filter(|text| !rx!(r"\W*(?:them|they)\b", "i").starts(text)).map(|text| rx!(r"^(?:\**me\**|i|you)\s*[:\-]\s*", "i").sub("", text).replace("**", "")).collect();
    let fresh = add_todos(pc, &mine.iter().map(String::as_str).collect::<Vec<_>>());
    if fresh.is_empty() {
        return Ok("Nothing new to do came out of your last call".into());
    }
    let when = calls::spell_start(&latest);
    let lower: String = when.chars().take(1).flat_map(char::to_lowercase).chain(when.chars().skip(1)).collect();
    Ok(format!("Added {} from your call {lower}", count(fresh.len(), "thing")))
}

pub fn style_of(text: &str) -> Res<String> {
    let whole = shield::clean(text);
    let text = whole.trim();
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let (said, total) = (rx!(r"[^.!?\n]+[.!?]*").all(text).len(), text.split_whitespace().count());
    if total < 60 {
        return wrong("I need at least 60 words you wrote to learn from");
    }
    let long = (total as f64 / said.max(1) as f64).round_ties_even() as usize;
    let low: Vec<String> = lines.iter().map(|line| trim_end(&line.to_lowercase(), ",.!").to_string()).collect();
    let opens = |hello: &str| {
        let shape = Re::of(format!("{hello}\\b"), "");
        low.iter().filter(|line| shape.starts(line) && line.split_whitespace().count() < 6).count()
    };
    let closes = |goodbye: &str| low.iter().filter(|line| *line == goodbye).count();
    let mut parts = vec![format!("{} sentences", if long < 11 { "short" } else if long > 20 { "long" } else { "medium" })];
    let shortened = rx!(r"\w['\u{2019}](?:s|t|re|ll|ve|d|m)\b").all(text).len();
    parts.push(if shortened * 60 > total { "contractions" } else { "no contractions" }.into());
    for (word, tally, among) in [("opens", &opens as &dyn Fn(&str) -> usize, HELLOS), ("ends", &closes, GOODBYES)] {
        let counts: Vec<usize> = among.iter().map(|one| tally(one)).collect();
        let most = counts.iter().copied().max().unwrap_or(0);
        if most > 0 {
            let first = counts.iter().position(|one| *one == most).unwrap_or(0);
            parts.push(format!("{word} \"{}\"", capital(among[first])));
        }
    }
    let letters: Vec<char> = lines.iter().filter_map(|line| line.chars().next()).filter(|letter| letter.is_alphabetic()).collect();
    if !letters.is_empty() && letters.iter().filter(|letter| letter.is_lowercase()).count() as f64 > letters.len() as f64 * 0.6 {
        parts.push("lowercase".into());
    }
    parts.push(if text.matches('!').count() * 40 > total { "exclamation marks" } else { "no exclamation marks" }.into());
    if text.chars().any(|letter| ('\u{1F300}'..='\u{1FAFF}').contains(&letter)) {
        parts.push("some emoji".into());
    }
    Ok(format!("Write as they do: {}.", parts.join(", ")))
}

fn keep_style(pc: &Pc, before: Value) {
    pc.note_sure(true, move |_| {
        store::write_json(&STYLE, &before);
        Ok(())
    });
}

pub fn style(pc: &mut Pc, what: &str) -> Res<String> {
    let text = if rx!(r"\b(?:copied|clipboard)\b", "i").found(what) {
        pc.os.clipboard()
    } else {
        let eyes = pc.reader();
        let paths = pc.files_for(what, "", true)?;
        paths.iter().take(20).map(|path| papers::text_of(path, &eyes)).collect::<Res<Vec<_>>>()?.join("\n")
    };
    let (line, before) = (style_of(&text)?, store::read_json(&STYLE));
    store::write_json(&STYLE, &json!({"line": line}));
    keep_style(pc, before);
    Ok(format!("Learned how you write. {} I kept only that line, not your text", line.replace("Write as they do", "You use")))
}

pub fn forget_style(pc: &mut Pc) -> Res<String> {
    let before = store::read_json(&STYLE);
    if STYLE.exists() {
        std::fs::remove_file(&*STYLE)?;
    }
    keep_style(pc, before);
    Ok("Forgot how you write".into())
}

pub fn own_style(request: &str) -> String {
    if WRITES.found(request) { store::read_json(&STYLE)["line"].as_str().unwrap_or("").to_string() } else { String::new() }
}

pub fn plain_address(address: &str) -> String {
    let whole = if address.contains("://") { address.to_string() } else { format!("https://{address}") };
    let (scheme, rest) = whole.split_once("://").unwrap_or(("https", &whole));
    let rest = rest.split('#').next().unwrap_or("");
    let (place, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = place.find('/').map_or((place, ""), |at| place.split_at(at));
    let host = host.rsplit('@').next().unwrap_or("");
    let pairs = query.split('&').filter_map(|part| part.split_once('=')).filter(|part| !part.1.is_empty()).map(|(name, value)| (unquote_plus(name), unquote_plus(value)));
    let kept: Vec<String> = pairs.filter(|(name, value)| !TRACKING.starts(name) && value.chars().count() < 80 && !crate::tables::shield::SECRET_VALUE.found(value)).map(|(name, value)| format!("{}={}", quote_plus(&name), quote_plus(&value))).collect();
    format!("{}://{host}{path}{}{}", scheme.to_lowercase(), if kept.is_empty() { "" } else { "?" }, kept.join("&"))
}

fn page_name(title: &str) -> String {
    rx!(r"\s+[-\u{2013}\u{2014}]\s+[^-\u{2013}\u{2014}]*$").sub("", title)
}

pub fn page_now(pc: &mut Pc) -> Res<(String, String)> {
    let found = pc.scan();
    let Some(address) = found.iter().map(|one| &one.1).find(|one| one.kind == "document" && rx!("https?://").starts(&one.value)).map(|one| one.value.clone()) else { return wrong("Open the page the fact comes from first") };
    let window = pc.window();
    let title = pc.place(window, false).title;
    let short = page_name(&title);
    Ok((if short.is_empty() { title } else { short }, plain_address(&address)))
}

pub fn source(pc: &mut Pc, fact: &str) -> Res<String> {
    let fact = squish(&shield::clean(fact));
    let (title, address) = page_now(pc)?;
    let there = pc.words_on_page().join(" ");
    let comma = rx!(r"(?<=\d),(?=\d)");
    let (flat, said) = (comma.sub("", &there), comma.sub("", &fact));
    let lost: Vec<&str> = rx!(r"\d+(?:\.\d+)?").all(&said).into_iter().filter(|number| !Re::of(format!(r"(?<![\d.]){}(?!\d|\.\d)", escape(number)), "").found(&flat)).take(3).collect();
    if !there.is_empty() && !lost.is_empty() {
        return wrong(format!("This page doesn't say {}. Write only what it says", lost.join(", ")));
    }
    if pc.kit.facts.len() >= FACTS as usize {
        return wrong("That's as many facts as one report holds. Save it first");
    }
    let one = (fact, title, address);
    if !pc.kit.facts.contains(&one) {
        pc.kit.facts.push(one);
    }
    pc.note_kind(Kind::Safe);
    Ok(format!("Kept, {} so far", count(pc.kit.facts.len(), "fact")))
}

pub fn report(pc: &mut Pc, title: &str, summary: &str) -> Res<String> {
    if pc.kit.facts.is_empty() {
        return wrong("Keep some facts with tool source first");
    }
    let title = named(if title.is_empty() { "Research" } else { title })?;
    let facts = pc.kit.facts.clone();
    let pages = unique(facts.iter().map(|one| (one.1.clone(), one.2.clone())));
    let mut lines = vec![format!("# {title}")];
    lines.extend(summary.replace("\\n", "\n").split('\n').map(String::from));
    lines.push("## What I found".into());
    lines.extend(facts.iter().map(|one| format!("- {} [{}]", one.0, pages.iter().position(|page| (&page.0, &page.1) == (&one.1, &one.2)).unwrap_or(0) + 1)));
    lines.push("## Sources".into());
    lines.extend(pages.iter().enumerate().map(|(at, (name, address))| format!("{}. {name}: {address} (read {})", at + 1, alerts::now().format("%d %B %Y"))));
    let target = safe::fresh(&safe::known("documents").join(format!("{title}.docx")))?;
    office::write_word(&lines.join("\n"), &target)?;
    pc.kit.facts.clear();
    let made = target.clone();
    pc.keep_with(std::slice::from_ref(&target), move |pc| {
        pc.kit.facts = facts.clone();
        let _ = std::fs::remove_file(&made);
        Ok(())
    });
    Ok(format!("Saved {} in Documents with {}", name_of(&target), count(pages.len(), "source")))
}

fn as_table(rows: Vec<Vec<String>>) -> Table {
    rows.into_iter().map(|row| row.into_iter().map(Cell::Text).collect()).collect()
}

fn table_shown(pc: &mut Pc) -> Res<Table> {
    let cells = pc.table_here();
    if !cells.is_empty() {
        let size = |pick: fn(&crate::os::Cell) -> i32| cells.iter().map(pick).max().unwrap_or(0).clamp(0, 20_000) as usize + 1;
        let (tall, wide) = (size(|cell| cell.0), size(|cell| cell.1));
        let mut rows = vec![vec![String::new(); wide]; tall];
        for (row, column, text) in &cells {
            if let Some(held) = rows.get_mut(*row as usize).and_then(|row| row.get_mut(*column as usize)).filter(|held| held.is_empty()) {
                *held = text.clone();
            }
        }
        rows.retain(|row| row.iter().any(|cell| !cell.is_empty()));
        if rows.len() > 1 && wide > 1 {
            return Ok(as_table(rows));
        }
    }
    let mut shown: Vec<Element> = pc.scan().into_iter().map(|one| one.1).filter(|one| !one.name.is_empty() && ["text", "link", "word", "item"].contains(&one.kind)).collect();
    shown.sort_by_key(|one| (one.rect.1 + one.rect.3, one.rect.0));
    let mut lines: Vec<(f64, Vec<(String, f64, f64)>)> = Vec::new();
    for one in shown {
        let middle = (one.rect.1 + one.rect.3) as f64 / 2.0;
        let cell = (one.name, one.rect.0 as f64, one.rect.2 as f64);
        match lines.last_mut() {
            Some(last) if (last.0 - middle).abs() < (one.rect.3 - one.rect.1) as f64 / 2.0 => last.1.push(cell),
            _ => lines.push((middle, vec![cell])),
        }
    }
    let runs: Vec<Vec<_>> = lines
        .into_iter()
        .map(|line| line.1)
        .filter(|cells| cells.len() > 1)
        .map(|mut cells| {
            cells.sort_by(|one, other| one.1.total_cmp(&other.1));
            cells
        })
        .collect();
    let rows = papers::in_columns(&runs);
    if rows.len() < 2 { wrong("I can't see a table on this page") } else { Ok(as_table(rows)) }
}

pub fn grab(pc: &mut Pc, name: &str) -> Res<String> {
    let rows = table_shown(pc)?;
    let window = pc.window();
    let title = page_name(&pc.os.title(window));
    let name = [name, cut(&title, 60), "Table"].into_iter().find(|one| !one.is_empty()).unwrap_or("Table").to_string();
    let target = safe::fresh(&safe::known("documents").join(format!("{}.xlsx", named(&name)?)))?;
    papers::write_table(&rows, &target, false)?;
    pc.keep_made(std::slice::from_ref(&target));
    Ok(format!("Saved {} to {} in Documents", count(rows.len(), "row"), name_of(&target)))
}

fn pick_row<'t>(rows: &'t [Vec<Cell>], which: &str, name: &str) -> Res<&'t Vec<Cell>> {
    let which = which.trim();
    let low = which.to_lowercase();
    match low.as_str() {
        "" if rows.len() == 1 => return Ok(&rows[0]),
        "" => return wrong(format!("{name} has {} rows. Say which one", rows.len())),
        "first" | "the first" => return Ok(&rows[0]),
        "last" | "the last" => return Ok(&rows[rows.len() - 1]),
        _ => {}
    }
    let wanted = squash(which);
    let worded = |row: &Vec<Cell>| -> Vec<String> { row.iter().filter(|cell| **cell != Cell::Blank).map(Cell::worded).collect() };
    let exact: Vec<&Vec<Cell>> = rows.iter().filter(|row| worded(row).iter().any(|cell| squash(cell) == wanted)).collect();
    if let [only] = exact[..] {
        return Ok(only);
    }
    let number = rx!(r"(?:row |line |number )?(\d+)", "i").full(which).and_then(|found| found.at(1).parse::<usize>().ok());
    if let Some(row) = number.and_then(|number| rows.get(number.checked_sub(1)?)) {
        return Ok(row);
    }
    let near = if exact.is_empty() { rows.iter().filter(|row| squash(&worded(row).join(" ")).contains(&wanted)).collect() } else { exact };
    match near[..] {
        [only] => Ok(only),
        [] => wrong(format!("No row in {name} matches {}", cut(which, 40))),
        _ => wrong(format!("{} rows in {name} match {}", near.len(), cut(which, 40))),
    }
}

fn read_back(pc: &mut Pc) -> BTreeMap<u32, Element> {
    let window = pc.window();
    let found = pc.numbered(window);
    pc.elements = found.iter().map(|(number, one)| (*number, one.clone())).collect();
    found
}

fn landed(value: &str, shown: &str) -> bool {
    let (value, shown) = (squash(value), squash(shown));
    !shown.is_empty() && (shown.contains(&value) || value.contains(&shown))
}

pub fn filled_rows(path: &std::path::Path, pc: &Pc) -> Res<Table> {
    let rows: Table = papers::table_of(path, &pc.reader())?.into_iter().filter(|row| row.iter().any(|cell| !cell.worded().is_empty())).collect();
    if rows.len() < 2 { wrong(format!("{} needs a first line of names and at least one row", name_of(path))) } else { Ok(rows) }
}

pub fn sheet_named(pc: &mut Pc, text: &str) -> Res<PathBuf> {
    let kind = files::kind_said(text);
    pc.file_for(text, if kind.is_empty() { "spreadsheet" } else { kind })
}

pub fn form(pc: &mut Pc, what: &str, which: &str) -> Res<String> {
    let path = sheet_named(pc, what)?;
    let (rows, name) = (filled_rows(&path, pc)?, name_of(&path));
    let row = pick_row(&rows[1..], which, &name)?;
    let given: Vec<(String, String)> = rows[0].iter().zip(row).map(|(head, cell)| (head.worded(), cell.worded())).filter(|one| !one.0.is_empty() && !one.1.is_empty()).collect();
    let boxes: BTreeMap<u32, Element> = read_back(pc).into_iter().filter(|(_, one)| ["edit", "combobox"].contains(&one.kind) && !one.name.is_empty() && !shield::ADDRESS_BAR.found(&one.name) && !shield::SEARCH_BOX.found(&one.name)).collect();
    if boxes.is_empty() {
        return wrong("I can't see a form to fill in here");
    }
    let (mut filled, mut missed, mut private): (Vec<(String, u32, String)>, Vec<String>, Vec<String>) = Default::default();
    let put = |pc: &mut Pc, number: u32, value: &str| {
        pc.check()?;
        pc.perform(&step(json!({"do": "fill", "id": number, "text": value})))
    };
    for (head, value) in &given {
        let free: Vec<(u32, String)> = boxes.iter().filter(|(number, _)| !filled.iter().any(|one| one.1 == **number)).map(|(number, one)| (*number, one.name.clone())).collect();
        let Some(name) = papers::closest(head, &unique(free.iter().map(|one| one.1.clone()))) else {
            missed.push(head.clone());
            continue;
        };
        if routines::private(&format!("{head} {name}"), value) {
            private.push(head.clone());
            continue;
        }
        let number = free.iter().find(|one| one.1 == name).map_or(0, |one| one.0);
        put(pc, number, value)?;
        filled.push((head.clone(), number, value.clone()));
    }
    if filled.is_empty() {
        let heads: Vec<&str> = given.iter().map(|one| one.0.as_str()).collect();
        let named: Vec<&str> = boxes.values().take(8).map(|one| cut(&one.name, 30)).collect();
        return wrong(format!("None of the columns ({}) match the boxes ({})", heads.join(", "), named.join(", ")));
    }
    let mut now = read_back(pc);
    let again: Vec<(u32, String)> = filled.iter().filter(|one| now.get(&one.1).is_some_and(|held| held.kind == "edit" && held.value.is_empty())).map(|one| (one.1, one.2.clone())).collect();
    if !again.is_empty() {
        for (number, value) in &again {
            put(pc, *number, value)?;
        }
        now = read_back(pc);
    }
    let odd: Vec<&str> = filled.iter().filter(|one| now.get(&one.1).is_none_or(|held| !landed(&one.2, &held.value))).map(|one| one.0.as_str()).collect();
    let empty: Vec<&str> = boxes.iter().filter(|(number, one)| one.value.is_empty() && !filled.iter().any(|held| held.1 == **number)).map(|one| cut(&one.1.name, 30)).take(5).collect();
    pc.kit.read = true;
    let mut notes = vec![format!("Filled {} from {name}. Nothing was submitted", count(filled.len() - odd.len(), "box").replace("boxs", "boxes"))];
    if !missed.is_empty() {
        notes.push(format!("No box for {}", missed[..missed.len().min(5)].join(", ")));
    }
    if !private.is_empty() {
        notes.push(format!("Left {} for you", private.join(", ")));
    }
    if !odd.is_empty() {
        notes.push(format!("Check {}", odd.join(", ")));
    }
    if !empty.is_empty() {
        notes.push(format!("Still empty: {}", empty.join(", ")));
    }
    Ok(notes.join(". "))
}

pub fn print_files(pc: &mut Pc, what: &str, copies: &str) -> Res<String> {
    let paths = pc.files_for(what, "", true)?;
    let number = rx!(r"\d+").search(copies).map_or(1, |found| found.at(0).parse::<usize>().unwrap_or(COPIES as usize)).clamp(1, COPIES as usize);
    let printable = |path: &&PathBuf| ["pdf", "picture", "word", "spreadsheet", "slides", "text"].contains(&files::kind_of(path)) && ![".html", ".xml"].contains(&ending(path).as_str());
    if let Some(odd) = paths.iter().find(|path| !printable(path)) {
        return wrong(format!("I can't print {}", name_of(odd)));
    }
    let Some(printer) = pc.os.printer() else { return wrong("This PC has no printer set up") };
    pc.ask(&format!("Print {}", names(&paths, 3)), &format!("{} on {printer}", count(number, "copy").replace("copys", "copies")))?;
    pc.final_step();
    for path in &paths {
        pc.check()?;
        pc.act(format!("Printing {}", name_of(path)));
        pc.os.print_file(path, number)?;
    }
    Ok(format!("Sent {} to {printer}", names(&paths, 3)))
}

pub fn scan_page(pc: &mut Pc, name: &str) -> Res<String> {
    let name = if name.is_empty() { alerts::now().format("Scan %Y-%m-%d %H.%M").to_string() } else { name.into() };
    let target = safe::fresh(&safe::known("documents").join(format!("{}.pdf", named(&name)?)))?;
    pc.act("Scanning");
    papers::picture_pdf(&[&images::image_of(&pc.os.scan_page()?)], &target)?;
    pc.keep_made(std::slice::from_ref(&target));
    Ok(format!("Scanned to {} in Documents", name_of(&target)))
}

fn codes_in(image: &image::DynamicImage) -> Vec<String> {
    let gray = image.to_luma8();
    let (wide, tall) = gray.dimensions();
    let found = rxing::helpers::detect_multiple_in_luma(gray.into_raw(), wide, tall).unwrap_or_default();
    found.into_iter().map(|code| code.getText().to_string()).filter(|text| !text.is_empty()).collect()
}

pub fn read_code(pc: &mut Pc, what: &str) -> Res<String> {
    pc.note_kind(Kind::Safe);
    let mut found = Vec::new();
    if rx!(r"\b(?:screen|page|window|here|this)\b", "i").found(what) && pc.selected().is_empty() {
        let window = pc.here();
        found.extend(pc.portrait(window).iter().flat_map(|shown| codes_in(&images::image_of(shown))));
    } else {
        let path = pc.file_for(what, "")?;
        if files::kind_of(&path) == "pdf" {
            papers::pages(&path, 2.0, 20, &mut |page| {
                found.extend(codes_in(&images::image_of(&page)));
                Ok(())
            })?;
        } else {
            found = codes_in(&images::open(&path)?);
        }
    }
    if found.is_empty() {
        return Ok("I can't find a barcode or QR code there".into());
    }
    let title = count(found.len(), "code");
    Ok(pc.tell_text(&title, &unique(found).join("\n"), 2000))
}

pub fn make_code(pc: &mut Pc, text: &str) -> Res<String> {
    use rxing::Writer;
    if text.chars().count() > 1500 {
        return wrong("That's too much for a QR code");
    }
    let dots = rxing::qrcode::QRCodeWriter.encode(text, &rxing::BarcodeFormat::QR_CODE, 0, 0).map_err(|error| Fault::Wrong(error.to_string()))?;
    let (wide, tall) = (dots.getWidth(), dots.getHeight());
    let image = image::GrayImage::from_fn(wide * 12, tall * 12, |x, y| image::Luma([if dots.get(x / 12, y / 12) { 0 } else { 255 }]));
    let name = safe::named_to(&format!("QR {}", rx!("https?://").sub("", text)), 40)?;
    let target = safe::fresh(&safe::known("pictures").join(format!("{name}.png")))?;
    images::save(&image.into(), &target)?;
    pc.keep_made(std::slice::from_ref(&target));
    Ok(format!("Saved {}.png in Pictures", stem_of(&target)))
}

pub fn without(held: &Map<String, Value>, name: &str) -> Map<String, Value> {
    held.iter().filter(|one| one.0 != name).map(|(key, value)| (key.clone(), value.clone())).collect()
}
