use std::sync::LazyLock;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Duration;

use egui_winit::winit::event_loop::EventLoopProxy;

use super::Wake;

pub static LIVELY: LazyLock<bool> = LazyLock::new(lively);

#[cfg(windows)]
fn lively() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
    let mut on = 1i32;
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    on != 0
}

#[cfg(target_os = "macos")]
fn lively() -> bool {
    !objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(target_os = "linux")]
fn lively() -> bool {
    let said = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "enable-animations"]).output();
    !said.is_ok_and(|said| said.stdout.starts_with(b"false"))
}

pub struct Spring {
    pub value: f64,
    pub goal: f64,
    speed: f64,
}

impl Spring {
    pub fn new(value: f64) -> Self {
        Self { value, goal: value, speed: 0.0 }
    }

    pub fn jump(&mut self, value: f64) {
        *self = Self::new(value);
    }

    pub fn aim(&mut self, goal: f64, at_once: bool) {
        if at_once || !*LIVELY { self.jump(goal) } else { self.goal = goal }
    }

    pub fn moving(&self) -> bool {
        self.value != self.goal
    }

    pub fn step(&mut self, mut seconds: f64) -> bool {
        while seconds > 0.0 && self.moving() {
            let slice = seconds.min(0.004);
            self.speed += ((self.goal - self.value) * 420.0 - self.speed * 34.0) * slice;
            self.value += self.speed * slice;
            seconds -= slice;
            if (self.goal - self.value).abs() < 0.004 * self.goal.abs().max(1.0) && self.speed.abs() < 6.0 {
                self.jump(self.goal);
            }
        }
        self.moving()
    }
}

pub struct Beat {
    ask: SyncSender<()>,
    asked: bool,
}

impl Beat {
    pub fn new(wake: EventLoopProxy<Wake>) -> Self {
        let (ask, asks) = sync_channel(1);
        std::thread::spawn(move || {
            while asks.recv().is_ok() {
                next_frame();
                if wake.send_event(Wake::Frame).is_err() {
                    return;
                }
            }
        });
        Self { ask, asked: false }
    }

    pub fn came(&mut self) {
        self.asked = false;
    }

    pub fn now(&self) -> bool {
        !self.asked
    }

    pub fn again(&mut self) {
        self.asked = self.asked || self.ask.try_send(()).is_ok();
    }
}

fn next_frame() {
    #[cfg(windows)]
    if unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }.is_ok() {
        return;
    }
    std::thread::sleep(Duration::from_millis(7));
}

pub fn smooth(part: f64) -> f64 {
    let part = part.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spring_settles_on_its_goal() {
        let mut spring = Spring::new(52.0);
        spring.goal = 180.0;
        let mut steps = 0;
        while spring.step(0.007) {
            steps += 1;
            assert!(steps < 200 && spring.value > 40.0 && spring.value < 200.0);
        }
        assert_eq!(spring.value, 180.0);
        assert!(steps > 10);
    }
}
