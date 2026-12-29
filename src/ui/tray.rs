use egui::Rect;
use egui_winit::winit::event_loop::EventLoopProxy;

use super::Wake;
use super::paint::app_icon;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    Open,
    Listen,
    Call,
    Mind,
    Type,
    Hide,
    Stop,
    Settings,
    Usage,
    Home,
    Update,
    Startup,
    Quit,
}

#[cfg(not(target_os = "linux"))]
const ALL: [Pick; 13] = [Pick::Open, Pick::Listen, Pick::Call, Pick::Mind, Pick::Type, Pick::Hide, Pick::Stop, Pick::Settings, Pick::Usage, Pick::Home, Pick::Update, Pick::Startup, Pick::Quit];

#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub text: String,
    pub key: String,
    pub pick: Option<Pick>,
    pub enabled: bool,
    pub picture: &'static str,
    pub checked: Option<bool>,
}

impl Line {
    pub fn new(text: &str, pick: Pick, picture: &'static str) -> Self {
        Self { text: text.into(), key: String::new(), pick: Some(pick), enabled: true, picture, checked: None }
    }

    pub fn words(text: &str) -> Self {
        Self { pick: None, enabled: false, ..Self::new(text, Pick::Open, "") }
    }

    pub fn gap() -> Self {
        Self::words("")
    }

    pub fn key(self, key: &str) -> Self {
        Self { key: key.into(), ..self }
    }

    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }

    fn said(&self) -> String {
        if self.key.is_empty() { self.text.clone() } else { format!("{}   {}", self.text, self.key) }
    }
}

fn plain(picture: &tiny_skia::Pixmap) -> Vec<u8> {
    picture.pixels().iter().map(|one| one.demultiply()).flat_map(|one| [one.red(), one.green(), one.blue(), one.alpha()]).collect()
}

fn send(wake: &EventLoopProxy<Wake>, pick: Pick) {
    let _ = wake.send_event(Wake::Tray(pick));
}

#[cfg(not(target_os = "linux"))]
mod kind {
    use tray_icon::menu::{CheckMenuItem, IconMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    use super::*;

    pub struct Tray {
        icon: Option<TrayIcon>,
        lines: Vec<Line>,
        tip: String,
    }

    impl Tray {
        pub fn new(wake: EventLoopProxy<Wake>) -> Self {
            let menu = wake.clone();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
                if let Some(pick) = ALL.iter().find(|one| format!("{one:?}") == event.id.0) {
                    send(&menu, *pick);
                }
            })));
            TrayIconEvent::set_event_handler(Some(move |event| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                    send(&wake, Pick::Open);
                }
            }));
            let picture = app_icon(64);
            let icon = Icon::from_rgba(plain(&picture), 64, 64).ok();
            let mut made = TrayIconBuilder::new().with_tooltip("Zephyr").with_menu_on_left_click(false);
            if let Some(icon) = icon {
                made = made.with_icon(icon);
            }
            let icon = made.build().inspect_err(|error| eprintln!("The tray icon couldn't be shown: {error}")).ok();
            Self { icon, lines: Vec::new(), tip: String::new() }
        }

        pub fn update(&mut self, lines: Vec<Line>, tip: &str) {
            let Some(icon) = &self.icon else { return };
            if tip != self.tip {
                let _ = icon.set_tooltip(Some(tip));
                self.tip = tip.into();
            }
            if lines != self.lines {
                icon.set_menu(Some(Box::new(menu(&lines))));
                self.lines = lines;
            }
        }

        pub fn spot(&self, scale: f32) -> Option<Rect> {
            let held = self.icon.as_ref()?.rect()?;
            let by = if cfg!(target_os = "macos") { scale } else { 1.0 };
            let (at, size) = (held.position, held.size);
            Some(Rect::from_min_size(egui::pos2(at.x as f32 / by, at.y as f32 / by), egui::vec2(size.width as f32 / by, size.height as f32 / by))).filter(|rect| rect.area() > 1.0)
        }
    }

    fn menu(lines: &[Line]) -> Menu {
        let made = Menu::new();
        for line in lines {
            let id = line.pick.map_or(String::new(), |pick| format!("{pick:?}"));
            let picture = || super::super::paint::drawn(line.picture, *super::super::paint::WARM, 32).and_then(|one| tray_icon::menu::Icon::from_rgba(plain(&one), 32, 32).ok());
            let item: Box<dyn IsMenuItem> = if line.text.is_empty() {
                Box::new(PredefinedMenuItem::separator())
            } else if let Some(on) = line.checked {
                Box::new(CheckMenuItem::with_id(id, line.said(), line.enabled, on, None))
            } else if line.picture.is_empty() {
                Box::new(MenuItem::with_id(id, line.said(), line.enabled, None))
            } else {
                Box::new(IconMenuItem::with_id(id, line.said(), line.enabled, picture(), None))
            };
            let _ = made.append(&*item);
        }
        made
    }
}

