use std::collections::HashMap;
use std::sync::LazyLock;

use unicode_normalization::UnicodeNormalization;

const WIDE: usize = 256;
const HEADS: usize = 4;
const EACH: usize = WIDE / HEADS;
const INNER: usize = 1024;
const LAYERS: usize = 4;
const PLACES: usize = 72;
const MARK: usize = 1;
const UNKNOWN: usize = 2;
const START: usize = 3;
const SPLIT: usize = 4;
const BEFORE: usize = 24;
const MOST: usize = 40;

struct Grid {
    rows: Vec<f32>,
    plus: Vec<f32>,
    wide: usize,
}

struct Even {
    scale: Vec<f32>,
    plus: Vec<f32>,
}

struct Layer {
    ask: Grid,
    key: Grid,
    value: Grid,
    out: Grid,
    settled: Even,
    grow: Grid,
    shrink: Grid,
    done: Even,
}

struct Model {
    words: HashMap<&'static str, usize>,
    word: (&'static [u8], Vec<f32>),
    place: Vec<f32>,
    side: Vec<f32>,
    even: Even,
    layers: Vec<Layer>,
    pool: Grid,
    last: Grid,
}

struct Bytes(&'static [u8]);

impl Bytes {
    fn take(&mut self, many: usize) -> &'static [u8] {
        let (front, rest) = self.0.split_at(many);
        self.0 = rest;
        front
    }

    fn floats(&mut self, many: usize) -> Vec<f32> {
        self.take(many * 4).as_chunks::<4>().0.iter().map(|one| f32::from_le_bytes(*one)).collect()
    }

    fn grid(&mut self, tall: usize, wide: usize) -> Grid {
        let scales = self.floats(tall);
        let rows = self.take(tall * wide).chunks_exact(wide).zip(&scales).flat_map(|(row, scale)| row.iter().map(move |one| *one as i8 as f32 * scale)).collect();
        Grid { rows, plus: self.floats(tall), wide }
    }

    fn even(&mut self) -> Even {
        Even { scale: self.floats(WIDE), plus: self.floats(WIDE) }
    }
}

static MODEL: LazyLock<Model> = LazyLock::new(|| {
    let mut held = Bytes(include_bytes!("addressee.bin"));
    let mut number = || u32::from_le_bytes(held.take(4).try_into().unwrap()) as usize;
    let (count, long) = (number(), number());
    let words = std::str::from_utf8(held.take(long)).unwrap().split('\n').enumerate().map(|(at, word)| (word, at)).collect();
    let scales = held.floats(count);
    let word = (held.take(count * WIDE), scales);
    let (place, side, even) = (held.floats(PLACES * WIDE), held.floats(2 * WIDE), held.even());
    let layers = (0..LAYERS).map(|_| Layer {
        ask: held.grid(WIDE, WIDE),
        key: held.grid(WIDE, WIDE),
        value: held.grid(WIDE, WIDE),
        out: held.grid(WIDE, WIDE),
        settled: held.even(),
        grow: held.grid(INNER, WIDE),
        shrink: held.grid(WIDE, INNER),
        done: held.even(),
    }).collect();
    let made = Model { words, word, place, side, even, layers, pool: held.grid(WIDE, WIDE), last: held.grid(1, WIDE) };
    assert!(held.0.is_empty());
    made
});

fn dot(one: &[f32], two: &[f32]) -> f32 {
    let (ones, rest) = one.as_chunks::<16>();
    let (twos, other) = two.as_chunks::<16>();
    let sums = ones.iter().zip(twos).fold([0.0f32; 16], |mut sum, (one, two)| {
        for at in 0..16 {
            sum[at] += one[at] * two[at];
        }
        sum
    });
    sums.iter().sum::<f32>() + rest.iter().zip(other).map(|(one, two)| one * two).sum::<f32>()
}

fn bump(x: f32) -> f32 {
    let (far, x) = (x.abs() / std::f32::consts::SQRT_2, x);
    let part = 1.0 / (1.0 + 0.327_591_1 * far);
    let near = 1.0 - ((((1.061_405_4 * part - 1.453_152) * part + 1.421_413_7) * part - 0.284_496_74) * part + 0.254_829_6) * part * (-far * far).exp();
    0.5 * x * (1.0 + near.copysign(x))
}

impl Grid {
    fn over(&self, sound: &[f32]) -> Vec<f32> {
        sound.chunks_exact(self.wide).flat_map(|row| self.rows.chunks_exact(self.wide).zip(&self.plus).map(move |(weights, plus)| dot(weights, row) + plus)).collect()
    }
}

impl Even {
    fn over(&self, all: &mut [f32]) {
        for row in all.chunks_exact_mut(WIDE) {
            let middle = row.iter().sum::<f32>() / WIDE as f32;
            let spread = (row.iter().map(|one| (one - middle).powi(2)).sum::<f32>() / WIDE as f32 + 1e-12).sqrt();
            row.iter_mut().zip(self.scale.iter().zip(&self.plus)).for_each(|(one, (scale, plus))| *one = (*one - middle) / spread * scale + plus);
        }
    }
}

fn add(all: &mut [f32], more: &[f32]) {
    all.iter_mut().zip(more).for_each(|(one, more)| *one += more);
}

impl Layer {
    fn over(&self, all: &mut [f32]) {
        let (ask, key, value) = (self.ask.over(all), self.key.over(all), self.value.over(all));
        let long = all.len() / WIDE;
        let mut mixed = vec![0.0; all.len()];
        for head in 0..HEADS {
            let part = |at: usize| at * WIDE + head * EACH..at * WIDE + (head + 1) * EACH;
            for at in 0..long {
                let mine = &ask[part(at)];
                let mut shares: Vec<f32> = (0..long).map(|other| dot(mine, &key[part(other)]) / (EACH as f32).sqrt()).collect();
                let top = shares.iter().copied().fold(f32::MIN, f32::max);
                shares.iter_mut().for_each(|one| *one = (*one - top).exp());
                let whole: f32 = shares.iter().sum();
                let into = &mut mixed[at * WIDE + head * EACH..][..EACH];
                for (other, share) in shares.iter().enumerate() {
                    into.iter_mut().zip(&value[part(other)]).for_each(|(one, held)| *one += held * share / whole);
                }
            }
        }
        add(all, &self.out.over(&mixed));
        self.settled.over(all);
        let mut inner = self.grow.over(all);
        inner.iter_mut().for_each(|one| *one = bump(*one));
        add(all, &self.shrink.over(&inner));
        self.done.over(all);
    }
}

impl Model {
    fn pieces(&self, text: &str) -> Vec<usize> {
        let mut found = Vec::new();
        let plain: String = text.nfd().filter(|one| !unicode_normalization::char::is_combining_mark(*one)).collect();
        for word in plain.split_whitespace().flat_map(|word| word.split_inclusive(|one: char| !one.is_alphanumeric())).flat_map(|word| {
            let end = word.char_indices().next_back().filter(|(_, one)| !one.is_alphanumeric()).map_or(word.len(), |(at, _)| at);
            [&word[..end], &word[end..]]
        }).filter(|word| !word.is_empty()) {
            let (mut start, before) = (0, found.len());
            while start < word.len() {
                let fits = (start + 1..=word.len()).rev().filter(|end| word.is_char_boundary(*end)).find_map(|end| {
                    let piece = &word[start..end];
                    let at = if start == 0 { self.words.get(piece) } else { self.words.get(format!("##{piece}").as_str()) };
                    at.map(|at| (*at, end))
                });
                let Some((at, end)) = fits else {
                    found.truncate(before);
                    found.push(UNKNOWN);
                    break;
                };
                found.push(at);
                start = end;
            }
        }
        found
    }

