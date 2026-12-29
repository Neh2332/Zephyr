use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::composite::{self, ConnectionExt as _};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::screensaver::ConnectionExt as _;
use x11rb::protocol::xproto::{self, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, ImageFormat, KeyButMask, MapState};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use super::{Desk, Fake, keysym, letter_sym};
use crate::frame::Frame;
use crate::marks::{Spot, inside, meet};
use crate::monitors::{Monitor, Rect, arranged, new_rect};
use crate::os::{Key, Placement, Role, Window};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _GTK_FRAME_EXTENTS,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST_STACKING,
        _NET_CLOSE_WINDOW,
        _NET_CURRENT_DESKTOP,
        _NET_FRAME_EXTENTS,
        _NET_MOVERESIZE_WINDOW,
        _NET_WM_DESKTOP,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WORKAREA,
        WM_CHANGE_STATE,
    }
}

pub struct X11 {
    link: RustConnection,
    root: xproto::Window,
    atoms: Atoms,
    codes: Mutex<HashMap<u16, Vec<u8>>>,
}

struct Board {
    first: u8,
    per: usize,
    syms: Vec<u32>,
    column: usize,
    lock: bool,
    shift: u8,
}

impl Board {
    fn find(&self, sym: u32) -> Option<(u8, bool)> {
        let group = [self.column, 0].into_iter().find_map(|column| {
            [0, 1].into_iter().find_map(|level| {
                let at = self.syms.chunks_exact(self.per).position(|held| held.get(column + level) == Some(&sym))?;
                Some((self.first + at as u8, level == 1))
            })
        })?;
        let cased = char::from_u32(sym).is_some_and(|letter| letter.is_alphabetic());
        Some((group.0, group.1 != (self.lock && cased)))
    }

    fn spare(&self) -> Vec<u8> {
        self.syms.chunks_exact(self.per).enumerate().filter(|(_, held)| held.iter().all(|sym| *sym == 0)).map(|(at, _)| self.first + at as u8).collect()
    }
}

impl X11 {
    pub fn open() -> Option<Self> {
        let (link, screen) = RustConnection::connect(None).ok()?;
        let root = link.setup().roots.get(screen)?.root;
        let atoms = Atoms::new(&link).ok()?.reply().ok()?;
        link.xtest_get_version(2, 2).ok()?.reply().ok()?;
        let _ = link.composite_query_version(0, 4).ok().and_then(|held| held.reply().ok());
        Some(Self { link, root, atoms, codes: Mutex::default() })
    }

    fn numbers(&self, window: u32, name: u32) -> Vec<u32> {
        let held = self.link.get_property(false, window, name, AtomEnum::ANY, 0, 4096).ok().and_then(|held| held.reply().ok());
        held.and_then(|held| held.value32().map(Iterator::collect)).unwrap_or_default()
    }

    fn words(&self, window: u32, name: u32) -> String {
        let held = self.link.get_property(false, window, name, AtomEnum::ANY, 0, 2048).ok().and_then(|held| held.reply().ok());
        held.map_or(String::new(), |held| String::from_utf8_lossy(&held.value).into_owned())
    }

    fn has(&self, window: u32, name: u32, atom: u32) -> bool {
        self.numbers(window, name).contains(&atom)
    }

    fn four(&self, window: u32, name: u32) -> [i32; 4] {
        let held = self.numbers(window, name);
        if held.len() == 4 { [held[0] as i32, held[1] as i32, held[2] as i32, held[3] as i32] } else { [0; 4] }
    }

