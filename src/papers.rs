use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use calamine::{Data, DataType, Reader};
use chrono::NaiveDateTime;
use image::DynamicImage;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

use crate::fault::{Fault, Res, refused, wrong};
use crate::files::{self, kind_of, words_of};
use crate::frame::Frame;
use crate::images;
use crate::office;
use crate::os::Line;
use crate::py::{Change, Matcher, brief, cut, money, ratio};
use crate::rx;
use crate::safe::{self, ending, name_of, suffix_of};
pub use crate::tables::papers::*;

pub type Eyes<'t> = &'t dyn Fn(&Frame) -> Vec<Line>;

#[derive(Clone, PartialEq, Debug)]
pub enum Cell {
    Blank,
    Text(String),
    Number(f64),
    Flag(bool),
    Date(NaiveDateTime),
}

impl Cell {
    pub fn is_blank(&self) -> bool {
        match self {
            Cell::Blank => true,
            Cell::Text(text) => text.is_empty(),
            _ => false,
        }
    }

    pub fn worded(&self) -> String {
        match self {
            Cell::Date(at) => at.format("%Y-%m-%d").to_string(),
            other => other.to_string().trim().into(),
        }
    }
}

impl fmt::Display for Cell {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Cell::Blank => Ok(()),
            Cell::Text(text) => write!(out, "{text}"),
            Cell::Number(number) => write!(out, "{number}"),
            Cell::Flag(flag) => write!(out, "{}", if *flag { "True" } else { "False" }),
            Cell::Date(at) => write!(out, "{at}"),
        }
    }
}

pub type Table = Vec<Vec<Cell>>;

pub fn amount(cell: &Cell) -> Option<f64> {
    match cell {
        Cell::Number(number) => Some(*number),
        Cell::Text(text) => amount_in(text),
        _ => None,
    }
}

pub fn amount_in(text: &str) -> Option<f64> {
    let text = text.trim();
    if !MONEY.is(text) {
        return None;
    }
    let value: f64 = rx!(r"[^\d.]").sub("", text).parse().unwrap_or(0.0);
    Some(if rx!(r"^\(.*\)$|-").found(text) { -value } else { value })
}

pub fn is_formula(text: &str) -> bool {
    text.starts_with('=') && FORMULA.is(text)
}

pub fn is_risky(text: &str) -> bool {
    RISKY.starts(text)
}

pub fn typed(text: &str, formulas: bool) -> Cell {
    let said = text.trim();
    let number = amount_in(said).filter(|_| !said.ends_with('%') && !rx!(r"0\d|.*\d \d").starts(said) && said.chars().filter(char::is_ascii_digit).count() < 13);
    match number {
        Some(number) => Cell::Number(number),
        None if formulas && is_formula(said) => Cell::Text(said.into()),
        None => Cell::Text(UNKEPT.sub("", text)),
    }
}

fn pdf_trouble(path: &Path) -> impl Fn(lopdf::Error) -> Fault {
    let name = name_of(path);
    move |error| match error {
        lopdf::Error::IO(error) => Fault::Disk(error),
        _ => Fault::Wrong(format!("I can't use {name}. It may be damaged or not really a PDF")),
    }
}

pub fn pdf(path: &Path) -> Res<Document> {
    let locked = || Fault::Wrong(format!("{} is locked with a password", name_of(path)));
    let mut held = match Document::load(path) {
        Err(lopdf::Error::InvalidPassword | lopdf::Error::Decryption(_)) => return Err(locked()),
        held => held.map_err(pdf_trouble(path))?,
    };
    if held.is_encrypted() {
        held.decrypt("").map_err(|_| locked())?;
    }
    Ok(held)
}

pub fn pages(path: &Path, scale: f32, most: usize, each: &mut dyn FnMut(Frame) -> Res<()>) -> Res<()> {
    use hayro::hayro_interpret::InterpreterSettings;
    use hayro::{PixmapSettings, RenderCache, RenderSettings, hayro_syntax::Pdf};
    let held = Pdf::new(std::fs::read(path)?).map_err(|_| Fault::Wrong(format!("I can't use {}. It may be damaged or locked with a password", name_of(path))))?;
    for page in held.pages().iter().take(most) {
        let cache = RenderCache::new();
        let longest = page.render_dimensions().0.max(page.render_dimensions().1).max(1.0);
        let scale = scale.min(12_000.0 / longest);
        let look = PixmapSettings { x_scale: scale, y_scale: scale, bg_color: hayro::vello_cpu::color::palette::css::WHITE };
        let drawn = hayro::render(page, &cache, &InterpreterSettings::default(), &RenderSettings::default(), &look);
        let bgra = drawn.data_as_u8_slice().as_chunks::<4>().0.iter().flat_map(|one| [one[2], one[1], one[0], 255]).collect();
        each(Frame::new(drawn.width() as usize, drawn.height() as usize, bgra))?;
    }
    Ok(())
}

type Run = (String, f64, f64);

