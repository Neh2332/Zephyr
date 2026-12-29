use std::collections::{HashSet, VecDeque};
use std::ffi::c_void;
use std::ptr::{NonNull, null};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use objc2_application_services::{AXCopyMultipleAttributeOptions, AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFBoolean, CFHash, CFNumber, CFRetained, CFString, CFType, CFURL, CGPoint, CGSize};

use super::win;
use crate::marks::{Handle, Spot, gap, inside};
use crate::monitors::Rect;
use crate::os::{Act, Cell, Node, Raw, Role, Window};
use crate::py::{cut, squish};

const FACTS: [&str; 17] = [
    "AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXHelp", "AXIdentifier", "AXPosition", "AXSize", "AXEnabled", "AXFocused", "AXSelected", "AXURL", "AXPlaceholderValue", "AXChildren", "AXVisibleRows",
    "AXExpanded",
];
const MOST: usize = 3000;
const LONGEST: Duration = Duration::from_millis(1500);

#[derive(Clone)]
pub struct Thing(CFRetained<AXUIElement>);

unsafe impl Send for Thing {}
unsafe impl Sync for Thing {}

type Held = CFRetained<CFType>;

fn words(held: &CFType) -> String {
    if let Some(text) = held.downcast_ref::<CFString>() {
        return text.to_string();
    }
    if let Some(on) = held.downcast_ref::<CFBoolean>() {
        return if on.as_bool() { "1" } else { "0" }.into();
    }
    if let Some(link) = held.downcast_ref::<CFURL>() {
        return link.string().to_string();
    }
    held.downcast_ref::<CFNumber>().and_then(CFNumber::as_f64).map_or(String::new(), |number| format!("{number}"))
}

fn truth(held: &CFType) -> bool {
    matches!(words(held).as_str(), "1" | "2")
}

fn things(held: &CFType) -> Vec<Thing> {
    let Some(list) = held.downcast_ref::<CFArray>() else { return Vec::new() };
    let list = unsafe { &*(list as *const CFArray).cast::<CFArray<CFType>>() };
    list.iter().filter_map(|one| one.downcast::<AXUIElement>().ok()).map(Thing).collect()
}

fn point(held: &CFType) -> Option<CGPoint> {
    let mut found = CGPoint::ZERO;
    unsafe { held.downcast_ref::<AXValue>()?.value(AXValueType::CGPoint, NonNull::from(&mut found).cast::<c_void>()) }.then_some(found)
}

fn size(held: &CFType) -> Option<CGSize> {
    let mut found = CGSize::ZERO;
    unsafe { held.downcast_ref::<AXValue>()?.value(AXValueType::CGSize, NonNull::from(&mut found).cast::<c_void>()) }.then_some(found)
}

fn boxed(at: Option<CGPoint>, size: Option<CGSize>) -> Option<Rect> {
    let (at, size) = (at?, size?);
    Some((at.x.round() as i32, at.y.round() as i32, (at.x + size.width).round() as i32, (at.y + size.height).round() as i32))
}

impl Thing {
    pub fn app(pid: u32) -> Self {
        static WOKEN: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
        let app = Self(unsafe { AXUIElement::new_application(pid as i32) });
        let _ = unsafe { app.0.set_messaging_timeout(1.0) };
        if WOKEN.lock().unwrap_or_else(|held| held.into_inner()).get_or_insert_default().insert(pid) {
            app.set("AXManualAccessibility", CFBoolean::new(true));
            if crate::tables::pc::BROWSERS.contains(&win::exe_of(pid).as_str()) {
                app.set("AXEnhancedUserInterface", CFBoolean::new(true));
            }
        }
        app
    }

    pub fn get(&self, name: &str) -> Option<Held> {
        let mut found: *const CFType = null();
        let failed = unsafe { self.0.copy_attribute_value(&CFString::from_str(name), NonNull::from(&mut found)) };
        let found = NonNull::new(found.cast_mut())?;
        let held = unsafe { CFRetained::from_raw(found) };
        (failed == AXError::Success).then_some(held)
    }

    fn many(&self) -> Option<Vec<Held>> {
        static NAMES: OnceLock<Vec<String>> = OnceLock::new();
        let names: Vec<CFRetained<CFString>> = NAMES.get_or_init(|| FACTS.map(String::from).to_vec()).iter().map(|name| CFString::from_str(name)).collect();
        let names = CFArray::from_retained_objects(&names);
        let names = unsafe { &*(&*names as *const CFArray<CFString>).cast::<CFArray>() };
        let mut found: *const CFArray = null();
        let failed = unsafe { self.0.copy_multiple_attribute_values(names, AXCopyMultipleAttributeOptions(0), NonNull::from(&mut found)) };
        let held = unsafe { CFRetained::from_raw(NonNull::new(found.cast_mut())?.cast::<CFArray<CFType>>()) };
        (failed == AXError::Success && held.len() == FACTS.len()).then(|| held.to_vec())
    }

