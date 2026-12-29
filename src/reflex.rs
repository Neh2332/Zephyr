use std::collections::{BTreeMap, HashSet};

use crate::fault::{Res, wrong};
use crate::frame::{Frame, Mask, apart, far, median, middle};
use crate::monitors::Rect;
use crate::tables::reflex as set;
pub use crate::tables::reflex::{ALSO, CUES};

const STEP: usize = set::STEP as usize;
const HOP: i32 = set::STEP as i32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    Quiet,
    Act,
    Next,
}

fn like(frame: &Frame, color: [i32; 3]) -> Mask {
    Mask::of(&frame.every(STEP), |one| (0..3).all(|side| (one[side] as i32 - color[side]).abs() < set::CLOSE as i32))
}

pub fn patches(mask: &Mask) -> Vec<Rect> {
    fn top_of(home: &mut [usize], mut run: usize) -> usize {
        while home[run] != run {
            home[run] = home[home[run]];
            run = home[run];
        }
        run
    }
    let mut runs: Vec<(i32, i32, i32)> = Vec::new();
    for (y, row) in mask.on.chunks(mask.wide.max(1)).enumerate() {
        let mut x = 0;
        while x < row.len() {
            if row[x] {
                let from = x;
                while x < row.len() && row[x] {
                    x += 1;
                }
                runs.push((y as i32, from as i32, x as i32 - 1));
            }
            x += 1;
        }
    }
    let (mut boxes, mut home, mut above): (Vec<Rect>, Vec<usize>, usize) = (Vec::new(), Vec::new(), 0);
    for (run, &(y, side, right)) in runs.iter().enumerate() {
        home.push(run);
        boxes.push((side, y, right, y));
        while above < run && (runs[above].0 < y - 1 || runs[above].0 == y - 1 && runs[above].2 < side - 1) {
            above += 1;
        }
        let mut near = above;
        while near < run && runs[near].0 == y - 1 && runs[near].1 <= right + 1 {
            let (one, other) = (top_of(&mut home, near), top_of(&mut home, run));
            if one != other {
                home[other] = one;
                let (a, b) = (boxes[one], boxes[other]);
                boxes[one] = (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3));
            }
            near += 1;
        }
    }
    (0..runs.len()).filter(|run| home[*run] == *run).map(|run| boxes[run]).map(|(side, top, right, bottom)| (side * HOP, top * HOP, (right + 1) * HOP, (bottom + 1) * HOP)).collect()
}

#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub color: [i32; 3],
    pub size: (i32, i32),
}

pub fn learn(frame: &Frame, spot: (i32, i32)) -> Res<Target> {
    let (x, y) = spot;
    let color = frame.crop(((x - 4).max(0), (y - 4).max(0), x + 5, y + 5)).median().map(|side| side as i32);
    let holding = patches(&like(frame, color)).into_iter().filter(|p| p.0 - HOP <= x && x <= p.2 + HOP && p.1 - HOP <= y && y <= p.3 + HOP);
    let Some(held) = holding.min_by_key(|p| (p.2 - p.0) * (p.3 - p.1)) else { return wrong("There is no target at that point") };
    let size = (held.2 - held.0, held.3 - held.1);
    if size.0 > 400 || size.1 > 400 {
        return wrong("That point is background, not a target. Give the middle of a target");
    }
    Ok(Target { color, size })
}

pub fn find(frame: &Frame, target: &Target) -> Vec<(i32, i32)> {
    let mask = like(frame, target.color);
    if mask.count() > 40000 {
        return Vec::new();
    }
    let fits = |long: i32, wanted: i32| 0.7 * wanted as f64 - STEP as f64 <= long as f64 && long as f64 <= 1.35 * wanted as f64 + STEP as f64;
    patches(&mask).into_iter().filter(|p| fits(p.2 - p.0, target.size.0) && fits(p.3 - p.1, target.size.1)).map(|p| ((p.0 + p.2) / 2, (p.1 + p.3) / 2)).collect()
}

