pub static ACCENT: &'static str = "#e07a53";
pub static BRIGHT: &'static str = "#ff9d72";
pub static ON_ACCENT: &'static str = "#24110a";
pub static THEMES: &'static [(&'static str, &'static [(&'static str, &'static str)])] = &[
    ("Dark", &[
    ("base", "#1f1a18"),
    ("glass", "#b31a1412"),
    ("sheen", "#1cffffff"),
    ("rim", "#6bfff0e6"),
    ("glow", "#2effffff"),
    ("raised", "#17ffffff"),
    ("press", "#2bffffff"),
    ("line", "#1cffe9dd"),
    ("text", "#fbf7f4"),
    ("second", "#e6dcd6"),
    ("muted", "#cbbfb8"),
    ("faint", "#978b84"),
    ("strong", "#ffb596"),
    ("accent", "#e07a53"),
    ("bright", "#ff9d72"),
]),
    ("Light", &[
    ("base", "#fbf7f3"),
    ("glass", "#c4fdf9f5"),
    ("sheen", "#80ffffff"),
    ("rim", "#e6ffffff"),
    ("glow", "#b3ffffff"),
    ("raised", "#0f3a1c0c"),
    ("press", "#1f3a1c0c"),
    ("line", "#213a1c0c"),
    ("text", "#1e1512"),
    ("second", "#43352f"),
    ("muted", "#57463e"),
    ("faint", "#95867e"),
    ("strong", "#8a3312"),
    ("accent", "#e8895f"),
    ("bright", "#e0703f"),
]),
];
pub static ICONS: &'static [(&'static str, &'static str)] = &[
    ("mic", r#"<path d="M12 19v3"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><rect x="9" y="2" width="6" height="13" rx="3"/>"#),
    ("stop", r#"<rect x="6" y="6" width="12" height="12" rx="2"/>"#),
    ("close", r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#),
    ("send", r#"<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>"#),
    ("settings", r#"<path d="M4 8h10M18 8h2M4 16h2M10 16h10"/><circle cx="16" cy="8" r="2"/><circle cx="8" cy="16" r="2"/>"#),
    ("screen", r#"<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8M12 17v4"/>"#),
    ("memory", r#"<path d="M6 3h12a1 1 0 0 1 1 1v17l-7-4-7 4V4a1 1 0 0 1 1-1z"/>"#),
    ("usage", r#"<path d="M4 20V10M12 20V4M20 20v-7"/>"#),
    ("account", r#"<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>"#),
    ("keyboard", r#"<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8"/>"#),
    ("power", r#"<path d="M12 3v9"/><path d="M6.3 7a8 8 0 1 0 11.4 0"/>"#),
    ("check", r#"<path d="m5 12 5 5L20 7"/>"#),
    ("home", r#"<path d="M5 4h14"/><path d="m6 14 6-6 6 6"/><path d="M12 8v12"/>"#),
    ("minimize", r#"<path d="M6 12h12"/>"#),
    ("call", r#"<path d="M6.6 3.5h2.6l1.5 4.3-2 1.5a12 12 0 0 0 6 6l1.5-2 4.3 1.5v2.6a2.6 2.6 0 0 1-2.8 2.6A16.7 16.7 0 0 1 4 6.3a2.6 2.6 0 0 1 2.6-2.8z"/>"#),
    ("mind", r#"<path d="M12 18V5"/><path d="M15 13a4.17 4.17 0 0 1-3-4 4.17 4.17 0 0 1-3 4"/><path d="M17.6 6.5A3 3 0 1 0 12 5a3 3 0 1 0-5.6 1.5"/><path d="M18 5.1a4 4 0 0 1 2.5 5.8"/><path d="M18 18a4 4 0 0 0 2-7.5"/><path d="M20 17.5A4 4 0 1 1 12 18a4 4 0 1 1-8-.5"/><path d="M6 18a4 4 0 0 1-2-7.5"/><path d="M6 5.1a4 4 0 0 0-2.5 5.8"/>"#),
    ("bell", r#"<path d="M6 9a6 6 0 0 1 12 0c0 6 2.5 7 2.5 7h-17S6 15 6 9z"/><path d="M10 20a2.2 2.2 0 0 0 4 0"/>"#),
    ("history", r#"<path d="M3.5 12a8.5 8.5 0 1 0 2.6-6.1L3.5 8.5"/><path d="M3.5 4v4.5H8"/><path d="M12 7.5V12l3 2"/>"#),
    ("back", r#"<path d="m14.5 6-6 6 6 6"/>"#),
    ("next", r#"<path d="m9.5 6 6 6-6 6"/>"#),
    ("down", r#"<path d="m6 9 6 6 6-6"/>"#),
];
pub static FONT: &'static str = "font-family: 'Inter', 'Segoe UI'";
pub static SHAPE: (&'static [f64], &'static [f64], (f64, i64)) = (&[7.6, 20.4], &[10.6, 12.3], (18.6, 9));
pub static FADE: f64 = 0.5;
pub static ARRIVE: f64 = 0.45;
pub static TUBE: i64 = 6;
pub static HALO: i64 = 20;
pub static PASSING_BY: &'static [&'static str] = &["#32768", "tooltips_class32"];
pub static FLOATING: i64 = 2361355;
