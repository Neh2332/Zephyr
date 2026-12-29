use std::cell::RefCell;
use std::sync::Arc;

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, SAFEARRAY};
use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayGetUBound, SafeArrayUnaccessData};
use windows::Win32::System::Variant::{VARIANT, VT_ARRAY, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::core::{BSTR, Interface, Result};

use super::win;
use crate::marks::{Handle, Spot};
use crate::monitors::Rect;
use crate::os::{Act, Cell, Node, Raw, Window};
use crate::py::{cut, squish};
use crate::tables::pc::{FLAT, KINDS};

const BUTTON: i32 = 50000;
const TEXT: i32 = 50020;

pub struct Item(IUIAutomationElement);

unsafe impl Send for Item {}
unsafe impl Sync for Item {}

pub fn ready() {
    thread_local! {
        static MADE: () = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        };
    }
    MADE.with(|_| {});
}

fn api() -> Result<IUIAutomation> {
    thread_local! {
        static MADE: RefCell<Option<IUIAutomation>> = const { RefCell::new(None) };
    }
    ready();
    MADE.with_borrow_mut(|made| {
        if let Some(held) = made {
            return Ok(held.clone());
        }
        let fresh: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }?;
        if let Ok(newer) = fresh.cast::<IUIAutomation2>() {
            unsafe {
                let _ = newer.SetConnectionTimeout(2000);
                let _ = newer.SetTransactionTimeout(6000);
            }
        }
        *made = Some(fresh.clone());
        Ok(fresh)
    })
}

fn kind_of(code: i32) -> &'static str {
    KINDS.iter().find(|one| one.0 == code as i64).map_or("", |one| one.1)
}

fn known(value: Result<VARIANT>) -> Option<VARIANT> {
    value.ok().filter(|value| !value.is_empty())
}

fn words(value: Result<VARIANT>) -> String {
    known(value).filter(|value| value.vt().0 == 8).and_then(|value| BSTR::try_from(&value).ok()).map_or(String::new(), |text| text.display().to_string())
}

fn yes(value: Result<VARIANT>) -> bool {
    known(value).and_then(|value| bool::try_from(&value).ok()).unwrap_or(false)
}

fn number(value: Result<VARIANT>) -> Option<i32> {
    known(value).filter(|value| value.vt() == VT_I4).and_then(|value| i32::try_from(&value).ok())
}

fn numbers(value: Result<VARIANT>) -> String {
    let Some(value) = known(value).filter(|value| value.vt().0 == VT_ARRAY.0 | VT_I4.0) else { return String::new() };
    unsafe {
        let list: *const SAFEARRAY = value.Anonymous.Anonymous.Anonymous.parray;
        let (Ok(last), mut from) = (SafeArrayGetUBound(list, 1), std::ptr::null_mut()) else { return String::new() };
        if SafeArrayAccessData(list, &mut from).is_err() {
            return String::new();
        }
        let told = std::slice::from_raw_parts(from as *const i32, (last + 1).max(0) as usize).iter().map(i32::to_string).collect::<Vec<_>>().join(".");
        let _ = SafeArrayUnaccessData(list);
        told
    }
}

fn cache(api: &IUIAutomation, props: &[i32]) -> Result<IUIAutomationCacheRequest> {
    unsafe {
        let request = api.CreateCacheRequest()?;
        props.iter().try_for_each(|prop| request.AddProperty(UIA_PROPERTY_ID(*prop)))?;
        Ok(request)
    }
}

fn is(api: &IUIAutomation, prop: i32, value: impl Into<VARIANT>) -> Result<IUIAutomationCondition> {
    unsafe { api.CreatePropertyCondition(UIA_PROPERTY_ID(prop), &value.into()) }
}

fn each(found: IUIAutomationElementArray, most: i32) -> impl Iterator<Item = IUIAutomationElement> {
    let many = unsafe { found.Length() }.unwrap_or(0).min(most);
    (0..many).filter_map(move |at| unsafe { found.GetElement(at) }.ok())
}

