use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use crate::fault::{Fault, Res, wrong};
use crate::papers::{Cell, amount, is_formula, is_risky, typed};
use crate::py::cut;
use crate::re::{Re, escape as escape_re};
use crate::rx;
use crate::safe::name_of;

const BLANK_WORD: &[u8] = include_bytes!("assets/blank.docx");
const BLANK_SLIDES: &[u8] = include_bytes!("assets/blank.pptx");
const DEEPEST: usize = 400;
const LARGEST: u64 = 400_000_000;

#[derive(Clone, Debug)]
pub enum Piece {
    Tag(Tag),
    Text(String),
    Raw(String),
}

#[derive(Clone, Debug, Default)]
pub struct Tag {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub kids: Vec<Piece>,
}

pub fn escape(text: &str) -> String {
    text.chars().filter(|one| !one.is_control() || "\t\n\r".contains(*one)).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn unescape(text: &str) -> String {
    rx!(r"&(#x[0-9a-fA-F]+|#\d+|\w+);").swap(text, |found| {
        let name = found.at(1);
        let code = |digits: &str, base| u32::from_str_radix(digits, base).ok().and_then(char::from_u32).map(String::from);
        match name {
            "lt" => "<".into(),
            "gt" => ">".into(),
            "amp" => "&".into(),
            "quot" => "\"".into(),
            "apos" => "'".into(),
            _ => name.strip_prefix("#x").map_or_else(|| name.strip_prefix('#').and_then(|one| code(one, 10)), |one| code(one, 16)).unwrap_or_else(|| found.at(0).into()),
        }
    })
}

impl Tag {
    pub fn new(name: &str, attrs: &[(&str, &str)], kids: Vec<Piece>) -> Self {
        Self { name: name.into(), attrs: attrs.iter().map(|one| (one.0.into(), escape(one.1))).collect(), kids }
    }

    pub fn attr(&self, name: &str) -> Option<String> {
        self.attrs.iter().find(|one| one.0 == name).map(|one| unescape(&one.1))
    }

    pub fn set(&mut self, name: &str, value: &str) {
        match self.attrs.iter_mut().find(|one| one.0 == name) {
            Some(held) => held.1 = escape(value),
            None => self.attrs.push((name.into(), escape(value))),
        }
    }

    pub fn unset(&mut self, name: &str) {
        self.attrs.retain(|one| one.0 != name);
    }

    pub fn tags(&self) -> impl Iterator<Item = &Tag> {
        self.kids.iter().filter_map(|one| if let Piece::Tag(tag) = one { Some(tag) } else { None })
    }

    pub fn tags_mut(&mut self) -> impl Iterator<Item = &mut Tag> {
        self.kids.iter_mut().filter_map(|one| if let Piece::Tag(tag) = one { Some(tag) } else { None })
    }

    pub fn child(&self, name: &str) -> Option<&Tag> {
        self.tags().find(|one| one.name == name)
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut Tag> {
        self.tags_mut().find(|one| one.name == name)
    }

    pub fn text(&self) -> String {
        self.kids.iter().map(|one| match one {
            Piece::Text(text) => unescape(text),
            Piece::Tag(tag) => tag.text(),
            Piece::Raw(raw) => raw.strip_prefix("<![CDATA[").and_then(|left| left.strip_suffix("]]>")).unwrap_or("").into(),
        }).collect()
    }

    pub fn every<'t>(&'t self, name: &str, found: &mut Vec<&'t Tag>) {
        for tag in self.tags() {
            if tag.name == name {
                found.push(tag);
            }
            tag.every(name, found);
        }
    }

    pub fn each_mut(&mut self, work: &mut dyn FnMut(&mut Tag)) {
        work(self);
        self.tags_mut().for_each(|tag| tag.each_mut(work));
    }

    fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for (name, value) in &self.attrs {
            out.push_str(&format!(" {name}=\"{value}\""));
        }
        if self.kids.is_empty() {
            return out.push_str("/>");
        }
        out.push('>');
        for one in &self.kids {
            match one {
                Piece::Tag(tag) => tag.write(out),
                Piece::Text(text) | Piece::Raw(text) => out.push_str(text),
            }
        }
        out.push_str(&format!("</{}>", self.name));
    }
}

