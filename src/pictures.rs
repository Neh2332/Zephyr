use std::sync::LazyLock;

use resvg::{tiny_skia, usvg};

use crate::fault::{Fault, Res, wrong};
use crate::frame::Frame;
use crate::monitors::Rect;
use crate::rx;

pub const SIZE: (u32, u32) = (1000, 700);
const CURVE: usize = 12;
const LONGEST: f64 = 60_000.0;

static FONTS: LazyLock<usvg::FontdbResolver> = LazyLock::new(|| {
    usvg::FontdbResolver::new(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        fonts
    })
});

fn trouble() -> Fault {
    Fault::Wrong("That SVG could not be read. Send complete, simpler SVG".into())
}

fn read(svg: &str) -> Res<usvg::Tree> {
    let mut svg = rx!(r"&(?!#?\w+;)").sub("&amp;", svg);
    if !svg.contains("xmlns=") {
        svg = svg.replacen("<svg", "<svg xmlns='http://www.w3.org/2000/svg'", 1);
    }
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver { resolve_data: Box::new(|_, _, _, _| None), resolve_string: Box::new(|_, _, _| None) },
        font: &*FONTS,
    };
    usvg::Tree::from_str(&svg, &usvg::Options::default(), &resolvers).map_err(|_| trouble())
}

pub fn render(svg: &str, size: (u32, u32)) -> Res<Frame> {
    let tree = read(svg)?;
    let (wide, tall) = size;
    let mut canvas = tiny_skia::Pixmap::new(wide, tall).ok_or_else(trouble)?;
    canvas.fill(tiny_skia::Color::WHITE);
    let own = tree.size();
    let scale = (wide as f32 / own.width()).min(tall as f32 / own.height());
    let place = tiny_skia::Transform::from_scale(scale, scale).post_translate((wide as f32 - own.width() * scale) / 2.0, (tall as f32 - own.height() * scale) / 2.0);
    resvg::render(&tree, place, &mut canvas.as_mut());
    let bgra = canvas.data().as_chunks::<4>().0.iter().flat_map(|one| [one[2], one[1], one[0], 255]).collect();
    Ok(Frame::new(wide as usize, tall as usize, bgra))
}

pub fn stamp(text: &str) -> Res<Frame> {
    render(&format!("<svg viewBox='0 0 62 22'><rect width='62' height='22'/><text x='5' y='17' font-size='16' font-family='sans-serif' fill='#ffffff'>{text}</text></svg>"), (62, 22))
}

pub type Lines = Vec<Vec<(f64, f64)>>;

fn outlines(group: &usvg::Group, whole: tiny_skia::Size, into: &mut Lines) {
    for node in group.children() {
        match node {
            usvg::Node::Group(inner) => outlines(inner, whole, into),
            usvg::Node::Text(text) => outlines(text.flattened(), whole, into),
            usvg::Node::Path(path) if path.is_visible() => {
                let edge = path.abs_bounding_box();
                let paper = path.stroke().is_none() && edge.is_some_and(|edge| edge.width() >= whole.width() * 0.98 && edge.height() >= whole.height() * 0.98);
                if let Some(shape) = path.data().clone().transform(path.abs_transform()).filter(|_| !paper) {
                    flat(&shape, into);
                }
            }
            _ => {}
        }
    }
}

fn flat(shape: &tiny_skia::Path, into: &mut Lines) {
    use tiny_skia::PathSegment::{Close, CubicTo, LineTo, MoveTo, QuadTo};
    let mut line: Vec<(f64, f64)> = Vec::new();
    let point = |one: tiny_skia::Point| (one.x as f64, one.y as f64);
    let mix = |a: (f64, f64), b: (f64, f64), part: f64| (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part);
    for piece in shape.segments() {
        let last = line.last().copied().unwrap_or_default();
        match piece {
            MoveTo(to) => {
                into.push(std::mem::replace(&mut line, vec![point(to)]));
            }
            LineTo(to) => line.push(point(to)),
            QuadTo(a, to) => line.extend((1..=CURVE).map(|at| at as f64 / CURVE as f64).map(|part| mix(mix(last, point(a), part), mix(point(a), point(to), part), part))),
            CubicTo(a, b, to) => line.extend((1..=CURVE).map(|at| at as f64 / CURVE as f64).map(|part| {
                let (one, two, three) = (mix(last, point(a), part), mix(point(a), point(b), part), mix(point(b), point(to), part));
                mix(mix(one, two, part), mix(two, three, part), part)
            })),
            Close => {
                let first = line.first().copied();
                line.extend(first);
                into.push(std::mem::take(&mut line));
                line.extend(first);
            }
        }
    }
    into.push(line);
}

pub fn lines(svg: &str, within: Rect) -> Res<Lines> {
    let tree = read(svg)?;
    let (own, mut found) = (tree.size(), Lines::new());
    outlines(tree.root(), own, &mut found);
    found.retain(|line| line.len() > 1);
    let (wide, tall) = ((within.2 - within.0) as f64, (within.3 - within.1) as f64);
    let scale = (wide / own.width() as f64).min(tall / own.height() as f64);
    let (left, top) = (within.0 as f64 + (wide - own.width() as f64 * scale) / 2.0, within.1 as f64 + (tall - own.height() as f64 * scale) / 2.0);
    for spot in found.iter_mut().flatten() {
        *spot = ((left + spot.0 * scale).clamp(within.0 as f64, within.2 as f64), (top + spot.1 * scale).clamp(within.1 as f64, within.3 as f64));
    }
    let long: f64 = found.iter().flat_map(|line| line.windows(2)).map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1)).sum();
    match found.len() {
        0 => wrong("That SVG has no lines to draw. Use path, line, circle, rect or text"),
        _ if found.len() > 400 || long > LONGEST => wrong("That is too much to draw by hand. Send simpler SVG"),
        _ => Ok(found),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_become_lines_inside_their_box() {
        let svg = "<svg viewBox='0 0 100 100'><rect width='100' height='100' fill='white'/><circle cx='50' cy='50' r='50' fill='none' stroke='black'/><path d='M0 0 L100 100' stroke='black'/></svg>";
        let found = lines(svg, (100, 200, 500, 400)).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[1], vec![(200.0, 200.0), (400.0, 400.0)]);
        assert!(found[0].iter().all(|spot| ((spot.0 - 300.0).hypot(spot.1 - 300.0) - 100.0).abs() < 1.0));
        assert!(lines("<svg viewBox='0 0 9 9'></svg>", (0, 0, 50, 50)).is_err());
    }

    #[test]
    fn drawings_fill_the_middle_of_a_white_page() {
        let drawn = render("<svg viewBox='0 0 10 10'><title>a & b</title><rect width='10' height='10' fill='#ff0000'/></svg>", (40, 20)).unwrap();
        assert_eq!((drawn.at(20, 10), drawn.at(2, 10)), ([0, 0, 255], [255, 255, 255]));
        assert!(render("<svg><rect", SIZE).is_err());
    }
}
