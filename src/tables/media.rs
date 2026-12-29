use crate::re::Re;

pub static RATE: i64 = 16000;
pub static LONGEST: i64 = 14400;
pub static QUIET_DB: i64 = -35;
pub static QUIET_FOR: f64 = 0.6;
pub static PAD: f64 = 0.15;
pub static SHORTEST: f64 = 0.12;
pub static FILLERS: Re = Re::new("^(?:u+m+|u+h+|u+h+m+|e+r+m*|h+m+|a+h+)$", "i");
pub static SHAPES: &'static [(&'static str, &'static [i64])] = &[
    ("square", &[1, 1]),
    ("vertical", &[9, 16]),
    ("portrait", &[4, 5]),
    ("wide", &[16, 9]),
    ("landscape", &[16, 9]),
];
pub static EVEN: &'static str = "crop=trunc(iw/2)*2:trunc(ih/2)*2";
