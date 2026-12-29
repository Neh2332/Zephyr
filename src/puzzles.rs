use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::f64::consts::PI;

use crate::fault::{Res, wrong};
use crate::frame::{Frame, Mask, middle};
use crate::rx;
use crate::tables::puzzles::{ATOMS, CELL, FLOOR, ROMAN};

pub static KINDS: [(&str, fn(&str) -> Res<String>); 5] = [("count", count), ("sudoku", sudoku), ("words", words), ("slide", slide), ("crosses", crosses)];
const LINES: [[usize; 3]; 8] = [[0, 1, 2], [3, 4, 5], [6, 7, 8], [0, 3, 6], [1, 4, 7], [2, 5, 8], [0, 4, 8], [2, 4, 6]];

pub fn rows_of(text: &str) -> Vec<Vec<String>> {
    let cells = |row: &str| if row.contains(' ') { row.split_whitespace().map(String::from).collect() } else { row.chars().map(String::from).collect() };
    text.split(['/', '\n']).map(str::trim).filter(|row| !row.is_empty()).map(cells).collect()
}

pub fn roman(letters: &str) -> i64 {
    let values: Vec<i64> = letters.chars().map(|letter| ROMAN.iter().find(|(known, _)| known.starts_with(letter)).map_or(0, |(_, value)| *value)).collect();
    values.iter().enumerate().map(|(at, value)| if values.get(at + 1).is_some_and(|later| value < later) { -value } else { *value }).sum()
}

fn atoms(text: &str) -> Vec<(&'static str, i64)> {
    let (mut found, mut rest) = (Vec::new(), text);
    while let Some(first) = rest.chars().next() {
        match ATOMS.iter().filter(|(symbol, _)| rest.starts_with(symbol)).max_by_key(|(symbol, _)| symbol.len()) {
            Some(atom) => {
                found.push(*atom);
                rest = &rest[atom.0.len()..];
            }
            None => rest = &rest[first.len_utf8()..],
        }
    }
    found
}

pub fn count(text: &str) -> Res<String> {
    let many = |test: fn(char) -> bool| text.chars().filter(|letter| test(*letter)).count();
    let mut parts = vec![
        format!("{} characters", text.chars().count()),
        format!("{} words", text.split_whitespace().count()),
        format!("{} capitals", many(char::is_uppercase)),
        format!("{} vowels", many(|letter| "aeiouAEIOU".contains(letter))),
        format!("digits add to {}", text.chars().filter_map(|letter| letter.to_digit(10)).sum::<u32>()),
    ];
    let numerals = rx!("[IVXLCDM]+").all(text);
    if !numerals.is_empty() {
        let shown: Vec<String> = numerals.iter().map(|one| format!("{one}={}", roman(one))).collect();
        parts.push(format!("Roman numerals {} multiply to {}", shown.join(", "), numerals.iter().fold(1i128, |all, one| all.saturating_mul(roman(one) as i128))));
    }
    let atoms = atoms(text);
    if !atoms.is_empty() {
        parts.push(format!("elements {} add to {}", atoms.iter().map(|one| one.0).collect::<Vec<_>>().join(" "), atoms.iter().map(|one| one.1).sum::<i64>()));
    }
    Ok(parts.join(", "))
}

pub fn sudoku(text: &str) -> Res<String> {
    let cells = rows_of(text).concat();
    let mut grid = Vec::new();
    for cell in &cells {
        match cell.as_str() {
            "0" | "." | "_" | "-" => grid.push(0u8),
            _ => match cell.parse::<u8>() {
                Ok(value) if value < 10 => grid.push(value),
                _ => return wrong(format!("{cell} is not a number from 1 to 9")),
            },
        }
    }
    if grid.len() != 81 {
        return wrong(format!("A sudoku has 81 cells, not {}. Write 9 rows with 0 for a blank", grid.len()));
    }
    let sees = |at: usize, other: usize| other != at && (other / 9 == at / 9 || other % 9 == at % 9 || (other / 27, other % 9 / 3) == (at / 27, at % 9 / 3));
    let near: Vec<Vec<usize>> = (0..81).map(|at| (0..81).filter(|other| sees(at, *other)).collect()).collect();
    if (0..81).any(|at| grid[at] != 0 && near[at].iter().any(|other| grid[*other] == grid[at])) {
        return wrong("The same number is twice in a row, column or box, so a cell was misread");
    }
    fn fill(grid: &mut [u8], near: &[Vec<usize>]) -> bool {
        let open = |at: usize| -> Vec<u8> { (1..10).filter(|value| near[at].iter().all(|other| grid[*other] != *value)).collect() };
        let Some((at, values)) = (0..81).filter(|at| grid[*at] == 0).map(|at| (at, open(at))).min_by_key(|one| one.1.len()) else { return true };
        for value in values {
            grid[at] = value;
            if fill(grid, near) {
                return true;
            }
        }
        grid[at] = 0;
        false
    }
    if !fill(&mut grid, &near) {
        return wrong("That sudoku has no answer, so a cell was misread");
    }
    Ok(grid.chunks(9).map(|row| row.iter().map(u8::to_string).collect::<String>()).collect::<Vec<_>>().join(" / "))
}