fn rows_of(frame: &Frame, eyes: Eyes) -> Vec<Vec<Run>> {
    let (size, small) = (frame.wide.max(frame.tall), 2500);
    let shrunk = (size > small).then(|| frame.shrink((frame.wide * small / size).max(1), (frame.tall * small / size).max(1)));
    let mut words: Vec<(String, (f64, f64, f64, f64))> = eyes(shrunk.as_ref().unwrap_or(frame)).into_iter().flatten().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut talls: Vec<f64> = words.iter().map(|one| one.1.3 - one.1.1).collect();
    talls.sort_by(f64::total_cmp);
    let tall = talls[talls.len() / 2];
    words.sort_by(|one, other| (one.1.1 + one.1.3).total_cmp(&(other.1.1 + other.1.3)));
    let mut lines: Vec<(f64, Vec<Run>)> = Vec::new();
    for (text, area) in words {
        let middle = (area.1 + area.3) / 2.0;
        match lines.last_mut() {
            Some(last) if (middle - last.0).abs() < tall * 0.6 => last.1.push((text, area.0, area.2)),
            _ => lines.push((middle, vec![(text, area.0, area.2)])),
        }
    }
    lines.into_iter().map(|(_, mut line)| {
        line.sort_by(|one, other| one.1.total_cmp(&other.1));
        let mut cells: Vec<Run> = Vec::new();
        for (text, left, right) in line {
            match cells.last_mut() {
                Some(last) if left - last.2 < tall * 1.1 => (last.0, last.2) = (format!("{} {text}", last.0), right),
                _ => cells.push((text, left, right)),
            }
        }
        cells
    }).collect()
}

pub fn in_columns(lines: &[Vec<Run>]) -> Vec<Vec<String>> {
    let mut spans: Vec<(f64, f64)> = lines.iter().filter(|line| line.len() > 1).flatten().map(|cell| (cell.1, cell.2)).collect();
    spans.sort_by(|one, other| one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1)));
    let mut edges: Vec<(f64, f64)> = Vec::new();
    for (left, right) in spans {
        match edges.last_mut() {
            Some(last) if left < last.1 => last.1 = last.1.max(right),
            _ => edges.push((left, right)),
        }
    }
    if edges.len() < 2 {
        return lines.iter().map(|line| line.iter().map(|cell| cell.0.clone()).collect()).collect();
    }
    lines.iter().map(|line| {
        let mut row = vec![String::new(); edges.len()];
        for (text, left, right) in line {
            let middle = (left + right) / 2.0;
            let far = |edge: &(f64, f64)| if (edge.0..=edge.1).contains(&middle) { -1.0 } else { ((edge.0 + edge.1) / 2.0 - middle).abs() };
            let place = (0..edges.len()).min_by(|one, other| far(&edges[*one]).total_cmp(&far(&edges[*other]))).unwrap_or(0);
            row[place] = format!("{} {text}", row[place]).trim().into();
        }
        row
    }).collect()
}

fn scanned(path: &Path, eyes: Eyes) -> Res<Vec<Vec<Vec<Run>>>> {
    if kind_of(path) != "pdf" {
        return Ok(vec![rows_of(&images::frame_of(&images::open(path)?), eyes)]);
    }
    let mut found = Vec::new();
    pages(path, 2.0, 40, &mut |frame| {
        found.push(rows_of(&frame, eyes));
        Ok(())
    })?;
    Ok(found)
}

fn seen_text(path: &Path, eyes: Eyes) -> Res<String> {
    let lines = scanned(path, eyes)?.into_iter().flatten().map(|line| line.into_iter().map(|cell| cell.0).collect::<Vec<_>>().join("  "));
    Ok(lines.collect::<Vec<_>>().join("\n"))
}

fn pdf_text(path: &Path, most: usize) -> Res<String> {
    let held = pdf(path)?;
    let count = held.get_pages().len();
    let bytes = std::fs::read(path)?;
    let quiet = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(&bytes).ok());
    if let Ok(Some(found)) = quiet {
        return Ok(found.into_iter().take(most).map(|page| rx!(r"\n\s*\n+").sub("\n", page.trim())).collect::<Vec<_>>().join("\n"));
    }
    Ok((1..=count.min(most) as u32).map(|page| held.extract_text(&[page]).unwrap_or_default()).collect::<Vec<_>>().join("\n"))
}

