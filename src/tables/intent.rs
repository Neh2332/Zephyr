use crate::re::Re;

pub static SIZE: i64 = 131072;
pub static IN_USE: f64 = -4.0;
pub static ALONE: f64 = -2.5;
pub static IN_CHAT: f64 = -1.5;
pub static WARM: i64 = 120;
pub static CHAT_MEMORY: i64 = 60;
pub static SAID_AGAIN: i64 = 25;
pub static KEPT: i64 = 100;
pub static PLAINLY: Re = Re::new(r"(?:open up|open|launch|click|scroll|search|google|type|minimize|maximize|zoom|refresh|mute|unmute|pause|copy|paste|highlight|screenshot|take a screenshot|go to|go back|close (?:this|that|the) (?:tab|window|page|app)|switch to|remind me|set (?:a|an) (?:timer|alarm|reminder))\b", "");
pub static OPENERS: Re = Re::new(r"^(?:(?:um+|uh+|hm+|oh|ah|yeah|yep|yes|no|nope|okay|ok|alright|all right|so|well|and|but|then|now|also|like|wait|hey|yo|dude|bro|man|damn|actually|look|listen|right|you know|i mean|zephyr)\s+)+(?=\S+ \S)", "");
pub static STUTTER: Re = Re::new(r"\b(\w[\w']*(?: \w[\w']*){0,3})(?: \1\b)+", "");
