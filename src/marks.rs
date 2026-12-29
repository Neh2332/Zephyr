use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::sync::Arc;

use crate::frame::{Frame, Mask, far};
use crate::monitors::Rect;
use crate::os::Node;
use crate::py::cut;
use crate::rx;
use crate::tables::pc::FLAT;

pub type Spot = (i32, i32);
pub type Handle = Arc<dyn Node>;

#[derive(Clone)]
pub struct Element {
    pub kind: &'static str,
    pub name: String,
    pub value: String,
    pub state: &'static str,
    pub rect: Rect,
    pub node: Option<Handle>,
}

impl fmt::Debug for Element {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "{} {:?} {:?}{} {:?}", self.kind, self.name, self.value, self.state, self.rect)
    }
}

impl Element {
    pub fn new(kind: &'static str, name: &str, rect: Rect) -> Self {
        Self { kind, name: name.into(), value: String::new(), state: "", rect, node: None }
    }

    pub fn middle(&self) -> Spot {
        middle_of(self.rect)
    }

    pub fn same_text(&self, other: &Element) -> bool {
        (self.kind, &self.name, &self.value, self.state) == (other.kind, &other.name, &other.value, other.state)
    }
}

pub fn middle_of(rect: Rect) -> Spot {
    ((rect.0 + rect.2).div_euclid(2), (rect.1 + rect.3).div_euclid(2))
}

pub fn dot(spot: Spot) -> Rect {
    (spot.0, spot.1, spot.0, spot.1)
}

pub fn gap(one: Rect, other: Rect) -> i32 {
    (one.0 - other.2).max(other.0 - one.2).max(one.1 - other.3).max(other.1 - one.3).max(0)
}

pub fn inside(inner: Rect, outer: Rect) -> bool {
    let (x, y) = middle_of(inner);
    outer.0 <= x && x <= outer.2 && outer.1 <= y && y <= outer.3
}

pub fn meet(one: Rect, other: Rect) -> Rect {
    (one.0.max(other.0), one.1.max(other.1), one.2.min(other.2), one.3.min(other.3))
}

pub fn distance(one: Spot, other: Spot) -> f64 {
    ((one.0 - other.0) as f64).hypot((one.1 - other.1) as f64)
}

pub fn in_order(found: &[Element]) -> Vec<Element> {
    let number = |name: &str| rx!(r"\d{1,3}").is(name).then(|| name.parse::<u32>().ok()).flatten();
    let letter = |name: &str| rx!("[A-Z]").is(name).then(|| name.as_bytes()[0] as u32);
    let mut best: Vec<Element> = Vec::new();
    for value in [&number as &dyn Fn(&str) -> Option<u32>, &letter] {
        let marks: Vec<(u32, &Element)> = found.iter().filter_map(|one| Some((value(&one.name)?, one))).collect();
        for (first, one) in &marks {
            let tall = one.rect.3 - one.rect.1;
            let mut alike: HashMap<u32, &Element> = HashMap::new();
            for (at, mark) in marks.iter().filter(|(_, mark)| (mark.rect.3 - mark.rect.1 - tall).abs() <= 4) {
                alike.entry(*at).or_insert(mark);
            }
            let run: Vec<Element> = (*first..).map_while(|at| alike.get(&at)).map(|mark| (*mark).clone()).collect();
            if run.len() > best.len() {
                best = run;
            }
        }
    }
    if best.len() > 2 { best } else { Vec::new() }
}

pub fn echoed(found: &[Element]) -> Vec<bool> {
    let solid: Vec<&Element> = found.iter().filter(|one| !FLAT.contains(&one.kind) && one.kind != "document" && !one.name.is_empty()).collect();
    found.iter().map(|one| FLAT.contains(&one.kind) && solid.iter().any(|other| other.name.contains(&one.name) && inside(one.rect, other.rect))).collect()
}

