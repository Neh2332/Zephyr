use std::collections::HashMap;

use egui::epaint::textures::TexturesDelta;
use egui::epaint::{ClippedPrimitive, ImageData, Mesh, Primitive, Vertex};
use egui::{Color32, Rect, TextureId};
use tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

pub type Brush = dyn Fn(&mut PixmapMut, Transform) + Send + Sync;

pub struct Art(pub Box<Brush>);

#[derive(Default)]
struct Texture {
    wide: usize,
    tall: usize,
    pixels: Vec<Color32>,
}

impl Texture {
    fn at(&self, x: i32, y: i32) -> [u8; 4] {
        let (x, y) = (x.clamp(0, self.wide as i32 - 1) as usize, y.clamp(0, self.tall as i32 - 1) as usize);
        self.pixels[y * self.wide + x].to_array()
    }

    fn between(&self, x: f32, y: f32) -> [u8; 4] {
        let (left, top) = (x.floor(), y.floor());
        let (across, down) = (x - left, y - top);
        let (left, top) = (left as i32, top as i32);
        if across < 0.01 && down < 0.01 {
            return self.at(left, top);
        }
        let corners = [self.at(left, top), self.at(left + 1, top), self.at(left, top + 1), self.at(left + 1, top + 1)];
        std::array::from_fn(|side| {
            let [a, b, c, d] = corners.map(|one| one[side] as f32);
            let upper = a + (b - a) * across;
            (upper + (c + (d - c) * across - upper) * down + 0.5) as u8
        })
    }
}

#[derive(Default)]
pub struct Raster {
    textures: HashMap<TextureId, Texture>,
}

#[derive(Clone, Copy)]
struct Clip {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Clip {
    fn of(rect: Rect, scale: f32, wide: i32, tall: i32) -> Self {
        let side = |value: f32, most: i32| ((value * scale).round() as i32).clamp(0, most);
        Self { left: side(rect.min.x, wide), top: side(rect.min.y, tall), right: side(rect.max.x, wide), bottom: side(rect.max.y, tall) }
    }

    fn empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }
}

fn part(value: u8, of: u8) -> u8 {
    let whole = value as u32 * of as u32 + 128;
    ((whole + (whole >> 8)) >> 8) as u8
}

fn blend(under: &mut [u8], over: [u8; 4]) {
    if over[3] == 255 {
        under.copy_from_slice(&over);
    } else if over[3] > 0 {
        let left = 255 - over[3];
        for (under, over) in under.iter_mut().zip(over) {
            *under = over.saturating_add(part(*under, left));
        }
    }
}

fn tint(one: [u8; 4], by: [u8; 4]) -> [u8; 4] {
    std::array::from_fn(|side| part(one[side], by[side]))
}

impl Raster {
    pub fn take(&mut self, delta: &TexturesDelta) {
        for (id, changes) in &delta.set {
            for change in changes {
                let ImageData::Color(image) = &change.image;
                let [wide, tall] = image.resolution();
                let held = self.textures.entry(*id).or_default();
                match change.pos {
                    None => *held = Texture { wide, tall, pixels: image.pixels().to_vec() },
                    Some([left, top]) => {
                        for line in 0..tall {
                            let start = (top + line) * held.wide + left;
                            held.pixels[start..start + wide].copy_from_slice(&image.pixels()[line * wide..(line + 1) * wide]);
                        }
                    }
                }
            }
        }
    }