pub struct Page {
    pub root: Tag,
    head: String,
}

impl Page {
    pub fn parse(text: &str) -> Res<Self> {
        let broken = || Fault::Wrong("That file is damaged".into());
        let text = text.trim_start_matches('\u{feff}');
        let (mut open, mut head, mut at): (Vec<Tag>, String, usize) = (Vec::new(), String::new(), 0);
        while at < text.len() {
            let left = &text[at..];
            let ends = |mark: &str| left.find(mark).map(|end| end + mark.len()).ok_or_else(broken);
            if !left.starts_with('<') {
                let end = left.find('<').unwrap_or(left.len());
                if let Some(top) = open.last_mut() {
                    top.kids.push(Piece::Text(left[..end].into()));
                }
                at += end;
                continue;
            }
            let raw = if left.starts_with("<!--") { ends("-->")? } else if left.starts_with("<![CDATA[") { ends("]]>")? } else if left.starts_with("<?") { ends("?>")? } else if left.starts_with("<!") { ends(">")? } else { 0 };
            if raw > 0 {
                match open.last_mut() {
                    Some(top) => top.kids.push(Piece::Raw(left[..raw].into())),
                    None => head.push_str(&left[..raw]),
                }
                at += raw;
                continue;
            }
            let mut quote = None;
            let end = left.bytes().position(|byte| match quote {
                Some(mark) if byte == mark => {
                    quote = None;
                    false
                }
                None if byte == b'"' || byte == b'\'' => {
                    quote = Some(byte);
                    false
                }
                _ => quote.is_none() && byte == b'>',
            }).ok_or_else(broken)?;
            let (inside, mut done) = (&left[1..end], None);
            at += end + 1;
            if let Some(name) = inside.strip_prefix('/') {
                done = Some(open.pop().filter(|tag| tag.name == name.trim()).ok_or_else(broken)?);
            } else {
                let body = inside.strip_suffix('/').unwrap_or(inside);
                let name = body.split_whitespace().next().ok_or_else(broken)?;
                let attrs = rx!(r#"([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)')"#).each(&body[name.len()..]).iter().map(|one| (one.at(1).into(), if one.get(2).is_some() { one.at(2).into() } else { one.at(3).replace('"', "&quot;") })).collect();
                let tag = Tag { name: name.into(), attrs, kids: Vec::new() };
                if inside.ends_with('/') { done = Some(tag) } else { open.push(tag) }
            }
            if open.len() > DEEPEST {
                return Err(broken());
            }
            if let Some(tag) = done {
                match open.last_mut() {
                    Some(top) => top.kids.push(Piece::Tag(tag)),
                    None => return Ok(Self { root: tag, head }),
                }
            }
        }
        Err(broken())
    }

    pub fn written(&self) -> Vec<u8> {
        let mut out = self.head.clone();
        self.root.write(&mut out);
        out.into_bytes()
    }
}

pub struct Bundle(Vec<(String, Vec<u8>)>);

impl Bundle {
    pub fn read(held: &[u8]) -> Res<Self> {
        let damaged = |_| Fault::Wrong("That file is damaged or locked with a password".into());
        let mut bundle = zip::ZipArchive::new(Cursor::new(held)).map_err(damaged)?;
        let (mut parts, mut total) = (Vec::new(), 0);
        for at in 0..bundle.len() {
            let mut item = bundle.by_index(at).map_err(damaged)?;
            total += item.size();
            if total > LARGEST {
                return wrong("That file is too large to read");
            }
            let mut held = Vec::new();
            (&mut item).take(LARGEST).read_to_end(&mut held)?;
            if !item.is_dir() {
                parts.push((item.name().trim_start_matches('/').to_string(), held));
            }
        }
        Ok(Self(parts))
    }

