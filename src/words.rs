use std::collections::HashSet;

use crate::desk;
use crate::fault::{Res, wrong};
use crate::files;
use crate::history::Kind;
use crate::office;
use crate::papers;
use crate::pc::Pc;
use crate::py::count;
use crate::rx;
use crate::safe::{self, name_of, named};
use crate::shield::Place;

const EMPTY: &str = "Nothing is copied. Copy some text first";
const HOWS: &str = "It can be upper, lower, title, one line, no blank lines, sorted, no duplicates, numbered, bullets, count, or replace OLD => NEW";

fn held(pc: &Pc) -> Res<String> {
    let text = pc.os.clipboard().replace("\r\n", "\n");
    if text.trim().is_empty() { wrong(EMPTY) } else { Ok(text) }
}

pub fn grab(pc: &mut Pc, what: &str) -> Res<String> {
    let (low, before) = (what.trim().to_lowercase(), pc.os.clipboard());
    let (place, text) = match low.as_str() {
        "" | "page" | "window" | "all" | "everything" => pc.text_here()?,
        "screen" | "picture" | "image" | "video" => pc.text_pictured()?,
        "link" | "address" | "url" => {
            let (_, address) = desk::page_now(pc)?;
            (pc.place(pc.window(), false), address)
        }
        _ => {
            let path = pc.file_for(what, "")?;
            (Place::new("", &name_of(&path), "files"), papers::text_of(&path, &pc.reader())?)
        }
    };
    let lines = pc.take_text(place, text.trim())?;
    pc.note_sure(true, move |pc| {
        pc.os.set_clipboard(&before);
        Ok(())
    });
    Ok(format!("Copied {}", count(lines, "line")))
}

pub fn save(pc: &mut Pc, name: &str) -> Res<String> {
    let text = held(pc)?;
    let (stem, end) = match name.rsplit_once('.') {
        Some((stem, end)) if ["txt", "md", "docx"].contains(&end.to_lowercase().as_str()) => (stem, end.to_lowercase()),
        _ => (name, "txt".into()),
    };
    let target = safe::fresh(&safe::known("documents").join(format!("{}.{end}", named(if stem.is_empty() { "Copied text" } else { stem })?)))?;
    if end == "docx" { office::write_word(&text, &target)? } else { std::fs::write(&target, &text)? }
    pc.keep_made(std::slice::from_ref(&target));
    Ok(format!("Saved {} in Documents", name_of(&target)))
}

pub fn type_out(pc: &mut Pc) -> Res<String> {
    let text = held(pc)?;
    if text.chars().count() > 20_000 {
        return wrong("That's too long to type. Paste it instead");
    }
    let window = pc.guard()?;
    pc.weigh_paste(window)?;
    pc.do_type(text.trim_end_matches('\n'))?;
    Ok("Typed what was copied".into())
}

fn each(text: &str, change: impl Fn(usize, &str) -> String) -> String {
    text.lines().filter(|line| !line.trim().is_empty()).enumerate().map(|(at, line)| change(at, line.trim())).collect::<Vec<_>>().join("\n")
}

fn unmarked(line: &str) -> String {
    rx!(r"^(?:[-*•]|\d{1,3}[.)])\s+").sub("", line)
}

pub fn changed(text: &str, how: &str) -> Res<String> {
    if let Some((old, new)) = rx!(r"(?:replace )?(.+?)\s*=>\s?(.*)", "is").full(how.trim()).map(|found| (found.at(1).to_string(), found.at(2).to_string())) {
        if !text.contains(&old) {
            return wrong(format!("The copied text doesn't have \"{}\"", crate::py::cut(&old, 40)));
        }
        return Ok(text.replace(&old, &new));
    }
    Ok(match how.trim().to_lowercase().as_str() {
        "upper" | "uppercase" | "capitals" => text.to_uppercase(),
        "lower" | "lowercase" => text.to_lowercase(),
        "title" => text.lines().map(crate::py::title).collect::<Vec<_>>().join("\n"),
        "one line" => crate::py::squish(text),
        "no blank lines" => each(text, |_, line| line.into()),
        "numbered" => each(text, |at, line| format!("{}. {}", at + 1, unmarked(line))),
        "bullets" => each(text, |_, line| format!("- {}", unmarked(line))),
        "sorted" => {
            let mut lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
            lines.sort_by_key(|line| line.to_lowercase());
            lines.join("\n")
        }
        "no duplicates" => {
            let mut seen = HashSet::new();
            text.lines().filter(|line| line.trim().is_empty() || seen.insert(line.trim().to_lowercase())).collect::<Vec<_>>().join("\n")
        }
        _ => return wrong(HOWS),
    })
}

pub fn change(pc: &mut Pc, how: &str) -> Res<String> {
    let before = held(pc)?;
    if how.trim().eq_ignore_ascii_case("count") {
        pc.note_kind(Kind::Safe);
        return Ok(format!("The copied text has {}, {} and {}", count(before.split_whitespace().count(), "word"), count(before.chars().count(), "letter and space").replace("letter and spaces", "letters and spaces"), count(before.lines().count(), "line")));
    }
    if !pc.os.set_clipboard(&changed(&before, how)?) {
        return wrong("The clipboard is busy");
    }
    pc.note_sure(true, move |pc| {
        pc.os.set_clipboard(&before);
        Ok(())
    });
    Ok("Changed the copied text".into())
}

pub fn a_file(text: &str) -> bool {
    !files::kind_said(text).is_empty() || rx!(r"\.[a-z0-9]{2,4}$|\b(?:file|document|doc|report|contract|resume)\b", "i").found(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_text_is_changed_here() {
        for (how, wanted) in [("upper", "B ONE\n\nA TWO\nB ONE"), ("one line", "b one a two b one"), ("numbered", "1. b one\n2. a two\n3. b one"), ("sorted", "a two\nb one\nb one"), ("no duplicates", "b one\n\na two"), ("replace one => 1", "b 1\n\na two\nb 1"), ("replace b => ", " one\n\na two\n one"), ("one => 1", "b 1\n\na two\nb 1")] {
            assert_eq!(changed("b one\n\na two\nb one", how).unwrap(), wanted, "{how}");
        }
        assert_eq!(changed("- a\n2. b", "bullets").unwrap(), "- a\n- b");
        assert!(changed("x", "sideways").is_err() && changed("x", "replace y => z").is_err());
    }
}