pub fn moving(first: &Frame, second: &Frame, third: &Frame, hidden: &[Rect]) -> Option<Target> {
    if (first.wide, first.tall) != (second.wide, second.tall) || (third.wide, third.tall) != (second.wide, second.tall) {
        return None;
    }
    let [before, now, after] = [first, second, third].map(|frame| frame.every(STEP));
    let moved = differs(&now, &before).join(&differs(&now, &after), |one, other| one && other);
    let fits = |p: &Rect| p.2 - p.0 <= 150 && p.3 - p.1 <= 150 && (p.2 - p.0) * (p.3 - p.1) >= 4 * HOP * HOP;
    let clear = |p: &Rect| !hidden.iter().any(|h| p.0 < h.2 && h.0 < p.2 && p.1 < h.3 && h.1 < p.3);
    let mut found: Vec<Rect> = patches(&moved).into_iter().filter(|p| fits(p) && clear(p)).collect();
    found.sort_by_key(|p| std::cmp::Reverse((p.2 - p.0) * (p.3 - p.1)));
    found.iter().take(4).find_map(|p| {
        let target = learn(second, ((p.0 + p.2) / 2, (p.1 + p.3) / 2)).ok()?;
        (target.size.0 <= 150 && target.size.1 <= 150).then_some(target)
    })
}

pub fn moments(small: &[&Frame], most: usize) -> Vec<usize> {
    let apart_by = |one: &Frame, other: &Frame| one.pixels().zip(other.pixels()).map(|(a, b)| apart(a, b) as f64).sum::<f64>() / (one.wide * one.tall).max(1) as f64;
    let mut chosen = vec![0];
    let mut off: Vec<f64> = small.iter().map(|one| apart_by(one, small[0])).collect();
    while chosen.len() < most {
        let Some((far, by)) = off.iter().copied().enumerate().max_by(|one, other| one.1.total_cmp(&other.1)) else { break };
        if by < set::NEW {
            break;
        }
        chosen.push(far);
        off.iter_mut().zip(small).for_each(|(off, one)| *off = off.min(apart_by(one, small[far])));
    }
    chosen.sort_unstable();
    chosen
}

pub struct Aim {
    across: bool,
    last: Option<((i32, i32), f64)>,
    speed: (f64, f64),
    walls: (f64, f64),
}

impl Aim {
    pub fn new(across: bool) -> Self {
        Self { across, last: None, speed: (0.0, 0.0), walls: (f64::MAX, f64::MIN) }
    }

    pub fn nearest(&self, spots: impl Iterator<Item = (i32, i32)>, now: f64) -> Option<(i32, i32)> {
        let likely = self.last.map(|(at, then)| (at.0 as f64 + self.speed.0 * (now - then), at.1 as f64 + self.speed.1 * (now - then)));
        let off = |spot: &(i32, i32)| likely.map_or(0.0, |likely| (spot.0 as f64 - likely.0).hypot(spot.1 as f64 - likely.1));
        spots.min_by(|one, other| off(one).total_cmp(&off(other)))
    }

    pub fn see(&mut self, spot: (i32, i32), now: f64, line: Option<i32>, long: f64) -> f64 {
        let (along, toward) = if self.across { (spot.0 as f64, spot.1 as f64) } else { (spot.1 as f64, spot.0 as f64) };
        self.walls = (self.walls.0.min(along), self.walls.1.max(along));
        match self.last {
            Some((_, then)) if now - then > 0.4 => (self.speed, self.last) = ((0.0, 0.0), Some((spot, now))),
            Some((last, then)) if now - then >= 0.012 => {
                let fresh = ((spot.0 - last.0) as f64 / (now - then), (spot.1 - last.1) as f64 / (now - then));
                let mix = |old: f64, new: f64| if old * new < 0.0 { new } else { old * 0.6 + new * 0.4 };
                self.speed = (mix(self.speed.0, fresh.0), mix(self.speed.1, fresh.1));
                self.last = Some((spot, now));
            }
            Some(_) => {}
            None => self.last = Some((spot, now)),
        }
        let (slide, close) = if self.across { self.speed } else { (self.speed.1, self.speed.0) };
        let wait = line.map_or(-1.0, |line| if close.abs() < 20.0 { -1.0 } else { (line as f64 - toward) / close });
        if !(0.0..2.5).contains(&wait) {
            return along;
        }
        let (low, high) = if self.walls.1 - self.walls.0 > long / 4.0 { self.walls } else { (0.0, long) };
        let wide = (high - low).max(1.0);
        let turned = (along + slide * wait - low).rem_euclid(2.0 * wide);
        low + if turned > wide { 2.0 * wide - turned } else { turned }
    }
}