pub fn text_of(path: &Path, eyes: Eyes) -> Res<String> {
    let kind = kind_of(path);
    if path.metadata()?.len() > safe::BIGGEST as u64 {
        return wrong(format!("{} is too large to read", name_of(path)));
    }
    let found = match kind {
        "pdf" => Some(pdf_text(path, usize::MAX)?).filter(|found| found.trim().chars().count() >= 20).map_or_else(|| seen_text(path, eyes), Ok)?,
        "picture" => seen_text(path, eyes)?,
        "word" => office::word_text(path)?,
        "slides" => office::slides_text(path)?,
        "spreadsheet" => table_of(path, eyes)?.iter().map(|row| row.iter().map(Cell::to_string).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n"),
        "text" => files::plain_text(path)?.replace("\r\n", "\n"),
        _ => return wrong(format!("I can't read {} files", Some(suffix_of(path)).filter(|end| !end.is_empty()).unwrap_or_else(|| "that kind of".into()))),
    };
    Ok(cut(&found, 400_000).into())
}

pub fn quick_text(path: &Path) -> Res<String> {
    if kind_of(path) == "pdf" { pdf_text(path, 30) } else { text_of(path, &|_| Vec::new()) }
}

fn inherited(held: &Document, page: ObjectId) -> Dictionary {
    let mut own = held.get_dictionary(page).cloned().unwrap_or_default();
    let mut above = own.get(b"Parent").and_then(Object::as_reference).ok();
    for _ in 0..50 {
        let Some(parent) = above.and_then(|id| held.get_dictionary(id).ok()) else { break };
        for key in [&b"Resources"[..], b"MediaBox", b"CropBox", b"Rotate"] {
            if let (false, Ok(value)) = (own.has(key), parent.get(key)) {
                own.set(key, value.clone());
            }
        }
        above = parent.get(b"Parent").and_then(Object::as_reference).ok();
    }
    own
}

struct Binder {
    made: Document,
    root: ObjectId,
    kids: Vec<ObjectId>,
}

impl Binder {
    fn new() -> Self {
        let mut made = Document::with_version("1.7");
        let root = made.new_object_id();
        Self { made, root, kids: Vec::new() }
    }

    fn add(&mut self, mut held: Document, chosen: Option<&[u32]>) {
        held.renumber_objects_with(self.made.max_id + 1);
        self.made.max_id = held.max_id;
        let listed = held.get_pages();
        let chosen: Vec<ObjectId> = chosen.map_or_else(|| listed.values().copied().collect(), |chosen| chosen.iter().filter_map(|one| listed.get(one).copied()).collect());
        let ready: Vec<(ObjectId, Dictionary)> = chosen.iter().map(|id| (*id, inherited(&held, *id))).collect();
        for id in listed.values() {
            held.objects.remove(id);
        }
        self.made.objects.append(&mut held.objects);
        for (id, mut page) in ready {
            page.set("Parent", self.root);
            let id = if self.kids.contains(&id) { self.made.new_object_id() } else { id };
            self.made.objects.insert(id, page.into());
            self.kids.push(id);
        }
    }

    fn picture(&mut self, image: &DynamicImage) {
        let (wide, tall) = (image.width() as i64, image.height() as i64);
        let shown = Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => wide, "Height" => tall, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode" }, images::jpeg(image, 92)).with_compression(false);
        let shown = self.made.add_object(shown);
        let drawn = self.made.add_object(Stream::new(Dictionary::new(), format!("q {wide} 0 0 {tall} 0 0 cm /Im0 Do Q").into_bytes()));
        let page = dictionary! { "Type" => "Page", "Parent" => self.root, "MediaBox" => vec![0.into(), 0.into(), wide.into(), tall.into()], "Contents" => drawn, "Resources" => dictionary! { "XObject" => dictionary! { "Im0" => shown } } };
        let page = self.made.add_object(page);
        self.kids.push(page);
    }

    fn finish(mut self, target: &Path) -> Res<usize> {
        let count = self.kids.len();
        self.made.objects.insert(self.root, dictionary! { "Type" => "Pages", "Count" => count as i64, "Kids" => self.kids.iter().map(|id| Object::Reference(*id)).collect::<Vec<_>>() }.into());
        let front = self.made.add_object(dictionary! { "Type" => "Catalog", "Pages" => self.root });
        self.made.trailer.set("Root", front);
        self.made.prune_objects();
        self.made.renumber_objects();
        save_pdf(&mut self.made, target)?;
        if pdf(target)?.get_pages().len() != count { wrong("The new PDF is missing pages") } else { Ok(count) }
    }
}

fn save_pdf(held: &mut Document, target: &Path) -> Res<()> {
    let mut out = std::io::BufWriter::new(std::fs::File::create_new(target)?);
    held.save_to(&mut out).map_err(|_| Fault::Wrong("That PDF couldn't be written".into()))
}

pub fn picture_pdf(shown: &[&DynamicImage], target: &Path) -> Res<()> {
    let mut binder = Binder::new();
    shown.iter().for_each(|image| binder.picture(image));
    binder.finish(target).map(drop)
}

pub fn merge(paths: &[PathBuf], target: &Path) -> Res<usize> {
    let mut binder = Binder::new();
    for path in paths {
        if kind_of(path) == "picture" { binder.picture(&images::open(path)?) } else { binder.add(pdf(path)?, None) }
    }
    binder.finish(target)
}

pub fn which_pages(text: &str, count: u32) -> Res<Vec<u32>> {
    let (mut chosen, few) = (Vec::new(), format!("It has {count} pages"));
    for one in rx!(r"(\d+)(?:\s*(?:-|to)\s*(\d+))?").each(text) {
        let start: u32 = one.at(1).parse().unwrap_or(0);
        let end: u32 = if one.at(2).is_empty() { start } else { one.at(2).parse().unwrap_or(0) };
        if !(1..=count).contains(&start) || !(1..=count).contains(&end) {
            return wrong(few);
        }
        if start <= end { chosen.extend(start..=end) } else { chosen.extend((end..=start).rev()) }
    }
    if chosen.is_empty() { wrong(few) } else { Ok(chosen) }
}

pub fn take_pages(path: &Path, text: &str, target: &Path) -> Res<usize> {
    let held = pdf(path)?;
    let chosen = which_pages(text, held.get_pages().len() as u32)?;
    let mut binder = Binder::new();
    binder.add(held, Some(&chosen));
    binder.finish(target)
}

#[derive(Clone, Debug)]
struct Field {
    id: ObjectId,
    kind: String,
    value: String,
    flags: i64,
    look: String,
    marks: Vec<ObjectId>,
}

fn worded_object(held: &Document, one: &Object) -> String {
    match held.dereference(one).map_or(one, |found| found.1) {
        Object::Name(name) => format!("/{}", String::from_utf8_lossy(name)),
        Object::Array(many) => many.iter().map(|one| worded_object(held, one)).collect::<Vec<_>>().join(", "),
        Object::Integer(number) => number.to_string(),
        Object::Real(number) => number.to_string(),
        other => lopdf::decode_text_string(other).unwrap_or_default(),
    }
}

fn form_of(held: &Document) -> Option<(Option<ObjectId>, Dictionary)> {
    let form = held.catalog().ok()?.get(b"AcroForm").ok()?;
    let (id, form) = held.dereference(form).ok()?;
    Some((id, form.as_dict().ok()?.clone()))
}

fn boxes(held: &Document) -> BTreeMap<String, Field> {
    let mut found = BTreeMap::new();
    let Some((_, form)) = form_of(held) else { return found };
    let list = |own: &Dictionary, key: &[u8]| -> Vec<ObjectId> { own.get(key).and_then(|one| held.dereference(one)).ok().and_then(|one| one.1.as_array().ok()).into_iter().flatten().filter_map(|one| one.as_reference().ok()).collect() };
    let text = |own: &Dictionary, key: &[u8]| own.get(key).map(|one| worded_object(held, one)).unwrap_or_default();
    let mut waiting: Vec<(ObjectId, String, Field, usize)> = list(&form, b"Fields").into_iter().map(|id| (id, String::new(), Field { id, kind: String::new(), value: String::new(), flags: 0, look: text(&form, b"DA"), marks: Vec::new() }, 0)).collect();
    while let Some((id, above, mut field, deep)) = waiting.pop() {
        let Ok(own) = held.get_dictionary(id) else { continue };
        let part = text(own, b"T");
        let name = [above.as_str(), part.as_str()].into_iter().filter(|one| !one.is_empty()).collect::<Vec<_>>().join(".");
        field.id = id;
        for (key, slot) in [(&b"FT"[..], &mut field.kind), (b"V", &mut field.value), (b"DA", &mut field.look)] {
            if own.has(key) {
                *slot = text(own, key);
            }
        }
        field.flags = own.get(b"Ff").and_then(Object::as_i64).unwrap_or(field.flags);
        let kids = list(own, b"Kids");
        let (named, marks): (Vec<_>, Vec<_>) = kids.into_iter().partition(|kid| held.get_dictionary(*kid).is_ok_and(|one| one.has(b"T")));
        if named.is_empty() {
            field.marks = if marks.is_empty() { vec![id] } else { marks };
            if ["/Tx", "/Btn", "/Ch"].contains(&field.kind.as_str()) && !name.is_empty() {
                found.insert(name, field);
            }
        } else if deep < 30 {
            waiting.extend(named.into_iter().map(|kid| (kid, name.clone(), field.clone(), deep + 1)));
        }
    }
    found
}

pub fn fields(path: &Path) -> Res<Vec<(String, String)>> {
    Ok(boxes(&pdf(path)?).into_iter().map(|(name, field)| (name, field.value)).collect())
}

fn stamp(held: &mut Document, mark: ObjectId, field: &Field, value: &str, font: ObjectId) {
    let Ok(own) = held.get_dictionary(mark) else { return };
    let side: Vec<f32> = own.get(b"Rect").and_then(|one| held.dereference(one)).ok().and_then(|one| one.1.as_array().ok()).into_iter().flatten().filter_map(|one| one.as_float().ok()).collect();
    let [left, bottom, right, top] = side[..] else { return };
    let (wide, tall) = ((right - left).abs(), (top - bottom).abs());
    let many = field.flags & (1 << 12) != 0;
    let asked = rx!(r"([\d.]+)\s+Tf").search(&field.look).and_then(|one| one.at(1).parse::<f32>().ok()).filter(|size| *size > 0.0);
    let size = asked.unwrap_or(if many { 11.0 } else { (tall * 0.65).clamp(4.0, 12.0) });
    let color = rx!(r"((?:[\d.]+\s+){1,4}(?:g|rg|k))\b").search(&field.look).map_or("0 g".into(), |one| one.at(1).to_string());
    let written = |line: &str| line.chars().map(|one| match one {
        '(' | ')' | '\\' => format!("\\{one}").into_bytes(),
        ' '..='~' | '\u{a0}'..='\u{ff}' => vec![one as u32 as u8],
        '\u{2019}' => vec![146],
        '\u{20ac}' => vec![128],
        '\u{2013}' => vec![150],
        '\u{2014}' => vec![151],
        _ => vec![b'?'],
    }).collect::<Vec<_>>().concat();
    let mut drawn = format!("/Tx BMC q 1 1 {} {} re W n BT /ZeHe {size} Tf {color} 2 {} Td {} TL ", wide - 2.0, tall - 2.0, if many { tall - size - 2.0 } else { (tall - size) / 2.0 + size * 0.22 }, size * 1.15).into_bytes();
    for line in value.split('\n') {
        drawn.push(b'(');
        drawn.extend(written(line));
        drawn.extend(b") Tj T* ");
    }
    drawn.extend(b"ET Q EMC");
    let shown = held.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), wide.into(), tall.into()], "Resources" => dictionary! { "Font" => dictionary! { "ZeHe" => font } } }, drawn));
    if let Ok(own) = held.get_dictionary_mut(mark) {
        own.set("AP", dictionary! { "N" => shown });
    }
}

