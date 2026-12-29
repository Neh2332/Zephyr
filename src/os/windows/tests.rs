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

#[test]
#[ignore = "opens an invisible window on every monitor and touches the real volume"]
fn a_maximized_window_changes_monitor_and_the_volume_reads_back() {
    use ::windows::Win32::Foundation::COLORREF;
    use ::windows::Win32::UI::WindowsAndMessaging::*;
    use ::windows::core::w;
    let level = super::office::loudness().unwrap();
    assert!(super::office::set_loudness(level) && super::office::loudness() == Some(level));
    let among = super::win::monitors();
    let [one, two] = among[..2] else { panic!() };
    let held = unsafe { CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("Static"), w!("Zephyr test"), WS_OVERLAPPEDWINDOW, one.work.0 + 50, one.work.1 + 50, 600, 400, None, None, None, None) }.unwrap();
    unsafe { SetLayeredWindowAttributes(held, COLORREF(0), 0, LWA_ALPHA) }.unwrap();
    let _ = unsafe { ShowWindow(held, SW_SHOWNOACTIVATE) };
    let _ = unsafe { ShowWindow(held, SW_MAXIMIZE) };
    let window = held.0 as crate::os::Window;
    let inside = |monitor: &crate::monitors::Monitor| super::win::rect(window).is_some_and(|rect| (monitor.rect.0..monitor.rect.2).contains(&((rect.0 + rect.2) / 2)) && (monitor.rect.1..monitor.rect.3).contains(&((rect.1 + rect.3) / 2)));
    let start = inside(&one);
    let mut landed = Vec::new();
    for (from, to) in [(&one, &two), (&two, &one), (&one, &two)] {
        super::win::move_maximized(window, from, to);
        landed.push(inside(to) && super::win::placement(window).unwrap().maximized);
    }
    let _ = unsafe { ShowWindow(held, SW_SHOWNOACTIVATE) };
    let edges = super::win::margin(window);
    println!("edges {edges:?}, microphone in use {}", super::office::microphone_shared());
    let _ = unsafe { DestroyWindow(held) };
    assert!(start && landed == [true; 3], "{start} {landed:?}");
}