    fn tell(&self, window: u32, name: u32, data: [u32; 5]) {
        let event = ClientMessageEvent::new(32, window, name, data);
        let _ = self.link.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, event);
        let _ = self.link.flush();
    }

    fn clients(&self) -> Vec<u32> {
        let mut found = self.numbers(self.root, self.atoms._NET_CLIENT_LIST_STACKING);
        found.reverse();
        found
    }

    fn kind(&self, window: u32, atom: u32) -> bool {
        self.has(window, self.atoms._NET_WM_WINDOW_TYPE, atom)
    }

    fn client(&self, window: u32) -> Option<Rect> {
        let shape = self.link.get_geometry(window).ok()?.reply().ok()?;
        let at = self.link.translate_coordinates(window, self.root, 0, 0).ok()?.reply().ok()?;
        let (x, y) = (at.dst_x as i32, at.dst_y as i32);
        Some((x, y, x + shape.width as i32, y + shape.height as i32))
    }

    fn outer(&self, window: u32) -> u32 {
        let mut held = window;
        while let Some(tree) = self.link.query_tree(held).ok().and_then(|held| held.reply().ok()) {
            if tree.parent == self.root || tree.parent == 0 {
                break;
            }
            held = tree.parent;
        }
        held
    }

    fn state(&self, window: u32, add: bool, one: u32, two: u32) {
        self.tell(window, self.atoms._NET_WM_STATE, [add as u32, one, two, 2, 0]);
    }

    fn maximize(&self, window: u32, on: bool) {
        self.state(window, on, self.atoms._NET_WM_STATE_MAXIMIZED_HORZ, self.atoms._NET_WM_STATE_MAXIMIZED_VERT);
    }

    fn picture(&self, from: u32, area: (i16, i16, u16, u16)) -> Option<Frame> {
        let held = self.link.get_image(ImageFormat::Z_PIXMAP, from, area.0, area.1, area.2, area.3, u32::MAX).ok()?.reply().ok()?;
        let (wide, tall) = (area.2 as usize, area.3 as usize);
        let mut bgra = held.data;
        if bgra.len() != wide * tall * 4 {
            return None;
        }
        bgra.chunks_exact_mut(4).for_each(|pixel| pixel[3] = 255);
        Some(Frame::new(wide, tall, bgra))
    }

    fn poke(&self, kind: u8, detail: u8, spot: Spot) {
        let _ = self.link.xtest_fake_input(kind, detail, 0, self.root, spot.0 as i16, spot.1 as i16, 0);
    }

    fn sync(&self) {
        let _ = self.link.get_input_focus().ok().and_then(|held| held.reply().ok());
    }

    fn board(&self) -> Option<Board> {
        let setup = self.link.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let held = self.link.get_keyboard_mapping(first, last - first + 1).ok()?.reply().ok()?;
        let mask = u16::from(self.link.query_pointer(self.root).ok()?.reply().ok()?.mask);
        let mut board = Board { first, per: held.keysyms_per_keycode as usize, syms: held.keysyms, column: (mask >> 13 & 3) as usize * 2, lock: mask & 2 != 0, shift: 0 };
        board.shift = board.find(0xFFE1).map_or(50, |held| held.0);
        Some(board)
    }

    fn bind(&self, code: u8, per: u8, sym: u32) {
        let _ = self.link.change_keyboard_mapping(1, code, per, &vec![sym; per as usize]);
    }

    fn press(&self, code: u8, down: bool) {
        self.poke(if down { xproto::KEY_PRESS_EVENT } else { xproto::KEY_RELEASE_EVENT }, code, (0, 0));
    }

    fn tap(&self, held: (u8, bool), shift: u8) {
        if held.1 {
            self.press(shift, true);
        }
        self.press(held.0, true);
        self.press(held.0, false);
        if held.1 {
            self.press(shift, false);
        }
    }

    fn top_at(&self, spot: Spot) -> u32 {
        self.link.translate_coordinates(self.root, self.root, spot.0 as i16, spot.1 as i16).ok().and_then(|held| held.reply().ok()).map_or(0, |held| held.child)
    }
}

impl Desk for X11 {
    fn wayland(&self) -> bool {
        false
    }

    fn windows(&self) -> Vec<Window> {
        let own = std::process::id();
        let now = self.numbers(self.root, self.atoms._NET_CURRENT_DESKTOP).first().copied().unwrap_or(0);
        let here = |window: u32| self.numbers(window, self.atoms._NET_WM_DESKTOP).first().is_none_or(|desk| [now, u32::MAX].contains(desk));
        let plain = |window: u32| self.role(window as Window) != Role::Desktop && self.role(window as Window) != Role::Taskbar;
        self.clients().into_iter().filter(|window| plain(*window) && here(*window) && self.pid(*window as Window) != own && !self.title(*window as Window).is_empty()).map(Window::from).collect()
    }

    fn front(&self) -> Window {
        self.numbers(self.root, self.atoms._NET_ACTIVE_WINDOW).first().copied().unwrap_or(0) as Window
    }

    fn title(&self, window: Window) -> String {
        let named = self.words(window as u32, self.atoms._NET_WM_NAME);
        if named.is_empty() { self.words(window as u32, AtomEnum::WM_NAME.into()) } else { named }
    }

    fn class(&self, window: Window) -> String {
        self.words(window as u32, AtomEnum::WM_CLASS.into()).split('\0').rfind(|part| !part.is_empty()).unwrap_or("").to_string()
    }

    fn pid(&self, window: Window) -> u32 {
        self.numbers(window as u32, self.atoms._NET_WM_PID).first().copied().unwrap_or(0)
    }

