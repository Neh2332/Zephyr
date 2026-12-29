use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use futures_util::future::{join, join3, join_all};
use zbus::{OwnedObjectPath, OwnedVariant};

use super::Desk;
use super::bus::{Props, access, ask, asked, text, wait};
use crate::marks::{Handle, Spot, dot, inside};
use crate::monitors::Rect;
use crate::os::{Act, Cell, Node, Raw, Window};
use crate::py::{cut, squish};

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENT: &str = "org.a11y.atspi.Component";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const TEXT: &str = "org.a11y.atspi.Text";

const CHECKED: u64 = 1 << 4;
const EDITABLE: u64 = 1 << 7;
const ENABLED: u64 = 1 << 8;
const FOCUSED: u64 = 1 << 12;
const PRESSED: u64 = 1 << 20;
const SELECTED: u64 = 1 << 23;
const SENSITIVE: u64 = 1 << 24;
const SHOWING: u64 = 1 << 25;
const CROWDED: u64 = 1 << 31;
const LOCKED: u64 = 1 << 43;
const MOST: usize = 3000;

type Pointed = (String, OwnedObjectPath);
pub type Machine = Arc<dyn Desk>;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Ref {
    bus: String,
    path: String,
}

impl From<Pointed> for Ref {
    fn from(held: Pointed) -> Self {
        Self { bus: held.0, path: held.1.to_string() }
    }
}

#[derive(Clone)]
pub struct Facts {
    at: Ref,
    role: String,
    kind: &'static str,
    name: String,
    help: String,
    made: String,
    states: u64,
    many: i32,
    rect: Rect,
}

fn kind_of(role: &str, states: u64) -> &'static str {
    match role {
        "push button" | "button" | "toggle button" | "push button menu" => "button",
        "check box" | "switch" => "checkbox",
        "combo box" | "editcombobox" => "combobox",
        "entry" | "password text" | "autocomplete" | "date editor" => "edit",
        "text" | "terminal" if states & EDITABLE != 0 || role == "terminal" => "edit",
        "link" => "link",
        "image" | "icon" => "image",
        "list item" | "table cell" => "item",
        "menu item" | "check menu item" | "radio menu item" | "tearoff menu item" | "menu" => "menuitem",
        "radio button" => "radio",
        "slider" | "scale" => "slider",
        "spin button" => "spinner",
        "page tab" => "tab",
        "label" | "static" | "text" | "heading" | "paragraph" | "caption" | "status bar" => "text",
        "tree item" => "treeitem",
        "table row" => "row",
        "document web" | "document frame" | "document text" | "document spreadsheet" | "document presentation" | "document email" => "document",
        _ => "",
    }
}

fn many_of(props: &Props) -> i32 {
    props.get("ChildCount").and_then(|value| i32::try_from(value).ok()).unwrap_or(0)
}

#[derive(Clone, Copy)]
struct Place {
    kind: u32,
    by: Spot,
}

impl Place {
    fn move_by(&self, held: (i32, i32, i32, i32)) -> Rect {
        let (left, top) = (held.0.saturating_add(self.by.0), held.1.saturating_add(self.by.1));
        (left, top, left.saturating_add(held.2), top.saturating_add(held.3))
    }
}

async fn extents(at: &Ref, kind: u32) -> Option<(i32, i32, i32, i32)> {
    let held: ((i32, i32, i32, i32),) = asked(access()?, &at.bus, &at.path, COMPONENT, "GetExtents", &(kind,)).await?;
    Some(held.0)
}

