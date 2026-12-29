pub static KEY_NAME: &'static str = "Zephyr Claude API key";
pub static RUN_KEY: &'static str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub static SILENCE: &'static [(&'static str, f64)] = &[
    ("Quick", 0.55),
    ("Normal", 0.8),
    ("Patient", 1.4),
];
pub static TALK_KEYS: &'static [(&'static str, i64)] = &[
    ("Right Ctrl", 163),
    ("Right Alt", 165),
    ("F8", 119),
    ("F9", 120),
];
pub static SHORTCUTS: &'static [(&'static str, i64)] = &[
    ("Ctrl+Shift+Space", 6),
    ("Ctrl+Alt+Space", 3),
];
pub static SPEEDS: &'static [&'static str] = &["Deliberate", "Balanced", "Fast"];
pub static HEARING: &'static [&'static str] = &["Best", "Light"];
pub static SCREENSHOTS: &'static [&'static str] = &["When needed", "Always"];
