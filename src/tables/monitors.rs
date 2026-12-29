use crate::re::Re;

pub static NAMED: &'static str = "(?:non[- ]?main|not main|secondary|second|other|side|main|primary|left|right)";
pub static SPOT: Re = Re::new("(?:the )?(?:very |dead |exact )?(?P<spot>(?:middle|cent(?:er|re)|top|bottom|left|right)(?:[ -](?:middle|cent(?:er|re)|top|bottom|left|right))?)(?:[ -]hand)?(?: side| corner| edge)?(?: (?:of|on|in) (?:my |the |this |that |your )?(?P<of>.+))?", "i");
pub static SHOWN: &'static str = "(?:screen|monitor|display)";
