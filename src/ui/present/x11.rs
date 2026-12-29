use std::sync::OnceLock;

use egui::Rect;
use egui_winit::winit;
use tiny_skia::Pixmap;
use winit::platform::x11::{WindowAttributesExtX11, WindowType};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{AtomEnum, ChangeWindowAttributesAux, ClipOrdering, ConfigureWindowAux, ConnectionExt as _, CreateGCAux, ImageFormat, PropMode, Rectangle, StackMode, VisualClass};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::marks::Spot;
use crate::ui::pane::Kind;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _GTK_FRAME_EXTENTS,
        _NET_WM_CM_S0,
        _NET_WM_USER_TIME,
        WM_HINTS,
    }
}

struct Link {
    line: RustConnection,
    atoms: Atoms,
    visual: u32,
}

fn link() -> Option<&'static Link> {
    static MADE: OnceLock<Option<Link>> = OnceLock::new();
    MADE.get_or_init(|| {
        let (line, screen) = RustConnection::connect(None).ok()?;
        let deep = line.setup().roots.get(screen)?.allowed_depths.iter().find(|one| one.depth == 32)?;
        let visual = deep.visuals.iter().find(|one| one.class == VisualClass::TRUE_COLOR && one.red_mask == 0xFF_0000)?.visual_id;
        let atoms = Atoms::new(&line).ok()?.reply().ok()?;
        Some(Link { line, atoms, visual })
    })
    .as_ref()
}

pub fn clear_glass() -> bool {
    false
}

type Part = (i16, i16, u16, u16);

#[derive(Clone, Copy)]
struct Sheet {
    pixmap: u32,
    gc: u32,
    size: (u32, u32),
}

pub struct Present {
    link: &'static Link,
    id: u32,
    kind: Kind,
    sheet: Option<Sheet>,
    shape: Option<Vec<Part>>,
    blended: bool,
}

fn solid(canvas: &Pixmap) -> Vec<Part> {
    let mut found: Vec<Part> = Vec::new();
    for (y, row) in canvas.data().chunks_exact(canvas.width() as usize * 4).enumerate() {
        let filled = |one: &[u8]| one[3] >= 128;
        let Some(first) = row.chunks_exact(4).position(filled) else { continue };
        let last = row.chunks_exact(4).rposition(filled).unwrap_or(first);
        let (x, width) = (first as i16, (last - first + 1) as u16);
        match found.last_mut().filter(|one| (one.0, one.2) == (x, width) && one.1 as usize + one.3 as usize == y) {
            Some(above) => above.3 += 1,
            None => found.push((x, y as i16, width, 1)),
        }
    }
    found
}

impl Present {
    fn loose(kind: Kind) -> bool {
        matches!(kind, Kind::Float | Kind::Card)
    }

    pub fn wanted(look: WindowAttributes, kind: Kind) -> WindowAttributes {
        let look = look.with_resizable(true).with_name("zephyr", "Zephyr").with_override_redirect(Self::loose(kind));
        let look = if kind == Kind::Bar { look.with_x11_window_type(vec![WindowType::Utility]) } else { look };
        match link() {
            Some(held) => look.with_x11_visual(held.visual),
            None => look,
        }
    }

