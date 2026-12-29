mod app;
pub mod bar;
pub mod motion;
pub mod over;
pub mod paint;
pub mod pane;
pub mod present;
pub mod raster;
pub mod settings;
#[cfg(test)]
mod shots;
#[cfg(all(test, windows))]
mod smooth;
pub mod tray;
pub mod widgets;

pub use app::run;

pub enum Wake {
    Tell(crate::tell::Tell),
    Access(egui_winit::accesskit_winit::Event),
    Tray(tray::Pick),
    Word(String),
    Summon,
    Frame,
}

impl From<egui_winit::accesskit_winit::Event> for Wake {
    fn from(event: egui_winit::accesskit_winit::Event) -> Self {
        Self::Access(event)
    }
}