    pub fn open(path: &Path) -> Res<Self> {
        Self::read(&std::fs::read(path)?)
    }

    pub fn save(&self, path: &Path) -> Res<()> {
        let trouble = |error: zip::result::ZipError| Fault::Wrong(format!("That file couldn't be written ({error})"));
        let mut out = zip::ZipWriter::new(std::fs::File::create_new(path)?);
        for (name, held) in &self.0 {
            out.start_file(name, zip::write::SimpleFileOptions::default()).map_err(trouble)?;
            out.write_all(held)?;
        }
        out.finish().map_err(trouble)?;
        Ok(())
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|one| one.0.as_str())
    }

    pub fn page(&self, name: &str) -> Res<Page> {
        let held = self.0.iter().find(|one| one.0 == name).ok_or_else(|| Fault::Wrong("That file is missing parts".into()))?;
        Page::parse(std::str::from_utf8(&held.1).map_err(|_| Fault::Wrong("That file is damaged".into()))?)
    }

    pub fn put(&mut self, name: &str, held: Vec<u8>) {
        match self.0.iter_mut().find(|one| one.0 == name) {
            Some(old) => old.1 = held,
            None => self.0.push((name.into(), held)),
        }
    }

    fn change(&mut self, name: &str, work: impl FnOnce(&mut Tag)) -> Res<()> {
        let mut page = self.page(name)?;
        work(&mut page.root);
        self.put(name, page.written());
        Ok(())
    }

    fn links(&self, name: &str) -> HashMap<String, String> {
        let (home, last) = name.rsplit_once('/').unwrap_or(("", name));
        let Ok(page) = self.page(&format!("{home}/_rels/{last}.rels")) else { return HashMap::new() };
        page.root.tags().filter_map(|one| Some((one.attr("Id")?, one.attr("Target")?))).map(|(id, target)| {
            let whole = target.strip_prefix('/').map_or_else(|| format!("{home}/{target}"), String::from);
            let mut parts: Vec<&str> = Vec::new();
            for part in whole.split('/') {
                if part == ".." { parts.pop(); } else { parts.push(part) }
            }
            (id, parts.join("/"))
        }).collect()
    }
}

fn paragraph_text(tag: &Tag, texts: &mut Vec<String>) {
    for one in tag.tags() {
        match one.name.as_str() {
            "w:p" => {}
            "w:t" => texts.push(one.text()),
            "w:tab" if tag.name == "w:r" => texts.push("\t".into()),
            "w:br" | "w:cr" => texts.push("\n".into()),
            _ => paragraph_text(one, texts),
        }
    }
}

fn said_in(tag: &Tag) -> String {
    let mut texts = Vec::new();
    paragraph_text(tag, &mut texts);
    texts.concat()
}

pub fn word_tables(path: &Path) -> Res<Vec<Vec<String>>> {
    let page = Bundle::open(path)?.page("word/document.xml")?;
    Ok(page.root.child("w:body").into_iter().flat_map(rows_in).collect())
}

fn rows_in(body: &Tag) -> Vec<Vec<String>> {
    body.tags().filter(|one| one.name == "w:tbl").flat_map(|table| table.tags().filter(|one| one.name == "w:tr"))
        .map(|row| row.tags().filter(|one| one.name == "w:tc").map(|cell| cell.tags().filter(|one| one.name == "w:p").map(said_in).collect::<Vec<_>>().join("\n")).collect()).collect()
}

pub fn word_text(path: &Path) -> Res<String> {
    let page = Bundle::open(path)?.page("word/document.xml")?;
    let Some(body) = page.root.child("w:body") else { return Ok(String::new()) };
    let lines = body.tags().filter(|one| one.name == "w:p").map(said_in).chain(rows_in(body).into_iter().map(|row| row.join("\t")));
    Ok(lines.collect::<Vec<_>>().join("\n"))
}

