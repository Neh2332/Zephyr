use crate::monitors::Rect;

#[derive(Clone, Default, PartialEq)]
pub struct Frame {
    pub wide: usize,
    pub tall: usize,
    pub bgra: Vec<u8>,
}

impl Frame {
    pub fn new(wide: usize, tall: usize, bgra: Vec<u8>) -> Self {
        assert_eq!(bgra.len(), wide * tall * 4);
        Self { wide, tall, bgra }
    }

    pub fn filled(wide: usize, tall: usize, color: [u8; 3]) -> Self {
        Self::new(wide, tall, [color[0], color[1], color[2], 255].repeat(wide * tall))
    }

    pub fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let from = (y * self.wide + x) * 4;
        [self.bgra[from], self.bgra[from + 1], self.bgra[from + 2]]
    }

    pub fn paint(&mut self, area: Rect, color: [u8; 3]) {
        for y in area.1.max(0) as usize..(area.3.max(0) as usize).min(self.tall) {
            for x in area.0.max(0) as usize..(area.2.max(0) as usize).min(self.wide) {
                let from = (y * self.wide + x) * 4;
                self.bgra[from..from + 3].copy_from_slice(&color);
            }
        }
    }

    pub fn crop(&self, area: Rect) -> Frame {
        let (left, top) = (area.0.clamp(0, self.wide as i32) as usize, area.1.clamp(0, self.tall as i32) as usize);
        let (right, bottom) = (area.2.clamp(left as i32, self.wide as i32) as usize, area.3.clamp(top as i32, self.tall as i32) as usize);
        let rows = (top..bottom).flat_map(|y| &self.bgra[(y * self.wide + left) * 4..(y * self.wide + right) * 4]).copied().collect();
        Frame::new(right - left, bottom - top, rows)
    }

    pub fn within(self, seen: Rect, area: Rect) -> Frame {
        if seen == area {
            return self;
        }
        Frame::filled((area.2 - area.0) as usize, (area.3 - area.1) as usize, [0, 0, 0]).over(&self, (seen.0 - area.0, seen.1 - area.1))
    }

    pub fn over(mut self, part: &Frame, at: (i32, i32)) -> Frame {
        for (row, line) in part.bgra.chunks_exact(part.wide * 4).enumerate() {
            let from = ((at.1 as usize + row) * self.wide + at.0 as usize) * 4;
            self.bgra[from..from + line.len()].copy_from_slice(line);
        }
        self
    }

    pub fn every(&self, step: usize) -> Frame {
        let (wide, tall) = (self.wide.div_ceil(step), self.tall.div_ceil(step));
        let mut bgra = Vec::with_capacity(wide * tall * 4);
        for y in (0..self.tall).step_by(step) {
            for x in (0..self.wide).step_by(step) {
                let from = (y * self.wide + x) * 4;
                bgra.extend_from_slice(&self.bgra[from..from + 4]);
            }
        }
        Frame::new(wide, tall, bgra)
    }

    pub fn shrink(&self, wide: usize, tall: usize) -> Frame {
        let span = |at: usize, many: usize, long: usize| {
            let from = at * long / many;
            from..((at + 1) * long).div_ceil(many).clamp(from + 1, long.max(from + 1))
        };
        let mut bgra = Vec::with_capacity(wide * tall * 4);
        for y in 0..tall {
            for x in 0..wide {
                let (mut sum, mut many) = ([0u32; 3], 0);
                for row in span(y, tall, self.tall) {
                    for column in span(x, wide, self.wide) {
                        let one = self.at(column, row);
                        (0..3).for_each(|side| sum[side] += one[side] as u32);
                        many += 1;
                    }
                }
                bgra.extend(sum.map(|side| ((side + many / 2) / many) as u8));
                bgra.push(255);
            }
        }
        Frame::new(wide, tall, bgra)
    }

    pub fn pixels(&self) -> impl Iterator<Item = [u8; 3]> + '_ {
        self.bgra.as_chunks::<4>().0.iter().map(|one| [one[0], one[1], one[2]])
    }

    pub fn median(&self) -> [f64; 3] {
        middle(self.pixels().map(|one| one.map(f64::from)))
    }

    pub fn alike(&self, other: &Frame, most: u8) -> bool {
        self.wide == other.wide && self.tall == other.tall && self.pixels().zip(other.pixels()).all(|(one, two)| apart(one, two) <= most)
    }
}

pub fn apart(one: [u8; 3], other: [u8; 3]) -> u8 {
    one[0].abs_diff(other[0]).max(one[1].abs_diff(other[1])).max(one[2].abs_diff(other[2]))
}

pub fn far(one: [f64; 3], other: [f64; 3]) -> f64 {
    (0..3).map(|side| (one[side] - other[side]).abs()).fold(0.0, f64::max)
}

pub fn median(mut values: Vec<f64>) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    let half = values.len() / 2;
    if values.len() % 2 == 1 { values[half] } else { (values[half - 1] + values[half]) / 2.0 }
}

pub fn middle(colors: impl Iterator<Item = [f64; 3]>) -> [f64; 3] {
    let held: Vec<[f64; 3]> = colors.collect();
    [0, 1, 2].map(|side| median(held.iter().map(|one| one[side]).collect()))
}

#[derive(Clone, PartialEq)]
pub struct Mask {
    pub wide: usize,
    pub tall: usize,
    pub on: Vec<bool>,
}

impl Mask {
    pub fn of(frame: &Frame, test: impl Fn([u8; 3]) -> bool) -> Self {
        Self { wide: frame.wide, tall: frame.tall, on: frame.pixels().map(test).collect() }
    }

    pub fn at(&self, x: i64, y: i64) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.wide && (y as usize) < self.tall && self.on[y as usize * self.wide + x as usize]
    }

    pub fn count(&self) -> usize {
        self.on.iter().filter(|one| **one).count()
    }

    pub fn share(&self) -> f64 {
        if self.on.is_empty() { 0.0 } else { self.count() as f64 / self.on.len() as f64 }
    }

    pub fn join(&self, other: &Mask, with: impl Fn(bool, bool) -> bool) -> Mask {
        Mask { wide: self.wide, tall: self.tall, on: self.on.iter().zip(&other.on).map(|(one, two)| with(*one, *two)).collect() }
    }
}