async fn facts(at: Ref, place: Place) -> Option<Facts> {
    let bus = access()?;
    let props = asked::<_, Props>(bus, &at.bus, &at.path, PROPERTIES, "GetAll", &(ACCESSIBLE,));
    let role = asked::<_, String>(bus, &at.bus, &at.path, ACCESSIBLE, "GetRoleName", &());
    let states = asked::<_, Vec<u32>>(bus, &at.bus, &at.path, ACCESSIBLE, "GetState", &());
    let ((props, role, states), rect) = join(join3(props, role, states), extents(&at, place.kind)).await;
    let (props, role, states) = (props.unwrap_or_default(), role?, states?);
    let states = states.iter().take(2).enumerate().fold(0, |sum, (part, bits)| sum | (*bits as u64) << (32 * part));
    Some(Facts {
        kind: kind_of(&role, states),
        name: text(&props, "Name"),
        help: text(&props, "Description"),
        made: text(&props, "AccessibleId"),
        many: many_of(&props),
        rect: rect.map_or((0, 0, 0, 0), |held| place.move_by(held)),
        states,
        role,
        at,
    })
}

async fn children(at: &Ref) -> Vec<Ref> {
    let Some(bus) = access() else { return Vec::new() };
    asked::<_, Vec<Pointed>>(bus, &at.bus, &at.path, ACCESSIBLE, "GetChildren", &()).await.unwrap_or_default().into_iter().map(Ref::from).collect()
}

async fn walk(roots: Vec<Ref>, place: Place, into: impl Fn(&Facts) -> bool) -> Vec<Facts> {
    let (mut level, mut found) = (roots, Vec::new());
    while !level.is_empty() && found.len() < MOST {
        let mut next = Vec::new();
        for part in level.chunks(150) {
            let seen: Vec<Facts> = join_all(part.iter().map(|at| facts(at.clone(), place))).await.into_iter().flatten().filter(|one| one.states & SHOWING != 0).collect();
            let open: Vec<&Facts> = seen.iter().filter(|one| one.many > 0 && one.many < 2000 && one.states & CROWDED == 0 && into(one)).collect();
            for more in join_all(open.iter().map(|one| children(&one.at))).await {
                next.extend(more);
            }
            found.extend(seen);
        }
        level = next;
    }
    found.truncate(MOST);
    found
}

async fn words_in(at: &Ref, most: i32) -> String {
    let Some(bus) = access() else { return String::new() };
    let long = asked::<_, OwnedVariant>(bus, &at.bus, &at.path, PROPERTIES, "Get", &(TEXT, "CharacterCount")).await.and_then(|value| i32::try_from(&value).ok()).unwrap_or(0);
    if long <= 0 {
        return String::new();
    }
    asked::<_, String>(bus, &at.bus, &at.path, TEXT, "GetText", &(0, long.min(most))).await.unwrap_or_default().replace('\u{fffc}', " ")
}

async fn worth(at: &Ref, kind: &str) -> String {
    let Some(bus) = access() else { return String::new() };
    match kind {
        "document" => {
            for name in ["DocURL", "URI"] {
                let held = asked::<_, String>(bus, &at.bus, &at.path, "org.a11y.atspi.Document", "GetAttributeValue", &(name,)).await.unwrap_or_default();
                if !held.is_empty() {
                    return held;
                }
            }
            String::new()
        }
        "edit" | "combobox" => words_in(at, 100_000).await,
        "slider" | "spinner" => asked::<_, OwnedVariant>(bus, &at.bus, &at.path, PROPERTIES, "Get", &("org.a11y.atspi.Value", "CurrentValue")).await.and_then(|value| f64::try_from(&value).ok()).map_or(String::new(), |held| format!("{held}")),
        _ => String::new(),
    }
}