pub fn slides_text(path: &Path) -> Res<String> {
    let bundle = Bundle::open(path)?;
    let show = bundle.page("ppt/presentation.xml")?;
    let links = bundle.links("ppt/presentation.xml");
    let mut said = Vec::new();
    for slide in show.root.child("p:sldIdLst").into_iter().flat_map(|list| list.tags()).filter_map(|one| links.get(&one.attr("r:id")?)) {
        let page = bundle.page(slide)?;
        let mut boxes = Vec::new();
        page.root.every("p:txBody", &mut boxes);
        said.extend(boxes.iter().map(|one| one.tags().filter(|one| one.name == "a:p").map(Tag::text).collect::<Vec<_>>().join("\n")));
    }
    Ok(said.join("\n"))
}

fn run_of(text: &str) -> Piece {
    Piece::Tag(Tag::new("w:r", &[], vec![Piece::Tag(Tag::new("w:t", &[("xml:space", "preserve")], vec![Piece::Text(escape(text))]))]))
}

fn paragraph(text: &str, style: &str) -> Piece {
    let look = (!style.is_empty()).then(|| Piece::Tag(Tag::new("w:pPr", &[], vec![Piece::Tag(Tag::new("w:pStyle", &[("w:val", style)], Vec::new()))])));
    Piece::Tag(Tag::new("w:p", &[], look.into_iter().chain([run_of(text)]).collect()))
}

fn add_paragraphs(root: &mut Tag, made: Vec<Piece>) {
    if let Some(body) = root.child_mut("w:body") {
        let end = body.kids.iter().rposition(|one| matches!(one, Piece::Tag(tag) if tag.name == "w:sectPr")).unwrap_or(body.kids.len());
        body.kids.splice(end..end, made);
    }
}

pub fn write_word(text: &str, target: &Path) -> Res<()> {
    let mut made = Vec::new();
    for line in text.replace("\\n", "\n").split('\n').map(str::trim).filter(|line| !line.is_empty()) {
        made.push(if let Some(head) = rx!(r"(#{1,4})\s+(.*)").full(line) {
            paragraph(head.at(2), &format!("Heading{}", head.at(1).len()))
        } else if rx!(r"[-*]\s+").starts(line) {
            paragraph(&rx!(r"^[-*]\s+").sub("", line), "ListBullet")
        } else if rx!(r"\d+[.)]\s+").starts(line) {
            paragraph(&rx!(r"^\d+[.)]\s+").sub("", line), "ListNumber")
        } else {
            paragraph(line, "")
        });
    }
    let mut bundle = Bundle::read(BLANK_WORD)?;
    bundle.change("word/document.xml", |root| add_paragraphs(root, made))?;
    bundle.save(target)
}

fn reword(part: &mut Tag, changes: &[(String, String)], done: &mut HashMap<String, usize>) {
    let mut texts = Vec::new();
    paragraph_text(part, &mut texts);
    let mut olds: Vec<&(String, String)> = changes.iter().collect();
    olds.sort_by_key(|one| std::cmp::Reverse(one.0.chars().count()));
    if olds.is_empty() || texts.is_empty() {
        return;
    }
    let shape = Re::of(olds.iter().map(|one| escape_re(&one.0)).collect::<Vec<_>>().join("|"), "");
    let whole = texts.concat();
    let found: Vec<(usize, usize, &(String, String))> = shape.each(&whole).iter().filter_map(|one| Some((one.start(), one.end(), *olds.iter().find(|old| old.0 == one.at(0))?))).collect();
    for (start, end, change) in found.iter().rev() {
        *done.entry(change.0.clone()).or_default() += 1;
        let (mut at, mut fresh) = (0, change.1.as_str());
        for text in &mut texts {
            let (from, to) = (at, at + text.len());
            at = to;
            if from < *end && to > *start && text != "\t" && text != "\n" {
                let own = [&text[..start.saturating_sub(from)], fresh, &text[(end - from).min(text.len())..]].concat();
                *text = own;
                fresh = "";
            }
        }
    }
    if !found.is_empty() {
        put_text(part, &mut texts.into_iter());
    }
}