type Shape = (i32, i32, i32, i32);
pub type Tile = (i32, i32, i32);

fn longest<T>(lists: impl IntoIterator<Item = Vec<T>>) -> Vec<T> {
    lists.into_iter().fold(Vec::new(), |best, one| if one.len() > best.len() { one } else { best })
}

pub fn grid(frame: &Frame) -> Vec<Tile> {
    let small = frame.every(STEP);
    let codes: Vec<u32> = small.pixels().map(|one| (one[0] as u32 >> 3) << 10 | (one[1] as u32 >> 3) << 5 | one[2] as u32 >> 3).collect();
    let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
    for code in &codes {
        *counts.entry(*code).or_default() += 1;
    }
    let mut common: Vec<(u32, usize)> = counts.into_iter().collect();
    common.sort_by_key(|one| std::cmp::Reverse(one.1));
    let found: Vec<Vec<Shape>> = common
        .iter()
        .take(12)
        .map(|(value, _)| {
            let mask = Mask { wide: small.wide, tall: small.tall, on: codes.iter().map(|code| code == value).collect() };
            let square = |p: &Shape| (36..=320).contains(&p.2) && (0.8..1.25).contains(&(p.2 as f64 / p.3 as f64)) && p.2 as f64 / p.3 as f64 > 0.8;
            patches(&mask).into_iter().map(|p| (p.0, p.1, p.2 - p.0, p.3 - p.1)).filter(square).collect()
        })
        .collect();
    longest(found.iter().take(8).map(|one| laid_out(one)).chain([laid_out(&found.concat())]))
}

fn laid_out(shapes: &[Shape]) -> Vec<Tile> {
    let near = |one: &Shape, wide: i32, tall: i32| (one.2 - wide).abs() <= 2 * HOP && (one.3 - tall).abs() <= 2 * HOP;
    let best: Vec<Shape> = longest(shapes.iter().take(12).map(|(_, _, wide, tall)| shapes.iter().filter(|one| near(one, *wide, *tall)).copied().collect()));
    if best.len() < 4 {
        return Vec::new();
    }
    let size = best[0].2;
    let columns = joined(best.iter().map(|one| one.0).collect(), size as f64 / 2.0);
    let rows = joined(best.iter().map(|one| one.1).collect(), size as f64 / 2.0);
    let many = columns.len() * rows.len();
    if columns.len() < 2 || rows.len() < 2 || many > 100 || (best.len() as f64) < 0.5 * many as f64 {
        return Vec::new();
    }
    rows.iter().flat_map(|y| columns.iter().map(move |x| (*x, *y, size))).collect()
}

fn joined(mut values: Vec<i32>, near: f64) -> Vec<i32> {
    values.sort_unstable();
    let mut kept: Vec<i32> = Vec::new();
    for value in values {
        if kept.last().is_none_or(|last| (value - last) as f64 > near) {
            kept.push(value);
        }
    }
    kept
}

pub struct Board {
    pub tiles: Vec<Tile>,
    rest: Option<Vec<[f64; 3]>>,
    on: HashSet<usize>,
}

impl Board {
    pub fn new(frame: &Frame) -> Self {
        Self { tiles: grid(frame), rest: None, on: HashSet::new() }
    }

    pub fn area(&self) -> Rect {
        let (first, last) = (self.tiles[0], self.tiles[self.tiles.len() - 1]);
        (first.0, first.1, last.0 + first.2, last.1 + first.2)
    }

    pub fn follow(&mut self, frame: &Frame) {
        let now = grid(frame);
        if now.len() == self.tiles.len() {
            self.tiles = now;
        }
    }

    pub fn lit(&mut self, part: &Frame) -> HashSet<usize> {
        let (left, top, _, _) = self.area();
        let colors: Vec<[f64; 3]> = self.tiles.iter().map(|(x, y, size)| part.crop((x - left + size / 5, y - top + size / 5, x - left + size / 3, y - top + size / 3)).median()).collect();
        let rest = self.rest.get_or_insert_with(|| {
            let usual = middle(colors.iter().copied());
            let alike = colors.iter().filter(|one| far(**one, usual) < set::GLOW as f64).count();
            if alike as f64 / colors.len() as f64 > 0.5 { vec![usual; colors.len()] } else { colors.clone() }
        });
        let change: Vec<[f64; 3]> = colors.iter().zip(rest.iter()).map(|(now, then)| [0, 1, 2].map(|side| now[side] - then[side])).collect();
        let usual = middle(change.iter().copied());
        self.on = change.iter().enumerate().filter(|(number, one)| far(**one, usual) > if self.on.contains(number) { set::DIM } else { set::GLOW } as f64).map(|(number, _)| number).collect();
        self.on.clone()
    }
}