fn below(window: Window, props: &[i32], test: impl Fn(&IUIAutomation) -> Result<IUIAutomationCondition>, most: i32) -> Result<Vec<IUIAutomationElement>> {
    let api = api()?;
    unsafe {
        let root = api.ElementFromHandle(win::hwnd(window))?;
        Ok(each(root.FindAllBuildCache(TreeScope_Descendants, &test(&api)?, &cache(&api, props)?)?, most).collect())
    }
}

fn paged(window: Window) -> Window {
    match win::page_of(window) {
        0 => window,
        page => page,
    }
}

const SCANNED: [i32; 12] = [30000, 30001, 30003, 30005, 30008, 30011, 30013, 30019, 30045, 30079, 30086, 30096];

fn raw(item: IUIAutomationElement) -> Option<Raw> {
    let cached = |prop: i32| unsafe { item.GetCachedPropertyValue(UIA_PROPERTY_ID(prop)) };
    let kind = kind_of(unsafe { item.CachedControlType() }.ok()?.0);
    if kind.is_empty() {
        return None;
    }
    let rect = win::edges(unsafe { item.CachedBoundingRectangle() }.ok()?);
    let password = yes(cached(30019));
    let toggled = number(cached(30086));
    Some(Raw {
        key: numbers(cached(30000)),
        kind,
        name: unsafe { item.CachedName() }.map_or(String::new(), |name| name.display().to_string()),
        value: if password { String::new() } else { words(cached(30045)) },
        help: words(cached(30013)),
        made: words(cached(30011)),
        rect,
        toggled: toggled.filter(|state| kind == "checkbox" && *state < 2 || *state == 1).map(|state| state == 1),
        pressed: number(cached(30096)).is_some_and(|state| state & 8 != 0),
        selected: yes(cached(30079)),
        focused: yes(cached(30008)),
        password,
        node: Some(Arc::new(Item(item))),
    })
}

pub fn read(window: Window) -> Vec<Raw> {
    below(paged(window), &SCANNED, |api| is(api, 30022, false), 3000).unwrap_or_default().into_iter().filter_map(raw).collect()
}

pub fn hints(window: Window) -> Vec<Raw> {
    let mut props = SCANNED.to_vec();
    props.push(30022);
    let chosen = |api: &IUIAutomation| unsafe { api.CreateOrCondition(&is(api, 30008, true)?, &is(api, 30079, true)?) };
    let found = below(window, &props, chosen, 12).unwrap_or_default().into_iter();
    found.filter(|item| unsafe { item.CachedIsPassword() }.is_ok_and(|is| is.as_bool()) || !unsafe { item.CachedIsOffscreen() }.is_ok_and(|is| is.as_bool())).filter_map(raw).collect()
}

pub fn names(window: Window, only_text: bool) -> Option<Vec<String>> {
    if !win::exists(window) {
        return None;
    }
    let test = |api: &IUIAutomation| if only_text { is(api, 30003, TEXT) } else { unsafe { api.CreateTrueCondition() } };
    let mut found = Vec::new();
    for item in below(paged(window), &[30003, 30005, 30019, 30045], test, 6000).unwrap_or_default() {
        let name = squish(&unsafe { item.CachedName() }.map_or(String::new(), |name| name.display().to_string()));
        let secret = only_text || unsafe { item.CachedIsPassword() }.is_ok_and(|is| is.as_bool());
        let value = if secret { String::new() } else { cut(&squish(&words(unsafe { item.GetCachedPropertyValue(UIA_PROPERTY_ID(30045)) })), 300).to_string() };
        let twice = value == name;
        found.extend([name, if twice { String::new() } else { value }].into_iter().filter(|text| !text.is_empty()));
    }
    Some(found)
}

pub fn bits(window: Window) -> Vec<(String, Rect)> {
    let shown = |api: &IUIAutomation| unsafe { api.CreateAndCondition(&is(api, 30003, TEXT)?, &is(api, 30022, false)?) };
    let found = below(window, &[30001, 30005], shown, 5000).unwrap_or_default().into_iter();
    found.filter_map(|item| unsafe { Some((item.CachedName().ok()?.display().to_string(), win::edges(item.CachedBoundingRectangle().ok()?))) }).filter(|one| !one.0.is_empty()).collect()
}