    fn role(&self, window: Window) -> Role {
        let kinds = self.numbers(window as u32, self.atoms._NET_WM_WINDOW_TYPE);
        if kinds.contains(&self.atoms._NET_WM_WINDOW_TYPE_DESKTOP) {
            Role::Desktop
        } else if kinds.contains(&self.atoms._NET_WM_WINDOW_TYPE_DOCK) {
            Role::Taskbar
        } else if kinds.contains(&self.atoms._NET_WM_WINDOW_TYPE_DIALOG) {
            Role::Dialog
        } else {
            Role::Normal
        }
    }

    fn rect(&self, window: Window) -> Option<Rect> {
        let held = self.client(window as u32)?;
        let [left, right, top, bottom] = self.four(window as u32, self.atoms._NET_FRAME_EXTENTS);
        let [shade_left, shade_right, shade_top, shade_bottom] = self.four(window as u32, self.atoms._GTK_FRAME_EXTENTS);
        Some((held.0 - left + shade_left, held.1 - top + shade_top, held.2 + right - shade_right, held.3 + bottom - shade_bottom))
    }

    fn origin(&self, window: Window) -> Spot {
        self.client(window as u32).map_or((0, 0), |held| (held.0, held.1))
    }

    fn exists(&self, window: Window) -> bool {
        window != 0 && self.link.get_window_attributes(window as u32).ok().and_then(|held| held.reply().ok()).is_some()
    }

    fn alive(&self, window: Window) -> bool {
        let shown = self.link.get_window_attributes(window as u32).ok().and_then(|held| held.reply().ok()).is_some_and(|held| held.map_state != MapState::UNMAPPED);
        window != 0 && (shown || self.has(window as u32, self.atoms._NET_WM_STATE, self.atoms._NET_WM_STATE_HIDDEN))
    }

    fn placement(&self, window: Window) -> Option<Placement> {
        let state = self.numbers(window as u32, self.atoms._NET_WM_STATE);
        Some(Placement { window, rect: self.rect(window)?, maximized: state.contains(&self.atoms._NET_WM_STATE_MAXIMIZED_VERT) && state.contains(&self.atoms._NET_WM_STATE_MAXIMIZED_HORZ), minimized: state.contains(&self.atoms._NET_WM_STATE_HIDDEN) })
    }

    fn settle(&self, spot: &Placement) {
        let window = spot.window as u32;
        if spot.minimized {
            return self.tell(window, self.atoms.WM_CHANGE_STATE, [3, 0, 0, 0, 0]);
        }
        self.reveal(spot.window);
        self.maximize(window, false);
        self.place(spot.window, spot.rect);
        if spot.maximized {
            self.maximize(window, true);
        }
    }

    fn reveal(&self, window: Window) {
        let _ = self.link.map_window(window as u32);
        let _ = self.link.flush();
    }

    fn raise(&self, window: Window) {
        self.tell(window as u32, self.atoms._NET_ACTIVE_WINDOW, [2, 0, 0, 0, 0]);
    }

    fn close(&self, window: Window) {
        self.tell(window as u32, self.atoms._NET_CLOSE_WINDOW, [0, 2, 0, 0, 0]);
    }

    fn place(&self, window: Window, rect: Rect) {
        let [left, right, top, bottom] = self.four(window as u32, self.atoms._NET_FRAME_EXTENTS);
        let shade = self.four(window as u32, self.atoms._GTK_FRAME_EXTENTS);
        let (x, y) = (rect.0 - shade[0], rect.1 - shade[2]);
        let (wide, tall) = (rect.2 - rect.0 - left - right + shade[0] + shade[1], rect.3 - rect.1 - top - bottom + shade[2] + shade[3]);
        self.tell(window as u32, self.atoms._NET_MOVERESIZE_WINDOW, [1 | 0xF00 | 2 << 12, x as u32, y as u32, wide.max(1) as u32, tall.max(1) as u32]);
    }

    fn move_maximized(&self, window: Window, start: &Monitor, end: &Monitor) {
        self.maximize(window as u32, false);
        std::thread::sleep(Duration::from_millis(80));
        self.place(window, new_rect(self.rect(window).unwrap_or(start.work), start, end));
        self.maximize(window as u32, true);
    }

    fn covers_screen(&self, window: Window) -> bool {
        if matches!(self.role(window), Role::Desktop | Role::Taskbar) {
            return false;
        }
        let whole = || self.rect(window).is_some_and(|held| self.monitors().iter().any(|one| inside(one.rect, held)));
        self.has(window as u32, self.atoms._NET_WM_STATE, self.atoms._NET_WM_STATE_FULLSCREEN) || whole() && self.numbers(window as u32, self.atoms._NET_WM_STATE).is_empty()
    }