pub fn shade(color: [u8; 3], name: &str) -> bool {
    let [blue, green, red] = color.map(i32::from);
    let (high, low) = (red.max(green).max(blue), red.min(green).min(blue));
    let spread = high - low;
    match name {
        "white" => return low > 215,
        "black" => return high < 45,
        "gray" => return spread < 25 && low >= 45 && high <= 215,
        _ => {}
    }
    if spread * 4 < high || high <= 50 {
        return false;
    }
    let wide = spread.max(1) as f64;
    let turn = if high == red { (green - blue) as f64 / wide } else if high == green { 2.0 + (blue - red) as f64 / wide } else { 4.0 + (red - green) as f64 / wide };
    let hue = (turn * 60.0).rem_euclid(360.0);
    let Some((_, ends)) = set::HUES.iter().find(|(known, _)| *known == name) else { return false };
    let (first, last) = (ends[0] as f64, ends[1] as f64);
    if first < last { hue >= first && hue < last } else { hue >= first || hue < last }
}

fn differs(one: &Frame, other: &Frame) -> Mask {
    Mask { wide: one.wide, tall: one.tall, on: one.pixels().zip(other.pixels()).map(|(a, b)| apart(a, b) as i64 > set::APART).collect() }
}

#[derive(Default)]
struct Steady {
    last: Option<Frame>,
    since: f64,
}

impl Steady {
    fn held(&mut self, frame: &Frame, now: f64) -> f64 {
        let same = self.last.as_ref().is_some_and(|last| last.wide == frame.wide && last.tall == frame.tall && (differs(frame, last).count() as i64) < set::ENOUGH);
        if !same {
            (self.last, self.since) = (Some(frame.clone()), now);
        }
        now - self.since
    }
}

pub struct SpotCue {
    cue: String,
    rest: Option<Frame>,
    before: Option<[f64; 3]>,
    shown: Option<[f64; 3]>,
    steady: Steady,
    gone: bool,
    pressed: bool,
}

impl SpotCue {
    pub fn new(cue: &str) -> Self {
        Self { cue: cue.into(), rest: None, before: None, shown: None, steady: Steady::default(), gone: false, pressed: false }
    }

    fn showing(&self, frame: &Frame) -> bool {
        if self.cue != "change" {
            return Mask::of(frame, |one| shade(one, &self.cue)).share() >= set::SHARE;
        }
        self.rest.as_ref().is_some_and(|rest| differs(frame, rest).share() >= set::SHARE)
    }

    pub fn see(&mut self, frame: &Frame, now: f64) -> Sign {
        let (held, middle) = (self.steady.held(frame, now), frame.median());
        let alike = |color: Option<[f64; 3]>| color.is_some_and(|color| far(middle, color) < set::APART as f64);
        let (on, named) = (self.showing(frame), self.cue != "change");
        if self.shown.is_some() {
            self.gone = self.gone || !if named { on } else { alike(self.shown) };
            if alike(self.before) && !on {
                self.shown = None;
            } else if !(named && self.gone && on) {
                if !self.pressed && held > if self.gone { set::RESULT } else { set::STUCK } {
                    self.pressed = true;
                    return Sign::Next;
                }
                return Sign::Quiet;
            }
        }
        if on {
            (self.shown, self.gone, self.pressed) = (Some(middle), false, false);
            return Sign::Act;
        }
        self.before = Some(middle);
        if self.rest.is_none() && held >= set::STEADY {
            self.rest = Some(frame.clone());
        }
        Sign::Quiet
    }
}

pub struct AnyCue {
    cue: String,
    hidden: Vec<Rect>,
    still: Option<Frame>,
    base: Option<Mask>,
    steady: Steady,
    pub spot: Option<(i32, i32)>,
}

impl AnyCue {
    pub fn new(cue: &str, hidden: Vec<Rect>) -> Self {
        let hidden = hidden.into_iter().map(|p| (p.0.div_euclid(HOP).max(0), p.1.div_euclid(HOP).max(0), (p.2.div_euclid(HOP) + 1).max(0), (p.3.div_euclid(HOP) + 1).max(0))).collect();
        Self { cue: cue.into(), hidden, still: None, base: None, steady: Steady::default(), spot: None }
    }

