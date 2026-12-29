use crate::re::Re;

pub static MOST: i64 = 200;
pub static LONGEST: i64 = 200;
pub static START: Re = Re::new("^(?:(?:hey|ok|okay)[ ,]+)?(?:zephyr[ ,]+)?(?:(?:please|can you|could you)[ ,]+)*", "i");
pub static KEEP: Re = Re::new(r"(?:remember|keep in mind|don'?t forget|note)(?: that)? (?P<fact>(?:my|i|i'm|i've|we|our|the|when i say)\b.+)", "i");
pub static FACT: Re = Re::new(r"\b(?:is|are|was|am|i'm|i've|'s|like|likes|love|hate|prefer|use|uses|live|lives|work|works|want|have|has|means?|goes|starts|called|named|drive|play|go)\b|'s\b", "i");
pub static STORY: Re = Re::new(r"\b(?:time|when) (?:we|i|he|she|they)\b|\bwhen (?:we|he|she|they)\b", "i");
pub static DROP: Re = Re::new(r"forget (?:that |about |what i said about )?(?P<words>(?:my|the|that i|i)\b.+)", "i");
pub static SECRET: Re = Re::new(r"\b(?:password|passcode|pass code|pin|cvv|cvc|social security|sin number|ssn|credit card|debit card|card number|secret key|api key|recovery code|seed phrase)\b|\b(?:\d[ -]?){12,19}\b", "i");
pub static COMMON: &'static [&'static str] = &["about", "and", "are", "called", "can", "did", "does", "for", "from", "get", "has", "have", "how", "into", "its", "like", "name", "need", "open", "our", "please", "put", "remember", "should", "tell", "that", "the", "this", "want", "was", "what", "whats", "when", "where", "who", "will", "with", "would", "you", "your", "zephyr"];
