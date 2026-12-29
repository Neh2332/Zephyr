use std::collections::HashMap;
use std::hash::Hash;

pub fn squish(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn cut(text: &str, most: usize) -> &str {
    text.char_indices().nth(most).map_or(text, |(at, _)| &text[..at])
}

pub fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().collect::<String>() + letters.as_str())
}

pub fn title(text: &str) -> String {
    let mut inside = false;
    text.chars()
        .flat_map(|letter| {
            let made: Vec<char> = if !letter.is_alphabetic() {
                vec![letter]
            } else if inside {
                letter.to_lowercase().collect()
            } else {
                letter.to_uppercase().collect()
            };
            inside = letter.is_alphabetic();
            made
        })
        .collect()
}

pub fn trim<'t>(text: &'t str, marks: &str) -> &'t str {
    text.trim_matches(|letter| marks.contains(letter))
}

pub fn trim_end<'t>(text: &'t str, marks: &str) -> &'t str {
    text.trim_end_matches(|letter| marks.contains(letter))
}

pub fn unique<T: PartialEq>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut kept = Vec::new();
    for item in items {
        if !kept.contains(&item) {
            kept.push(item);
        }
    }
    kept
}

pub fn quote_plus(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b' ' => "+".into(),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

pub fn unquote(text: &str) -> String {
    let (held, mut made, mut at) = (text.as_bytes(), Vec::new(), 0);
    while at < held.len() {
        let value = held.get(at + 1..at + 3).filter(|_| held[at] == b'%').and_then(|pair| std::str::from_utf8(pair).ok()).filter(|pair| pair.bytes().all(|byte| byte.is_ascii_hexdigit())).and_then(|pair| u8::from_str_radix(pair, 16).ok());
        made.push(value.unwrap_or(held[at]));
        at += if value.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&made).into_owned()
}

pub fn unquote_plus(text: &str) -> String {
    unquote(&text.replace('+', " "))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    Same,
    Replace,
    Delete,
    Insert,
}

pub struct Matcher<'t, T> {
    a: &'t [T],
    b: &'t [T],
    places: HashMap<&'t T, Vec<usize>>,
}

impl<'t, T: Eq + Hash> Matcher<'t, T> {
    pub fn new(a: &'t [T], b: &'t [T], autojunk: bool) -> Self {
        let mut places: HashMap<&T, Vec<usize>> = HashMap::new();
        for (at, item) in b.iter().enumerate() {
            places.entry(item).or_default().push(at);
        }
        if autojunk && b.len() >= 200 {
            places.retain(|_, held| held.len() <= b.len() / 100 + 1);
        }
        Self { a, b, places }
    }

    fn longest(&self, alo: usize, ahi: usize, blo: usize, bhi: usize) -> (usize, usize, usize) {
        let (mut besti, mut bestj, mut size) = (alo, blo, 0);
        let mut lengths: HashMap<usize, usize> = HashMap::new();
        for i in alo..ahi {
            let mut fresh = HashMap::new();
            for &j in self.places.get(&self.a[i]).map_or(&[][..], |held| held) {
                if j < blo {
                    continue;
                }
                if j >= bhi {
                    break;
                }
                let run = if j == 0 { 1 } else { lengths.get(&(j - 1)).copied().unwrap_or(0) + 1 };
                fresh.insert(j, run);
                if run > size {
                    (besti, bestj, size) = (i + 1 - run, j + 1 - run, run);
                }
            }
            lengths = fresh;
        }
        while besti > alo && bestj > blo && self.a[besti - 1] == self.b[bestj - 1] {
            (besti, bestj, size) = (besti - 1, bestj - 1, size + 1);
        }
        while besti + size < ahi && bestj + size < bhi && self.a[besti + size] == self.b[bestj + size] {
            size += 1;
        }
        (besti, bestj, size)
    }

    pub fn blocks(&self) -> Vec<(usize, usize, usize)> {
        let (mut waiting, mut found) = (vec![(0, self.a.len(), 0, self.b.len())], Vec::new());
        while let Some((alo, ahi, blo, bhi)) = waiting.pop() {
            let (i, j, size) = self.longest(alo, ahi, blo, bhi);
            if size > 0 {
                found.push((i, j, size));
                if alo < i && blo < j {
                    waiting.push((alo, i, blo, j));
                }
                if i + size < ahi && j + size < bhi {
                    waiting.push((i + size, ahi, j + size, bhi));
                }
            }
        }
        found.sort_unstable();
        let mut joined: Vec<(usize, usize, usize)> = Vec::new();
        for (i, j, size) in found {
            match joined.last_mut() {
                Some(last) if last.0 + last.2 == i && last.1 + last.2 == j => last.2 += size,
                _ => joined.push((i, j, size)),
            }
        }
        joined.push((self.a.len(), self.b.len(), 0));
        joined
    }

    pub fn ratio(&self) -> f64 {
        let (same, total) = (self.blocks().iter().map(|block| block.2).sum::<usize>(), self.a.len() + self.b.len());
        if total == 0 { 1.0 } else { 2.0 * same as f64 / total as f64 }
    }

    pub fn changes(&self) -> Vec<(Change, usize, usize, usize, usize)> {
        let (mut i, mut j, mut found) = (0, 0, Vec::new());
        for (ai, bj, size) in self.blocks() {
            let kind = match (i < ai, j < bj) {
                (true, true) => Some(Change::Replace),
                (true, false) => Some(Change::Delete),
                (false, true) => Some(Change::Insert),
                _ => None,
            };
            if let Some(kind) = kind {
                found.push((kind, i, ai, j, bj));
            }
            (i, j) = (ai + size, bj + size);
            if size > 0 {
                found.push((Change::Same, ai, i, bj, j));
            }
        }
        found
    }
}

pub fn close_names(wanted: &str, among: &[String], most: usize, least: f64) -> Vec<String> {
    let mut scored: Vec<(f64, &String)> = among.iter().map(|name| (ratio(name, wanted), name)).filter(|one| one.0 >= least).collect();
    scored.sort_by(|one, other| other.0.total_cmp(&one.0).then_with(|| other.1.cmp(one.1)));
    scored.into_iter().take(most).map(|one| one.1.clone()).collect()
}

pub fn ratio(one: &str, other: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (one.chars().collect(), other.chars().collect());
    Matcher::new(&a, &b, true).ratio()
}

pub fn money(value: f64) -> String {
    let made = format!("{:.2}", value.abs());
    let (whole, part) = made.split_once('.').unwrap_or((&made, "00"));
    let mut spaced = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at) % 3 == 0 {
            spaced.push(',');
        }
        spaced.push(digit);
    }
    format!("{}{spaced}.{part}", if value < 0.0 { "-" } else { "" })
}

pub fn brief(value: f64) -> String {
    let rounded: f64 = format!("{value:.5e}").parse().unwrap_or(value);
    rounded.to_string()
}

pub fn count(number: usize, what: &str) -> String {
    let one = |ending: &str, many: &str| what.strip_suffix(ending).map(|stem| format!("{stem}{many}"));
    let many = one("y", "ies").filter(|_| what.ends_with("py")).or_else(|| one("x", "xes")).unwrap_or_else(|| format!("{what}s"));
    format!("{number} {}", if number == 1 { what } else { &many })
}
