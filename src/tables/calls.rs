use crate::re::Re;

pub static RATE: i64 = 16000;
pub static BLOCK: i64 = 512;
pub static KEPT: i64 = 90;
pub static SPOKEN: Re = Re::new(r"\[(\d+:\d\d:\d\d)\] (Me|Them|Zephyr): (.*)", "");
pub static STARTED: Re = Re::new(r"\d{4}-\d\d-\d\d \d\d\.\d\d\.\d\d", "");
pub static WORDS: Re = Re::new("[a-z0-9']+", "");
