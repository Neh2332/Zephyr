use std::process::{Child, Command};
use std::time::Instant;

use super::*;

struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const FORM: &str = r#"
import gi, sys
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk
window = Gtk.Window(title='Zephyr form')
window.set_default_size(420, 260)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
entry = Gtk.Entry(); entry.set_placeholder_text('Name')
secret = Gtk.Entry(); secret.set_visibility(False); secret.set_text('hidden')
label = Gtk.Label(label='Nothing yet')
button = Gtk.Button(label='Greet')
button.connect('clicked', lambda *_: label.set_text('Hello ' + entry.get_text()))
check = Gtk.CheckButton(label='Loud')
for one in (entry, secret, button, check, label): box.pack_start(one, False, False, 0)
window.add(box); window.connect('destroy', Gtk.main_quit); window.show_all(); Gtk.main()
"#;

fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(start.elapsed() < Duration::from_secs(8), "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(60));
    }
}

fn tap(os: &Linux, window: Window, spot: Spot) {
    let target = Target { window, ..Default::default() };
    os.mouse(target, Mouse::Move { held: None }, spot, &[]);
    os.mouse(target, Mouse::Down { button: Button::Left, again: false }, spot, &[]);
    os.mouse(target, Mouse::Up { button: Button::Left }, spot, &[]);
}

#[test]
#[ignore = "needs a Linux desktop"]
fn a_real_app_can_be_read_and_used() {
    let os = Linux::new().expect("a desktop");
    println!("wayland: {}", os.desk.wayland());
    let _app = App(Command::new("python3").args(["-c", FORM]).spawn().unwrap());
    let window = until("the window", || os.windows().into_iter().find(|one| os.title(*one) == "Zephyr form"));
    os.raise(window);
    until("the front", || (os.front() == window).then_some(()));
    let find = |kind: &str, name: &str| os.read(window).into_iter().find(|raw| raw.kind == kind && raw.name.contains(name));
    let button = until("the button", || find("button", "Greet"));
    let start = Instant::now();
    let all = os.read(window);
    println!("{} things in {:?}", all.len(), start.elapsed());
    all.iter().for_each(|raw| println!("  {} {:?} {:?} {:?} password {}", raw.kind, raw.name, raw.value, raw.rect, raw.password));
    let edge = os.rect(window).unwrap();
    println!("window {edge:?}, exe {}, screens {:?}", os.exe(window), os.monitors());
    assert!(all.iter().all(|raw| crate::marks::inside(raw.rect, (edge.0 - 2, edge.1 - 2, edge.2 + 2, edge.3 + 2))));
    assert!(all.iter().filter(|raw| raw.password).all(|raw| raw.value.is_empty()));
    let entry = all.iter().find(|raw| raw.kind == "edit" && !raw.password).unwrap();
    let home = os.cursor();
    tap(&os, window, crate::marks::middle_of(entry.rect));
    assert_eq!(os.cursor(), home);
    until("the focus", || os.focus().filter(|node| node.kind() == "edit"));
    os.keys(&"Zoë ok".chars().map(Key::Letter).collect::<Vec<_>>());
    let node = entry.node.clone().unwrap();
    until("the typing", || (node.value() == "Zoë ok").then_some(()));
    os.keys(&[Key::Down(17), Key::Down(65), Key::Up(65), Key::Up(17)]);
    os.keys(&"Привет, A!".chars().map(Key::Letter).collect::<Vec<_>>());
    let start = Instant::now();
    while node.value() != "Привет, A!" && start.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("typed over: {:?}", node.value());
    assert_eq!(node.value(), "Привет, A!");
    assert!(node.set_value("Ann"));
    assert_eq!(os.node_at(crate::marks::middle_of(button.rect)).unwrap().name().as_deref(), Some("Greet"));
    assert_eq!(os.at(crate::marks::middle_of(button.rect)).1, window);
    tap(&os, window, crate::marks::middle_of(button.rect));
    until("the greeting", || find("text", "Hello Ann"));
    let check = find("checkbox", "Loud").unwrap();
    assert_eq!(check.toggled, Some(false));
    assert!(check.node.as_ref().unwrap().act(Act::Toggle));
    until("the tick", || (check.node.as_ref().unwrap().toggled() == Some(true)).then_some(()));
    let start = Instant::now();
    let picture = os.portrait(window).expect("a portrait");
    println!("portrait {}x{} in {:?}", picture.wide, picture.tall, start.elapsed());
    assert_eq!((picture.wide as i32, picture.tall as i32), (edge.2 - edge.0, edge.3 - edge.1));
    let start = Instant::now();
    let screen = os.monitors()[0].rect;
    let picture = os.grab(screen).expect("a screen");
    println!("screen {}x{} in {:?}", picture.wide, picture.tall, start.elapsed());
    assert_eq!(picture.wide as i32, screen.2 - screen.0);
    assert!(os.set_clipboard("kept") && os.clipboard() == "kept");
    let lent = os.lend(&Frame::filled(8, 8, [1, 2, 3])).unwrap();
    assert_eq!(os.clipboard(), "");
    drop(lent);
    assert_eq!(os.clipboard(), "kept");
    let place = (60, 70, 560, 420);
    os.place(window, place);
    until("the move", || os.rect(window).filter(|now| (now.0 - 60).abs() < 3 && (now.1 - 70).abs() < 3 && (now.2 - 560).abs() < 3));
    os.close(window);
    until("the close", || (!os.exists(window)).then_some(()));
    println!("{} apps, browser {:?}, idle {:.1}", os.apps().len(), os.default_browser(), os.idle());
}

#[test]
fn desktop_entries_are_understood() {
    let entry = |path: &str, text: &str| apps::Entry::parse(Path::new(path), text).unwrap();
    let chrome = entry("/x/com.google.Chrome.desktop", "[Desktop Entry]\nName=Google Chrome\nExec=/usr/bin/flatpak run --branch=stable com.google.Chrome %U\n\n[Desktop Action new]\nName=New");
    assert_eq!((chrome.get("Name"), chrome.exe().as_str()), ("Google Chrome", "chrome.exe"));
    let snap = entry("/x/firefox_firefox.desktop", "[Desktop Entry]\nName=Firefox\nExec=env BAMF=1 /snap/bin/firefox %u");
    assert_eq!(snap.exe(), "firefox.exe");
    assert_eq!(entry("/x/gimp.desktop", "[Desktop Entry]\nName=GIMP\nExec=gimp-2.10 %U").exe(), "gimp-2.10.exe");
    assert_eq!(apps::folder_of("file:///home/a/My%20Files"), Some("/home/a/My Files".into()));
}