fn tick(held: &mut Document, mark: ObjectId, value: &str) -> bool {
    let states: Vec<Vec<u8>> = held.get_dictionary(mark).and_then(|own| own.get(b"AP")).and_then(|one| held.dereference(one)).ok().and_then(|one| one.1.as_dict().ok()?.get(b"N").ok()).and_then(|one| held.dereference(one).ok()?.1.as_dict().ok()).map(|one| one.iter().map(|one| one.0.clone()).collect()).unwrap_or_default();
    let yes = rx!(r"(?:yes|on|true|x|checked|tick(?:ed)?|1)", "i").is(value.trim());
    let on = states.iter().find(|state| *state != b"Off" && (yes || String::from_utf8_lossy(state).to_lowercase() == value.to_lowercase())).cloned();
    if let Ok(own) = held.get_dictionary_mut(mark) {
        own.set("AS", Object::Name(on.clone().unwrap_or_else(|| b"Off".to_vec())));
    }
    on.is_some()
}

pub struct Filled {
    pub kept: Vec<String>,
    pub missed: Vec<String>,
    pub signing: Vec<String>,
}

pub fn fill(path: &Path, values: &[(String, String)], target: &Path) -> Res<Filled> {
    let mut held = pdf(path)?;
    let known = boxes(&held);
    if known.is_empty() {
        return wrong("That PDF has no boxes to fill in");
    }
    let names: Vec<String> = known.keys().cloned().collect();
    let (mut chosen, mut missed, mut signing): (Vec<(String, String)>, _, _) = (Vec::new(), Vec::new(), Vec::new());
    for (name, value) in values {
        match closest(name, &names) {
            None => missed.push(name.clone()),
            Some(found) if rx!(r"\bsign(?:ature|ed)?\b|initials", "i").found(&found) => signing.push(found),
            Some(found) => {
                chosen.retain(|one| one.0 != found);
                chosen.push((found, value.clone()));
            }
        }
    }
    let font = held.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let mut kept = Vec::new();
    for (name, value) in chosen {
        let field = &known[&name];
        let worked = if field.kind == "/Btn" {
            let ticked: Vec<bool> = field.marks.iter().map(|mark| tick(&mut held, *mark, &value)).collect();
            let state = field.marks.iter().zip(&ticked).find(|one| *one.1).and_then(|one| held.get_dictionary(*one.0).ok()?.get(b"AS").ok().cloned());
            if let (Some(state), Ok(own)) = (&state, held.get_dictionary_mut(field.id)) {
                own.set("V", state.clone());
            }
            state.is_some()
        } else {
            for mark in &field.marks {
                stamp(&mut held, *mark, field, &value, font);
            }
            held.get_dictionary_mut(field.id).map(|own| own.set("V", lopdf::text_string(&value))).is_ok()
        };
        if worked { kept.push(name) } else { missed.push(name) }
    }
    if let Some((id, mut form)) = form_of(&held) {
        form.set("NeedAppearances", true);
        match id {
            Some(id) => drop(held.objects.insert(id, form.into())),
            None => held.catalog_mut().map_err(pdf_trouble(path))?.set("AcroForm", form),
        }
    }
    save_pdf(&mut held, target)?;
    Ok(Filled { kept, missed, signing })
}

