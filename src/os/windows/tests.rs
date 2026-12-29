use super::*;

#[test]
fn this_pc_can_be_read() {
    let os = Windows::new();
    let screens = os.monitors();
    assert!(screens.iter().filter(|one| one.main).count() == 1);
    assert_eq!(os.role(os.desktop()), Role::Desktop);
    assert!(os.taskbars().iter().all(|bar| os.role(*bar) == Role::Taskbar && os.exe(*bar) == "explorer.exe"));
    let start = Instant::now();
    let listed = os.windows();
    println!("{} windows in {:?}", listed.len(), start.elapsed());
    for window in &listed {
        assert!(os.exists(*window) && !os.title(*window).is_empty());
    }
    let start = Instant::now();
    let bar = os.read(os.taskbars()[0]);
    println!("taskbar: {} things in {:?}", bar.len(), start.elapsed());
    assert!(bar.iter().any(|raw| raw.kind == "button" && !raw.name.is_empty() && !raw.key.is_empty()));
    let button = bar.iter().find(|raw| raw.kind == "button").unwrap();
    assert_eq!(button.node.as_ref().unwrap().rect(), Some(button.rect));
    let start = Instant::now();
    let main = screens.iter().find(|one| one.main).unwrap().rect;
    let picture = os.grab(main).unwrap();
    println!("screen {}x{} in {:?}", picture.wide, picture.tall, start.elapsed());
    assert_eq!((picture.wide as i32, picture.tall as i32), (main.2 - main.0, main.3 - main.1));
    assert!(os.default_browser().ends_with(".exe"));
    let start = Instant::now();
    let apps = os.apps();
    println!("{} apps in {:?}", apps.len(), start.elapsed());
    assert!(apps.len() > 10 && apps.iter().all(|one| !one.0.is_empty()));
    let _ = (os.muted(), os.idle(), os.typing(), os.sessions(), os.printer(), os.cursor());
}

#[test]
fn printed_words_are_read_from_a_picture() {
    let words = "<svg viewBox='0 0 600 160'><rect width='600' height='160' fill='white'/><text x='30' y='100' font-size='64' font-family='Arial'>Hello Zephyr</text></svg>";
    let picture = crate::pictures::render(words, (600, 160)).unwrap();
    let start = Instant::now();
    let lines = Windows::new().read_words(&picture);
    println!("read in {:?}", start.elapsed());
    let said: Vec<&str> = lines.iter().flatten().map(|one| one.0.as_str()).collect();
    assert_eq!(said, ["Hello", "Zephyr"]);
}
