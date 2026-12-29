use crate::monitors::Rect;
use crate::rx;
use crate::tables::alongside::STRAIGHT;

#[derive(Clone, Debug)]
pub struct Bit {
    pub text: String,
    pub rect: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub top: i32,
    pub bottom: i32,
}

pub fn straight(text: &str) -> String {
    text.chars()
        .map(|letter| STRAIGHT.iter().find(|(code, _)| *code == letter as i64).map_or_else(|| letter.to_string(), |(_, plain)| plain.to_string()))
        .collect()
}

pub fn blocks(bits: &[Bit]) -> Vec<Vec<Word>> {
    let (mut found, mut words, mut open): (Vec<Vec<Word>>, Vec<Word>, String) = (Vec::new(), Vec::new(), String::new());
    let (mut last, mut top, mut bottom) = (None::<Rect>, 0, 0);
    let end_word = |open: &mut String, words: &mut Vec<Word>, top: i32, bottom: i32| {
        if !open.is_empty() {
            words.push(Word { text: std::mem::take(open), top, bottom });
        }
    };
    for bit in bits {
        let (text, rect) = (straight(&bit.text), bit.rect);
        if let Some(last) = last {
            let tall = (last.3 - last.1).min(rect.3 - rect.1).max(1) as f64;
            let level = (last.3.min(rect.3) - last.1.max(rect.1)) as f64 > tall * 0.5;
            let (across, down) = ((rect.0 - last.2) as f64, (rect.1 - last.3) as f64);
            if !(level && -tall * 0.4 < across && across < tall * 0.17) {
                end_word(&mut open, &mut words, top, bottom);
                let near = if level { 0.0 <= across && across < tall * 3.0 } else { -tall * 0.5 < down && down < tall * 1.6 };
                if !near && !words.is_empty() {
                    found.push(std::mem::take(&mut words));
                }
            }
        }
        for piece in rx!(r"\s+|\S+").all(&text) {
            if piece.trim().is_empty() {
                end_word(&mut open, &mut words, top, bottom);
            } else {
                open.push_str(piece);
                (top, bottom) = (rect.1, rect.3);
            }
        }
        last = Some(rect);
    }
    end_word(&mut open, &mut words, top, bottom);
    if !words.is_empty() {
        found.push(words);
    }
    found
}

fn flat(word: &str) -> String {
    rx!(r"\W").sub("", &word.to_lowercase())
}

pub fn start_of(found: &[Vec<Word>], first: &str) -> Vec<String> {
    let wanted: Vec<String> = straight(first).split_whitespace().map(flat).filter(|word| !word.is_empty()).collect();
    let mut best: Option<((usize, usize), Vec<String>)> = None;
    for block in found {
        let said: Vec<String> = block.iter().map(|word| flat(&word.text)).collect();
        for place in 0..said.len() {
            let same = wanted.iter().zip(&said[place..]).take_while(|(one, other)| one == other).count();
            let score = (same, said.len() - place);
            if same > 0 && best.as_ref().is_none_or(|held| score > held.0) {
                best = Some((score, block[place..].iter().map(|word| word.text.clone()).collect()));
            }
        }
    }
    best.filter(|held| held.0.0 >= wanted.len().min(3)).map(|held| held.1).unwrap_or_default()
}

pub fn rest_of(found: &[Vec<Word>], typed: &[String]) -> Option<Vec<String>> {
    let need = typed.len().min(4);
    let mut best: Option<((bool, usize), Vec<String>)> = None;
    for block in found {
        for end in need..=block.len() {
            let same = block[..end].iter().rev().zip(typed.iter().rev()).take(30).take_while(|(one, other)| one.text == **other).count();
            let score = (end < block.len(), same);
            if same >= need && best.as_ref().is_none_or(|held| score > held.0) {
                best = Some((score, block[end..].iter().map(|word| word.text.clone()).collect()));
            }
        }
    }
    best.map(|held| held.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bit(text: &str, rect: Rect) -> Bit {
        Bit { text: text.into(), rect }
    }

    #[test]
    fn lines_join_and_columns_stay_apart() {
        let found = blocks(&[bit("The qui", (0, 0, 60, 20)), bit("ck fox", (61, 0, 110, 20)), bit("jumps over", (0, 24, 90, 44)), bit("Menu", (600, 0, 660, 20))]);
        let said: Vec<Vec<&str>> = found.iter().map(|block| block.iter().map(|word| word.text.as_str()).collect()).collect();
        assert_eq!(said, [vec!["The", "quick", "fox", "jumps", "over"], vec!["Menu"]]);
        assert_eq!(start_of(&found, "quick fox"), ["quick", "fox", "jumps", "over"]);
        assert_eq!(rest_of(&found, &["The".into(), "quick".into()]), Some(vec!["fox".into(), "jumps".into(), "over".into()]));
        assert_eq!(rest_of(&found, &["nothing".into()]), None);
    }
}