pub fn closest(name: &str, known: &[String]) -> Option<String> {
    let wanted = words_of(name);
    let score = |other: &String| {
        let have = words_of(other);
        ratio(&wanted.join(" "), &have.join(" ")) + if !wanted.is_empty() && wanted.iter().all(|word| have.contains(word)) { 0.5 } else { 0.0 }
    };
    let scores: Vec<f64> = known.iter().map(score).collect();
    let best = scores.iter().copied().fold(0.0, f64::max);
    if best < 0.72 { None } else { scores.iter().position(|score| *score == best).map(|at| known[at].clone()) }
}

pub fn pairs_in(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut found: Vec<(String, String)> = Vec::new();
    for part in rx!(r"\s*;\s*|\n").split(text) {
        if let Some((name, value)) = part.split_once('=').map(|(name, value)| (name.trim(), value.trim())).filter(|(name, _)| !name.is_empty()) {
            match found.iter_mut().find(|held| held.0 == name) {
                Some(held) => held.1 = value.into(),
                None => found.push((name.into(), value.into())),
            }
        }
    }
    if found.is_empty() { Err("Write it like: Name = Sam; Date = 4 May".into()) } else { Ok(found) }
}

pub fn differences(one: &str, other: &str) -> Vec<(String, String)> {
    let split = |text: &str| -> Vec<String> { rx!(r"\n+|(?<=[.!?;])\s+").split(text).into_iter().map(str::trim).filter(|part| !part.is_empty()).map(String::from).collect() };
    let (before, after) = (split(one), split(other));
    Matcher::new(&before, &after, false).changes().into_iter().filter(|one| one.0 != Change::Same).map(|(_, a, b, c, d)| (before[a..b].join(" "), after[c..d].join(" "))).collect()
}

