use crate::re::Re;

pub static MOST: i64 = 150;
pub static LONGEST: i64 = 160;
pub static BUDGET: i64 = 420;
pub static RULE_ROOM: i64 = 200;
pub static APPS: i64 = 40;
pub static DAYS: i64 = 30;
pub static WORTH: &'static [(&'static str, i64)] = &[
    ("rule", 6),
    ("like", 4),
    ("fix", 3),
    ("way", 1),
    ("undone", 1),
];
pub static OPEN: &'static str = "(?:open(?: up)?|launch|start|pull up|bring up|go to|show me|take me to|load|switch to)";
pub static ALIKE: Re = Re::new("(?:open(?: up)?|launch|start|pull up|bring up|go to|show me|take me to|load|switch to) (?:the |my |a )?(.+?)(?: (?:app|page|website|site))?", "");
pub static GENERIC: &'static [(&'static str, &'static str)] = &[
    ("browser", "web"),
    ("web browser", "web"),
    ("internet browser", "web"),
    ("music", "music"),
    ("music app", "music"),
    ("music player", "music"),
    ("email app", "mail"),
    ("mail app", "mail"),
    ("code editor", "code"),
    ("editor", "code"),
    ("ide", "code"),
    ("notes app", "notes"),
    ("chat app", "chat"),
];
pub static TOPICS: &'static [(&'static str, &'static [&'static [&'static str]])] = &[
    ("web", &[&["browser", "internet", "link", "site", "tab", "web", "webpage", "website"], &["arc", "brave", "chrome", "edge", "firefox", "helium", "librewolf", "msedge", "opera", "vivaldi", "zen"]]),
    ("music", &[&["album", "artist", "music", "playlist", "song"], &["applemusic", "deezer", "foobar2000", "itunes", "musicbee", "spotify", "tidal"]]),
    ("mail", &[&["email", "inbox", "mail"], &["gmail", "hxoutlook", "olk", "outlook", "thunderbird"]]),
    ("chat", &[&["chat", "message", "text"], &["discord", "ms-teams", "signal", "slack", "teams", "telegram", "whatsapp"]]),
    ("code", &[&["code", "coding", "editor", "ide", "programming"], &["cursor", "devenv", "idea64", "pycharm64", "vscode", "windsurf", "zed"]]),
    ("notes", &[&["note"], &["notion", "obsidian", "onenote"]]),
];
pub static VAGUE: &'static [&'static str] = &["again", "all", "always", "any", "app", "back", "best", "better", "but", "click", "close", "day", "dislike", "don", "ever", "every", "everything", "find", "generally", "give", "hate", "instead", "just", "keep", "listen", "look", "love", "make", "more", "mostly", "move", "never", "new", "normally", "not", "now", "only", "over", "play", "prefer", "rather", "read", "really", "said", "say", "search", "send", "show", "stand", "start", "stuff", "than", "them", "they", "thing", "time", "too", "turn", "type", "use", "used", "using", "usually", "very", "watch", "work", "write"];
pub static OFTEN: &'static str = "(?:always|usually|normally|generally|mostly|typically|never|only)";
pub static DOING: &'static str = "(?:use|open|want|need|keep|put|have|watch|listen|play|read|write|search|type|like|go|do|send|sign|start|save|work|buy|order|pay|book)";
pub static LIKES: Re = Re::new(r"\bI (?:(?:really|do|just|actually|much|kind of|absolutely) )*(?:(?:always|usually|normally|generally|mostly|typically|never|only) (?:use|open|want|need|keep|put|have|watch|listen|play|read|write|search|type|like|go|do|send|sign|start|save|work|buy|order|pay|book)\b|prefer\b|(?:hate|love|dislike|can't stand|don't like|do not like)\b)[^.;!?\n]+|\bI(?:'d| would) (?:much )?rather\b[^.;!?\n]+", "i");
pub static CUT: Re = Re::new(r",? (?:so|because|but|and then|and (?:can|could|please|also)|then) .*|,? please$|, (?:can|could|open|play|go|put|show|find|send|make)\b.*", "i");
pub static FROM_NOW: &'static str = "(?:from now on|from here on(?: out)?|going forward|in (?:the )?future|next time)";
pub static RULES: [Re; 2] = [Re::new(r"(?:^|[.;!?,] ?)(?:from now on|from here on(?: out)?|going forward|in (?:the )?future|next time),? (?P<what>[^.;!?\n]+)", "i"), Re::new(r"(?:^|[.;!?] ?)(?P<what>[^.;!?,\n]+?),? (?:from now on|from here on(?: out)?|going forward|in (?:the )?future|next time)(?=[.;!?]|$)", "i")];
pub static WRITING: Re = Re::new(r"\b(?:type|write|reply|respond|answer|send|text|message|email|post|tweet|comment|draft|dictate|tell|say|saying|says|said|caption|paste)\b", "i");
pub static SEEKING: Re = Re::new(r"\b(?:search|google|look|find|things|stuff|songs?|videos?|called|titled|named)\b", "i");
pub static LASTING: Re = Re::new(r"(?:always|never|don't|do not|when|if|only|ask|use|(?!(?:turn|switch|set|change|enable|disable|mute|unmute)\b)(?:open|close|launch|start|begin|go|click|press|type|write|draft|send|search|google|find|show|play|pause|resume|stop|turn|switch|move|drag|put|make|create|draw|delete|remove|clear|scroll|copy|paste|cut|save|read|reply|respond|answer|tell|ask|remind|set|add|check|look up|look at|look for|pull|bring|do|finish|solve|fill|download|install|book|order|buy|call|email|message|text|mute|unmute|undo|redo|zoom|minimize|maximize|summarize|summarise|translate|explain|take|use|select|pick|choose|change|fix|run|give|help|get|try|keep|continue|rename|sort|count|watch|log|sign|refresh|reload|skip|snooze|cancel|navigate|visit|enter|submit|post|upload|share|describe|calculate|convert|compare|list|focus|snap|resize|remember|forget|let me know|lower|raise))\b", "i");
pub static POINTING: Re = Re::new(r"\b(?:this|that|these|those|it|its|here|there|one|ones|today|tonight|tomorrow|yesterday|latest|current|same|again|other|another|last|previous|her|him|them)\b", "i");
pub static AGAINST: Re = Re::new(r"\b(?:hate|dislike|don't|do not|never|can't stand|not|stop)\b", "i");
pub static BROWSER: Re = Re::new(r"\b(helium|chrome|google chrome|firefox|edge|microsoft edge|brave|opera|vivaldi)\b", "i");
pub static SKIPPED: &'static [&'static str] = &["applicationframehost", "consent", "credentialuibroker", "dwm", "explorer", "lockapp", "logonui", "python", "pythonw", "searchapp", "searchhost", "shellexperiencehost", "startmenuexperiencehost", "taskmgr", "textinputhost", "zephyr"];