    pub fn set(&self, name: &str, value: &CFType) -> bool {
        unsafe { self.0.set_attribute_value(&CFString::from_str(name), value) == AXError::Success }
    }

    fn settable(&self, name: &str) -> bool {
        let mut found = 0;
        unsafe { self.0.is_attribute_settable(&CFString::from_str(name), NonNull::from(&mut found)) == AXError::Success && found != 0 }
    }

    pub fn act(&self, name: &str) -> bool {
        unsafe { self.0.perform_action(&CFString::from_str(name)) == AXError::Success }
    }

    pub fn text(&self, name: &str) -> String {
        self.get(name).map_or(String::new(), |held| words(&held))
    }

    pub fn is(&self, name: &str) -> bool {
        self.get(name).is_some_and(|held| truth(&held))
    }

    pub fn list(&self, name: &str) -> Vec<Thing> {
        self.get(name).map_or(Vec::new(), |held| things(&held))
    }

    pub fn one(&self, name: &str) -> Option<Thing> {
        self.get(name)?.downcast::<AXUIElement>().ok().map(Thing)
    }

    pub fn rect(&self) -> Option<Rect> {
        boxed(point(&*self.get("AXPosition")?), size(&*self.get("AXSize")?))
    }

    pub fn place(&self, rect: Rect) {
        let (at, long) = (CGPoint::new(rect.0 as f64, rect.1 as f64), CGSize::new((rect.2 - rect.0) as f64, (rect.3 - rect.1) as f64));
        let at = unsafe { AXValue::new(AXValueType::CGPoint, NonNull::from(&at).cast()) };
        let long = unsafe { AXValue::new(AXValueType::CGSize, NonNull::from(&long).cast()) };
        for (name, value) in [("AXSize", &long), ("AXPosition", &at), ("AXSize", &long)] {
            if let Some(value) = value {
                self.set(name, value);
            }
        }
    }

    fn key(&self) -> String {
        let mut pid = 0;
        unsafe { self.0.pid(NonNull::from(&mut pid)) };
        format!("{pid}:{:x}", CFHash(Some(&self.0)))
    }

    fn at(&self, spot: Spot) -> Option<Thing> {
        let mut found: *const AXUIElement = null();
        let failed = unsafe { self.0.copy_element_at_position(spot.0 as f32, spot.1 as f32, NonNull::from(&mut found)) };
        let held = unsafe { CFRetained::from_raw(NonNull::new(found.cast_mut())?) };
        (failed == AXError::Success).then_some(Thing(held))
    }
}

#[derive(Clone)]
struct Facts {
    thing: Thing,
    role: String,
    sub: String,
    kind: &'static str,
    name: String,
    value: String,
    help: String,
    made: String,
    rect: Rect,
    ready: bool,
    focused: bool,
    selected: bool,
    link: String,
    below: Vec<Thing>,
}

fn kind_of(role: &str, sub: &str) -> &'static str {
    match (role, sub) {
        (_, "AXTabButton") => "tab",
        ("AXRow", "AXOutlineRow") => "treeitem",
        ("AXButton" | "AXMenuButton" | "AXDisclosureTriangle" | "AXDockItem", _) => "button",
        ("AXPopUpButton" | "AXComboBox", _) => "combobox",
        ("AXCheckBox" | "AXSwitch", _) => "checkbox",
        ("AXRadioButton", _) => "radio",
        ("AXTextField" | "AXTextArea" | "AXSearchField", _) => "edit",
        ("AXLink", _) => "link",
        ("AXImage", _) => "image",
        ("AXMenuItem" | "AXMenuBarItem", _) => "menuitem",
        ("AXSlider", _) => "slider",
        ("AXIncrementor", _) => "spinner",
        ("AXStaticText" | "AXHeading", _) => "text",
        ("AXCell", _) => "item",
        ("AXRow", _) => "row",
        ("AXWebArea", _) => "document",
        _ => "",
    }
}