pub fn words(text: &str) -> Res<String> {
    let (letters, wanted) = text.split_once('|').unwrap_or((text, ""));
    let grid: Vec<Vec<String>> = rows_of(letters).into_iter().map(|row| row.into_iter().map(|cell| cell.to_lowercase()).collect()).collect();
    let cell = |y: i64, x: i64| usize::try_from(y).ok().and_then(|y| grid.get(y)).and_then(|row| usize::try_from(x).ok().and_then(|x| row.get(x)));
    let mut found = Vec::new();
    for word in rx!(r"[^\W\d_]+").all(&wanted.to_lowercase()) {
        let (spelled, last) = (word.chars().map(String::from).collect::<Vec<_>>(), word.chars().count() as i64 - 1);
        let ways = (0..grid.len() as i64).flat_map(|y| (0..grid[y as usize].len() as i64).flat_map(move |x| (-1..2i64).flat_map(move |dy| (-1..2i64).map(move |dx| (y, x, dy, dx)))));
        let at = ways.filter(|way| way.2 != 0 || way.3 != 0).find(|(y, x, dy, dx)| spelled.iter().enumerate().all(|(n, letter)| cell(y + dy * n as i64, x + dx * n as i64) == Some(letter)));
        found.push(match at {
            Some((y, x, dy, dx)) => format!("{word}: row {} column {} to row {} column {}", y + 1, x + 1, y + dy * last + 1, x + dx * last + 1),
            None => format!("{word}: not there"),
        });
    }
    if found.is_empty() { wrong("Write the rows of letters, then |, then the words") } else { Ok(found.join("; ")) }
}

pub fn slide(text: &str) -> Res<String> {
    let rows = rows_of(text);
    let wide = rows.first().map_or(0, Vec::len);
    let start: Option<Vec<u8>> = rows.iter().flatten().map(|cell| if ["0", ".", "_", "-"].contains(&cell.as_str()) { Some(0) } else { cell.parse().ok() }).collect();
    let start = start.unwrap_or_default();
    let mut ordered = start.clone();
    ordered.sort_unstable();
    if wide < 2 || rows.iter().any(|row| row.len() != wide) || ordered.iter().enumerate().any(|(at, value)| at != *value as usize) || start.is_empty() {
        return wrong("Write every row, with each number once and 0 for the gap");
    }
    let goal: Vec<u8> = (1..start.len() as u8).chain([0]).collect();
    let order: Vec<u8> = start.iter().copied().filter(|tile| *tile != 0).collect();
    let swaps: usize = order.iter().enumerate().map(|(at, one)| order[at + 1..].iter().filter(|other| one > other).count()).sum();
    let gap_of = |tiles: &[u8]| tiles.iter().position(|tile| *tile == 0).unwrap_or(0);
    if (swaps + if wide % 2 == 1 { 0 } else { rows.len() - 1 - gap_of(&start) / wide }) % 2 == 1 {
        return wrong("Those tiles can't be put in order, so one was misread");
    }
    let away = |tiles: &[u8]| -> usize {
        let far = |(at, tile): (usize, &u8)| {
            let home = *tile as usize - 1;
            (at / wide).abs_diff(home / wide) + (at % wide).abs_diff(home % wide)
        };
        tiles.iter().enumerate().filter(|(_, tile)| **tile != 0).map(far).sum()
    };
    let weight = if start.len() <= 9 { 1 } else { 3 };
    let mut came: HashMap<Vec<u8>, (Option<Vec<u8>>, u8, usize)> = HashMap::from([(start.clone(), (None, 0, 0))]);
    let mut waiting = BinaryHeap::from([Reverse((away(&start), start))]);
    while let Some(Reverse((_, tiles))) = waiting.pop() {
        if tiles == goal {
            break;
        }
        if came.len() > 600_000 {
            return wrong("That one takes too long to work out");
        }
        let (gap, steps) = (gap_of(&tiles), came[&tiles].2 + 1);
        let near = [gap.checked_sub(wide), Some(gap + wide), gap.checked_sub(1).filter(|_| gap % wide > 0), (gap % wide < wide - 1).then_some(gap + 1)];
        for at in near.into_iter().flatten().filter(|at| *at < tiles.len()) {
            let mut new = tiles.clone();
            new.swap(gap, at);
            if came.get(&new).is_none_or(|known| steps < known.2) {
                came.insert(new.clone(), (Some(tiles.clone()), tiles[at], steps));
                waiting.push(Reverse((steps + weight * away(&new), new)));
            }
        }
    }
    let (mut moves, mut tiles) = (Vec::new(), &goal);
    while let Some((Some(before), tile, _)) = came.get(tiles) {
        moves.push(tile.to_string());
        tiles = before;
    }
    moves.reverse();
    Ok(if moves.is_empty() { "It is already in order".into() } else { format!("Click tiles in this order: {}", moves.join(" ")) })
}