    pub fn forget(&mut self, delta: &TexturesDelta) {
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    pub fn paint(&self, canvas: &mut Pixmap, parts: &[ClippedPrimitive], scale: f32) {
        let (wide, tall) = (canvas.width() as i32, canvas.height() as i32);
        for one in parts {
            let clip = Clip::of(one.clip_rect, scale, wide, tall);
            if clip.empty() {
                continue;
            }
            match &one.primitive {
                Primitive::Mesh(mesh) => self.mesh(canvas, mesh, clip, scale),
                Primitive::Callback(call) => {
                    if let Some(art) = call.callback.downcast_ref::<Art>() {
                        paint_art(canvas, art, Clip::of(call.rect, scale, wide, tall), clip, scale);
                    }
                }
                Primitive::Clear(rect) => {
                    let area = Clip::of(rect.intersect(one.clip_rect), scale, wide, tall);
                    for line in area.top..area.bottom {
                        let start = (line * wide) as usize * 4;
                        canvas.data_mut()[start + area.left as usize * 4..start + area.right.max(area.left) as usize * 4].fill(0);
                    }
                }
            }
        }
    }

    fn mesh(&self, canvas: &mut Pixmap, mesh: &Mesh, clip: Clip, scale: f32) {
        let Some(texture) = self.textures.get(&mesh.texture_id) else { return };
        let wide = canvas.width() as usize;
        let data = canvas.data_mut();
        let mut place = 0;
        while place + 2 < mesh.indices.len() {
            let corner = |at: usize| &mesh.vertices[mesh.indices[at] as usize];
            if place + 5 < mesh.indices.len() && let Some((least, most)) = quad(std::array::from_fn(|at| corner(place + at))) {
                paint_quad(data, wide, texture, least, most, clip, scale);
                place += 6;
                continue;
            }
            paint_triangle(data, wide, texture, [corner(place), corner(place + 1), corner(place + 2)], clip, scale);
            place += 3;
        }
    }
}

fn paint_art(canvas: &mut Pixmap, art: &Art, area: Clip, clip: Clip, scale: f32) {
    let whole = area.left >= clip.left && area.top >= clip.top && area.right <= clip.right && area.bottom <= clip.bottom;
    if whole {
        art.0(&mut canvas.as_mut(), Transform::from_scale(scale, scale));
        return;
    }
    let cut = Clip { left: area.left.max(clip.left), top: area.top.max(clip.top), right: area.right.min(clip.right), bottom: area.bottom.min(clip.bottom) };
    if cut.empty() {
        return;
    }
    let Some(mut apart) = Pixmap::new((cut.right - cut.left) as u32, (cut.bottom - cut.top) as u32) else { return };
    art.0(&mut apart.as_mut(), Transform::from_scale(scale, scale).post_translate(-cut.left as f32, -cut.top as f32));
    canvas.draw_pixmap(cut.left, cut.top, apart.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
}

fn quad(six: [&Vertex; 6]) -> Option<(&Vertex, &Vertex)> {
    let color = six[0].color;
    let (mut least, mut most) = (six[0], six[0]);
    for one in six {
        if one.color != color {
            return None;
        }
        if one.pos.x <= least.pos.x && one.pos.y <= least.pos.y {
            least = one;
        }
        if one.pos.x >= most.pos.x && one.pos.y >= most.pos.y {
            most = one;
        }
    }
    if least.uv == most.uv || least.pos.x == most.pos.x || least.pos.y == most.pos.y {
        return None;
    }
    let mut seen = 0u8;
    for one in six {
        let across = if one.pos.x == least.pos.x && one.uv.x == least.uv.x { 0 } else if one.pos.x == most.pos.x && one.uv.x == most.uv.x { 1 } else { return None };
        let down = if one.pos.y == least.pos.y && one.uv.y == least.uv.y { 0 } else if one.pos.y == most.pos.y && one.uv.y == most.uv.y { 2 } else { return None };
        seen |= 1 << (across + down);
    }
    (seen == 15).then_some((least, most))
}

fn paint_quad(data: &mut [u8], wide: usize, texture: &Texture, least: &Vertex, most: &Vertex, clip: Clip, scale: f32) {
    let (left, top, right, bottom) = (least.pos.x * scale, least.pos.y * scale, most.pos.x * scale, most.pos.y * scale);
    let edge = |value: f32| (value - 0.5).ceil() as i32;
    let color = least.color.to_array();
    let (u, v) = (least.uv.x * texture.wide as f32, least.uv.y * texture.tall as f32);
    let (each_x, each_y) = ((most.uv.x - least.uv.x) * texture.wide as f32 / (right - left), (most.uv.y - least.uv.y) * texture.tall as f32 / (bottom - top));
    for y in edge(top).max(clip.top)..edge(bottom).min(clip.bottom) {
        let down = v + (y as f32 + 0.5 - top) * each_y - 0.5;
        for x in edge(left).max(clip.left)..edge(right).min(clip.right) {
            let seen = texture.between(u + (x as f32 + 0.5 - left) * each_x - 0.5, down);
            if seen[3] > 0 {
                let at = (y as usize * wide + x as usize) * 4;
                blend(&mut data[at..at + 4], tint(seen, color));
            }
        }
    }
}

fn paint_triangle(data: &mut [u8], wide: usize, texture: &Texture, mut corners: [&Vertex; 3], clip: Clip, scale: f32) {
    let spot = |one: &Vertex| (one.pos.x * scale, one.pos.y * scale);
    let twice = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let mut area = twice(spot(corners[0]), spot(corners[1]), spot(corners[2]));
    if area == 0.0 || !area.is_finite() {
        return;
    }
    if area < 0.0 {
        corners.swap(1, 2);
        area = -area;
    }
    let spots = corners.map(spot);
    let low = |at: fn(&(f32, f32)) -> f32| spots.iter().map(at).fold(f32::INFINITY, f32::min);
    let high = |at: fn(&(f32, f32)) -> f32| spots.iter().map(at).fold(f32::NEG_INFINITY, f32::max);
    let (top, bottom) = (((low(|one| one.1) - 0.5).ceil() as i32).max(clip.top), ((high(|one| one.1) - 0.5).ceil() as i32).min(clip.bottom));
    let (left, right) = (((low(|one| one.0) - 0.5).ceil() as i32).max(clip.left), ((high(|one| one.0) - 0.5).ceil() as i32).min(clip.right));
    if top >= bottom || left >= right {
        return;
    }
    let edges: [(f32, f32, f32, bool); 3] = std::array::from_fn(|at| {
        let (from, to) = (spots[(at + 1) % 3], spots[(at + 2) % 3]);
        let (across, down) = (-(to.1 - from.1), to.0 - from.0);
        let kept = across > 0.0 || across == 0.0 && down > 0.0;
        (across, down, -(across * from.0 + down * from.1), kept)
    });
    let same = corners[0].color == corners[1].color && corners[0].color == corners[2].color;
    let white = texture.at((corners[0].uv.x * texture.wide as f32) as i32, (corners[0].uv.y * texture.tall as f32) as i32);
    let plain = corners[0].uv == corners[1].uv && corners[0].uv == corners[2].uv;
    let solid = tint(white, corners[0].color.to_array());
    let colors = corners.map(|one| one.color.to_array().map(f32::from));
    for y in top..bottom {
        let middle = y as f32 + 0.5;
        let inside = |x: i32| edges.iter().all(|(across, down, rest, kept)| {
            let value = across * (x as f32 + 0.5) + down * middle + rest;
            value > 0.0 || *kept && value == 0.0
        });
        let (mut start, mut end) = (left, right);
        for (across, down, rest, _) in &edges {
            let cross = -(down * middle + rest) / across - 0.5;
            if *across > 0.0 {
                start = start.max((cross.floor() as i32).max(left));
            } else if *across < 0.0 {
                end = end.min((cross.ceil() as i32).saturating_add(1).min(right));
            }
        }
        while start < end && !inside(start) {
            start += 1;
        }
        while start < end && !inside(end - 1) {
            end -= 1;
        }
        let row = &mut data[(y as usize * wide + start.max(0) as usize) * 4..(y as usize * wide + end.max(start) as usize) * 4];
        if same && plain {
            row.as_chunks_mut::<4>().0.iter_mut().for_each(|under| blend(under, solid));
            continue;
        }
        for (step, under) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = (start + step as i32) as f32 + 0.5;
            let share: [f32; 3] = std::array::from_fn(|at| ((edges[at].0 * x + edges[at].1 * middle + edges[at].2) / area).clamp(0.0, 1.0));
            let color = std::array::from_fn(|side| (colors[0][side] * share[0] + colors[1][side] * share[1] + colors[2][side] * share[2] + 0.5) as u8);
            let seen = if plain {
                white
            } else {
                let at = |pick: fn(&Vertex) -> f32| (0..3).map(|one| pick(corners[one]) * share[one]).sum::<f32>();
                texture.between(at(|one| one.uv.x) * texture.wide as f32 - 0.5, at(|one| one.uv.y) * texture.tall as f32 - 0.5)
            };
            blend(under, tint(seen, color));
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, pos2, vec2};

    use super::*;

    fn white() -> Raster {
        let mut raster = Raster::default();
        raster.textures.insert(TextureId::default(), Texture { wide: 1, tall: 1, pixels: vec![Color32::WHITE] });
        raster
    }

    fn shown(mesh: Mesh, clip: Rect) -> Pixmap {
        let mut canvas = Pixmap::new(20, 20).unwrap();
        white().paint(&mut canvas, &[ClippedPrimitive { clip_rect: clip, primitive: Primitive::Mesh(mesh) }], 1.0);
        canvas
    }

    #[test]
    fn neighbouring_triangles_share_no_pixels_and_leave_no_gaps() {
        let see_through = Color32::from_rgba_premultiplied(0, 0, 100, 100);
        for middle in [pos2(10.0, 10.0), pos2(7.3, 12.9), pos2(3.5, 3.5)] {
            let mut mesh = Mesh::default();
            let around = [pos2(2.0, 2.0), pos2(18.0, 2.0), pos2(18.0, 18.0), pos2(2.0, 18.0)];
            for spot in std::iter::once(middle).chain(around) {
                mesh.colored_vertex(spot, see_through);
            }
            for at in 0..4u32 {
                mesh.add_triangle(0, 1 + at, 1 + (at + 1) % 4);
            }
            let canvas = shown(mesh, Rect::from_min_size(Pos2::ZERO, vec2(20.0, 20.0)));
            for y in 0..20 {
                for x in 0..20 {
                    let wanted = if (2..18).contains(&x) && (2..18).contains(&y) { 100 } else { 0 };
                    assert_eq!(canvas.pixel(x, y).unwrap().alpha(), wanted, "{middle:?} {x} {y}");
                }
            }
        }
    }

    #[test]
    fn clipping_keeps_paint_inside() {
        let mut mesh = Mesh::default();
        mesh.add_colored_rect(Rect::from_min_max(pos2(0.0, 0.0), pos2(20.0, 20.0)), Color32::RED);
        let canvas = shown(mesh, Rect::from_min_max(pos2(5.0, 6.0), pos2(8.0, 9.0)));
        assert_eq!(canvas.pixels().iter().filter(|one| one.alpha() > 0).count(), 9);
        assert_eq!(canvas.pixel(5, 6).unwrap().red(), 255);
    }

    #[test]
    fn a_picture_is_copied_exactly_at_its_own_size() {
        let mut raster = Raster::default();
        let pixels: Vec<Color32> = (0..16).map(|at| Color32::from_rgb(at * 10, 0, 255 - at)).collect();
        raster.textures.insert(TextureId::default(), Texture { wide: 4, tall: 4, pixels: pixels.clone() });
        let mut mesh = Mesh::default();
        mesh.add_rect_with_uv(Rect::from_min_size(pos2(3.0, 5.0), vec2(4.0, 4.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let mut canvas = Pixmap::new(12, 12).unwrap();
        raster.paint(&mut canvas, &[ClippedPrimitive { clip_rect: Rect::EVERYTHING, primitive: Primitive::Mesh(mesh) }], 1.0);
        for (at, wanted) in pixels.iter().enumerate() {
            let seen = canvas.pixel(3 + at as u32 % 4, 5 + at as u32 / 4).unwrap();
            assert_eq!([seen.red(), seen.green(), seen.blue()], [wanted.r(), wanted.g(), wanted.b()]);
        }
    }
}