fn as_text(rows: Vec<Vec<String>>) -> Table {
    rows.into_iter().map(|row| row.into_iter().map(Cell::Text).collect()).collect()
}

pub fn table_of(path: &Path, eyes: Eyes) -> Res<Table> {
    match kind_of(path) {
        "pdf" | "picture" => return Ok(as_text(scanned(path, eyes)?.iter().flat_map(|page| in_columns(page)).collect())),
        "word" => return Ok(as_text(office::word_tables(path)?)),
        "spreadsheet" if ending(path) == ".csv" => return Ok(as_text(files::read_rows(path)?)),
        "spreadsheet" => {}
        _ => return wrong(format!("I can't read a table from {}", name_of(path))),
    }
    let trouble = |_| Fault::Wrong(format!("I can't use {}. It may be damaged or locked with a password", name_of(path)));
    let mut book: calamine::Xlsx<_> = calamine::open_workbook(path).map_err(trouble)?;
    let held = book.worksheet_range_at(0).ok_or("That workbook has no sheets")?.map_err(trouble)?;
    let rows = held.rows().map(|row| row.iter().map(|cell| match cell {
        Data::Empty => Cell::Blank,
        Data::String(text) | Data::DurationIso(text) => Cell::Text(text.clone()),
        Data::Int(number) => Cell::Number(*number as f64),
        Data::Float(number) => Cell::Number(*number),
        Data::Bool(flag) => Cell::Flag(*flag),
        Data::DateTime(_) | Data::DateTimeIso(_) => cell.as_datetime().map_or_else(|| Cell::Text(cell.to_string()), Cell::Date),
        Data::Error(error) => Cell::Text(error.to_string()),
    }).collect::<Vec<_>>());
    Ok(rows.filter(|row| row.iter().any(|cell| !cell.is_blank())).collect())
}

pub fn for_csv(cell: &Cell) -> String {
    let text = match cell {
        Cell::Text(text) => typed(text, false).to_string(),
        other => other.to_string(),
    };
    let number = matches!(cell, Cell::Number(_)) || matches!(cell, Cell::Text(text) if matches!(typed(text, false), Cell::Number(_)));
    if !number && is_risky(text.trim_start_matches(' ')) { format!("'{text}") } else { text }
}

pub fn write_table(rows: &[Vec<Cell>], target: &Path, formulas: bool) -> Res<()> {
    if ending(target) != ".csv" {
        return office::write_book(rows, target, formulas);
    }
    let mut out = csv::WriterBuilder::new().flexible(true).terminator(csv::Terminator::CRLF).from_writer("\u{feff}".as_bytes().to_vec());
    for row in rows {
        out.write_record(row.iter().map(for_csv)).map_err(|error| Fault::Wrong(error.to_string()))?;
    }
    std::fs::write(target, out.into_inner().map_err(|error| Fault::Wrong(error.to_string()))?)?;
    Ok(())
}