    fn popups(&self, window: Window) -> Vec<Window> {
        let owner = self.pid(window);
        let tops = self.link.query_tree(self.root).ok().and_then(|held| held.reply().ok()).map(|held| held.children).unwrap_or_default();
        let asked: Vec<_> = tops.iter().rev().filter_map(|one| Some((*one, self.link.get_window_attributes(*one).ok()?))).collect();
        let loose: Vec<u32> = asked.into_iter().filter(|_| owner != 0).filter_map(|(one, held)| held.reply().ok().filter(|held| held.override_redirect && held.map_state == MapState::VIEWABLE).map(|_| one)).filter(|one| self.pid(*one as Window) == owner).collect();
        let owned = self.clients().into_iter().filter(|one| self.numbers(*one, AtomEnum::WM_TRANSIENT_FOR.into()).first() == Some(&(window as u32)));
        let big = |one: &Window| self.rect(*one).is_some_and(|held| held.2 - held.0 > 8 && held.3 - held.1 > 8);
        loose.into_iter().chain(owned).map(Window::from).filter(|one| *one != window && big(one)).collect()
    }

    fn special(&self, role: Role) -> Vec<Window> {
        let atom = if role == Role::Desktop { self.atoms._NET_WM_WINDOW_TYPE_DESKTOP } else { self.atoms._NET_WM_WINDOW_TYPE_DOCK };
        self.clients().into_iter().filter(|one| self.kind(*one, atom)).map(Window::from).collect()
    }

    fn monitors(&self) -> Vec<Monitor> {
        let held = self.numbers(self.root, self.atoms._NET_WORKAREA);
        let work = |rect: Rect| {
            let shared = held.get(..4).map_or(rect, |held| meet(rect, (held[0] as i32, held[1] as i32, held[0] as i32 + held[2] as i32, held[1] as i32 + held[3] as i32)));
            if shared.2 > shared.0 && shared.3 > shared.1 { shared } else { rect }
        };
        let found = self.link.randr_get_monitors(self.root, true).ok().and_then(|held| held.reply().ok()).map(|held| held.monitors).unwrap_or_default();
        let mut listed: Vec<(Rect, Rect, bool)> = found.iter().map(|one| {
            let rect = (one.x as i32, one.y as i32, one.x as i32 + one.width as i32, one.y as i32 + one.height as i32);
            (rect, work(rect), one.primary)
        }).collect();
        if listed.is_empty() {
            let rect = self.client(self.root).unwrap_or((0, 0, 1920, 1080));
            listed.push((rect, work(rect), true));
        }
        if !listed.iter().any(|one| one.2) {
            listed[0].2 = true;
        }
        arranged(listed)
    }

    fn under(&self, spot: Spot) -> Window {
        let top = self.top_at(spot);
        let clients = self.clients();
        let mut held = top;
        for _ in 0..6 {
            if held == 0 || clients.contains(&held) {
                break;
            }
            held = self.link.translate_coordinates(self.root, held, spot.0 as i16, spot.1 as i16).ok().and_then(|held| held.reply().ok()).map_or(0, |held| held.child);
        }
        if held == 0 { clients.into_iter().find(|one| top != 0 && self.outer(*one) == top).unwrap_or(top) as Window } else { held as Window }
    }

    fn cursor(&self) -> Spot {
        self.link.query_pointer(self.root).ok().and_then(|held| held.reply().ok()).map_or((0, 0), |held| (held.root_x as i32, held.root_y as i32))
    }

    fn idle(&self) -> f64 {
        self.link.screensaver_query_info(self.root).ok().and_then(|held| held.reply().ok()).map_or(0.0, |held| held.ms_since_user_input as f64 / 1000.0)
    }

    fn held(&self, key: u16) -> bool {
        let codes = self.codes.lock().unwrap_or_else(|held| held.into_inner()).entry(key).or_insert_with(|| {
            let Some(board) = self.board() else { return Vec::new() };
            let wanted = match key {
                165 => vec![0xFFEA, 0xFE03],
                _ => keysym(key).into_iter().collect(),
            };
            (0..board.syms.len() / board.per.max(1)).filter(|at| board.syms[at * board.per..][..board.per].iter().any(|sym| wanted.contains(sym))).map(|at| board.first + at as u8).collect()
        }).clone();
        !codes.is_empty() && self.link.query_keymap().ok().and_then(|held| held.reply().ok()).is_some_and(|held| codes.iter().any(|code| held.keys[*code as usize / 8] >> (code % 8) & 1 == 1))
    }

