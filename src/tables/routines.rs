use crate::re::Re;

pub static LONGEST: i64 = 600;
pub static MOST: i64 = 80;
pub static ROWS: i64 = 200;
pub static WAITS: f64 = 5.0;
pub static EMPTY: Re = Re::new(r"\b(?:something|this|that|it|you|me|how|what|why|where|a thing|them|him|her)\b", "i");
pub static EDITS: &'static [(i64, &'static str)] = &[
    (50004, "edit"),
    (50003, "combobox"),
];
