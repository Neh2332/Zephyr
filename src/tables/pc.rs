use crate::re::Re;

pub static SHOT: &'static [i64] = &[1280, 720];
pub static FRAME: f64 = 0.012;
pub static KNOWN_AS: &'static [(&'static str, &'static str)] = &[
    ("msedge", "Microsoft Edge"),
    ("code", "Visual Studio Code"),
    ("olk", "Outlook"),
    ("winword", "Word"),
    ("powerpnt", "PowerPoint"),
    ("windowsterminal", "Terminal"),
];
pub static VAULTS: &'static [&'static str] = &["1password.exe", "bitwarden.exe", "dashlane.exe", "enpass.exe", "keepass.exe", "keepassxc.exe", "lastpass.exe", "nordpass.exe", "proton pass.exe", "protonpass.exe"];
pub static SENDS_ON_ENTER: &'static [&'static str] = &["chatgpt.exe", "claude.exe", "cmd.exe", "code.exe", "conhost.exe", "cursor.exe", "discord.exe", "messenger.exe", "mintty.exe", "ms-teams.exe", "olk.exe", "openconsole.exe", "outlook.exe", "powershell.exe", "pwsh.exe", "signal.exe", "slack.exe", "tabby.exe", "teams.exe", "telegram.exe", "wezterm-gui.exe", "whatsapp.exe", "whatsapp.root.exe", "windowsterminal.exe", "windsurf.exe"];
pub static TYPING: Re = Re::new(r"\b(?:type|write|paste|dictate)\b|\bput (?:this|that|it) in\b", "i");
pub static CHAT_TITLES: Re = Re::new("slack|discord|gmail|outlook|whatsapp|messenger|telegram|teams|instagram|linkedin|reddit|chatgpt|claude|checkout|payment|compose|inbox", "i");
pub static RISKY: Re = Re::new(r"\b(delete|remove|erase|wipe|format|uninstall|discard|don.?t save|overwrite|replace|empty|reset|send|reply|post|publish|submit|share|tweet|buy|pay|purchase|order|checkout|subscribe|donate|transfer|confirm|accept|agree|authorize|allow|sign out|log out|shut ?down|restart|merge|push|commit|deploy|approve|run|execute|always allow)\b", "i");
pub static UNDOABLE: &'static [&'static str] = &["figma.exe", "gimp-2.10.exe", "gimp-3.0.exe", "gimp-3.exe", "krita.exe", "mspaint.exe", "notepad++.exe", "notepad.exe", "paintdotnet.exe", "photoshop.exe", "wordpad.exe"];
pub static UNDOABLE_KEYS: &'static [&'static str] = &["excel.exe", "figma.exe", "gimp-2.10.exe", "gimp-3.0.exe", "gimp-3.exe", "krita.exe", "mspaint.exe", "notepad++.exe", "notepad.exe", "onenote.exe", "paintdotnet.exe", "photoshop.exe", "powerpnt.exe", "winword.exe", "wordpad.exe"];
pub static AGENTS: Re = Re::new(r"\b(continue|proceed|start|implement)\b", "i");
pub static OPENS_A_BOX: Re = Re::new(r"(?:reply|reply all|reply to .+|comment|share|send feedback|format|run (?:and debug|menu))\W*", "i");
pub static ROWS: &'static [&'static str] = &["document", "item", "row", "text", "treeitem"];
pub static EDITORS: &'static [&'static str] = &["code.exe", "cursor.exe", "windsurf.exe"];
pub static SENDS: Re = Re::new(r"(?:send|submit|post)(?: (?:message|prompt|reply|now|comment|chat|it|email|text|dm|a message))?(?: (?:ctrl|enter|return|alt)\b.*)?|(?:steer|queue) message.*", "");
pub static SEARCHES: Re = Re::new(r"\b(?:search|find|filter|look up|address|url|password|subject)\b", "i");
pub static WRITES: Re = Re::new(r"\b(?:message|chat|reply|write|type|ask|prompt|compose|comment|body)\b", "i");
pub static MAILS: Re = Re::new(r"\b(?:gmail|outlook|proton ?mail|yahoo mail|mail|compose|inbox)\b", "i");
pub static TERMINALS: &'static [&'static str] = &["cmd.exe", "conhost.exe", "mintty.exe", "openconsole.exe", "powershell.exe", "pwsh.exe", "tabby.exe", "wezterm-gui.exe", "windowsterminal.exe"];
pub static TOUCHING: &'static [&'static str] = &["chase", "drag", "echo", "fill", "hold", "mash", "maze", "order", "picture", "react", "recall", "repeat", "send", "sketch", "switch", "trace", "track", "turn", "type", "typealong"];
pub static LONGEST_READ: i64 = 6000;
pub static EDITS: Re = Re::new(r"\b(delete|remove|erase|format|replace)\b", "i");
pub static PAINT: &'static str = "mspaint.exe";
pub static PAINT_TOOLS: &'static [&'static str] = &["Color picker", "Eraser", "Fill with color", "Magnifier", "Pencil", "Text"];
pub static RISKY_KEYS: &'static [&'static str] = &["alt+f4", "ctrl+d", "ctrl+enter", "ctrl+s", "ctrl+w", "delete", "shift+delete", "win+r", "win+x"];
pub static KINDS: &'static [(i64, &'static str)] = &[
    (50000, "button"),
    (50002, "checkbox"),
    (50003, "combobox"),
    (50004, "edit"),
    (50005, "link"),
    (50006, "image"),
    (50007, "item"),
    (50011, "menuitem"),
    (50013, "radio"),
    (50015, "slider"),
    (50016, "spinner"),
    (50019, "tab"),
    (50020, "text"),
    (50024, "treeitem"),
    (50029, "row"),
    (50030, "document"),
    (50031, "button"),
];
pub static KEYS: &'static [(&'static str, i64)] = &[
    ("enter", 13),
    ("tab", 9),
    ("esc", 27),
    ("escape", 27),
    ("space", 32),
    ("backspace", 8),
    ("delete", 46),
    ("insert", 45),
    ("home", 36),
    ("end", 35),
    ("pageup", 33),
    ("pagedown", 34),
    ("left", 37),
    ("up", 38),
    ("right", 39),
    ("down", 40),
    ("ctrl", 17),
    ("control", 17),
    ("shift", 16),
    ("alt", 18),
    ("win", 91),
    ("printscreen", 44),
    ("plus", 187),
    ("minus", 189),
    ("comma", 188),
    ("period", 190),
    ("slash", 191),
    ("volumemute", 173),
    ("volumedown", 174),
    ("volumeup", 175),
    ("nexttrack", 176),
    ("prevtrack", 177),
    ("playpause", 179),
    ("f1", 112),
    ("f2", 113),
    ("f3", 114),
    ("f4", 115),
    ("f5", 116),
    ("f6", 117),
    ("f7", 118),
    ("f8", 119),
    ("f9", 120),
    ("f10", 121),
    ("f11", 122),
    ("f12", 123),
];
pub static EXTENDED: &'static [i64] = &[33, 34, 35, 36, 37, 38, 39, 40, 45, 46, 91, 173, 174, 175, 176, 177, 179];
pub static LISTED: i64 = 90;
pub static CHANGES: i64 = 50;
pub static FOUND: i64 = 30;
pub static SPARSE: i64 = 6;
pub static CAPTIONS: &'static [&'static str] = &["Close", "Maximize", "Minimize", "Restore", "System"];
pub static FLAT: &'static [&'static str] = &["image", "text"];
pub static WATCHED: &'static [i64] = &[1, 2, 4, 5, 6, 8, 9, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 136, 137, 138, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 164, 165, 166, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198, 199, 200, 201, 202, 203, 204, 205, 206, 207, 208, 209, 210, 211, 212, 213, 214, 215, 216, 217, 218, 219, 220, 221, 222, 223, 224, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 235, 236, 237, 238, 239, 240, 241, 242, 243, 244, 245, 246, 247, 248, 249, 250, 251, 252, 253, 254];
pub static AHEAD: &'static [&'static str] = &["chase", "click", "copy", "drag", "echo", "fill", "focus", "hold", "key", "mash", "maze", "move", "open", "order", "picture", "react", "recall", "repeat", "scroll", "sketch", "switch", "trace", "track", "turn", "type", "typealong", "volume"];
pub static SAYING: &'static [&'static str] = &["text", "word"];
pub static GO_ON: Re = Re::new(r"(?:continue|next(?: (?:level|round|one|question))?|keep going|got it|ok(?:ay)?)\W*", "i");
pub static QUIET: &'static [&'static str] = &["at", "draw", "forget", "remember", "wait", "when"];
pub static SHAPES: &'static [&'static str] = &["arrow", "box", "circle", "note"];
pub static SMALL_WORDS: &'static [&'static str] = &["and", "can", "click", "for", "from", "into", "open", "please", "that", "the", "then", "this", "type", "with", "you"];
pub static GOING: Re = Re::new(r"\b(delete|remove|trash|archive)\b|ctrl\+[wd]\b|alt\+f4", "i");
pub static HARMLESS_KEYS: &'static [&'static str] = &["ctrl+a", "ctrl+c", "ctrl+end", "ctrl+f", "ctrl+home", "ctrl+l", "ctrl+minus", "ctrl+plus", "ctrl+r", "ctrl+shift+tab", "ctrl+tab", "down", "end", "esc", "f5", "home", "left", "pagedown", "pageup", "right", "shift+tab", "tab", "up", "win", "win+a", "win+shift+s"];
pub static OPPOSITE: &'static [(&'static str, &'static str)] = &[
    ("volumeup", "volumedown"),
    ("volumedown", "volumeup"),
    ("volumemute", "volumemute"),
    ("playpause", "playpause"),
    ("nexttrack", "prevtrack"),
    ("prevtrack", "nexttrack"),
    ("win+d", "win+d"),
    ("f11", "f11"),
    ("alt+left", "alt+right"),
    ("alt+right", "alt+left"),
    ("ctrl+z", "ctrl+y"),
    ("ctrl+y", "ctrl+z"),
];
pub static OFFICE: &'static [&'static str] = &["acrobat.exe", "acrord32.exe", "adobe premiere pro.exe", "afterfx.exe", "capcut.exe", "excel.exe", "foxitpdfeditor.exe", "notepad++.exe", "notepad.exe", "onenote.exe", "photoshop.exe", "powerpnt.exe", "resolve.exe", "soffice.bin", "winword.exe"];
pub static HOLDS: &'static [(&'static str, &'static [i64])] = &[
    ("ctrl", &[17, 8]),
    ("shift", &[16, 4]),
    ("alt", &[18, 0]),
];
pub static SNAPS: &'static [&'static str] = &["win+down", "win+left", "win+right", "win+up"];
pub static BROWSERS: &'static [&'static str] = &["brave.exe", "chrome.exe", "firefox.exe", "helium.exe", "msedge.exe", "opera.exe", "vivaldi.exe"];
pub static CHAT_APPS: &'static [&'static str] = &["discord.exe", "messenger.exe", "ms-teams.exe", "signal.exe", "slack.exe", "teams.exe", "telegram.exe", "whatsapp.exe", "whatsapp.root.exe"];
pub static CHAT_SITES: &'static [(&'static str, &'static str)] = &[
    ("discord.com", "/channels/@me/"),
    ("web.whatsapp.com", "/"),
    ("web.telegram.org", "/"),
    ("www.messenger.com", "/t/"),
    ("www.instagram.com", "/direct/t/"),
];
pub static REEL: Re = Re::new(r"https://(?:www\.)?instagram\.com/reels?/([\w-]+)/?(?:\?[^ ]*)?", "");
pub static SEND_BUTTON: Re = Re::new(r"send(?: (?:now|message|dm|text))?(?: \(enter\))?", "i");
pub static DIRECT: Re = Re::new("(?:(?:oh|yeah|okay|ok|hey|zephyr|please|just|now|can you|could you|would you|go ahead and|go)[, ]+)*((?:send|message|text|dm|share) .+)", "i");
pub static BUTTONS: &'static [(&'static str, &'static [i64])] = &[
    ("left", &[513, 514, 1]),
    ("right", &[516, 517, 2]),
    ("middle", &[519, 520, 16]),
];
pub static PAIRS: &'static [[&'static str; 2]] = &[["left", "right"], ["up", "down"], ["a", "d"], ["w", "s"]];
pub static GAMES: Re = Re::new(r"(?:javaw?|minecraft\.windows|robloxplayerbeta|osu!|valorant.*|cs2|fortniteclient.*|league of legends|gta5|rocketleague|terraria|factorio|steamwebgame)\.exe", "i");
pub static GAME_FOLDERS: Re = Re::new(r"[\\/](?:steamapps|epic games|riot games|xboxgames|gog galaxy[\\/]games|gog games|battle\.net games|ea games|ubisoft game launcher[\\/]games|itch[\\/]apps|roblox)[\\/]", "i");
pub static LAUNCHERS: Re = Re::new(r"(?:.*launcher.*|steam|steamwebhelper|.*crash.*|.*setup.*|battle\.net|epicgames.*|riotclient.*|wallpaper(?:32|64).*)\.exe", "i");