fn pid_of(bus: &str) -> u32 {
    static KNOWN: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);
    if let Some(pid) = known.lock().unwrap().get(bus) {
        return *pid;
    }
    let found = access().and_then(|held| ask::<_, u32>(held, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetConnectionUnixProcessID", &(bus,))).unwrap_or(0);
    known.lock().unwrap().insert(bus.into(), found);
    found
}

fn apps() -> Vec<Ref> {
    wait(children(&Ref { bus: "org.a11y.atspi.Registry".into(), path: "/org/a11y/atspi/accessible/root".into() }))
}

struct Rooted {
    frame: Ref,
    more: Vec<Ref>,
    place: Place,
}

fn rooted(desk: &Machine, window: Window) -> Option<Rooted> {
    let (pid, title) = (desk.pid(window), desk.title(window));
    let flat = Place { kind: 0, by: (0, 0) };
    let all = apps();
    let mut tried: Vec<&Ref> = all.iter().filter(|app| pid != 0 && pid_of(&app.bus) == pid).collect();
    if tried.is_empty() {
        tried = all.iter().collect();
    }
    let mut frames = wait(async {
        let tops: Vec<Ref> = join_all(tried.iter().map(|app| children(app))).await.into_iter().flatten().collect();
        join_all(tops.into_iter().map(|at| facts(at, flat))).await.into_iter().flatten().collect::<Vec<_>>()
    });
    let small = |one: &Facts| matches!(one.role.as_str(), "window" | "popup menu" | "menu" | "tool tip") && one.name != title;
    let more = frames.iter().filter(|one| small(one) && one.states & SHOWING != 0).map(|one| one.at.clone()).collect();
    frames.retain(|one| !small(one));
    let rect = desk.rect(window)?;
    let far = |one: &Facts| one.rect.0.abs_diff(rect.0).saturating_add(one.rect.1.abs_diff(rect.1));
    let named = frames.iter().any(|one| one.name == title);
    let known = frames.iter().any(|one| pid_of(&one.at.bus) == pid);
    let frame = frames.into_iter().filter(|one| if named { one.name == title } else { known }).min_by_key(|one| (one.states & SHOWING == 0, far(one)))?;
    let place = if far(&frame) < 90 && !desk.wayland() { flat } else { Place { kind: 1, by: desk.origin(window) } };
    Some(Rooted { frame: frame.at, more, place })
}

fn seen(desk: &Machine, window: Window, into: impl Fn(&Facts) -> bool) -> (Vec<Facts>, Place) {
    let Some(root) = rooted(desk, window) else { return (Vec::new(), Place { kind: 0, by: (0, 0) }) };
    let mut roots = vec![root.frame];
    roots.extend(root.more);
    (wait(walk(roots, root.place, into)), root.place)
}

pub struct Item {
    at: Ref,
    desk: Machine,
    window: Window,
    kind: u32,
}

impl Item {
    fn handle(at: &Ref, desk: &Machine, window: Window, place: Place) -> Handle {
        Arc::new(Self { at: at.clone(), desk: desk.clone(), window, kind: place.kind })
    }

    fn place(&self) -> Place {
        Place { kind: self.kind, by: if self.kind == 0 { (0, 0) } else { self.desk.origin(self.window) } }
    }

    fn now(&self) -> Option<Facts> {
        wait(facts(self.at.clone(), self.place()))
    }

    fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(&self, of: &str, what: &str, body: &B) -> bool {
        access().and_then(|bus| ask::<_, bool>(bus, &self.at.bus, &self.at.path, of, what, body)).unwrap_or(false)
    }

    fn is(&self, states: u64) -> bool {
        self.now().is_some_and(|one| one.states & states != 0)
    }
}

fn select(one: &Item) -> bool {
    let Some(parent) = above(&one.at) else { return false };
    let Some(place) = access().and_then(|bus| ask::<_, i32>(bus, &one.at.bus, &one.at.path, ACCESSIBLE, "GetIndexInParent", &())) else { return false };
    access().and_then(|bus| ask::<_, bool>(bus, &parent.bus, &parent.path, "org.a11y.atspi.Selection", "SelectChild", &(place,))).unwrap_or(false)
}

fn above(at: &Ref) -> Option<Ref> {
    let held: OwnedVariant = ask(access()?, &at.bus, &at.path, PROPERTIES, "Get", &(ACCESSIBLE, "Parent"))?;
    let found = Ref::from(Pointed::try_from(held).ok()?);
    (!found.path.ends_with("/null") && !found.bus.is_empty()).then_some(found)
}

impl Node for Item {
    fn name(&self) -> Option<String> {
        self.now().map(|one| one.name)
    }
    fn value(&self) -> String {
        if self.password() { String::new() } else { wait(worth(&self.at, self.kind())) }
    }
    fn text(&self) -> String {
        wait(words_in(&self.at, 2000))
    }
    fn kind(&self) -> &'static str {
        self.now().map_or("", |one| one.kind)
    }
    fn rect(&self) -> Option<Rect> {
        self.now().map(|one| one.rect)
    }
    fn ready(&self) -> bool {
        self.now().is_some_and(|one| one.states & SHOWING != 0 && one.states & (ENABLED | SENSITIVE) != 0)
    }
    fn focused(&self) -> bool {
        self.is(FOCUSED)
    }
    fn selected(&self) -> bool {
        self.now().is_some_and(|one| one.states & SELECTED != 0 || one.kind == "radio" && one.states & CHECKED != 0)
    }
    fn toggled(&self) -> Option<bool> {
        let one = self.now()?;
        (one.kind == "checkbox" || one.role == "check menu item" || one.role == "toggle button").then_some(one.states & (CHECKED | PRESSED) != 0)
    }
    fn password(&self) -> bool {
        self.now().is_some_and(|one| one.role == "password text")
    }
    fn writable(&self) -> bool {
        self.now().is_some_and(|one| one.states & EDITABLE != 0 && one.states & LOCKED == 0)
    }
    fn act(&self, how: Act) -> bool {
        how == Act::Select && select(self) || self.call("org.a11y.atspi.Action", "DoAction", &(0i32,))
    }
    fn focus(&self) -> bool {
        self.call(COMPONENT, "GrabFocus", &())
    }
    fn set_value(&self, text: &str) -> bool {
        self.call("org.a11y.atspi.EditableText", "SetTextContents", &(text,))
    }
    fn buttons(&self) -> Vec<Handle> {
        let place = self.place();
        wait(walk(vec![self.at.clone()], place, |_| true)).iter().filter(|one| one.kind == "button").map(|one| Self::handle(&one.at, &self.desk, self.window, place)).collect()
    }
    fn parent(&self) -> Option<Handle> {
        above(&self.at).map(|at| Self::handle(&at, &self.desk, self.window, self.place()))
    }
}

