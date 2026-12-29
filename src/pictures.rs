use std::sync::LazyLock;

use resvg::{tiny_skia, usvg};

use crate::fault::{Fault, Res};
use crate::frame::Frame;
use crate::rx;

pub const SIZE: (u32, u32) = (1000, 700);

static FONTS: LazyLock<usvg::FontdbResolver> = LazyLock::new(|| {
    usvg::FontdbResolver::new(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        fonts
    })
});

pub fn render(svg: &str, size: (u32, u32)) -> Res<Frame> {
    let trouble = || Fault::Wrong("That SVG could not be read. Send complete, simpler SVG".into());
    let mut svg = rx!(r"&(?!#?\w+;)").sub("&amp;", svg);
    if !svg.contains("xmlns=") {
        svg = svg.replacen("<svg", "<svg xmlns='http://www.w3.org/2000/svg'", 1);
    }
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver { resolve_data: Box::new(|_, _, _, _| None), resolve_string: Box::new(|_, _, _| None) },
        font: &*FONTS,
    };
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default(), &resolvers).map_err(|_| trouble())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_fill_the_middle_of_a_white_page() {
        let drawn = render("<svg viewBox='0 0 10 10'><title>a & b</title><rect width='10' height='10' fill='#ff0000'/></svg>", (40, 20)).unwrap();
        assert_eq!((drawn.at(20, 10), drawn.at(2, 10)), ([0, 0, 255], [255, 255, 255]));
        assert!(render("<svg><rect", SIZE).is_err());
    }
}
