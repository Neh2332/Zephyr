use crate::re::Re;

pub static PATCH: i64 = 28;
pub static BOX: &'static [i64] = &[1280, 720];
pub static LONGEST: i64 = 2000;
pub static WORDS: i64 = 45;
pub static SHAPES: i64 = 24;
pub static BUSY: i64 = 60;
pub static BROAD: i64 = 4000;
pub static CLEAR: i64 = 600;
pub static CELL: i64 = 4;
pub static EDGE: i64 = 26;
pub static SMALL: i64 = 12;
pub static LARGE: i64 = 320;
pub static PLACES: ((&'static str, Re, (i64, i64, f64, f64)), (&'static str, Re, (f64, i64, i64, f64)), (&'static str, Re, (i64, f64, f64, i64)), (&'static str, Re, (f64, f64, i64, i64)), (&'static str, Re, (i64, f64, i64, i64))) = (("top left", Re::new(r"\b(?:top|upper)[ -]left\b", "i"), (0, 0, 0.55, 0.55)), ("top right", Re::new(r"\b(?:top|upper)[ -]right\b", "i"), (0.45, 0, 1, 0.55)), ("bottom left", Re::new(r"\b(?:bottom|lower)[ -]left\b", "i"), (0, 0.45, 0.55, 1)), ("bottom right", Re::new(r"\b(?:bottom|lower)[ -]right\b", "i"), (0.45, 0.45, 1, 1)), ("bottom", Re::new(r"\b(?:taskbar|system tray)\b", "i"), (0, 0.8, 1, 1)));
