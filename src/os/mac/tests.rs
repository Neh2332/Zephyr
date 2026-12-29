use std::time::Instant;

use super::*;

#[test]
fn this_mac_can_be_read() {
    let os = Mac::new();
    let screens = os.monitors();
    println!("allowed {:?}, screens {screens:?}", Mac::allowed(false));
    assert_eq!(screens.iter().filter(|one| one.main).count(), 1);
    let start = Instant::now();
    let listed = os.windows();
    println!("{} windows in {:?}", listed.len(), start.elapsed());
    listed.iter().for_each(|one| println!("  {} {:?} {:?}", os.exe(*one), os.title(*one), os.rect(*one)));
    assert!(os.apps().iter().any(|one| one.0 == "Finder"));
    assert!(os.default_browser().ends_with(".exe"));
    let _ = (os.idle(), os.typing(), os.cursor(), os.muted(), os.printer(), os.front());
}

#[test]
fn printed_words_are_read_from_a_picture() {
    let words = "<svg viewBox='0 0 600 160'><rect width='600' height='160' fill='white'/><text x='30' y='100' font-size='64' font-family='Arial'>Hello Zephyr</text></svg>";
    let picture = crate::pictures::render(words, (600, 160)).unwrap();
    let start = Instant::now();
    let lines = Mac::new().read_words(&picture);
    println!("read in {:?}", start.elapsed());
    let said: Vec<&str> = lines.iter().flatten().map(|one| one.0.as_str()).collect();
    assert_eq!(said, ["Hello", "Zephyr"]);
}

#[test]
#[ignore = "needs Accessibility and Screen Recording access"]
fn text_edit_can_be_used() {
    let os = Mac::new();
    assert_eq!(Mac::allowed(false), (true, true));
    let path = std::env::temp_dir().join("zephyr test.txt");
    std::fs::write(&path, "one").unwrap();
    said("open", &["-a", "TextEdit", &path.to_string_lossy()]).unwrap();
    let start = Instant::now();
    let window = loop {
        if let Some(found) = os.windows().into_iter().find(|one| os.title(*one).contains("zephyr test")) {
            break found;
        }
        assert!(start.elapsed().as_secs() < 15);
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    os.raise(window);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(os.front(), window);
    let field = os.read(window).into_iter().find(|raw| raw.kind == "edit").unwrap();
    assert_eq!(field.value, "one");
    field.node.as_ref().unwrap().focus();
    os.keys(&[Key::Down(17), Key::Down(65), Key::Up(65), Key::Up(17)]);
    os.keys(&"Zoë ok".chars().map(Key::Letter).collect::<Vec<_>>());
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(field.node.as_ref().unwrap().value(), "Zoë ok");
    let rect = os.rect(window).unwrap();
    let picture = os.portrait(window).unwrap();
    assert_eq!((picture.wide as i32, picture.tall as i32), (rect.2 - rect.0, rect.3 - rect.1));
    assert!(os.grab(os.monitors()[0].rect).is_some());
}
