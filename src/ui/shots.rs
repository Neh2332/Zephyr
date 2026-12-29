use std::time::Duration;

use egui::{Event, Key, Modifiers, PointerButton, RawInput, Ui, pos2};
use serde_json::json;
use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

use super::bar::{Deed, SHADOW, State, TALL, View, WIDTH};
use super::pane::Face;
use super::paint::theme;
use super::settings::Board;

fn frames(face: &mut Face, size: (f32, f32), scale: f32, events: Vec<Event>, mut ui: impl FnMut(&mut Ui)) {
    let whole = ((size.0 * scale).ceil() as u32, (size.1 * scale).ceil() as u32);
    for (at, events) in [Vec::new(), events, Vec::new()].into_iter().enumerate() {
        face.paint(RawInput { time: Some(at as f64), events, focused: true, ..RawInput::default() }, whole, scale, &mut ui);
    }
}

fn keep(face: &Face, name: &str, back: Color) {
    let Ok(folder) = std::env::var("ZEPHYR_SHOTS") else { return };
    let mut whole = Pixmap::new(face.canvas.width(), face.canvas.height()).unwrap();
    whole.fill(back);
    whole.draw_pixmap(0, 0, face.canvas.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    whole.save_png(std::path::Path::new(&folder).join(format!("{name}.png"))).unwrap();
}

fn view(look: &str) -> View {
    let mut view = View::new(look, "Right Ctrl");
    view.clear = false;
    view.state = State::Ready;
    view
}

fn drawn(view: &mut View, name: &str, events: Vec<Event>) -> f32 {
    let mut face = Face::new(view.theme);
    let size = |view: &View| (WIDTH + 2.0 * SHADOW + 24.0, view.window_height());
    view.wide.jump(view.wanted_width() as f64);
    frames(&mut face, size(view), 1.5, Vec::new(), |ui| view.show(ui));
    view.tall.jump(view.measured as f64);
    view.deeds.clear();
    frames(&mut face, size(view), 1.5, events, |ui| view.show(ui));
    keep(&face, name, if view.theme.dark { Color::from_rgba8(70, 90, 110, 255) } else { Color::from_rgba8(180, 200, 215, 255) });
    view.measured
}

fn click(x: f32, y: f32) -> Vec<Event> {
    let spot = pos2(x, y);
    let press = |pressed| Event::PointerButton { pos: spot, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    vec![Event::PointerMoved(spot), press(true), press(false)]
}

#[test]
fn the_bar_grows_with_what_it_says() {
    let mut view = view("Dark");
    assert_eq!(drawn(&mut view, "bar", Vec::new()), TALL);
    view.say("Opened Spotify and played your liked songs", Some("play my liked songs"), &[], "");
    let said = drawn(&mut view, "bar-reply", Vec::new());
    assert!(said > TALL + 50.0);
    view.questioning = true;
    view.say("Send this to Sam on WhatsApp?", Some("tell Sam I'm late"), &["Yes".into(), "No".into()], "I'm running ten minutes late, sorry!\nSee you soon. مرحبا 你好 😀");
    assert_eq!(view.choices[0].words, "No");
    assert!(drawn(&mut view, "bar-question", Vec::new()) > said + 60.0);
    view.alarm(Some("Call the bank"));
    view.notice("The better speech model is ready");
    view.set_hearing(true);
    drawn(&mut view, "bar-alarm", Vec::new());
}

#[test]
fn a_small_bar_and_a_light_one_can_be_drawn() {
    let mut view = view("Light");
    view.set_hearing(true);
    (0..60).for_each(|at| view.hear(0.1 + 0.1 * (at as f32 * 0.7).sin()));
    drawn(&mut view, "bar-light", Vec::new());
    view.compact = true;
    drawn(&mut view, "bar-small", Vec::new());
    view.talking = true;
    drawn(&mut view, "bar-long", Vec::new());
    assert!(view.wanted_width() < WIDTH);
}

#[test]
fn a_task_is_typed_and_sent() {
    let mut view = view("Dark");
    view.active = true;
    view.want_focus = true;
    let mut face = Face::new(view.theme);
    let size = (WIDTH + 2.0 * SHADOW + 24.0, view.window_height());
    frames(&mut face, size, 1.0, vec![Event::Text("open spotify".into())], |ui| view.show(ui));
    assert_eq!(view.composer, "open spotify");
    let key = |pressed| Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    frames(&mut face, size, 1.0, vec![key(true), key(false)], |ui| view.show(ui));
    assert!(view.deeds.contains(&Deed::Ask("open spotify".into())) && view.composer.is_empty());
}

#[test]
fn a_button_is_clicked_once() {
    let mut view = view("Dark");
    let left = 12.0 + SHADOW;
    drawn(&mut view, "bar-click", click(left + 26.0, SHADOW + 26.0));
    assert_eq!(view.deeds.iter().filter(|one| **one == Deed::Listen).count(), 1);
    drawn(&mut view, "bar-click", click(left + WIDTH - 26.0, SHADOW + 26.0));
    assert!(view.deeds.contains(&Deed::Power));
}

#[test]
fn every_page_can_be_drawn() {
    let agent = crate::agent::tests::spare(&[("theme", json!("Dark")), ("claude", json!("plan"))]);
    let _ = agent.memory.keep("Meetings are on Tuesdays");
    agent.alerts.add(crate::alerts::Alert { text: "Call Sam".into(), at: crate::alerts::now() + chrono::Duration::hours(2), ..Default::default() });
    agent.settings_mut("speak", true.into());
    let mut board = Board::new(agent.clone());
    board.show_plan(json!({"unifiedWindows": {"five_hour": {"utilization": 0.42}, "seven_day": {"utilization": 0.18}}}));
    board.show_account("Using the Max plan Claude Code is signed in to", true);
    for page in crate::tables::settings_window::PAGES {
        board.open(Some(page[0]));
        let mut face = Face::new(theme("Dark"));
        frames(&mut face, (880.0, 700.0), 1.25, Vec::new(), |ui| board.show(ui));
        keep(&face, &format!("page-{}", page[0]), Color::from_rgba8(70, 90, 110, 255));
        assert!(face.canvas.pixel(550, 400).unwrap().alpha() > 100);
        let still = (10..20).map(|at| face.paint(RawInput { time: Some(at as f64), focused: true, events: if at == 10 { vec![Event::PointerMoved(pos2(500.0, 200.0))] } else { Vec::new() }, ..RawInput::default() }, (1100, 875), 1.25, |ui| board.show(ui)).1).last().unwrap();
        assert!(still > Duration::from_millis(400), "{} keeps repainting: {:?}", page[0], face.ctx.repaint_causes());
    }
}