fn raws(desk: &Machine, window: Window, found: Vec<Facts>, place: Place) -> Vec<Raw> {
    let values = wait(join_all(found.iter().map(|one| async { if one.role == "password text" { String::new() } else { worth(&one.at, one.kind).await } })));
    found.into_iter().zip(values).map(|(one, value)| {
        let on = one.states & (CHECKED | PRESSED) != 0;
        Raw {
            key: format!("{}{}", one.at.bus, one.at.path),
            kind: one.kind,
            name: one.name,
            value,
            help: one.help,
            made: one.made,
            rect: one.rect,
            toggled: if one.kind == "checkbox" { Some(on) } else { (one.role == "check menu item" && on).then_some(true) },
            pressed: one.role == "toggle button" && on,
            selected: one.states & SELECTED != 0 || one.kind == "radio" && on,
            focused: one.states & FOCUSED != 0,
            password: one.role == "password text",
            node: Some(Item::handle(&one.at, desk, window, place)),
        }
    }).collect()
}

pub fn read(desk: &Machine, window: Window) -> Vec<Raw> {
    let (mut found, place) = seen(desk, window, |_| true);
    found.retain(|one| !one.kind.is_empty());
    raws(desk, window, found, place)
}

pub fn hints(desk: &Machine, window: Window) -> Vec<Raw> {
    let (mut found, place) = seen(desk, window, |_| true);
    found.retain(|one| !one.kind.is_empty() && one.states & (FOCUSED | SELECTED) != 0);
    found.truncate(12);
    raws(desk, window, found, place)
}

