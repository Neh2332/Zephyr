use std::borrow::Cow;
use std::sync::OnceLock;

use fancy_regex::{Captures, Regex, RegexBuilder};

pub struct Re {
    source: Cow<'static, str>,
    flags: &'static str,
    anywhere: OnceLock<Regex>,
    whole: OnceLock<Regex>,
    front: OnceLock<Regex>,
}

pub struct Caps<'t>(Captures<'t, str>);

impl<'t> Caps<'t> {
    pub fn get(&self, at: usize) -> Option<&'t str> {
        self.0.get(at).map(|found| found.as_str())
    }

    pub fn at(&self, at: usize) -> &'t str {
        self.get(at).unwrap_or("")
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.name(name).is_some_and(|found| !found.as_str().is_empty())
    }

    pub fn name(&self, name: &str) -> &'t str {
        self.0.name(name).map_or("", |found| found.as_str())
    }

    pub fn first_of(&self, names: &[&str]) -> &'t str {
        names.iter().map(|name| self.name(name)).find(|found| !found.is_empty()).unwrap_or("")
    }

    pub fn start(&self) -> usize {
        self.0.get(0).map_or(0, |found| found.start())
    }

    pub fn end(&self) -> usize {
        self.0.get(0).map_or(0, |found| found.end())
    }
}

impl Re {
    pub const fn new(source: &'static str, flags: &'static str) -> Self {
        Self { source: Cow::Borrowed(source), flags, anywhere: OnceLock::new(), whole: OnceLock::new(), front: OnceLock::new() }
    }

    pub fn of(source: String, flags: &'static str) -> Self {
        Self { source: Cow::Owned(source), flags, anywhere: OnceLock::new(), whole: OnceLock::new(), front: OnceLock::new() }
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn compile(&self, before: &str, after: &str) -> Result<Regex, String> {
        let flags = if self.flags.is_empty() { String::new() } else { format!("(?{})", self.flags) };
        RegexBuilder::new(&format!("{flags}{before}{}{after}", self.source)).backtrack_limit(4_000_000).build().map_err(|error| error.to_string())
    }

    fn ready(&self, before: &str, after: &str) -> Regex {
        self.compile(before, after).unwrap_or_else(|error| panic!("bad pattern {}: {error}", self.source))
    }

    fn anywhere(&self) -> &Regex {
        self.anywhere.get_or_init(|| self.ready("", ""))
    }

    pub fn search<'t>(&self, text: &'t str) -> Option<Caps<'t>> {
        self.anywhere().captures(text).ok().flatten().map(Caps)
    }

    pub fn full<'t>(&self, text: &'t str) -> Option<Caps<'t>> {
        self.whole.get_or_init(|| self.ready(r"\A(?:", r")\z")).captures(text).ok().flatten().map(Caps)
    }

    pub fn front<'t>(&self, text: &'t str) -> Option<Caps<'t>> {
        self.front.get_or_init(|| self.ready(r"\A(?:", ")")).captures(text).ok().flatten().map(Caps)
    }

    pub fn found(&self, text: &str) -> bool {
        self.anywhere().is_match(text).unwrap_or(false)
    }

    pub fn is(&self, text: &str) -> bool {
        self.full(text).is_some()
    }

    pub fn starts(&self, text: &str) -> bool {
        self.front(text).is_some()
    }

    pub fn each<'t>(&self, text: &'t str) -> Vec<Caps<'t>> {
        self.anywhere().captures_iter(text).filter_map(Result::ok).map(Caps).collect()
    }

    pub fn all<'t>(&self, text: &'t str) -> Vec<&'t str> {
        self.anywhere().find_iter(text).filter_map(Result::ok).map(|found| found.as_str()).collect()
    }

    pub fn swap(&self, text: &str, mut with: impl FnMut(&Caps) -> String) -> String {
        let (mut made, mut last) = (String::with_capacity(text.len()), 0);
        for found in self.each(text) {
            made.push_str(&text[last..found.start()]);
            made.push_str(&with(&found));
            last = found.end();
        }
        made.push_str(&text[last..]);
        made
    }

    pub fn sub(&self, with: &str, text: &str) -> String {
        self.swap(text, |_| with.to_string())
    }

    pub fn split<'t>(&self, text: &'t str) -> Vec<&'t str> {
        let (mut parts, mut last) = (Vec::new(), 0);
        for found in self.each(text) {
            parts.push(&text[last..found.start()]);
            last = found.end();
        }
        parts.push(&text[last..]);
        parts
    }
}

#[macro_export]
macro_rules! rx {
    ($source:expr) => {
        $crate::rx!($source, "")
    };
    ($source:expr, $flags:expr) => {{
        static HELD: $crate::re::Re = $crate::re::Re::new($source, $flags);
        &HELD
    }};
}

pub fn escape(text: &str) -> String {
    fancy_regex::escape(text).into_owned()
}