    fn clear(&self, mut seen: Mask) -> Mask {
        for (left, top, right, bottom) in &self.hidden {
            for y in *top as usize..(*bottom as usize).min(seen.tall) {
                let (from, to) = ((*left as usize).min(seen.wide), (*right as usize).min(seen.wide));
                seen.on[y * seen.wide + from..y * seen.wide + to.max(from)].fill(false);
            }
        }
        seen
    }

    pub fn see(&mut self, frame: &Frame, now: f64) -> Sign {
        let frame = frame.every(STEP);
        let mut showing = None;
        let fresh = if self.cue == "change" {
            let Some(still) = &self.still else {
                let mut plain = frame.clone();
                for area in &self.hidden {
                    plain.paint(*area, [0; 3]);
                }
                if self.steady.held(&plain, now) >= set::STEADY {
                    self.still = Some(frame);
                }
                return Sign::Quiet;
            };
            self.clear(differs(&frame, still))
        } else {
            let seen = self.clear(Mask::of(&frame, |one| shade(one, &self.cue)));
            let base = self.base.as_ref().map_or_else(|| seen.clone(), |base| base.join(&seen, |a, b| a && b));
            let fresh = seen.join(&base, |a, b| a && !b);
            (self.base, showing) = (Some(base), Some(seen));
            fresh
        };
        let spots: Vec<(f64, f64)> = fresh.on.iter().enumerate().filter(|(_, on)| **on).map(|(at, _)| ((at % fresh.wide) as f64, (at / fresh.wide) as f64)).collect();
        if (spots.len() as i64) < set::ENOUGH {
            return Sign::Quiet;
        }
        let (across, down) = (median(spots.iter().map(|one| one.0).collect()), median(spots.iter().map(|one| one.1).collect()));
        let nearest = spots.iter().min_by(|a, b| (a.0 - across).hypot(a.1 - down).total_cmp(&(b.0 - across).hypot(b.1 - down)));
        self.spot = nearest.map(|one| (one.0 as i32 * HOP, one.1 as i32 * HOP));
        (self.still, self.base, self.steady) = (None, showing, Steady::default());
        Sign::Act
    }
}

#[derive(Default)]
pub struct Faces {
    kept: Vec<Vec<f64>>,
    last: Option<Vec<f64>>,
}

impl Faces {
    pub fn name(&mut self, frame: &Frame) -> String {
        let (tall, wide) = (frame.tall / 12, frame.wide / 12);
        if tall == 0 || wide == 0 {
            return String::new();
        }
        let mut small = vec![0.0; 432];
        for y in 0..tall * 12 {
            for x in 0..wide * 12 {
                for (side, value) in frame.at(x, y).into_iter().enumerate() {
                    small[(y / tall * 12 + x / wide) * 3 + side] += value as f64;
                }
            }
        }
        small.iter_mut().for_each(|value| *value /= (tall * wide) as f64);
        let far = |one: &[f64], other: &[f64]| one.iter().zip(other).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        let still = self.last.as_ref().is_some_and(|last| far(last, &small) < 6.0);
        self.last = Some(small.clone());
        let range = (0..3).map(|side| {
            let held = small.iter().skip(side).step_by(3);
            held.clone().copied().fold(f64::MIN, f64::max) - held.copied().fold(f64::MAX, f64::min)
        });
        if !still || range.fold(0.0, f64::max) < 8.0 {
            return String::new();
        }
        let alike = |one: &Vec<f64>| one.iter().zip(&small).map(|(a, b)| (a - b).abs()).sum::<f64>() / 432.0 < 5.0 && far(one, &small) < 40.0;
        let found = self.kept.iter().position(alike).unwrap_or_else(|| {
            self.kept.push(small.clone());
            self.kept.len() - 1
        });
        format!("picture {found}")
    }
}