pub fn table(window: Window) -> Vec<Cell> {
    let mut best = Vec::new();
    let Ok(api) = api() else { return best };
    let (Ok(cell), Ok(request)) = (is(&api, 30029, true), cache(&api, &[30005, 30064, 30065])) else { return best };
    for table in below(paged(window), &[], |api| is(api, 30030, true), 30).unwrap_or_default() {
        let Ok(cells) = (unsafe { table.FindAllBuildCache(TreeScope_Descendants, &cell, &request) }) else { continue };
        let at = |item: &IUIAutomationElement, prop: i32| number(unsafe { item.GetCachedPropertyValue(UIA_PROPERTY_ID(prop)) });
        let found: Vec<Cell> = each(cells, 20000).filter_map(|item| Some((at(&item, 30064)?, at(&item, 30065)?, unsafe { item.CachedName() }.ok()?.display().to_string()))).collect();
        if found.len() > best.len() {
            best = found;
        }
    }
    best
}

fn parent(item: &IUIAutomationElement) -> Option<IUIAutomationElement> {
    unsafe { api().ok()?.ControlViewWalker().ok()?.GetParentElement(item).ok() }
}

fn control(item: &IUIAutomationElement) -> i32 {
    unsafe { item.CurrentControlType() }.map_or(0, |kind| kind.0)
}

pub fn chrome(window: Window, kind: &str) -> Vec<Handle> {
    let Some(code) = KINDS.iter().find(|one| one.1 == kind).map(|one| one.0 as i32) else { return Vec::new() };
    let outside = |item: &IUIAutomationElement| std::iter::successors(parent(item), parent).map(|one| control(&one)).find(|kind| matches!(kind, 50030 | 50032)) == Some(50032);
    let found = below(window, &[30005, 30079], |api| is(api, 30003, code), 3000).unwrap_or_default();
    found.into_iter().filter(outside).map(|item| Arc::new(Item(item)) as Handle).collect()
}

pub fn focus() -> Option<Handle> {
    Some(Arc::new(Item(unsafe { api().ok()?.GetFocusedElement() }.ok()?)))
}

pub fn node_at(spot: Spot) -> Option<Handle> {
    let first = unsafe { api().ok()?.ElementFromPoint(win::point(spot)) }.ok()?;
    let solid = |item: &IUIAutomationElement| Some(kind_of(control(item))).is_some_and(|kind| !kind.is_empty() && !FLAT.contains(&kind));
    let found = std::iter::successors(Some(first.clone()), parent).take(3).find(solid).unwrap_or(first);
    Some(Arc::new(Item(found)))
}

pub fn buttons_named(window: Window, fits: impl Fn(&str) -> bool) -> Vec<Handle> {
    let found = below(window, &[30005], |api| is(api, 30003, BUTTON), 500).unwrap_or_default().into_iter();
    found.filter(|item| unsafe { item.CachedName() }.is_ok_and(|name| fits(&name.display().to_string()))).map(|item| Arc::new(Item(item)) as Handle).collect()
}

pub fn search_result(window: Window, name: &str, fits: impl Fn(&str) -> bool) -> Option<Handle> {
    let wanted = format!("pp{}", name.to_lowercase());
    let made = |item: &IUIAutomationElement| unsafe { item.CurrentAutomationId() }.map_or(String::new(), |id| id.display().to_string().replace(['\u{e000}', '\u{e001}'], "").to_lowercase());
    let label = |item: &IUIAutomationElement| unsafe { item.CurrentName() }.map_or(String::new(), |name| squish(&name.display().to_string()));
    let found = below(window, &[], |api| is(api, 30003, 50007), 200).unwrap_or_default().into_iter().find(|item| made(item) == wanted && fits(label(item).trim_start_matches("Apps Group,").trim()));
    found.map(|item| Arc::new(Item(item)) as Handle)
}

pub fn typing_in(window: Window, made: &str) -> bool {
    let Ok(item) = api().and_then(|api| unsafe { api.GetFocusedElement() }) else { return false };
    unsafe { item.CurrentAutomationId().is_ok_and(|id| id == made) && item.CurrentProcessId().is_ok_and(|id| id as u32 == win::pid(window)) && item.CurrentHasKeyboardFocus().is_ok_and(|is| is.as_bool()) }
}