pub fn crosses(text: &str) -> Res<String> {
    let (board, me) = text.split_once('|').unwrap_or((text, ""));
    let me = match me.trim().to_lowercase().as_str() {
        "" | "x" => 'x',
        "o" => 'o',
        _ => '?',
    };
    let mut cells: Vec<char> = rows_of(board).concat().iter().map(|cell| match cell.to_lowercase().as_str() {
        "x" => 'x',
        "o" => 'o',
        one if "._-0123456789".contains(one) => ' ',
        _ => '?',
    }).collect();
    if cells.len() != 9 || me == '?' || cells.contains(&'?') {
        return wrong("Write 3 rows with . for an empty cell, then | and x or o for your side");
    }
    fn worth(cells: &mut [char], turn: char, me: char, depth: i32) -> (i32, Option<usize>) {
        if LINES.iter().any(|line| cells[line[0]] != ' ' && line.iter().all(|at| cells[*at] == cells[line[0]])) {
            return (if turn == me { depth - 10 } else { 10 - depth }, None);
        }
        let mut best: Option<(i32, usize)> = None;
        for at in 0..9 {
            if cells[at] == ' ' {
                cells[at] = turn;
                let score = worth(cells, if turn == 'x' { 'o' } else { 'x' }, me, depth + 1).0;
                cells[at] = ' ';
                if best.is_none_or(|held| if turn == me { score > held.0 } else { score < held.0 }) {
                    best = Some((score, at));
                }
            }
        }
        best.map_or((0, None), |(score, at)| (score, Some(at)))
    }
    Ok(match worth(&mut cells, me, me, 0).1 {
        Some(best) => format!("Play row {} column {}", best / 3 + 1, best % 3 + 1),
        None => "The game is over".into(),
    })
}