pub fn check_totals(rows: &[Vec<Cell>]) -> Res<(Vec<String>, usize)> {
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    if rows.is_empty() {
        return wrong("There are no numbers there");
    }
    let near = |value: f64| (value * 100.0).round_ties_even() / 100.0;
    let grid: Vec<Vec<Cell>> = rows.iter().map(|row| row.iter().cloned().chain(std::iter::repeat(Cell::Blank)).take(wide).collect()).collect();
    let (mut problems, mut checked) = (Vec::new(), 0);
    for column in 0..wide {
        let (mut running, mut since, mut section, mut sections) = (0.0, 0, 0.0, Vec::new());
        for (place, row) in grid.iter().enumerate() {
            let Some(value) = amount(&row[column]) else { continue };
            let label = row.iter().find_map(|cell| if let Cell::Text(text) = cell { TOTALS.found(text).then_some(text) } else { None });
            let Some(label) = label else {
                (running, section, since) = (running + value, section + value, since + 1);
                continue;
            };
            let sub = label.to_lowercase().contains("sub");
            let expected = if sub || sections.is_empty() { vec![near(section)] } else { vec![near(running), near(sections.iter().sum::<f64>() + section)] };
            if since > 0 {
                checked += 1;
                if expected.iter().all(|one| (value - one).abs() > 0.011) {
                    problems.push(format!("{} (row {}) says {} but adds up to {}", cut(label.trim(), 40), place + 1, money(value), money(expected[0])));
                }
            }
            if sub {
                sections.push(value);
                section = 0.0;
            } else if sections.is_empty() {
                (section, running, since) = (0.0, value, 0);
            }
        }
    }
    let heads: Vec<String> = grid[0].iter().map(|cell| cell.to_string().to_lowercase()).collect();
    let at = |names: &[&str]| heads.iter().position(|head| names.iter().any(|name| head.contains(name)));
    if let (Some(count), Some(each), Some(whole)) = (at(&["qty", "quantity", "hours", "units"]), at(&["price", "rate", "unit cost", "each"]), at(&["amount", "line total", "total"]))
        && HashSet::from([count, each, whole]).len() == 3 {
            for (place, row) in grid.iter().enumerate().skip(1) {
                if let (Some(a), Some(b), Some(c)) = (amount(&row[count]), amount(&row[each]), amount(&row[whole])) {
                    checked += 1;
                    if (a * b - c).abs() > 0.011 {
                        problems.push(format!("Row {}: {} x {} is {}, not {}", place + 1, brief(a), money(b), money(a * b), money(c)));
                    }
                }
            }
        }
    let mut seen: HashMap<Vec<String>, usize> = HashMap::new();
    for (place, row) in grid.iter().enumerate().skip(1) {
        let key: Vec<String> = row.iter().filter(|cell| !cell.is_blank()).map(|cell| cell.to_string().trim().to_lowercase()).collect();
        if key.len() > 2 && row.iter().any(|cell| amount(cell).is_some()) {
            match seen.get(&key) {
                Some(first) => problems.push(format!("Row {} is the same as row {first}", place + 1)),
                None => drop(seen.insert(key, place + 1)),
            }
        }
    }
    Ok((problems, checked))
}