    pub fn new(window: &Window, kind: Kind) -> Result<Self, String> {
        let link = link().ok_or("This screen can't show see-through windows")?;
        let id = match window.window_handle().map_err(|error| error.to_string())?.as_raw() {
            RawWindowHandle::Xlib(held) => held.window as u32,
            RawWindowHandle::Xcb(held) => held.window.get(),
            _ => return Err("The window has no handle".into()),
        };
        let blended = link.line.get_selection_owner(link.atoms._NET_WM_CM_S0).ok().and_then(|held| held.reply().ok()).is_some_and(|held| held.owner != 0);
        let mut made = Self { link, id, kind, sheet: None, shape: None, blended };
        link.line.get_geometry(id).map_err(|error| error.to_string())?.reply().map_err(|error| error.to_string())?;
        if kind == Kind::Float {
            let _ = link.line.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, id, 0, 0, &[]);
        }
        if !Self::loose(kind) {
            let around = (if kind == Kind::Bar { crate::ui::bar::SHADOW } else { crate::ui::settings::SHADOW } * window.scale_factor() as f32) as u32;
            let _ = link.line.change_property32(PropMode::REPLACE, id, link.atoms._GTK_FRAME_EXTENTS, AtomEnum::CARDINAL, &[around; 4]);
        }
        made.takes_focus(window, kind == Kind::Settings);
        Ok(made)
    }

    fn backing(&mut self, size: (u32, u32)) -> Option<Sheet> {
        if let Some(sheet) = self.sheet.filter(|one| one.size == size) {
            return Some(sheet);
        }
        self.forget();
        let line = &self.link.line;
        let (pixmap, gc) = (line.generate_id().ok()?, line.generate_id().ok()?);
        line.create_pixmap(32, pixmap, self.id, size.0 as u16, size.1 as u16).ok()?;
        line.create_gc(gc, pixmap, &CreateGCAux::new()).ok()?;
        self.sheet = Some(Sheet { pixmap, gc, size });
        self.sheet
    }

    fn forget(&mut self) {
        if let Some(old) = self.sheet.take() {
            let _ = self.link.line.free_gc(old.gc);
            let _ = self.link.line.free_pixmap(old.pixmap);
        }
    }

    pub fn show(&mut self, _window: &Window, canvas: &Pixmap, opacity: f32) {
        let size = (canvas.width(), canvas.height());
        let Some(sheet) = self.backing(size) else { return };
        let line = &self.link.line;
        let part = (opacity * 256.0).round() as u32;
        let pixels: Vec<u8> = canvas.data().as_chunks::<4>().0.iter().flat_map(|one| [one[2], one[1], one[0], one[3]].map(|side| ((side as u32 * part) >> 8) as u8)).collect();
        let row = size.0 as usize * 4;
        let rows = ((line.maximum_request_bytes().min(4 << 20) - 64) / row).max(1);
        for (at, part) in pixels.chunks(rows * row).enumerate() {
            let _ = line.put_image(ImageFormat::Z_PIXMAP, sheet.pixmap, sheet.gc, size.0 as u16, (part.len() / row) as u16, 0, (at * rows) as i16, 0, 32, part);
        }
        let _ = line.change_window_attributes(self.id, &ChangeWindowAttributesAux::new().background_pixmap(sheet.pixmap));
        if self.kind != Kind::Float || !self.blended {
            let shape = solid(canvas);
            if self.shape.as_ref() != Some(&shape) {
                let parts: Vec<Rectangle> = shape.iter().map(|&(x, y, width, height)| Rectangle { x, y, width, height }).collect();
                if self.kind != Kind::Float {
                    let _ = line.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, self.id, 0, 0, &parts);
                }
                if !self.blended {
                    let _ = line.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED, self.id, 0, 0, &parts);
                }
                self.shape = Some(shape);
            }
        }
        let _ = line.clear_area(false, self.id, 0, 0, 0, 0);
        let _ = line.flush();
    }

    fn set(&self, wanted: ConfigureWindowAux) {
        let _ = self.link.line.configure_window(self.id, &wanted);
        let _ = self.link.line.flush();
    }

    pub fn place(&mut self, _window: &Window, at: Spot) {
        self.set(ConfigureWindowAux::new().x(at.0).y(at.1));
    }

    pub fn size(&mut self, _window: &Window, size: (u32, u32)) {
        self.set(ConfigureWindowAux::new().width(size.0).height(size.1));
    }

    pub fn appear(&mut self, window: &Window) {
        if self.kind != Kind::Settings {
            let _ = self.link.line.change_property32(PropMode::REPLACE, self.id, self.link.atoms._NET_WM_USER_TIME, AtomEnum::CARDINAL, &[0]);
            let _ = self.link.line.sync();
        }
        window.set_visible(true);
        self.keep_in_front(window);
    }

    pub fn vanish(&mut self, window: &Window) {
        window.set_visible(false);
    }

    pub fn id(&self) -> Option<crate::os::Window> {
        Some(self.id as crate::os::Window)
    }

    pub fn takes_focus(&mut self, _window: &Window, on: bool) {
        let hints = [1, on as u32, 0, 0, 0, 0, 0, 0, 0];
        let _ = self.link.line.change_property32(PropMode::REPLACE, self.id, self.link.atoms.WM_HINTS, AtomEnum::WM_HINTS, &hints);
        let _ = self.link.line.sync();
    }

    pub fn glass(&mut self, _window: &Window, _inner: Option<(Rect, f32)>) {}

    pub fn keep_in_front(&mut self, _window: &Window) {
        if Self::loose(self.kind) {
            self.set(ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
        }
    }
}

impl Drop for Present {
    fn drop(&mut self) {
        self.forget();
        let _ = self.link.line.flush();
    }
}

#[test]
fn only_the_solid_part_takes_clicks() {
    let mut canvas = Pixmap::new(6, 5).unwrap();
    canvas.fill_rect(tiny_skia::Rect::from_xywh(1.0, 1.0, 4.0, 3.0).unwrap(), &tiny_skia::Paint::default(), tiny_skia::Transform::identity(), None);
    assert_eq!(solid(&canvas), [(1, 1, 4, 3)]);
}