    fn rate(&self, ids: &[usize], split: usize) -> f32 {
        let mut all = Vec::with_capacity(ids.len() * WIDE);
        for (at, id) in ids.iter().enumerate() {
            let side = usize::from(at >= split) * WIDE;
            let word = self.word.0[id * WIDE..][..WIDE].iter().map(|one| *one as i8 as f32 * self.word.1[*id]);
            all.extend(word.zip(self.place[at * WIDE..].iter().zip(&self.side[side..])).map(|(word, (place, side))| word + place + side));
        }
        self.even.over(&mut all);
        self.layers.iter().for_each(|layer| layer.over(&mut all));
        let mut whole = self.pool.over(&all[..WIDE]);
        whole.iter_mut().for_each(|one| *one = one.tanh());
        self.last.over(&whole)[0]
    }
}

#[derive(Clone, Copy)]
pub enum Before<'b> {
    Nothing,
    Friend(&'b str),
    Zephyr(&'b str),
}

pub fn rate(before: Before, text: &str) -> f64 {
    let model = &*MODEL;
    let (mark, before) = match before {
        Before::Nothing => (false, Vec::new()),
        Before::Friend(line) => (false, model.pieces(line)),
        Before::Zephyr(line) => (true, model.pieces(line)),
    };
    let mut ids = vec![START];
    ids.extend(mark.then_some(MARK));
    ids.extend(&before[before.len().saturating_sub(BEFORE - usize::from(mark))..]);
    ids.push(SPLIT);
    let (split, said) = (ids.len(), model.pieces(text));
    if said.len() <= MOST {
        ids.extend(said);
    } else {
        ids.extend(said[..MOST / 2].iter().chain(&said[said.len() - MOST / 2..]));
    }
    ids.push(SPLIT);
    model.rate(&ids, split) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_gives_the_same_answers_as_the_model_it_was_made_from() {
        let known: Vec<(String, String, f64)> = serde_json::from_str(include_str!("addressee.json")).unwrap();
        for (before, text, wanted) in known {
            let around = match before.strip_prefix("zephyr ") {
                Some(line) => Before::Zephyr(line),
                None if before.is_empty() => Before::Nothing,
                None => Before::Friend(&before),
            };
            let found = rate(around, &text);
            assert!((found - wanted).abs() < 0.02, "{before} | {text}: {found} {wanted}");
        }
    }

    #[test]
    #[ignore = "measures time"]
    fn it_decides_quickly() {
        rate(Before::Nothing, "warm up");
        let began = std::time::Instant::now();
        for _ in 0..50 {
            rate(Before::Friend("so are you coming over on friday or what"), "yeah let me check with my sister first and then i will tell you");
        }
        println!("{:?} each", began.elapsed() / 50);
    }
}
