use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, GenericImageView, GrayImage, ImageDecoder, ImageFormat, ImageReader, Luma, RgbImage, RgbaImage};

use crate::fault::{Fault, Res, wrong};
use crate::files::PICTURE_KINDS;
use crate::frame::{Frame, apart, median};
use crate::papers;
use crate::rx;
use crate::safe::{ending, name_of};

const SHAPES: [(&str, (u32, u32)); 5] = [("square", (1, 1)), ("vertical", (9, 16)), ("portrait", (4, 5)), ("wide", (16, 9)), ("landscape", (16, 9))];

pub type Change = Box<dyn Fn(DynamicImage) -> Res<DynamicImage>>;

fn trouble(path: &Path) -> impl Fn(image::ImageError) -> Fault {
    let name = name_of(path);
    move |error| match error {
        image::ImageError::IoError(error) if error.kind() != std::io::ErrorKind::InvalidData && error.raw_os_error().is_some() => Fault::Disk(error),
        _ => Fault::Wrong(format!("I can't use {name}. It may be damaged, empty or not what its name says")),
    }
}

pub fn open(path: &Path) -> Res<DynamicImage> {
    let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder().map_err(trouble(path))?;
    let (wide, tall) = decoder.dimensions();
    if wide as u64 * tall as u64 > 200_000_000 {
        return wrong(format!("{} is too large", name_of(path)));
    }
    let turn = decoder.orientation().map_err(trouble(path))?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(trouble(path))?;
    image.apply_orientation(turn);
    Ok(image)
}

fn on_white(image: &DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    let held = image.to_rgba8();
    RgbImage::from_fn(held.width(), held.height(), |x, y| {
        let [red, green, blue, alpha] = held.get_pixel(x, y).0;
        image::Rgb([red, green, blue].map(|side| ((side as u32 * alpha as u32 + 255 * (255 - alpha as u32) + 127) / 255) as u8))
    })
}

pub fn jpeg(image: &DynamicImage, quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = on_white(image).write_with_encoder(JpegEncoder::new_with_quality(&mut out, quality));
    out
}

pub fn save(image: &DynamicImage, target: &Path) -> Res<()> {
    let end = ending(target);
    let shape = PICTURE_KINDS.iter().find(|one| one.0 == end).map(|one| one.1);
    match shape {
        Some("PDF") => papers::picture_pdf(&[image], target)?,
        Some("JPEG") => std::fs::write(target, jpeg(image, 92))?,
        Some("BMP") => on_white(image).save_with_format(target, ImageFormat::Bmp).map_err(trouble(target))?,
        Some("WEBP") => DynamicImage::from(image.to_rgba8()).save_with_format(target, ImageFormat::WebP).map_err(trouble(target))?,
        Some("GIF") => DynamicImage::from(image.to_rgba8()).save_with_format(target, ImageFormat::Gif).map_err(trouble(target))?,
        Some(_) => image.save_with_format(target, if end == ".png" { ImageFormat::Png } else { ImageFormat::Tiff }).map_err(trouble(target))?,
        None => return wrong(format!("I can't make {end} files")),
    }
    Ok(())
}

pub fn picture(path: &Path, target: PathBuf, change: Option<&Change>) -> Res<PathBuf> {
    let image = open(path)?;
    save(&if let Some(change) = change { change(image)? } else { image }, &target)?;
    Ok(target)
}

pub fn frame_of(image: &DynamicImage) -> Frame {
    let held = image.to_rgb8();
    Frame::new(held.width() as usize, held.height() as usize, held.pixels().flat_map(|one| [one.0[2], one.0[1], one.0[0], 255]).collect())
}

pub fn image_of(frame: &Frame) -> DynamicImage {
    RgbImage::from_raw(frame.wide as u32, frame.tall as u32, frame.pixels().flat_map(|one| [one[2], one[1], one[0]]).collect()).unwrap_or_default().into()
}