pub type Stroke = (&'static str, Vec<String>, Option<(f64, f64)>);

pub fn shapes(text: &str) -> Res<Vec<Stroke>> {
    let mut strokes = Vec::new();
    for part in text.split(';').map(str::trim).filter(|part| !part.is_empty()) {
        let low = rx!(r"\s*,\s*").sub(",", &part.to_lowercase());
        let mut held = low.split_whitespace();
        let (kind, rest) = (held.next().unwrap_or(""), held.map(String::from).collect::<Vec<_>>());
        let sizes: Option<Vec<f64>> = rest.iter().skip(1).map(|one| Some(one).filter(|one| rx!(r"(?=.*\d)\d*\.?\d*").is(one)).and_then(|one| one.parse().ok())).collect();
        strokes.push(match (kind, sizes.as_deref()) {
            ("circle", Some([size])) => ("circle", vec![rest[0].clone()], Some((*size, *size))),
            ("oval", Some([wide, tall])) => ("oval", vec![rest[0].clone()], Some((*wide, *tall))),
            ("line", _) if rest.len() > 1 => ("line", rest, None),
            _ => return wrong("Write it like: trace circle X,Y RADIUS; oval X,Y WIDE TALL; line X,Y X,Y X,Y"),
        });
    }
    if strokes.is_empty() || strokes.len() > 200 { wrong("Give between 1 and 200 shapes") } else { Ok(strokes) }
}

pub type Dot = (f64, f64);

pub fn around(middle: Dot, wide: f64, tall: f64) -> Vec<Dot> {
    let many = ((PI * (wide + tall) / 5.0) as usize).max(24);
    let turn = |at: usize| 2.0 * PI * at as f64 / many as f64;
    (0..many + 2).map(|at| (middle.0 + wide * turn(at).sin(), middle.1 - tall * turn(at).cos())).collect()
}

pub fn along(points: &[Dot], step: f64) -> Vec<Dot> {
    let mut path = vec![points[0]];
    for pair in points.windows(2) {
        let (one, other) = (pair[0], pair[1]);
        let parts = ((other.0 - one.0).hypot(other.1 - one.1) / step).round_ties_even().max(1.0);
        path.extend((1..=parts as usize).map(|at| at as f64).map(|at| (one.0 + (other.0 - one.0) * at / parts, one.1 + (other.1 - one.1) * at / parts)));
    }
    path
}

pub fn way(frame: &Frame, start: (i32, i32), end: (i32, i32)) -> Res<Vec<(i32, i32)>> {
    let small = frame.every(CELL as usize);
    let spot = |one: (i32, i32)| (one.0 as i64 / CELL, one.1 as i64 / CELL);
    let (first, last) = (spot(start), spot(end));
    let (wide, tall) = (small.wide as i64, small.tall as i64);
    if [first, last].iter().any(|one| one.0 < 0 || one.1 < 0 || one.0 >= wide || one.1 >= tall) {
        return wrong("One of those points is off the picture");
    }
    let close: Vec<[u8; 3]> = [first, last].iter().flat_map(|(x, y)| small.crop((*x as i32 - 14, *y as i32 - 14, *x as i32 + 15, *y as i32 + 15)).pixels().collect::<Vec<_>>()).collect();
    let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
    for one in &close {
        *counts.entry(one.map(|side| side >> 4)).or_default() += 1;
    }
    let common = counts.into_iter().max_by_key(|(color, many)| (*many, Reverse(*color))).map(|one| one.0).unwrap_or_default();
    let floor = middle(close.iter().filter(|one| one.map(|side| side >> 4) == common).map(|one| one.map(f64::from)));
    let colors = [floor, small.at(first.0 as usize, first.1 as usize).map(f64::from), small.at(last.0 as usize, last.1 as usize).map(f64::from)];
    let free = Mask::of(&small, |one| colors.iter().any(|color| crate::frame::far(one.map(f64::from), *color) < FLOOR as f64));
    let mut layers = vec![free.clone()];
    for _ in 0..5 {
        let before = &layers[layers.len() - 1];
        let on = (0..tall).flat_map(|y| (0..wide).map(move |x| (x, y))).map(|(x, y)| before.at(x, y) && before.at(x, y - 1) && before.at(x, y + 1) && before.at(x - 1, y) && before.at(x + 1, y)).collect();
        layers.push(Mask { wide: small.wide, tall: small.tall, on });
    }
    let by_end = |x: i64, y: i64| [first, last].iter().any(|one| (one.0 - x).abs() <= 5 && (one.1 - y).abs() <= 5);
    for layer in layers.iter().rev() {
        let (mut came, mut seen, mut edge) = (HashMap::new(), HashSet::from([first]), VecDeque::from([first]));
        while let Some((x, y)) = edge.pop_front() {
            if (x, y) == last {
                break;
            }
            for next in [(x, y - 1), (x, y + 1), (x - 1, y), (x + 1, y)] {
                if (layer.at(next.0, next.1) || free.at(next.0, next.1) && by_end(next.0, next.1)) && seen.insert(next) {
                    came.insert(next, (x, y));
                    edge.push_back(next);
                }
            }
        }
        if seen.contains(&last) {
            let mut path = vec![last];
            while let Some(before) = came.get(&path[path.len() - 1]) {
                path.push(*before);
            }
            return Ok(path.into_iter().rev().map(|(x, y)| ((x * CELL + 1) as i32, (y * CELL + 1) as i32)).collect());
        }
    }
    wrong("I can't find a way through between those two points")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_maze_is_crossed_without_touching_walls() {
        let mut frame = Frame::filled(300, 200, [255; 3]);
        frame.paint((140, 0, 160, 150), [0; 3]);
        let path = way(&frame, (30, 30), (270, 30)).unwrap();
        assert!(path.iter().any(|(_, y)| *y > 150));
        assert!(path.iter().all(|(x, y)| frame.at(*x as usize, *y as usize) == [255; 3]));
        frame.paint((140, 0, 160, 200), [0; 3]);
        assert!(way(&frame, (30, 30), (270, 30)).is_err());
    }
}
