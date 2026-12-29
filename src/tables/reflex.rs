pub static STEP: i64 = 3;
pub static CLOSE: i64 = 26;
pub static GLOW: i64 = 30;
pub static DIM: i64 = 18;
pub static HUES: &'static [(&'static str, &'static [i64])] = &[
    ("red", &[345, 15]),
    ("orange", &[15, 45]),
    ("yellow", &[45, 70]),
    ("green", &[70, 170]),
    ("blue", &[170, 255]),
    ("purple", &[255, 295]),
    ("pink", &[295, 345]),
];
pub static ALSO: &'static [(&'static str, &'static str)] = &[
    ("grey", "gray"),
    ("cyan", "blue"),
    ("teal", "blue"),
    ("violet", "purple"),
    ("magenta", "pink"),
    ("gold", "yellow"),
    ("lime", "green"),
    ("any", "change"),
    ("changes", "change"),
];
pub static CUES: &'static [&'static str] = &["red", "orange", "yellow", "green", "blue", "purple", "pink", "white", "black", "gray", "change"];
pub static APART: i64 = 40;
pub static SHARE: f64 = 0.35;
pub static ENOUGH: i64 = 16;
pub static STEADY: f64 = 0.15;
pub static RESULT: f64 = 0.7;
pub static STUCK: f64 = 1.5;
pub static NEW: f64 = 4.0;