fn put_text(tag: &mut Tag, texts: &mut impl Iterator<Item = String>) {
    let inside = tag.name == "w:r";
    for one in tag.tags_mut() {
        match one.name.as_str() {
            "w:p" => {}
            "w:t" => {
                one.kids = vec![Piece::Text(escape(&texts.next().unwrap_or_default()))];
                one.set("xml:space", "preserve");
            }
            "w:tab" if inside => drop(texts.next()),
            "w:br" | "w:cr" => drop(texts.next()),
            _ => put_text(one, texts),
        }
    }
}

pub fn word_change(path: &Path, changes: &[(String, String)], target: &Path) -> Res<usize> {
    let mut bundle = Bundle::open(path)?;
    let mut done = HashMap::new();
    let (adds, swaps): (Vec<_>, Vec<_>) = changes.iter().cloned().partition(|one| one.0.to_lowercase() == "add");
    let parts: Vec<String> = bundle.names().filter(|name| rx!(r"word/(?:document|header\d*|footer\d*)\.xml").is(name)).map(String::from).collect();
    for part in parts {
        bundle.change(&part, |root| {
            root.each_mut(&mut |tag| {
                if tag.name == "w:p" {
                    reword(tag, &swaps, &mut done);
                }
            });
        })?;
    }
    if let Some(missed) = swaps.iter().find(|one| !done.contains_key(&one.0)) {
        return wrong(format!("\"{}\" isn't in {}", cut(&missed.0, 60), name_of(path)));
    }
    let many = done.values().sum::<usize>() + adds.len();
    bundle.change("word/document.xml", |root| add_paragraphs(root, adds.iter().map(|one| paragraph(&one.1, "")).collect()))?;
    bundle.save(target)?;
    Ok(many)
}

