use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui_winit::winit::application::ApplicationHandler;
use egui_winit::winit::event::WindowEvent;
use egui_winit::winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use egui_winit::winit::platform::windows::EventLoopBuilderExtWindows;
use egui_winit::winit::window::WindowId;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect};
use windows::core::w;

use super::Wake;
use super::motion::Beat;
use super::over::Pointer;

struct Only {
    wake: EventLoopProxy<Wake>,
    pointer: Pointer,
    beat: Beat,
    done: Arc<AtomicBool>,
    began: Instant,
    moves: usize,
}

const STOPS: [(f64, f64); 4] = [(-300.0, 900.0), (-1700.0, 300.0), (-400.0, 400.0), (-1500.0, 1000.0)];

impl ApplicationHandler<Wake> for Only {
    fn resumed(&mut self, _: &ActiveEventLoop) {}
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    fn user_event(&mut self, _: &ActiveEventLoop, _: Wake) {
        self.beat.came();
    }
    fn about_to_wait(&mut self, on: &ActiveEventLoop) {
        if self.began.elapsed() > Duration::from_millis(900) * self.moves as u32 {
            if self.moves == STOPS.len() {
                self.done.store(true, Ordering::Relaxed);
                return on.exit();
            }
            self.pointer.travel(STOPS[self.moves], 0.7, false);
            self.moves += 1;
        }
        if self.beat.now() && self.pointer.tick(&self.wake, on, super::paint::theme("dark"), |_| 1.0, 1.0) {
            self.beat.again();
        }
        on.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(5)));
    }
}

#[test]
#[ignore = "moves the pointer on the left monitor"]
fn the_pointer_moves_on_every_frame() {
    let done = Arc::new(AtomicBool::new(false));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (over, list) = (done.clone(), seen.clone());
    let watch = std::thread::spawn(move || {
        while !over.load(Ordering::Relaxed) {
            let _ = unsafe { DwmFlush() };
            let mut rect = RECT::default();
            if let Ok(found) = unsafe { FindWindowW(None, w!("Zephyr pointer")) }
                && unsafe { GetWindowRect(found, &mut rect) }.is_ok()
            {
                list.lock().unwrap().push((rect.left as f64, rect.top as f64));
            }
        }
    });
    let events = EventLoop::<Wake>::with_user_event().with_any_thread(true).build().unwrap();
    let wake = events.create_proxy();
    events.run_app(&mut Only { beat: Beat::new(wake.clone()), wake, pointer: Pointer::new((-1700.0, 900.0)), done, began: Instant::now(), moves: 0 }).unwrap();
    watch.join().unwrap();
    let steps: Vec<f64> = seen.lock().unwrap().windows(2).map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1)).collect();
    let (mut stalls, mut jolts, mut busy) = (0, 0, 0);
    for three in steps.windows(3) {
        let around = (three[0] + three[2]) / 2.0;
        if around > 6.0 {
            busy += 1;
            stalls += (three[1] < around * 0.5) as usize;
            jolts += (three[1] > around * 1.5) as usize;
        }
    }
    println!("{busy} fast frames, {stalls} stalled, {jolts} jumped");
    assert!(busy > 100 && (stalls + jolts) * 20 < busy, "{busy} fast frames, {stalls} stalled, {jolts} jumped");
}
