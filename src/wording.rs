use std::collections::BTreeSet;

use crate::py::{Change, Matcher, capital, squish, trim};
use crate::re::{Re, escape};
use crate::rx;
use crate::tables::voice::FILLER;

pub fn tidy(text: &str) -> String {
    capital(trim(&squish(&FILLER.sub("", text)), " ,"))
}

pub fn words(text: &str) -> Vec<String> {
    rx!("[a-z0-9']+").all(&text.to_lowercase()).into_iter().map(String::from).collect()
}

pub fn settle_on(sharp: &str, quick: &str, names: &[String]) -> (String, String) {
    if sharp.is_empty() || quick.is_empty() {
        return if !sharp.is_empty() && words(sharp).len() < 4 { Default::default() } else { (if sharp.is_empty() { quick } else { sharp }.into(), String::new()) };
    }
    let (ours, theirs): (Vec<&str>, Vec<&str>) = (sharp.split_whitespace().collect(), quick.split_whitespace().collect());
    let known: BTreeSet<String> = names.iter().map(|name| words(name).join(" ")).filter(|name| !name.is_empty()).collect();
    let flat = |side: &[&str]| side.iter().map(|word| words(word).join(" ")).collect::<Vec<_>>();
    let (a_side, b_side) = (flat(&ours), flat(&theirs));
    let (mut merged, mut differ) = (Vec::new(), false);
    for (kind, a, b, c, d) in Matcher::new(&a_side, &b_side, false).changes() {
        let said = b_side[c..d].join(" ").trim().to_string();
        let named = kind == Change::Replace && known.iter().any(|name| Re::of(format!(r"\b{}\b", escape(name)), "").found(&said));
        merged.extend_from_slice(if named { &theirs[c..d] } else { &ours[a..b] });
        differ |= kind != Change::Same && !named && a_side[a..b].concat() != b_side[c..d].concat();
    }
    (merged.join(" "), if differ { quick.into() } else { String::new() })
}