fn facts(thing: &Thing) -> Option<Facts> {
    let held = thing.many()?;
    let text = |at: usize| words(&held[at]);
    let (role, sub) = (text(0), text(1));
    let kind = kind_of(&role, &sub);
    let secret = sub == "AXSecureTextField";
    let value = if secret { String::new() } else { text(4) };
    let mut names = vec![text(2), text(3)];
    if kind == "text" {
        names.push(value.clone());
    }
    if kind == "edit" {
        names.push(text(13));
    }
    let rows = things(&held[15]);
    Some(Facts {
        thing: thing.clone(),
        kind,
        name: names.into_iter().find(|name| !name.is_empty()).unwrap_or_default(),
        help: text(5),
        made: text(6),
        rect: boxed(point(&held[7]), size(&held[8])).unwrap_or_default(),
        ready: truth(&held[9]) || held[9].downcast_ref::<CFBoolean>().is_none(),
        focused: truth(&held[10]),
        selected: truth(&held[11]),
        link: text(12),
        below: if rows.is_empty() { things(&held[14]) } else { rows },
        value,
        role,
        sub,
    })
}

fn walk(roots: Vec<Thing>, area: Rect, into: impl Fn(&Facts) -> bool) -> Vec<Facts> {
    let (start, mut waiting, mut found) = (Instant::now(), VecDeque::from(roots), Vec::new());
    while let Some(thing) = waiting.pop_front() {
        if found.len() >= MOST || start.elapsed() > LONGEST {
            break;
        }
        let Some(one) = facts(&thing) else { continue };
        let sized = one.rect.2 > one.rect.0 && one.rect.3 > one.rect.1;
        let menu = one.role.starts_with("AXMenu");
        if sized && !menu && gap(one.rect, area) > 0 {
            continue;
        }
        if into(&one) && (one.role != "AXMenuBarItem" || one.selected) {
            waiting.extend(one.below.iter().cloned());
        }
        found.push(one);
    }
    found
}

pub fn window(window: Window) -> Option<Thing> {
    let about = win::about(window)?;
    let far = |rect: Rect| (rect.0 - about.rect.0).abs() + (rect.1 - about.rect.1).abs() + (rect.2 - about.rect.2).abs() + (rect.3 - about.rect.3).abs();
    let listed = Thing::app(about.pid).list("AXWindows");
    let near = listed.into_iter().filter_map(|one| Some((far(one.rect()?), one.text("AXTitle") != about.title, one)));
    near.min_by_key(|one| (one.0 > 8, one.1, one.0)).map(|one| one.2)
}

fn seen(id: Window, into: impl Fn(&Facts) -> bool) -> Vec<Facts> {
    let Some(about) = win::about(id) else { return Vec::new() };
    let app = Thing::app(about.pid);
    if win::role(id) == Role::Taskbar {
        return walk(app.list("AXChildren"), about.rect, into);
    }
    let mut roots: Vec<Thing> = window(id).into_iter().collect();
    if win::front() == id {
        roots.extend(app.one("AXMenuBar"));
    }
    walk(roots, about.rect, into)
}

struct Item(Thing);

fn handle(thing: &Thing) -> Handle {
    Arc::new(Item(thing.clone()))
}

fn toggled(one: &Facts) -> Option<bool> {
    (one.kind == "checkbox").then_some(matches!(one.value.as_str(), "1" | "2"))
}

impl Node for Item {
    fn name(&self) -> Option<String> {
        facts(&self.0).map(|one| one.name)
    }
    fn value(&self) -> String {
        facts(&self.0).map_or(String::new(), |one| if one.kind == "document" { one.link } else { one.value })
    }
    fn text(&self) -> String {
        cut(&self.value(), 2000).to_string()
    }
    fn kind(&self) -> &'static str {
        kind_of(&self.0.text("AXRole"), &self.0.text("AXSubrole"))
    }
    fn rect(&self) -> Option<Rect> {
        self.0.rect()
    }
    fn ready(&self) -> bool {
        facts(&self.0).is_some_and(|one| one.ready)
    }
    fn focused(&self) -> bool {
        self.0.is("AXFocused")
    }
    fn selected(&self) -> bool {
        facts(&self.0).is_some_and(|one| one.selected || matches!(one.kind, "radio" | "tab") && one.value == "1")
    }
    fn toggled(&self) -> Option<bool> {
        toggled(&facts(&self.0)?)
    }
    fn password(&self) -> bool {
        self.0.text("AXSubrole") == "AXSecureTextField"
    }
    fn writable(&self) -> bool {
        self.0.settable("AXValue")
    }
    fn act(&self, how: Act) -> bool {
        match how {
            Act::Select => self.0.set("AXSelected", CFBoolean::new(true)) || self.0.act("AXPress"),
            Act::Expand => self.0.act("AXPress") || self.0.set("AXExpanded", CFBoolean::new(true)) || self.0.act("AXShowMenu"),
            Act::Invoke | Act::Toggle => self.0.act("AXPress") || self.0.act("AXOpen"),
        }
    }
    fn focus(&self) -> bool {
        self.0.set("AXFocused", CFBoolean::new(true))
    }
    fn set_value(&self, text: &str) -> bool {
        self.writable() && self.0.set("AXValue", &CFString::from_str(text))
    }
    fn buttons(&self) -> Vec<Handle> {
        let area = self.0.rect().unwrap_or_default();
        walk(vec![self.0.clone()], area, |_| true).iter().filter(|one| one.kind == "button").map(|one| handle(&one.thing)).collect()
    }
    fn parent(&self) -> Option<Handle> {
        self.0.one("AXParent").map(|one| handle(&one))
    }
}