pub fn label(number: &str, element: &Element, longest: usize) -> String {
    let long = if element.kind == "text" { longest * 2 } else { longest };
    let mut line = format!("{number} {}", cut(&element.name, long)).trim_end().to_string() + element.state;
    if !element.value.is_empty() && element.value != element.name {
        let most = if cut(&element.value, 12).contains("://") { 80 } else if matches!(element.kind, "edit" | "document") { 300 } else { longest };
        line += &format!(" = {}", cut(&element.value, most));
    }
    line
}

pub type Pair = (u32, Element);

pub fn listing(pairs: &[Pair], longest: usize, group: bool) -> Vec<String> {
    let mut alike: HashMap<(&str, &str, &str, &str), Vec<u32>> = HashMap::new();
    let key = |one: &'_ Element| (one.kind, one.state);
    if group {
        for (number, one) in pairs {
            alike.entry((key(one).0, &one.name, key(one).1, &one.value)).or_default().push(*number);
        }
    }
    let (mut lines, mut last): (Vec<String>, &str) = (Vec::new(), "");
    for (number, one) in pairs {
        let same = alike.get(&(one.kind, one.name.as_str(), one.state, one.value.as_str())).map_or(&[][..], |held| held);
        if same.len() > 3 && *number != same[0] {
            continue;
        }
        let shown = label(&if same.len() <= 3 { number.to_string() } else { ranges(same) }, one, longest);
        match lines.last_mut() {
            Some(line) if one.kind == last => *line += &format!(" | {shown}"),
            _ => lines.push(format!("{} {shown}", one.kind)),
        }
        last = one.kind;
    }
    lines
}

pub fn beside(pairs: &[Pair], spots: &[usize]) -> Vec<Pair> {
    let mut kept = BTreeSet::new();
    for spot in spots {
        let rect = pairs[*spot].1.rect;
        kept.extend((spot.saturating_sub(3)..(spot + 4).min(pairs.len())).filter(|at| {
            let half = (pairs[*at].1.rect.1 + pairs[*at].1.rect.3) as f64 / 2.0;
            at == spot || rect.1 as f64 <= half && half <= rect.3 as f64
        }));
    }
    kept.into_iter().map(|at| pairs[at].clone()).collect()
}

pub fn ranges(numbers: &[u32]) -> String {
    let mut numbers = numbers.to_vec();
    numbers.sort_unstable();
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for number in numbers {
        match runs.last_mut() {
            Some(run) if number == run.1 + 1 => run.1 = number,
            _ => runs.push((number, number)),
        }
    }
    runs.iter().map(|(a, b)| if a == b { a.to_string() } else { format!("{a}-{b}") }).collect::<Vec<_>>().join(",")
}

pub type Dot = (f64, f64);

pub fn along(start: Dot, end: Dot, part: f64, bend: f64) -> Dot {
    let part = part.clamp(0.0, 1.0);
    let eased = part.powi(3) * (10.0 - 15.0 * part + 6.0 * part * part);
    let (across, down) = (end.0 - start.0, end.1 - start.1);
    let lift = 4.0 * eased * (1.0 - eased) * bend;
    (start.0 + across * eased + down * lift, start.1 + down * eased - across * lift)
}

pub fn curve(points: &[Dot], part: f64) -> Dot {
    if points.len() == 2 {
        return along(points[0], points[1], part, 0.0);
    }
    let lengths: Vec<f64> = points.windows(2).map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1)).map(|long| if long == 0.0 { 1.0 } else { long }).collect();
    let part = part.clamp(0.0, 1.0);
    let (mut left, mut place) = (part * part * (3.0 - 2.0 * part) * lengths.iter().sum::<f64>(), 0);
    while place < lengths.len() - 1 && left > lengths[place] {
        left -= lengths[place];
        place += 1;
    }
    let share = (left / lengths[place]).min(1.0);
    let (before, start, end, after) = (points[place.saturating_sub(1)], points[place], points[place + 1], points[(place + 2).min(points.len() - 1)]);
    let bend = |a: f64, b: f64, c: f64, d: f64| 0.5 * (2.0 * b + (c - a) * share + (2.0 * a - 5.0 * b + 4.0 * c - d) * share.powi(2) + (3.0 * b - a - 3.0 * c + d) * share.powi(3));
    (bend(before.0, start.0, end.0, after.0), bend(before.1, start.1, end.1, after.1))
}