pub fn invoke_window(window: Window) -> bool {
    api().and_then(|api| unsafe { api.ElementFromHandle(win::hwnd(window)) }).is_ok_and(|item| Item(item).act(Act::Invoke))
}

impl Item {
    fn pattern<T: Interface>(&self, id: i32) -> Option<T> {
        ready();
        unsafe { self.0.GetCurrentPatternAs(UIA_PATTERN_ID(id)) }.ok()
    }

    fn now(&self, prop: i32) -> Result<VARIANT> {
        unsafe { self.0.GetCurrentPropertyValue(UIA_PROPERTY_ID(prop)) }
    }
}

impl Node for Item {
    fn name(&self) -> Option<String> {
        unsafe { self.0.CurrentName() }.ok().map(|name| name.display().to_string())
    }
    fn value(&self) -> String {
        words(self.now(30045))
    }
    fn text(&self) -> String {
        let value = self.value();
        if !value.is_empty() {
            return value;
        }
        let whole = self.pattern::<IUIAutomationTextPattern>(10014).and_then(|held| unsafe { held.DocumentRange().ok()?.GetText(501).ok() });
        whole.map_or(String::new(), |text| text.display().to_string())
    }
    fn kind(&self) -> &'static str {
        kind_of(control(&self.0))
    }
    fn rect(&self) -> Option<Rect> {
        unsafe { self.0.CurrentBoundingRectangle() }.ok().map(win::edges)
    }
    fn ready(&self) -> bool {
        unsafe { self.0.CurrentIsEnabled().is_ok_and(|is| is.as_bool()) && !self.0.CurrentIsOffscreen().is_ok_and(|is| is.as_bool()) }
    }
    fn focused(&self) -> bool {
        unsafe { self.0.CurrentHasKeyboardFocus() }.is_ok_and(|is| is.as_bool())
    }
    fn selected(&self) -> bool {
        yes(self.now(30079))
    }
    fn toggled(&self) -> Option<bool> {
        self.pattern::<IUIAutomationTogglePattern>(10015).and_then(|held| unsafe { held.CurrentToggleState() }.ok()).filter(|state| state.0 < 2).map(|state| state.0 == 1)
    }
    fn password(&self) -> bool {
        unsafe { self.0.CurrentIsPassword() }.is_ok_and(|is| is.as_bool())
    }
    fn writable(&self) -> bool {
        self.pattern::<IUIAutomationValuePattern>(10002).is_some_and(|held| unsafe { held.CurrentIsReadOnly() }.is_ok_and(|is| !is.as_bool()))
    }
    fn act(&self, how: Act) -> bool {
        unsafe {
            match how {
                Act::Invoke => self.pattern::<IUIAutomationInvokePattern>(10000).map(|held| held.Invoke()),
                Act::Select => self.pattern::<IUIAutomationSelectionItemPattern>(10010).map(|held| held.Select()),
                Act::Toggle => self.pattern::<IUIAutomationTogglePattern>(10015).map(|held| held.Toggle()),
                Act::Expand => self.pattern::<IUIAutomationExpandCollapsePattern>(10005).map(|held| held.Expand()),
            }
        }.is_some_and(|done| done.is_ok())
    }
    fn focus(&self) -> bool {
        unsafe { self.0.SetFocus() }.is_ok()
    }
    fn set_value(&self, text: &str) -> bool {
        self.pattern::<IUIAutomationValuePattern>(10002).is_some_and(|held| unsafe { held.SetValue(&BSTR::from(text)) }.is_ok())
    }
    fn buttons(&self) -> Vec<Handle> {
        let found = api().and_then(|api| unsafe { self.0.FindAll(TreeScope_Descendants, &is(&api, 30003, BUTTON)?) });
        found.map_or(Vec::new(), |found| each(found, 50).map(|item| Arc::new(Item(item)) as Handle).collect())
    }
    fn parent(&self) -> Option<Handle> {
        parent(&self.0).map(|item| Arc::new(Item(item)) as Handle)
    }
}
