use crate::re::Re;

pub static PLAYING: i64 = 4;
pub static PAUSED: i64 = 5;
pub static WHOLE: &'static str = "(?:full ?-?screen|fullscreen)";
pub static STEPS: &'static [(&'static str, (&'static str, bool))] = &[
    ("play", ("playing", true)),
    ("resume", ("playing", true)),
    ("pause", ("playing", false)),
    ("full screen", ("full", true)),
    ("fullscreen", ("full", true)),
    ("exit full screen", ("full", false)),
    ("exit fullscreen", ("full", false)),
    ("mute", ("mute", true)),
    ("unmute", ("mute", false)),
    ("show desktop", ("desktop", true)),
];
pub static SAYS: &'static [((&'static str, bool), &'static str)] = &[
    (("playing", true), "play"),
    (("playing", false), "pause"),
    (("full", true), "full screen"),
    (("full", false), "exit full screen"),
    (("mute", true), "mute"),
    (("mute", false), "unmute"),
    (("desktop", true), "show desktop"),
];
pub static NOW: &'static [((&'static str, bool), &'static str)] = &[
    (("playing", true), "It is playing"),
    (("playing", false), "It is paused"),
    (("full", true), "It is full screen"),
    (("full", false), "It is out of full screen"),
    (("mute", true), "The sound is off"),
    (("mute", false), "The sound is on"),
    (("desktop", true), "The desktop is showing"),
];
pub static DOING: &'static [((&'static str, bool), &'static str)] = &[
    (("playing", true), "Playing it"),
    (("playing", false), "Pausing it"),
    (("full", true), "Making it full screen"),
    (("full", false), "Leaving full screen"),
    (("mute", true), "Muting the sound"),
    (("mute", false), "Unmuting the sound"),
    (("desktop", true), "Showing the desktop"),
];
pub static WHAT: &'static str = "(?: (?:the|this|that|my|it))?(?: youtube| netflix| spotify)?(?: (?P<what>video|clip|movie|show|episode|film|stream|music|song|track|playlist|podcast|audio))?(?: again| back up)?";
pub static PLAY: Re = Re::new(r"(?:play|resume|unpause|continue playing|keep playing|hit play(?: on)?|press play(?: on)?|(?:start|continue|restart)(?= (?:\w+ )*(?:video|clip|movie|music|song|podcast)\b))(?: (?:the|this|that|my|it))?(?: youtube| netflix| spotify)?(?: (?P<what>video|clip|movie|show|episode|film|stream|music|song|track|playlist|podcast|audio))?(?: again| back up)?", "");
pub static PAUSE: Re = Re::new(r"(?:pause|hit pause(?: on)?|press pause(?: on)?|stop playing|stop(?= (?:\w+ )*(?:video|clip|movie|music|song|podcast)\b))(?: (?:the|this|that|my|it))?(?: youtube| netflix| spotify)?(?: (?P<what>video|clip|movie|show|episode|film|stream|music|song|track|playlist|podcast|audio))?(?: again| back up)?", "");
pub static FULL: Re = Re::new("(?:go |make |put |turn |set )?(?:it |this |that |(?:the |this |that |my )?(?:youtube )?(?:video|movie|clip|show|stream) )?(?:go )?(?:in ?to |in |on )?(?:a )?(?:full ?-?screen|fullscreen)(?: mode)?(?: (?:it|this|that|(?:the |this |that |my )?(?:youtube )?(?:video|movie|clip|show|stream)))?", "");
pub static UNFULL: Re = Re::new("(?:(?:exit|leave|close|quit|stop|get out of|go out of|come out of|take (?:it|this|that) out of|turn off|undo) (?:the )?|un-?)(?:full ?-?screen|fullscreen)(?: mode)?(?: (?:it|this|that|the video))?", "");
pub static MUTE: Re = Re::new("mute(?: (?:it|this|that|the (?:sound|volume|pc|computer)|my (?:pc|computer)|everything))?", "");
pub static UNMUTE: Re = Re::new("(?:unmute|turn (?:the )?sound back on)(?: (?:it|this|that|the (?:sound|volume|pc|computer)|my (?:pc|computer)|everything))?", "");
pub static DESKTOP: Re = Re::new("(?:show|show me|go to) (?:the |my )?desktop|minimi[sz]e (?:everything|all(?: (?:the |my )?windows)?)", "");
pub static PAIRS: &'static [&'static [&'static str]] = &[&["play|resume|start playing", "pause|playing"], &["(?:enter |view |go )?(?:full ?-?screen|fullscreen)", "(?:exit|leave|close) (?:full ?-?screen|fullscreen)"], &["mute", "unmute"], &["start", "stop"], &["show", "hide"], &["expand", "collapse"], &["follow", "unfollow|following"], &["subscribe", "unsubscribe|subscribed"], &["like", "unlike|liked"], &["save", "unsave|saved"], &["pin", "unpin"], &["lock", "unlock"], &["turn on", "turn off"], &["enable", "disable"], &["connect", "disconnect"], &["open", "close"], &["join", "leave"]];
pub static BUTTON: Re = Re::new("(?:(?P<play>play|resume)|(?P<pause>pause)|(?P<leave>(?:exit|leave|close) (?:full ?-?screen|fullscreen))|(?P<full>(?:enter |view |go )?(?:full ?-?screen|fullscreen)))(?: (?:video|mode|view))?", "i");
pub static WATCHED: Re = Re::new(r"\b(?:videos?|songs?|music|youtube|spotify|netflix|twitch|movies?|episodes?|clips?|podcasts?|trailers?|playlists?|streams?|tracks?|albums?)\b", "i");
pub static KEYS: &'static [(&'static str, &'static str)] = &[
    ("f11", "full"),
    ("alt+enter", "full"),
    ("f", "full"),
    ("k", "playing"),
    ("space", "playing"),
    ("playpause", "playing"),
];