pub fn nearest_mark(image: &Frame, reach: f64, largest: i64) -> Option<Spot> {
    let (wide, tall) = (image.wide as i64, image.tall as i64);
    let (middle, high) = (wide / 2, tall / 2);
    let plain = image.median();
    let first = Mask::of(image, |one| far(one.map(f64::from), plain) > 40.0);
    let near = |x: i64, y: i64, many: i64| (-many..=many).any(|down| (-many..=many).any(|across| first.at(x + across, y + down)));
    if near(middle, high, 3) || first.count() == 0 {
        return None;
    }
    let marked = Mask { wide: image.wide, tall: image.tall, on: (0..tall).flat_map(|y| (0..wide).map(move |x| (x, y))).map(|(x, y)| near(x, y, 2)).collect() };
    let away = |x: i64, y: i64| ((x - middle) as f64).hypot((y - high) as f64);
    let start = (0..tall).flat_map(|y| (0..wide).map(move |x| (x, y))).filter(|(x, y)| marked.at(*x, *y)).min_by(|a, b| away(a.0, a.1).total_cmp(&away(b.0, b.1)))?;
    if away(start.0, start.1) > reach {
        return None;
    }
    let (mut waiting, mut blob) = (VecDeque::from([start]), HashSet::from([start]));
    while let Some((x, y)) = waiting.pop_front() {
        for next in [(x, y + 1), (x, y - 1), (x + 1, y), (x - 1, y)] {
            if marked.at(next.0, next.1) && blob.insert(next) {
                waiting.push_back(next);
            }
        }
    }
    let (left, right) = (blob.iter().map(|one| one.0).min()?, blob.iter().map(|one| one.0).max()?);
    let (top, bottom) = (blob.iter().map(|one| one.1).min()?, blob.iter().map(|one| one.1).max()?);
    if (bottom - top).max(right - left) > largest || top == 0 || left == 0 || bottom == tall - 1 || right == wide - 1 {
        return None;
    }
    Some((((left + right) / 2 - middle) as i32, ((top + bottom) / 2 - high) as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_put_in_order() {
        let mark = |name: &str, x: i32| Element::new("text", name, (x, 0, x + 20, 20));
        let found = [mark("3", 0), mark("1", 50), mark("2", 100), mark("9", 150), mark("A", 200)];
        assert_eq!(in_order(&found).iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["1", "2", "3"]);
        assert!(in_order(&found[3..]).is_empty());
    }

    #[test]
    fn alike_elements_are_grouped() {
        let pairs: Vec<Pair> = (1..6).map(|at| (at, Element::new("button", "Like", (0, at as i32 * 30, 20, at as i32 * 30 + 20)))).chain([(6, Element::new("link", "Home", (0, 0, 9, 9)))]).collect();
        assert_eq!(listing(&pairs, 60, true), ["button 1-5 Like", "link 6 Home"]);
        assert_eq!(listing(&pairs[3..], 60, false), ["button 4 Like | 5 Like", "link 6 Home"]);
    }

    #[test]
    fn a_near_mark_pulls_the_click() {
        let mut frame = Frame::filled(91, 91, [255; 3]);
        assert_eq!(nearest_mark(&frame, 14.0, 44), None);
        frame.paint((52, 40, 62, 50), [0; 3]);
        assert_eq!(nearest_mark(&frame, 14.0, 44), Some((11, -1)));
        frame.paint((45, 45, 46, 46), [0; 3]);
        assert_eq!(nearest_mark(&frame, 14.0, 44), None);
    }
}
