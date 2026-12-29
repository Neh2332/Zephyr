use base64::Engine;

use crate::frame::{Frame, apart, far, median, middle};
use crate::monitors::Rect;
use crate::os::Line;
use crate::re::Re;
use crate::rx;

const PATCH: i32 = 28;
const LONGEST: f64 = 2000.0;
const WORDS: usize = 45;
const SHAPES: usize = 24;
const BUSY: usize = 60;
const CELL: usize = 4;
const EDGE: u8 = 26;
const SMALL: i32 = 12;
const LARGE: i32 = 320;
pub const BROAD: f64 = 4000.0;
pub const CLEAR: i32 = 600;

type Part = (f64, f64, f64, f64);
type Size = (i32, i32);

static PLACES: [(&str, Re, Part); 5] = [
    ("top left", Re::new(r"\b(?:top|upper)[ -]left\b", "i"), (0.0, 0.0, 0.55, 0.55)),
    ("top right", Re::new(r"\b(?:top|upper)[ -]right\b", "i"), (0.45, 0.0, 1.0, 0.55)),
    ("bottom left", Re::new(r"\b(?:bottom|lower)[ -]left\b", "i"), (0.0, 0.45, 0.55, 1.0)),
    ("bottom right", Re::new(r"\b(?:bottom|lower)[ -]right\b", "i"), (0.45, 0.45, 1.0, 1.0)),
    ("bottom", Re::new(r"\b(?:taskbar|system tray)\b", "i"), (0.0, 0.8, 1.0, 1.0)),
];

fn even(value: f64) -> i32 {
    value.round_ties_even() as i32
}

pub fn tiles(size: Size) -> i32 {
    (size.0 as u32).div_ceil(PATCH as u32) as i32 * (size.1 as u32).div_ceil(PATCH as u32) as i32
}

pub fn within(size: Size) -> Size {
    let shot = crate::tables::pc::SHOT;
    let scale = (shot[0] as f64 / size.0 as f64).min(shot[1] as f64 / size.1 as f64).min(1.0);
    (even(size.0 as f64 * scale).max(1), even(size.1 as f64 * scale).max(1))
}

pub fn usual(size: Size) -> i32 {
    tiles(within(size))
}

pub fn fit(size: Size, room: i32) -> Size {
    let (room, wide, tall) = (room.max(1), size.0 as f64, size.1 as f64);
    let mut scale = (LONGEST / wide.max(tall)).min((room as f64 * (PATCH * PATCH) as f64 / (wide * tall)).sqrt() * 1.05).min(1.0);
    loop {
        let now = (even(wide * scale).max(1), even(tall * scale).max(1));
        if tiles(now) <= room || now == (1, 1) {
            return now;
        }
        scale *= 0.99;
    }
}

pub fn tokens(text: &str) -> i32 {
    text.chars().count().div_ceil(3) as i32
}

pub fn place_named(request: &str) -> Option<(&'static str, Part)> {
    let named: Vec<_> = PLACES.iter().filter(|one| one.1.found(request)).collect();
    if let [only] = named.as_slice() { Some((only.0, only.2)) } else { None }
}

pub fn cut(rect: Rect, part: Part) -> Rect {
    let (wide, tall) = ((rect.2 - rect.0) as f64, (rect.3 - rect.1) as f64);
    let (left, top) = (rect.0 as f64, rect.1 as f64);
    (even(left + wide * part.0), even(top + tall * part.1), even(left + wide * part.2), even(top + tall * part.3))
}

pub fn around(spot: Size, rect: Rect) -> Rect {
    let (wide, tall) = ((rect.2 - rect.0).min(640), (rect.3 - rect.1).min(364));
    let x = (spot.0 - wide / 2).max(rect.0).min(rect.2 - wide);
    let y = (spot.1 - tall / 2).max(rect.1).min(rect.3 - tall);
    (x, y, x + wide, y + tall)
}