pub fn make(target: &Path, content: &str) -> Res<()> {
    let content = content.replace("\\n", "\n");
    match ending(target).as_str() {
        ".docx" => office::write_word(&content, target),
        ".pptx" => office::write_slides(&content, target).map(drop),
        ".xlsx" | ".csv" => write_table(&as_text(rx!(r"\n|\s*;\s*").split(content.trim()).into_iter().flat_map(|line| files::split_rows(line, ',')).collect()), target, true),
        ".txt" | ".md" => Ok(std::fs::write(target, content)?),
        end => refused(format!("I can't make {end} files")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blind(_: &Frame) -> Vec<Line> {
        Vec::new()
    }

    fn table(rows: &[&[&str]]) -> Table {
        rows.iter().map(|row| row.iter().map(|cell| Cell::Text((*cell).into())).collect()).collect()
    }

    fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter().map(|one| (one.0.into(), one.1.into())).collect()
    }

    fn spare(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("zephyr-papers-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let path = home.join(name);
        let _ = std::fs::remove_file(&path);
        path
    }

    #[test]
    fn totals_are_checked() {
        let mut rows = table(&[&["Item", "Qty", "Price", "Amount"], &["Pens", "2", "1.50", "3.00"], &["Paper", "1", "4.00", "4.00"], &["Total", "", "", "7.00"]]);
        assert_eq!(check_totals(&rows).unwrap(), (vec![], 3));
        rows[3][3] = Cell::Text("8.00".into());
        assert!(check_totals(&rows).unwrap().0[0].contains("adds up to 7.00"));
        let taxed = table(&[&["Pens", "3.00"], &["Paper", "4.00"], &["Subtotal", "7.00"], &["Tax", "0.91"], &["Total", "7.91"]]);
        assert!(check_totals(&taxed).unwrap().0.is_empty());
    }

    #[test]
    fn amounts() {
        for (text, value) in [("$1,200.50", Some(1200.5)), ("(45.00)", Some(-45.0)), ("-3", Some(-3.0)), ("4 May", None), ("12%", Some(12.0)), ("INV-22", None), ("", None)] {
            assert_eq!(amount_in(text), value, "{text}");
        }
        assert_eq!((typed("007", false), typed("12", false), typed("=SUM(A1:A9)", true)), (Cell::Text("007".into()), Cell::Number(12.0), Cell::Text("=SUM(A1:A9)".into())));
    }

    #[test]
    fn a_cell_cannot_smuggle_in_a_formula() {
        let bad = table(&[&["=HYPERLINK(\"http://x.example\",A1)", "=cmd|' /C calc'!A0", "+SUM(1)", "@SUM(1)", "+1 416 555 1234"]]);
        let (book, plain) = (spare("bad.xlsx"), spare("bad.csv"));
        write_table(&bad, &book, true).unwrap();
        let sheet = office::Bundle::open(&book).unwrap().page("xl/worksheets/sheet1.xml").unwrap();
        let mut formulas = Vec::new();
        sheet.root.every("f", &mut formulas);
        assert!(formulas.is_empty());
        write_table(&bad, &plain, false).unwrap();
        let firsts: Vec<char> = files::read_rows(&plain).unwrap()[0].iter().filter_map(|cell| cell.chars().next()).collect();
        assert_eq!(firsts, ['\'', '\'', '\'', '\'', '+']);
    }

    #[test]
    fn office_files_are_made_and_edited() {
        let (book, edited) = (spare("Sales.xlsx"), spare("Sales edited.xlsx"));
        make(&book, "Name,Amount\\nDana,5\\nSam,7\\nTotal,=SUM(B2:B3)").unwrap();
        assert_eq!(office::sheet_change(&book, &pairs(&[("B2", "9"), ("add row", "Kim, =1+1"), ("D9", "=cmd|x")]), &edited).unwrap(), 3);
        assert_eq!(table_of(&book, &blind).unwrap()[1], [Cell::Text("Dana".into()), Cell::Number(5.0)]);
        let rows = table_of(&edited, &blind).unwrap();
        assert_eq!((rows[1][1].clone(), rows[4][0].clone(), rows[5][3].clone()), (Cell::Number(9.0), Cell::Text("Kim".into()), Cell::Text("=cmd|x".into())));
        let (letter, changed) = (spare("Letter.docx"), spare("Letter edited.docx"));
        make(&letter, "# Hello\\nDear Dana & co,\\n- one").unwrap();
        assert_eq!(office::word_change(&letter, &pairs(&[("Dana & co", "Sam <3"), ("add", "Bye")]), &changed).unwrap(), 2);
        assert_eq!(text_of(&changed, &blind).unwrap(), "Hello\nDear Sam <3,\none\nBye");
        assert!(office::word_change(&letter, &pairs(&[("Bob", "Sam")]), &spare("no.docx")).is_err());
        let deck = spare("Deck.pptx");
        make(&deck, "Title\\n\\nSecond\\n- point").unwrap();
        assert!(text_of(&deck, &blind).unwrap().contains("Second\npoint"));
    }

    #[test]
    fn pages_are_joined_and_taken() {
        let shades = [[255, 0, 0], [0, 255, 0], [0, 0, 255]].map(|one| DynamicImage::from(image::RgbImage::from_pixel(60, 30, image::Rgb(one))));
        let (one, two, joined, part) = (spare("one.pdf"), spare("two.pdf"), spare("joined.pdf"), spare("part.pdf"));
        picture_pdf(&[&shades[0], &shades[1]], &one).unwrap();
        picture_pdf(&[&shades[2]], &two).unwrap();
        assert_eq!(merge(&[one, two], &joined).unwrap(), 3);
        assert_eq!(take_pages(&joined, "3-2", &part).unwrap(), 2);
        assert!(which_pages("4", 3).is_err());
        let mut seen = Vec::new();
        pages(&part, 1.0, 9, &mut |frame| {
            seen.push(frame.at(30, 15));
            Ok(())
        }).unwrap();
        assert!(seen.len() == 2 && seen[0][0] > 200 && seen[0][1] < 60 && seen[1][1] > 200, "{seen:?}");
    }

    #[test]
    fn filling_a_form_leaves_the_signature() {
        let (plain, filled) = (spare("form.pdf"), spare("form filled.pdf"));
        let mut binder = Binder::new();
        binder.picture(&DynamicImage::from(image::RgbImage::from_pixel(300, 300, image::Rgb([255, 255, 255]))));
        binder.finish(&plain).unwrap();
        let mut held = pdf(&plain).unwrap();
        let made: Vec<Object> = ["Full name", "Date", "Signature"].iter().enumerate().map(|(at, name)| {
            let low = 10 + at as i64 * 40;
            held.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx", "T" => lopdf::text_string(name), "DA" => lopdf::text_string("/Helv 12 Tf 0 g"), "Rect" => vec![10.into(), low.into(), 200.into(), (low + 30).into()] }).into()
        }).collect();
        let page = held.get_pages()[&1];
        held.get_dictionary_mut(page).unwrap().set("Annots", made.clone());
        held.catalog_mut().unwrap().set("AcroForm", dictionary! { "Fields" => made });
        std::fs::remove_file(&plain).unwrap();
        save_pdf(&mut held, &plain).unwrap();
        let done = fill(&plain, &pairs(&[("name", "Sam"), ("date", "4 May"), ("signature", "Sam"), ("shoe size", "9")]), &filled).unwrap();
        assert_eq!((done.kept.len(), done.missed, done.signing), (2, vec!["shoe size".to_string()], vec!["Signature".to_string()]));
        assert_eq!(fields(&filled).unwrap(), pairs(&[("Date", "4 May"), ("Full name", "Sam"), ("Signature", "")]));
        let mut dark = 0;
        pages(&filled, 1.0, 1, &mut |frame| {
            dark = frame.pixels().filter(|one| one[0] < 100).count();
            Ok(())
        }).unwrap();
        assert!(dark > 20, "the words must show on the page");
    }

    #[test]
    fn two_versions_are_compared() {
        assert_eq!(differences("Rent is 900.\nPets are allowed.", "Rent is 950.\nPets are allowed."), pairs(&[("Rent is 900.", "Rent is 950.")]));
    }
}
