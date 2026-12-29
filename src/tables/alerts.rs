use crate::re::Re;

pub static DAYS: &'static [&'static str] = &["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
pub static ONES: &'static [(&'static str, i64)] = &[
    ("zero", 0),
    ("one", 1),
    ("two", 2),
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
    ("eleven", 11),
    ("twelve", 12),
    ("thirteen", 13),
    ("fourteen", 14),
    ("fifteen", 15),
    ("sixteen", 16),
    ("seventeen", 17),
    ("eighteen", 18),
    ("nineteen", 19),
];
pub static TENS: &'static [(&'static str, i64)] = &[
    ("twenty", 20),
    ("thirty", 30),
    ("forty", 40),
    ("fifty", 50),
];
pub static NUMBER: &'static str = r"(?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?)";
pub static UNITS: &'static [(&'static str, i64)] = &[
    ("second", 1),
    ("sec", 1),
    ("minute", 60),
    ("min", 60),
    ("hour", 3600),
    ("day", 86400),
    ("week", 604800),
];
pub static UNIT: &'static str = "(?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?)";
pub static LENGTH: &'static str = r"(?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?)[ -](?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?)(?: and a half)?(?:(?: and|,)? (?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?) (?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?))?";
pub static CLOCK: &'static str = r"(?:noon|midnight|(?:\d{1,2}(?::\d{2})?|(?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?)(?: (?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?))?)(?: ?(?:a\.?m\.?|p\.?m\.?)(?!\w)| o'?clock)?)";
pub static SURE: &'static str = r"(?:noon|midnight|\d{1,2}:\d{2}(?: ?(?:a\.?m\.?|p\.?m\.?)(?!\w))?|\d{1,2} ?(?:a\.?m\.?|p\.?m\.?)(?!\w))";
pub static AFTER: Re = Re::new(r"\bin (?P<length>(?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?)[ -](?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?)(?: and a half)?(?:(?: and|,)? (?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?) (?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?))?)(?= |$)", "i");
pub static AT: Re = Re::new(r"\bat (?P<clock>(?:noon|midnight|(?:\d{1,2}(?::\d{2})?|(?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?)(?: (?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?))?)(?: ?(?:a\.?m\.?|p\.?m\.?)(?!\w)| o'?clock)?))(?= |$)|\b(?:by |for )?(?P<sure>(?:noon|midnight|\d{1,2}:\d{2}(?: ?(?:a\.?m\.?|p\.?m\.?)(?!\w))?|\d{1,2} ?(?:a\.?m\.?|p\.?m\.?)(?!\w)))(?= |$)", "i");
pub static EVERY: Re = Re::new(r"\bevery (?P<every>day|morning|afternoon|evening|night|weekday|weekend|(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday)(?:(?:,| and|, and) (?:monday|tuesday|wednesday|thursday|friday|saturday|sunday))*)\b", "i");
pub static DAY: Re = Re::new(r"\b(?P<day>today|tonight|this morning|this afternoon|this evening|tomorrow(?: (?:morning|afternoon|evening|night))?|(?:on |next |this )?(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday))\b", "i");
pub static PARTS: &'static [(&'static str, i64)] = &[
    ("morning", 9),
    ("afternoon", 14),
    ("evening", 18),
    ("night", 20),
    ("tonight", 20),
];
pub static START: Re = Re::new("^(?:(?:hey|ok|okay)[ ,]+)?(?:zephyr[ ,]+)?(?:(?:please|can you|could you|would you)[ ,]+)*", "i");
pub static TIMER: Re = Re::new(r"(?:set|start|make|give me|put)(?: me)?(?: an?| another)? timer (?:for|of) (?P<a>(?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?)[ -](?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?)(?: and a half)?(?:(?: and|,)? (?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?) (?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?))?)(?: (?:for|to|called|named) (?P<name>.+))?|(?:set|start|make|give me|put)(?: me)?(?: an?| another)? (?P<b>(?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?)[ -](?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?)(?: and a half)?(?:(?: and|,)? (?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?) (?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?))?) timer(?: (?:for|to|called|named) (?P<name_b>.+))?|(?P<c>(?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?)[ -](?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?)(?: and a half)?(?:(?: and|,)? (?:\d+|(?:twenty|thirty|forty|fifty)(?:[ -](?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen))?|seventeen|thirteen|fourteen|eighteen|nineteen|fifteen|sixteen|eleven|twelve|three|seven|eight|zero|four|five|nine|one|two|six|ten|an?|half an?) (?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?))?) timer", "i");
pub static ALARM: Re = Re::new("(?:set|make)(?: me)?(?: an?| another)? alarm (?P<rest>.+)|wake me(?: up)? (?P<wake>.+)", "i");
pub static REMIND: Re = Re::new(r"remind me\b(?P<rest>.+)|(?:set|make|add|create)(?: me)?(?: an?| another)? reminder\b(?P<set>.+)", "i");
pub static UNSURE: Re = Re::new(r"\b(when|whenever|after|before|until|once|if|unless|every other|january|february|march|april|may \d|june|july|august|september|october|november|december)\b", "i");
pub static WRITTEN: Re = Re::new(r"(?:\+(?P<plus>\d+)(?P<unit>[smhd])|(?:(?P<date>\d{4}-\d\d-\d\d)[ T]|(?P<repeat>daily|weekdays|weekends|(?:mon|tue|wed|thu|fri|sat|sun)(?:,(?:mon|tue|wed|thu|fri|sat|sun))*) )?(?P<hour>\d{1,2}):(?P<minute>\d\d))\s+(?P<kind>tell|do)\s+(?P<text>.+)", "is");
pub static LATE: i64 = 90;