pub fn changed_part(before: &Frame, after: &Frame) -> Option<Rect> {
    const MARGIN: i32 = 24;
    let (wide, tall) = (after.wide as i32, after.tall as i32);
    let all = (0, 0, wide, tall);
    if (before.wide, before.tall) != (after.wide, after.tall) {
        return Some(all);
    }
    let mut found: Option<Rect> = None;
    for (at, (then, now)) in before.pixels().zip(after.pixels()).enumerate() {
        if apart(then, now) > 24 {
            let (x, y) = ((at % after.wide) as i32, (at / after.wide) as i32);
            found = Some(found.map_or((x, y, x, y), |held| (held.0.min(x), held.1.min(y), held.2.max(x), held.3.max(y))));
        }
    }
    let held = found?;
    let part = ((held.0 - MARGIN).max(0), (held.1 - MARGIN).max(0), (held.2 + MARGIN + 1).min(wide), (held.3 + MARGIN + 1).min(tall));
    let small = (part.2 - part.0) as f64 * (part.3 - part.1) as f64 <= wide as f64 * tall as f64 * 0.45;
    Some(if small { part } else { all })
}

fn phrases(line: &Line) -> Vec<(String, Rect)> {
    let mut groups: Vec<(String, Part)> = Vec::new();
    for (text, one) in line {
        if let Some((words, last)) = groups.last_mut().filter(|(_, last)| one.0 - last.2 < 1.1 * (one.3 - one.1).max(last.3 - last.1)) {
            *words += &format!(" {text}");
            *last = (last.0.min(one.0), last.1.min(one.1), last.2.max(one.2), last.3.max(one.3));
        } else {
            groups.push((text.clone(), *one));
        }
    }
    groups.into_iter().filter(|one| rx!(r"\w\w|\d").found(&one.0)).map(|(text, one)| (text, (even(one.0), even(one.1), even(one.2), even(one.3)))).collect()
}

fn blobs(grid: &[Vec<bool>]) -> Vec<Rect> {
    fn root(parent: &mut [usize], mut item: usize) -> usize {
        while parent[item] != item {
            parent[item] = parent[parent[item]];
            item = parent[item];
        }
        item
    }
    let (mut parent, mut boxes): (Vec<usize>, Vec<Rect>) = (Vec::new(), Vec::new());
    let mut above: Vec<(i32, i32, usize)> = Vec::new();
    for (y, row) in grid.iter().enumerate() {
        let (mut here, mut x) = (Vec::new(), 0);
        while x < row.len() {
            if !row[x] {
                x += 1;
                continue;
            }
            let start = x;
            while x < row.len() && row[x] {
                x += 1;
            }
            let (start, end, mine) = (start as i32, x as i32, parent.len());
            parent.push(mine);
            boxes.push((start, y as i32, end, y as i32 + 1));
            for (low, high, other) in &above {
                if *low <= end && *high >= start {
                    let (one, two) = (root(&mut parent, *other), root(&mut parent, mine));
                    parent[one] = two;
                }
            }
            here.push((start, end, mine));
        }
        above = here;
    }
    let mut joined: Vec<Option<Rect>> = vec![None; boxes.len()];
    let mut order = Vec::new();
    for (item, one) in boxes.iter().enumerate() {
        let home = root(&mut parent, item);
        if joined[home].is_none() {
            order.push(home);
        }
        let held = joined[home].unwrap_or(*one);
        joined[home] = Some((held.0.min(one.0), held.1.min(one.1), held.2.max(one.2), held.3.max(one.3)));
    }
    order.into_iter().filter_map(|home| joined[home]).collect()
}

fn colour(bgr: [f64; 3]) -> &'static str {
    let [blue, green, red] = bgr.map(|part| part / 255.0);
    let (high, low) = (red.max(green).max(blue), red.min(green).min(blue));
    let (light, spread) = ((high + low) / 2.0, high - low);
    let strong = if spread == 0.0 { 0.0 } else if light <= 0.5 { spread / (high + low) } else { spread / (2.0 - high - low) };
    if light > 0.93 {
        return "white";
    }
    if light < 0.09 {
        return "black";
    }
    if strong < 0.18 || spread < 0.09 {
        return "gray";
    }
    let turn = if high == red { (green - blue) / spread } else if high == green { 2.0 + (blue - red) / spread } else { 4.0 + (red - green) / spread };
    let degrees = (turn / 6.0).rem_euclid(1.0) * 360.0;
    if (12.0..45.0).contains(&degrees) && light < 0.36 {
        return "brown";
    }
    let named = [(12.0, "red"), (42.0, "orange"), (68.0, "yellow"), (165.0, "green"), (195.0, "teal"), (255.0, "blue"), (290.0, "purple"), (342.0, "pink")];
    named.iter().find(|one| degrees < one.0).map_or("red", |one| one.1)
}