pub fn names(desk: &Machine, window: Window, only_text: bool) -> Vec<String> {
    let mut found = Vec::new();
    for raw in read(desk, window) {
        if only_text && raw.kind != "text" {
            continue;
        }
        let (name, value) = (squish(&raw.name), cut(&squish(&raw.value), 300).to_string());
        let twice = only_text || name == value;
        found.extend([name, if twice { String::new() } else { value }].into_iter().filter(|text| !text.is_empty()));
    }
    found
}

pub fn bits(desk: &Machine, window: Window) -> Vec<(String, Rect)> {
    seen(desk, window, |_| true).0.into_iter().filter(|one| one.kind == "text" && !one.name.is_empty()).map(|one| (one.name, one.rect)).collect()
}

pub fn chrome(desk: &Machine, window: Window, kind: &str) -> Vec<Handle> {
    let (found, place) = seen(desk, window, |one| one.kind != "document");
    found.iter().filter(|one| one.kind == kind).map(|one| Item::handle(&one.at, desk, window, place)).collect()
}

pub fn focus(desk: &Machine) -> Option<Handle> {
    let window = desk.front();
    let (found, place) = seen(desk, window, |_| true);
    found.iter().rfind(|one| one.states & FOCUSED != 0).map(|one| Item::handle(&one.at, desk, window, place))
}

pub fn node_at(desk: &Machine, window: Window, spot: Spot) -> Option<Handle> {
    let root = rooted(desk, window)?;
    let place = root.place;
    let near = wait(async {
        let mut best = None;
        for root in root.more.into_iter().chain([root.frame]) {
            let mut at = root;
            for _ in 0..40 {
                let Some(one) = facts(at.clone(), place).await.filter(|one| inside(dot(spot), one.rect)) else { break };
                if !one.kind.is_empty() && !matches!(one.kind, "text" | "image") || best.is_none() {
                    best = Some(one.at.clone());
                }
                let below: Option<(Pointed,)> = asked(access()?, &at.bus, &at.path, COMPONENT, "GetAccessibleAtPoint", &(spot.0 - place.by.0, spot.1 - place.by.1, place.kind)).await;
                let Some(next) = below.map(|held| Ref::from(held.0)).filter(|next| *next != at && !next.path.ends_with("/null")) else { break };
                at = next;
            }
            if best.is_some() {
                break;
            }
        }
        best
    })?;
    Some(Item::handle(&near, desk, window, place))
}

pub fn table(desk: &Machine, window: Window) -> Vec<Cell> {
    const TABLE: &str = "org.a11y.atspi.Table";
    let (found, place) = seen(desk, window, |_| true);
    let mut best = Vec::new();
    for one in found.iter().filter(|one| matches!(one.role.as_str(), "table" | "tree table")).take(30) {
        let cells = wait(async {
            let bus = access()?;
            let props: Props = asked(bus, &one.at.bus, &one.at.path, PROPERTIES, "GetAll", &(TABLE,)).await?;
            let long = |name: &str, most: i32| props.get(name).and_then(|value| i32::try_from(value).ok()).unwrap_or(0).clamp(0, most);
            let spots: Vec<(i32, i32)> = (0..long("NRows", 300)).flat_map(|row| (0..long("NColumns", 30)).map(move |column| (row, column))).collect();
            let mut cells = Vec::new();
            for part in spots.chunks(300) {
                let named = join_all(part.iter().map(|(row, column)| async move {
                    let at: Ref = asked::<_, (Pointed,)>(bus, &one.at.bus, &one.at.path, TABLE, "GetAccessibleAt", &(*row, *column)).await?.0.into();
                    let held = facts(at.clone(), place).await?;
                    let name = if held.name.is_empty() { words_in(&at, 300).await } else { held.name };
                    Some((*row, *column, name))
                })).await;
                cells.extend(named.into_iter().flatten());
            }
            Some(cells)
        }).unwrap_or_default();
        if cells.len() > best.len() {
            best = cells;
        }
    }
    best
}