pub fn slid(before: &Frame, after: &Frame, right: bool) -> Option<i32> {
    let (half, step) = (60.min(before.tall as i32 / 4), 4);
    let (x, y) = (before.wide as i32 / 2, before.tall as i32 / 2);
    let gray = |frame: &Frame, x: i32, y: i32| frame.at(x as usize, y as usize).iter().map(|one| i64::from(*one)).sum::<i64>();
    let apart = |by: i32| {
        let shift = if right { -by } else { by };
        let spots = (-half..half).step_by(step).flat_map(|down| (-half..half).step_by(step).map(move |along| (x + along, y + down)));
        spots.map(|(x, y)| (gray(before, x, y) - gray(after, x + shift, y)).abs()).sum::<i64>()
    };
    let most = (x - half - 1).min(400);
    let best = (0..most).min_by_key(|by| apart(*by))?;
    (best > 5 && apart(best) * 2 < apart(0)).then_some(best)
}

#[cfg(test)]
mod tests {
    #[test]
    fn how_far_a_view_slid_is_measured() {
        let shade = |x: usize, y: usize| ((x * 7919 + y * 104729) % 251) as u8;
        let view = |from: usize| Frame::new(800, 400, (0..400).flat_map(|y| (0..800).flat_map(move |x| [shade((x + from) / 9, y / 9), 40, 90, 255])).collect());
        assert_eq!(slid(&view(0), &view(72), true), Some(72));
        assert_eq!(slid(&view(90), &view(0), false), Some(90));
        assert_eq!(slid(&view(0), &view(0), true), None);
    }

    use super::*;

    const GRAY: [u8; 3] = [90, 90, 90];
    const RED: [u8; 3] = [30, 30, 220];
    const GREEN: [u8; 3] = [60, 200, 60];

    #[test]
    fn a_target_is_learned_and_found_again() {
        let mut frame = Frame::filled(600, 400, GRAY);
        frame.paint((99, 99, 141, 141), RED);
        let target = learn(&frame, (120, 120)).unwrap();
        assert!((target.size.0 - 42).abs() <= 3);
        let mut next = Frame::filled(600, 400, GRAY);
        next.paint((300, 201, 342, 243), RED);
        let found = find(&next, &target);
        assert_eq!(found.len(), 1);
        assert!((found[0].0 - 321).abs() <= 3 && (found[0].1 - 222).abs() <= 3);
        assert!(learn(&frame, (500, 300)).is_err());
    }

    #[test]
    fn a_board_shows_which_tile_lights_up() {
        let mut frame = Frame::filled(500, 500, GRAY);
        for (row, column) in (0..3).flat_map(|row| (0..3).map(move |column| (row, column))) {
            frame.paint((60 + column * 120, 60 + row * 120, 159 + column * 120, 159 + row * 120), [160, 80, 40]);
        }
        let mut board = Board::new(&frame);
        assert_eq!(board.tiles.len(), 9);
        let area = board.area();
        assert!(board.lit(&frame.crop(area)).is_empty());
        frame.paint((180, 60, 279, 159), [250, 250, 250]);
        assert_eq!(board.lit(&frame.crop(area)), HashSet::from([1]));
    }

    #[test]
    fn a_named_color_is_acted_on_once() {
        let (rest, green) = (Frame::filled(40, 40, RED), Frame::filled(40, 40, GREEN));
        let mut cue = SpotCue::new("green");
        assert_eq!(cue.see(&rest, 0.0), Sign::Quiet);
        assert_eq!(cue.see(&green, 0.2), Sign::Act);
        assert_eq!(cue.see(&green, 0.3), Sign::Quiet);
        assert_eq!(cue.see(&rest, 0.4), Sign::Quiet);
        assert_eq!(cue.see(&green, 0.6), Sign::Act);
    }

    #[test]
    fn a_change_anywhere_gives_its_place() {
        let rest = Frame::filled(300, 300, GRAY);
        let mut cue = AnyCue::new("change", vec![(0, 0, 60, 60)]);
        cue.see(&rest, 0.0);
        cue.see(&rest, 0.2);
        let mut next = rest.clone();
        next.paint((0, 0, 60, 60), RED);
        assert_eq!(cue.see(&next, 0.3), Sign::Quiet);
        next.paint((180, 180, 240, 240), RED);
        assert_eq!(cue.see(&next, 0.4), Sign::Act);
        let (x, y) = cue.spot.unwrap();
        assert!((180..240).contains(&x) && (180..240).contains(&y));
    }

    #[test]
    fn colors_have_names() {
        assert!(shade(RED, "red") && shade(GREEN, "green") && shade(GRAY, "gray") && !shade(RED, "green"));
    }
}