fn tight(part: &Frame) -> Rect {
    let (wide, tall) = (part.wide, part.tall);
    let rows = [0, tall - 1].into_iter().flat_map(|y| (0..wide).map(move |x| (x, y)));
    let sides = [0, wide - 1].into_iter().flat_map(|x| (0..tall).map(move |y| (x, y)));
    let rim = middle(rows.chain(sides).map(|(x, y)| part.at(x, y).map(f64::from)));
    let mut found: Option<Rect> = None;
    for (at, pixel) in part.pixels().enumerate() {
        if far(pixel.map(f64::from), rim) > EDGE as f64 {
            let (x, y) = ((at % wide) as i32, (at / wide) as i32);
            found = Some(found.map_or((x, y, x + 1, y + 1), |held| (held.0.min(x), held.1.min(y), held.2.max(x + 1), held.3.max(y + 1))));
        }
    }
    found.unwrap_or((0, 0, wide as i32, tall as i32))
}

fn called(part: &Frame) -> String {
    let (wide, tall) = (part.wide, part.tall);
    let centre = part.crop(((wide * 2 / 5) as i32, (tall * 2 / 5) as i32, (wide * 3 / 5 + 1) as i32, (tall * 3 / 5 + 1) as i32)).median();
    let same = |pixel: [u8; 3]| far(pixel.map(f64::from), centre) < 40.0;
    let share = part.pixels().filter(|one| same(*one)).count() as f64 / (wide * tall) as f64;
    let slim = wide.max(tall) as f64 / wide.min(tall) as f64;
    if share < 0.42 {
        let vivid: Vec<[u8; 3]> = part.pixels().filter(|one| one.iter().max().unwrap_or(&0) - one.iter().min().unwrap_or(&0) > 60).collect();
        if vivid.len() as f64 <= (wide * tall) as f64 * 0.08 {
            return "icon".into();
        }
        return format!("{} icon", colour([0, 1, 2].map(|side| median(vivid.iter().map(|one| one[side] as f64).collect()))));
    }
    let corners = [(0, 0), (wide - 1, 0), (0, tall - 1), (wide - 1, tall - 1)];
    let shape = if slim < 1.2 && 0.7 < share && share < 0.86 && !corners.iter().any(|(x, y)| same(part.at(*x, *y))) {
        "circle"
    } else if share >= 0.86 {
        if slim < 1.2 { "square" } else { "box" }
    } else {
        "shape"
    };
    format!("{} {shape}", colour(centre))
}

fn halved(image: &Frame) -> Frame {
    let (wide, tall) = (image.wide / 2, image.tall / 2);
    image.crop((0, 0, wide as i32 * 2, tall as i32 * 2)).shrink(wide, tall)
}

fn shapes(image: &Frame, taken: &[Rect]) -> Vec<(String, Rect)> {
    let step = if image.wide * image.tall > 900_000 { 2 } else { 1 };
    let small = if step > 1 { &halved(image) } else { image };
    let cell = CELL / step;
    let (across, down) = (small.wide / cell, small.tall / cell);
    if across == 0 || down == 0 {
        return Vec::new();
    }
    let mut grid = vec![vec![false; across]; down];
    for y in 0..down * cell {
        for x in 0..across * cell {
            let here = small.at(x, y);
            if x > 0 && apart(small.at(x - 1, y), here) > EDGE || y > 0 && apart(small.at(x, y - 1), here) > EDGE {
                grid[y / cell][x / cell] = true;
            }
        }
    }
    let size = CELL as i32;
    for (left, top, right, bottom) in taken {
        let span = |low: i32, high: i32, most: usize| (low.div_euclid(size) - 1).clamp(0, most as i32) as usize..(high.div_euclid(size) + 2).clamp(0, most as i32) as usize;
        let columns = span(*left, *right, across);
        for row in grid.iter_mut().take(span(*top, *bottom, down).end).skip(span(*top, *bottom, down).start) {
            for x in columns.clone() {
                row[x] = false;
            }
        }
    }
    let mut found: Vec<Rect> = blobs(&grid).into_iter().map(|one| (one.0 * size, one.1 * size, (one.2 * size).min(image.wide as i32), (one.3 * size).min(image.tall as i32))).collect();
    found.retain(|one| {
        let (across, down) = (one.2 - one.0, one.3 - one.1);
        (SMALL..=LARGE).contains(&across) && (SMALL..=LARGE).contains(&down) && across.max(down) as f64 / across.min(down) as f64 <= 5.0
    });
    if found.len() >= 400 {
        return Vec::new();
    }
    let within = |one: &Rect, other: &Rect| other != one && other.0 <= one.0 && other.1 <= one.1 && other.2 >= one.2 && other.3 >= one.3;
    let mut outer: Vec<Rect> = found.iter().filter(|one| !found.iter().any(|other| within(one, other))).copied().collect();
    if outer.len() > BUSY {
        return Vec::new();
    }
    outer.sort_by_key(|one| (one.1 / 24, one.0));
    outer.truncate(SHAPES);
    outer
        .into_iter()
        .map(|one| {
            let inner = tight(&image.crop(one));
            let rect = (one.0 + inner.0, one.1 + inner.1, one.0 + inner.2, one.1 + inner.3);
            (called(&image.crop(rect)), rect)
        })
        .collect()
}

