use crate::re::Re;

pub static TODO: &'static str = "to[- ]?do(?:s| list)?";
pub static WRITES: Re = Re::new(r"\b(?:write|draft|reply|respond|answer|e-?mail|message|text|post)\b", "i");
pub static TRACKING: Re = Re::new(r"^(?:utm_\w+|fbclid|gclid|igshid|mc_\w+|ref|ref_src|si|session\w*|token|auth|key|sig\w*)$", "i");
pub static HELLOS: &'static [&'static str] = &["hey", "hi", "hello", "dear", "good morning", "good afternoon", "yo"];
pub static GOODBYES: &'static [&'static str] = &["thanks", "thank you", "best", "best regards", "kind regards", "regards", "cheers", "sincerely", "talk soon", "warmly"];
pub static MAILS: &'static [(&'static str, (&'static str, &'static str, &'static [&'static str]))] = &[
    ("Gmail", ("mail.google.com", "https://mail.google.com/mail/?view=cm&fs=1&", &["to", "su", "body"])),
    ("Outlook", ("outlook.live.com", "https://outlook.live.com/mail/0/deeplink/compose?", &["to", "subject", "body"])),
    ("Outlook for work", ("outlook.office.com", "https://outlook.office.com/mail/deeplink/compose?", &["to", "subject", "body"])),
];
pub static LONGEST_LINK: i64 = 7000;
pub static MOST_TODOS: i64 = 300;
pub static FACTS: i64 = 200;
pub static COPIES: i64 = 20;
pub static TITLES: Re = Re::new(r"\b(?:to[- ]?dos?|action items?|next steps?|follow[- ]?ups?|tasks?)\b", "i");