fn raws(found: Vec<Facts>) -> Vec<Raw> {
    found.into_iter().filter(|one| !one.kind.is_empty()).map(|one| Raw {
        key: one.thing.key(),
        toggled: toggled(&one),
        pressed: false,
        selected: one.selected || matches!(one.kind, "radio" | "tab") && one.value == "1",
        password: one.sub == "AXSecureTextField",
        node: Some(handle(&one.thing)),
        value: match one.kind {
            "document" => one.link,
            "edit" | "combobox" | "slider" | "spinner" => one.value,
            _ => String::new(),
        },
        kind: one.kind,
        name: one.name,
        help: one.help,
        made: one.made,
        rect: one.rect,
        focused: one.focused,
    }).collect()
}

pub fn read(window: Window) -> Vec<Raw> {
    raws(seen(window, |_| true))
}

pub fn hints(window: Window) -> Vec<Raw> {
    let mut found = raws(seen(window, |_| true));
    found.retain(|one| one.focused || one.selected);
    found.truncate(12);
    found
}

pub fn names(window: Window, only_text: bool) -> Vec<String> {
    let mut found = Vec::new();
    for raw in read(window) {
        if only_text && raw.kind != "text" {
            continue;
        }
        let (name, value) = (squish(&raw.name), cut(&squish(&raw.value), 300).to_string());
        let twice = only_text || name == value;
        found.extend([name, if twice { String::new() } else { value }].into_iter().filter(|text| !text.is_empty()));
    }
    found
}

pub fn bits(window: Window) -> Vec<(String, Rect)> {
    seen(window, |_| true).into_iter().filter(|one| one.kind == "text" && !one.name.is_empty()).map(|one| (one.name, one.rect)).collect()
}

pub fn table(window: Window) -> Vec<Cell> {
    let tables: Vec<Thing> = seen(window, |one| one.role != "AXTable").into_iter().filter(|one| one.role == "AXTable").map(|one| one.thing).collect();
    let cells = |table: &Thing| -> Vec<Cell> {
        let rows = table.list("AXRows");
        rows.iter().take(300).enumerate().flat_map(|(row, held)| {
            held.list("AXChildren").iter().take(30).enumerate().map(|(column, cell)| {
                let said = facts(cell).map_or(String::new(), |one| if one.value.is_empty() { one.name } else { one.value });
                let below = || cell.list("AXChildren").iter().map(|one| one.text("AXValue")).filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" ");
                (row as i32, column as i32, if said.is_empty() { below() } else { said })
            }).collect::<Vec<_>>()
        }).collect()
    };
    tables.iter().take(6).map(cells).max_by_key(Vec::len).unwrap_or_default()
}

pub fn chrome(window: Window, kind: &str) -> Vec<Handle> {
    seen(window, |one| one.kind != "document").iter().filter(|one| one.kind == kind).map(|one| handle(&one.thing)).collect()
}

pub fn focus() -> Option<Handle> {
    let pid = win::front_pid();
    (pid != 0).then(|| Thing::app(pid).one("AXFocusedUIElement")).flatten().map(|one| handle(&one))
}

pub fn node_at(window: Window, spot: Spot) -> Option<Handle> {
    let mut held = Thing::app(win::about(window)?.pid).at(spot)?;
    for _ in 0..4 {
        if !matches!(kind_of(&held.text("AXRole"), &held.text("AXSubrole")), "" | "text" | "image") {
            break;
        }
        let Some(above) = held.one("AXParent").filter(|one| !matches!(one.text("AXRole").as_str(), "AXWindow" | "AXApplication" | "AXWebArea")) else { break };
        if kind_of(&above.text("AXRole"), &above.text("AXSubrole")).is_empty() || !above.rect().is_some_and(|rect| inside(crate::marks::dot(spot), rect)) {
            break;
        }
        held = above;
    }
    Some(handle(&held))
}