    fn typing(&self) -> bool {
        self.left_down() || self.link.query_keymap().ok().and_then(|held| held.reply().ok()).is_some_and(|held| held.keys.iter().any(|bits| *bits != 0))
    }

    fn left_down(&self) -> bool {
        self.link.query_pointer(self.root).ok().and_then(|held| held.reply().ok()).is_some_and(|held| held.mask.contains(KeyButMask::BUTTON1))
    }

    fn fake(&self, list: &[Fake]) {
        for one in list {
            match one {
                Fake::Move(spot) => self.poke(xproto::MOTION_NOTIFY_EVENT, 0, *spot),
                Fake::Button(button, down) => self.poke(if *down { xproto::BUTTON_PRESS_EVENT } else { xproto::BUTTON_RELEASE_EVENT }, *button, (0, 0)),
            }
        }
        self.sync();
    }

    fn keys(&self, keys: &[Key]) {
        let Some(board) = self.board() else { return };
        let spare = board.spare();
        let (mut lent, mut used) = (Vec::<(u32, u8)>::new(), 0);
        for (at, key) in keys.iter().enumerate() {
            match key {
                Key::Down(code) | Key::Up(code) => {
                    if let Some((held, _)) = keysym(*code).and_then(|sym| board.find(sym)) {
                        self.press(held, matches!(key, Key::Down(_)));
                    }
                }
                Key::Letter(letter) => {
                    let sym = letter_sym(*letter);
                    if let Some(held) = board.find(sym) {
                        self.tap(held, board.shift);
                        continue;
                    }
                    if !lent.iter().any(|one| one.0 == sym) {
                        if !lent.is_empty() {
                            self.sync();
                            std::thread::sleep(Duration::from_millis(40));
                        }
                        lent.clear();
                        for next in &keys[at..] {
                            let Key::Letter(next) = next else { continue };
                            let next = letter_sym(*next);
                            if lent.len() < spare.len() && board.find(next).is_none() && !lent.iter().any(|one| one.0 == next) {
                                lent.push((next, spare[lent.len()]));
                            }
                        }
                        used = used.max(lent.len());
                        lent.iter().for_each(|one| self.bind(one.1, board.per as u8, one.0));
                        self.sync();
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    if let Some(one) = lent.iter().find(|one| one.0 == sym) {
                        self.tap((one.1, false), board.shift);
                    }
                }
            }
        }
        self.sync();
        if used > 0 {
            std::thread::sleep(Duration::from_millis(60));
            spare.iter().take(used).for_each(|code| self.bind(*code, board.per as u8, 0));
            self.sync();
        }
    }

    fn portrait(&self, window: Window) -> Option<Frame> {
        let rect = self.rect(window)?;
        let outer = self.outer(window as u32);
        let edge = self.client(outer)?;
        let size = (u16::try_from(edge.2 - edge.0).ok()?, u16::try_from(edge.3 - edge.1).ok()?);
        let whole = || -> Option<Frame> {
            self.link.extension_information(composite::X11_EXTENSION_NAME).ok()??;
            let pixmap = self.link.generate_id().ok()?;
            self.link.composite_name_window_pixmap(outer, pixmap).ok()?.check().ok()?;
            let made = self.picture(pixmap, (0, 0, size.0, size.1));
            let _ = self.link.free_pixmap(pixmap);
            Some(made?.crop((rect.0 - edge.0, rect.1 - edge.1, rect.2 - edge.0, rect.3 - edge.1)))
        };
        let clear = || {
            let middle = ((rect.0 + rect.2) / 2, (rect.1 + rect.3) / 2);
            [middle, (rect.0 + 12, rect.1 + 12), (rect.2 - 12, rect.1 + 12), (rect.0 + 12, rect.3 - 12), (rect.2 - 12, rect.3 - 12)].iter().all(|spot| self.under(*spot) == window)
        };
        whole().or_else(|| clear().then(|| self.grab(rect)).flatten())
    }

    fn grab(&self, area: Rect) -> Option<Frame> {
        let all = self.client(self.root)?;
        let seen = meet(area, all);
        let (wide, tall) = (seen.2 - seen.0, seen.3 - seen.1);
        if wide <= 0 || tall <= 0 {
            return None;
        }
        let held = self.picture(self.root, (seen.0 as i16, seen.1 as i16, wide as u16, tall as u16))?;
        Some(held.within(seen, area))
    }

    fn own_boxes(&self) -> Vec<Rect> {
        let own = std::process::id();
        self.clients().into_iter().map(Window::from).filter(|one| self.pid(*one) == own).filter_map(|one| self.rect(one)).collect()
    }
}