#[cfg(target_os = "linux")]
mod kind {
    use ksni::blocking::{Handle, TrayMethods};
    use ksni::menu::{CheckmarkItem, StandardItem};
    use ksni::{Icon, MenuItem};

    use super::*;

    struct Held {
        lines: Vec<Line>,
        tip: String,
        wake: EventLoopProxy<Wake>,
    }

    impl ksni::Tray for Held {
        fn id(&self) -> String {
            "zephyr".into()
        }
        fn title(&self) -> String {
            "Zephyr".into()
        }
        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip { title: self.tip.clone(), ..Default::default() }
        }
        fn icon_pixmap(&self) -> Vec<Icon> {
            [22, 32, 64].map(|side| Icon { width: side, height: side, data: plain(&app_icon(side as u32)).as_chunks::<4>().0.iter().flat_map(|one| [one[3], one[0], one[1], one[2]]).collect() }).into()
        }
        fn activate(&mut self, _: i32, _: i32, _: Option<String>) {
            send(&self.wake, Pick::Open);
        }
        fn menu(&self) -> Vec<MenuItem<Self>> {
            self.lines.iter().map(|line| {
                let pick = line.pick;
                let act = Box::new(move |held: &mut Self, _| {
                    if let Some(pick) = pick {
                        send(&held.wake, pick);
                    }
                });
                if line.text.is_empty() {
                    MenuItem::Separator
                } else if let Some(on) = line.checked {
                    CheckmarkItem { label: line.said(), enabled: line.enabled, checked: on, activate: act, ..Default::default() }.into()
                } else {
                    let data = super::super::paint::drawn(line.picture, *super::super::paint::WARM, 32).and_then(|one| one.encode_png().ok()).unwrap_or_default();
                    StandardItem { label: line.said(), enabled: line.enabled, icon_data: data, activate: act, ..Default::default() }.into()
                }
            }).collect()
        }
    }

    pub struct Tray {
        handle: Option<Handle<Held>>,
        lines: Vec<Line>,
        tip: String,
    }

    impl Tray {
        pub fn new(wake: EventLoopProxy<Wake>) -> Self {
            let held = Held { lines: Vec::new(), tip: "Zephyr".into(), wake };
            let handle = held.assume_sni_available(true).spawn().inspect_err(|error| eprintln!("The tray icon couldn't be shown: {error}")).ok();
            Self { handle, lines: Vec::new(), tip: String::new() }
        }

        pub fn update(&mut self, lines: Vec<Line>, tip: &str) {
            let Some(handle) = &self.handle else { return };
            if lines != self.lines || tip != self.tip {
                (self.lines, self.tip) = (lines, tip.into());
                let (lines, tip) = (self.lines.clone(), self.tip.clone());
                handle.update(move |held| (held.lines, held.tip) = (lines, tip));
            }
        }

        pub fn spot(&self, _scale: f32) -> Option<Rect> {
            None
        }
    }
}

pub use kind::Tray;
