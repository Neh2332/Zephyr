use std::sync::Mutex;

use arboard::{Clipboard, ImageData};

use super::Kept;
use crate::fault::{Res, wrong};
use crate::frame::Frame;

static HELD: Mutex<Option<Clipboard>> = Mutex::new(None);

fn with<T>(work: impl FnOnce(&mut Clipboard) -> Result<T, arboard::Error>) -> Option<T> {
    let mut held = HELD.lock().unwrap_or_else(|held| held.into_inner());
    if held.is_none() {
        *held = Clipboard::new().ok();
    }
    work(held.as_mut()?).ok()
}

pub fn text() -> String {
    with(|clip| clip.get_text()).unwrap_or_default()
}

pub fn set(text: &str) -> bool {
    with(|clip| clip.set_text(text)).is_some()
}

pub fn lend(picture: &Frame) -> Res<Kept> {
    let (words, image) = (with(|clip| clip.get_text()), with(|clip| clip.get_image()));
    let bytes: Vec<u8> = picture.bgra.chunks_exact(4).flat_map(|pixel| [pixel[2], pixel[1], pixel[0], 255]).collect();
    if with(|clip| clip.set_image(ImageData { width: picture.wide, height: picture.tall, bytes: bytes.clone().into() })).is_none() {
        return wrong("The picture couldn't be copied");
    }
    Ok(Kept::new(move || {
        with(|clip| {
            if !clip.get_image().is_ok_and(|now| now.bytes[..] == bytes[..]) {
                return Ok(());
            }
            match (words, image) {
                (Some(words), _) => clip.set_text(words),
                (None, Some(image)) => clip.set_image(image),
                _ => clip.clear(),
            }
        });
    }))
}