pub fn resized(how: &str) -> Res<Change> {
    let how = how.to_lowercase();
    let pair = rx!(r"(\d{2,5})\s*(?:x|by|×)\s*(\d{2,5})").search(&how).map(|one| (one.at(1).parse().unwrap_or(0), one.at(2).parse().unwrap_or(0)));
    let share = rx!(r"(\d{1,3})\s*(?:%|percent)").search(&how).and_then(|one| one.at(1).parse::<f64>().ok());
    let side: Option<u32> = rx!(r"(\d{2,5})").search(&how).and_then(|one| one.at(1).parse().ok());
    if how.contains("half") || share.is_some() {
        let part = share.map_or(0.5, |one| (one / 100.0).clamp(0.01, 1.0));
        return Ok(Box::new(move |image| {
            let size = |long: u32| ((long as f64 * part).round_ties_even() as u32).max(1);
            Ok(image.resize_exact(size(image.width()), size(image.height()), FilterType::Lanczos3))
        }));
    }
    let tall = how.contains("tall") || how.contains("high");
    let Some((wide, high)) = pair.or(side.map(|side| if tall { (100_000, side) } else { (side, 100_000) })) else { return wrong("Say a size, such as 1080 wide, 800 by 600 or half") };
    Ok(Box::new(move |image| Ok(if image.width() <= wide && image.height() <= high { image } else { image.resize(wide, high, FilterType::Lanczos3) })))
}

pub fn cropped(how: &str) -> Res<Change> {
    let how = how.to_lowercase();
    let ratio = rx!(r"(\d{1,2})\s*(?:x|by|:|to)\s*(\d{1,2})\b").search(&how).map(|one| (one.at(1).parse().unwrap_or(0), one.at(2).parse().unwrap_or(0)));
    let shape = ratio.or_else(|| SHAPES.iter().find(|one| how.contains(one.0)).map(|one| one.1));
    let Some((across, down)) = shape.filter(|one| one.0 > 0 && one.1 > 0) else { return wrong("Say a shape, such as square, 16 by 9 or vertical") };
    Ok(Box::new(move |image| {
        let (own_wide, own_tall) = (image.width() as f64, image.height() as f64);
        let (wide, tall) = (own_wide.min(own_tall * across as f64 / down as f64), own_tall.min(own_wide * down as f64 / across as f64));
        let (left, top) = (((own_wide - wide) / 2.0).round_ties_even() as u32, ((own_tall - tall) / 2.0).round_ties_even() as u32);
        Ok(image.crop_imm(left, top, (wide.round_ties_even() as u32).max(1), (tall.round_ties_even() as u32).max(1)))
    }))
}

pub fn cut_out(image: DynamicImage) -> Res<DynamicImage> {
    let (wide, tall) = image.dimensions();
    let mut held: RgbaImage = image.to_rgba8();
    let color = |held: &RgbaImage, x, y| {
        let one = held.get_pixel(x, y).0;
        [one[0], one[1], one[2]]
    };
    let edge: Vec<[u8; 3]> = (0..wide).flat_map(|x| [(x, 0), (x, tall - 1)]).chain((0..tall).flat_map(|y| [(0, y), (wide - 1, y)])).map(|(x, y)| color(&held, x, y)).collect();
    let plain = [0, 1, 2].map(|side| median(edge.iter().map(|one| one[side] as f64).collect()) as u8);
    if (edge.iter().filter(|one| apart(**one, plain) < 28).count() as f64) < edge.len() as f64 * 0.85 {
        return wrong("I can only remove a background that is one plain colour");
    }
    let mut outside = vec![false; (wide * tall) as usize];
    let mut waiting: Vec<(u32, u32)> = (0..wide).flat_map(|x| [(x, 0), (x, tall - 1)]).chain((0..tall).flat_map(|y| [(0, y), (wide - 1, y)])).collect();
    while let Some((x, y)) = waiting.pop() {
        let at = (y * wide + x) as usize;
        if outside[at] || apart(color(&held, x, y), plain) >= 28 {
            continue;
        }
        outside[at] = true;
        waiting.extend([(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)].into_iter().filter(|one| one.0 < wide && one.1 < tall));
    }
    let mask = GrayImage::from_fn(wide, tall, |x, y| Luma([if outside[(y * wide + x) as usize] { 0 } else { 255 }]));
    let soft = imageops::blur(&mask, 0.7);
    let mut solid = 0;
    for (x, y, pixel) in held.enumerate_pixels_mut() {
        pixel.0[3] = pixel.0[3].min(soft.get_pixel(x, y).0[0]);
        solid += u64::from(pixel.0[3] > 128);
    }
    let share = solid as f64 / (wide as f64 * tall as f64);
    if share <= 0.01 || share >= 0.995 { wrong("I can't tell the subject from the background there") } else { Ok(held.into()) }
}