pub fn look(image: &Frame, taken: &[Rect], lines: &[Line]) -> Vec<(&'static str, String, Rect)> {
    let words: Vec<(String, Rect)> = lines.iter().flat_map(phrases).take(WORDS).collect();
    let hidden = |one: &Rect| {
        let (x, y) = ((one.0 + one.2) as f64 / 2.0, (one.1 + one.3) as f64 / 2.0);
        taken.iter().any(|rect| rect.0 as f64 - 2.0 <= x && x <= rect.2 as f64 + 2.0 && rect.1 as f64 - 2.0 <= y && y <= rect.3 as f64 + 2.0)
    };
    let all: Vec<Rect> = taken.iter().copied().chain(words.iter().map(|one| one.1)).collect();
    let marks = shapes(image, &all);
    let mut seen: Vec<_> = words.into_iter().filter(|one| !hidden(&one.1)).map(|(text, rect)| ("word", text, rect)).collect();
    seen.extend(marks.into_iter().map(|(name, rect)| ("shape", name, rect)));
    seen.sort_by_key(|one| (one.0 == "shape", one.2.1.div_euclid(16), one.2.0));
    seen
}

pub fn packed(image: &Frame, size: Size) -> String {
    let rgb: Vec<u8> = image.pixels().flat_map(|one| [one[2], one[1], one[0]]).collect();
    let Some(whole) = image::RgbImage::from_raw(image.wide as u32, image.tall as u32, rgb) else { return String::new() };
    let sized = if (image.wide as i32, image.tall as i32) == size { whole } else { image::imageops::resize(&whole, size.0 as u32, size.1 as u32, image::imageops::FilterType::Lanczos3) };
    let mut out = Vec::new();
    match image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 75).encode_image(&sized) {
        Ok(()) => base64::engine::general_purpose::STANDARD.encode(out),
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_fit_the_room() {
        assert_eq!(within((1920, 1080)), (1280, 720));
        assert_eq!(usual((1920, 1080)), 46 * 26);
        let size = fit((1920, 1080), 600);
        assert!(tiles(size) <= 600 && tiles(size) > 520, "{size:?}");
        assert_eq!(fit((200, 100), 600), (200, 100));
    }

    #[test]
    fn only_the_changed_part_is_kept() {
        let before = Frame::filled(400, 300, [0, 0, 0]);
        let mut after = before.clone();
        assert_eq!(changed_part(&before, &after), None);
        after.paint((100, 100, 120, 110), [255, 255, 255]);
        assert_eq!(changed_part(&before, &after), Some((76, 76, 144, 134)));
        assert_eq!(changed_part(&before, &Frame::filled(10, 10, [0, 0, 0])), Some((0, 0, 10, 10)));
    }

    #[test]
    fn plain_shapes_and_words_are_named() {
        let mut image = Frame::filled(400, 300, [255, 255, 255]);
        image.paint((40, 40, 100, 100), [0, 0, 230]);
        image.paint((200, 40, 330, 80), [230, 60, 0]);
        let line = vec![("Play".to_string(), (40.0, 200.0, 80.0, 216.0)), ("game".to_string(), (86.0, 200.0, 130.0, 216.0))];
        let seen = look(&image, &[], &[line]);
        let named: Vec<(&str, &str)> = seen.iter().map(|one| (one.0, one.1.as_str())).collect();
        assert_eq!(named, [("word", "Play game"), ("shape", "red square"), ("shape", "blue box")]);
        assert_eq!(seen[1].2, (40, 40, 100, 100));
    }
}
