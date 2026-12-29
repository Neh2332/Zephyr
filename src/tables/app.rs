pub static VERSION: &'static str = "1.0.0";
pub static ESC: i64 = 27;
pub static WELCOME: &'static [(&'static str, &'static str)] = &[
    ("1", "Updated"),
    ("failed", "The update didn't work, so the version before is back"),
];
pub static CALLS: &'static [(&'static str, &'static str)] = &[
    ("settings", "ZephyrSettings"),
    ("quit", "ZephyrQuit"),
];
pub static STARTED: &'static str = "ZephyrStarted";
pub static MIC_TROUBLE: &'static str = "The microphone didn't work. Pick another one in settings, or check Windows Settings, Privacy, Microphone";
pub static ONCE: i64 = 16384;
pub static SPACE: i64 = 32;
pub static WM_HOTKEY: i64 = 786;
pub static SPEEDS: &'static [(&'static str, f64)] = &[
    ("Deliberate", 2.0),
    ("Balanced", 1.0),
    ("Fast", 0.35),
];