pub fn write_slides(text: &str, target: &Path) -> Res<usize> {
    let mut bundle = Bundle::read(BLANK_SLIDES)?;
    let text = text.replace("\\n", "\n");
    let parts: Vec<&str> = rx!(r"\n\s*\n|\s*\n?#\s+").split(&text).into_iter().map(str::trim).filter(|part| !part.is_empty()).collect();
    let row = |text: &str| format!("<a:p><a:r><a:t>{}</a:t></a:r></a:p>", escape(text));
    let shape = |id: usize, name: &str, kind: &str, rows: String| format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph {kind}/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{rows}</p:txBody></p:sp>"#);
    let (mut ids, mut links, mut kinds) = (Vec::new(), Vec::new(), Vec::new());
    for (place, part) in parts.iter().enumerate() {
        let mut lines = part.split('\n').map(|line| crate::py::trim(line, " -*")).filter(|line| !line.is_empty());
        let (title, lines): (&str, Vec<&str>) = (lines.next().unwrap_or(""), lines.collect());
        let opening = place == 0 && lines.len() < 2;
        let body = if lines.is_empty() { "<a:p/>".into() } else { lines.iter().map(|line| row(line)).collect::<String>() };
        let shapes = [shape(2, "Title 1", if opening { r#"type="ctrTitle""# } else { r#"type="title""# }, row(title)), shape(3, "Content 2", if opening { r#"type="subTitle" idx="1""# } else { r#"idx="1""# }, body)].concat();
        let number = place + 1;
        bundle.put(&format!("ppt/slides/slide{number}.xml"), format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#).into_bytes());
        bundle.put(&format!("ppt/slides/_rels/slide{number}.xml.rels"), format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout{}.xml"/></Relationships>"#, if opening { 1 } else { 2 }).into_bytes());
        let (link, name) = (format!("rId{}", 100 + number), format!("slides/slide{number}.xml"));
        ids.push(Piece::Tag(Tag::new("p:sldId", &[("id", &(255 + number).to_string()), ("r:id", &link)], Vec::new())));
        links.push(Piece::Tag(Tag::new("Relationship", &[("Id", &link), ("Type", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide"), ("Target", &name)], Vec::new())));
        kinds.push(Piece::Tag(Tag::new("Override", &[("PartName", &format!("/ppt/{name}")), ("ContentType", "application/vnd.openxmlformats-officedocument.presentationml.slide+xml")], Vec::new())));
    }
    bundle.change("ppt/presentation.xml", |root| {
        let after = root.kids.iter().position(|one| matches!(one, Piece::Tag(tag) if tag.name == "p:sldMasterIdLst")).map_or(0, |at| at + 1);
        root.kids.insert(after, Piece::Tag(Tag::new("p:sldIdLst", &[], ids)));
    })?;
    bundle.change("ppt/_rels/presentation.xml.rels", |root| root.kids.extend(links))?;
    bundle.change("[Content_Types].xml", |root| root.kids.extend(kinds))?;
    bundle.save(target)?;
    Ok(parts.len())
}

fn letters_of(mut column: usize) -> String {
    let mut made = String::new();
    while column > 0 {
        made.insert(0, (b'A' + ((column - 1) % 26) as u8) as char);
        column = (column - 1) / 26;
    }
    made
}

fn spot_of(place: &str) -> Option<(usize, usize)> {
    let found = rx!(r"([A-Za-z]{1,3})(\d{1,7})").full(place)?;
    let column = found.at(1).bytes().fold(0, |sum, byte| sum * 26 + (byte.to_ascii_uppercase() - b'A' + 1) as usize);
    Some((column, found.at(2).parse().ok().filter(|row| (1..=1_048_576).contains(row))?)).filter(|spot| spot.0 <= 16_384)
}

fn filled(cell: &Tag) -> bool {
    cell.tags().any(|one| matches!(one.name.as_str(), "v" | "f" | "is") && (one.name == "f" || !one.text().is_empty()))
}

fn merged(sheet: &Tag, column: usize, row: usize) -> bool {
    sheet.child("mergeCells").into_iter().flat_map(Tag::tags).filter_map(|one| one.attr("ref")).any(|area| {
        let Some((from, to)) = area.split_once(':').and_then(|(from, to)| Some((spot_of(from)?, spot_of(to)?))) else { return false };
        (from.0..=to.0).contains(&column) && (from.1..=to.1).contains(&row) && (column, row) != from
    })
}

fn slot<'t>(kids: &'t mut Vec<Piece>, name: &str, wanted: usize, number: impl Fn(&Tag) -> usize, label: &str) -> &'t mut Tag {
    let at = kids.iter().position(|one| matches!(one, Piece::Tag(tag) if tag.name == name && number(tag) >= wanted)).unwrap_or(kids.len());
    let there = matches!(kids.get(at), Some(Piece::Tag(tag)) if number(tag) == wanted);
    if !there {
        kids.insert(at, Piece::Tag(Tag::new(name, &[("r", label)], Vec::new())));
    }
    match &mut kids[at] {
        Piece::Tag(tag) => tag,
        _ => unreachable!(),
    }
}

fn put_cell(sheet: &mut Tag, column: usize, row: usize, value: &str, quoted: &mut dyn FnMut(usize) -> usize) -> Res<()> {
    let place = format!("{}{row}", letters_of(column));
    if merged(sheet, column, row) {
        return wrong(format!("{place} is inside a merged cell. Use its first cell"));
    }
    let Some(data) = sheet.child_mut("sheetData") else { return wrong("That sheet can't be changed") };
    let line = slot(&mut data.kids, "row", row, |tag| tag.attr("r").and_then(|one| one.parse().ok()).unwrap_or(0), &row.to_string());
    line.unset("spans");
    let cell = slot(&mut line.kids, "c", column, |tag| tag.attr("r").and_then(|one| spot_of(&one)).map_or(0, |one| one.0), &place);
    if cell.child("f").is_some_and(|one| one.attr("ref").is_some()) {
        return wrong(format!("{place} holds a formula other cells share, so I left it alone"));
    }
    cell.unset("t");
    let one = |name: &str, text: &str| Piece::Tag(Tag::new(name, &[], vec![Piece::Text(escape(text))]));
    cell.kids = match typed(value, true) {
        Cell::Number(number) => vec![one("v", &number.to_string())],
        Cell::Text(text) if is_formula(&text) => vec![one("f", &text[1..])],
        Cell::Text(text) if text.is_empty() => Vec::new(),
        other => {
            let text = other.to_string();
            cell.set("t", "inlineStr");
            if is_risky(&text) {
                let look = cell.attr("s").and_then(|one| one.parse().ok()).unwrap_or(0);
                cell.set("s", &quoted(look).to_string());
            }
            vec![Piece::Tag(Tag::new("is", &[], vec![Piece::Tag(Tag::new("t", &[("xml:space", "preserve")], vec![Piece::Text(escape(&text))]))]))]
        }
    };
    Ok(())
}

pub fn sheet_change(path: &Path, changes: &[(String, String)], target: &Path) -> Res<usize> {
    if crate::safe::ending(path) != ".xlsx" {
        return wrong("I can change .xlsx files");
    }
    let mut bundle = Bundle::open(path)?;
    let (book, links) = (bundle.page("xl/workbook.xml")?, bundle.links("xl/workbook.xml"));
    let sheets: Vec<(String, String)> = book.root.child("sheets").into_iter().flat_map(Tag::tags).filter_map(|one| Some((one.attr("name")?, links.get(&one.attr("r:id")?)?.clone()))).collect();
    let shown = book.root.child("bookViews").and_then(|one| one.tags().next()).and_then(|one| one.attr("activeTab")).and_then(|one| one.parse().ok()).unwrap_or(0);
    let mut look = bundle.page("xl/styles.xml").ok();
    let mut made: HashMap<usize, usize> = HashMap::new();
    let mut quoted = |style: usize| {
        *made.entry(style).or_insert_with(|| {
            let Some(held) = look.as_mut().and_then(|page| page.root.child_mut("cellXfs")) else { return style };
            let mut copy = held.tags().nth(style).cloned().unwrap_or_else(|| Tag::new("xf", &[], Vec::new()));
            copy.set("quotePrefix", "1");
            held.kids.push(Piece::Tag(copy));
            let count = held.tags().count();
            held.set("count", &count.to_string());
            count - 1
        })
    };
    let mut pages: HashMap<String, Page> = HashMap::new();
    for (place, value) in changes {
        let named = place.split_once('!').and_then(|(sheet, cell)| Some((sheets.iter().find(|one| one.0 == sheet)?, cell)));
        let (sheet, spot) = named.map_or((sheets.get(shown).or(sheets.first()), place.as_str()), |one| (Some(one.0), one.1));
        let Some((_, part)) = sheet else { return wrong("That workbook has no sheets") };
        if !pages.contains_key(part) {
            pages.insert(part.clone(), bundle.page(part)?);
        }
        let sheet = &mut pages.get_mut(part).unwrap().root;
        if place.to_lowercase() == "add row" {
            let last = sheet.child("sheetData").into_iter().flat_map(Tag::tags).filter(|row| row.tags().any(filled)).filter_map(|row| row.attr("r")?.parse::<usize>().ok()).max().unwrap_or(0);
            for (across, cell) in value.split(',').enumerate() {
                put_cell(sheet, across + 1, last + 1, cell.trim(), &mut quoted)?;
            }
        } else if let Some((column, row)) = spot_of(spot) {
            put_cell(sheet, column, row, value, &mut quoted)?;
        } else {
            return wrong(format!("{place} isn't a cell, such as B4"));
        }
    }
    if let Some(look) = look {
        bundle.put("xl/styles.xml", look.written());
    }
    for (name, page) in pages {
        bundle.put(&name, page.written());
    }
    for (_, part) in &sheets {
        bundle.change(part, |root| {
            root.unset("dimension");
            root.each_mut(&mut |tag| {
                if tag.name == "c" && tag.child("f").is_some() {
                    tag.kids.retain(|one| !matches!(one, Piece::Tag(held) if held.name == "v"));
                    tag.unset("t");
                }
            });
        })?;
    }
    bundle.0.retain(|one| one.0 != "xl/calcChain.xml");
    let unchained = |root: &mut Tag| root.kids.retain(|one| !matches!(one, Piece::Tag(tag) if tag.attrs.iter().any(|held| held.1.ends_with("calcChain.xml"))));
    bundle.change("[Content_Types].xml", unchained)?;
    bundle.change("xl/_rels/workbook.xml.rels", unchained)?;
    bundle.change("xl/workbook.xml", |root| {
        if root.child("calcPr").is_none() {
            let after = root.kids.iter().rposition(|one| matches!(one, Piece::Tag(tag) if matches!(tag.name.as_str(), "sheets" | "functionGroups" | "externalReferences" | "definedNames"))).map_or(root.kids.len(), |at| at + 1);
            root.kids.insert(after, Piece::Tag(Tag::new("calcPr", &[], Vec::new())));
        }
        root.child_mut("calcPr").unwrap().set("fullCalcOnLoad", "1");
    })?;
    bundle.save(target)?;
    Ok(changes.len())
}

pub fn write_book(rows: &[Vec<Cell>], target: &Path, formulas: bool) -> Res<()> {
    use rust_xlsxwriter::{Format, Formula, Workbook};
    let trouble = |error: rust_xlsxwriter::XlsxError| Fault::Wrong(format!("That spreadsheet couldn't be written ({error})"));
    let head = rows.first().is_some_and(|row| row.iter().filter(|cell| !cell.is_blank()).all(|cell| amount(cell).is_none()));
    let mut book = Workbook::new();
    let page = book.add_worksheet();
    for (down, row) in rows.iter().enumerate() {
        for (across, cell) in row.iter().enumerate() {
            let (down, across) = (down as u32, across as u16);
            let look = if head && down == 0 { Format::new().set_bold() } else { Format::new() };
            let cell = if let Cell::Text(text) = cell { typed(text, formulas) } else { cell.clone() };
            match &cell {
                Cell::Blank => Ok(&mut *page),
                Cell::Number(number) => page.write_number_with_format(down, across, *number, &look),
                Cell::Flag(flag) => page.write_boolean_with_format(down, across, *flag, &look),
                Cell::Date(at) => page.write_datetime_with_format(down, across, at, &look.set_num_format("yyyy-mm-dd")),
                Cell::Text(text) if formulas && is_formula(text) => page.write_formula_with_format(down, across, Formula::new(text.as_str()), &look),
                Cell::Text(text) => page.write_string_with_format(down, across, cut(text, 32_767), &if is_risky(text) { look.set_quote_prefix() } else { look }),
            }.map_err(trouble)?;
        }
    }
    if head {
        page.set_freeze_panes(1, 0).map_err(trouble)?;
    }
    for place in 0..rows.iter().map(Vec::len).max().unwrap_or(0) {
        let wide = rows.iter().filter_map(|row| row.get(place)).filter(|cell| !cell.is_blank()).map(|cell| cell.to_string().chars().count()).max().unwrap_or(8);
        page.set_column_width(place as u16, (wide + 2).min(50) as f64).map_err(trouble)?;
    }
    book.save(target).map_err(trouble)?;
    Ok(())
}
