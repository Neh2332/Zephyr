use std::path::{Path, PathBuf};
use std::sync::Arc;

use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::GetActiveObject;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{SHFILEOPSTRUCTW, SHFileOperationW, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD;
use windows::core::{BSTR, GUID, HSTRING, Interface, PCWSTR, Result};

use super::look::within;
use super::{tree, win};
use crate::child::{Spare, quiet};
use crate::fault::{Fault, Res, wrong};
use crate::frame::Frame;
use crate::os::{Undo, Window};
use crate::rx;
use crate::safe;
use crate::switches::Session;

#[derive(Clone)]
struct Com(IDispatch);

unsafe impl Send for Com {}
unsafe impl Sync for Com {}

impl Com {
    fn class(name: &str) -> Result<GUID> {
        tree::ready();
        unsafe { CLSIDFromProgID(&HSTRING::from(name)) }
    }

    fn make(name: &str) -> Result<Self> {
        Ok(Self(unsafe { CoCreateInstance(&Self::class(name)?, None, CLSCTX_ALL) }?))
    }

    fn running(name: &str) -> Result<Self> {
        let (class, mut found) = (Self::class(name)?, None);
        unsafe { GetActiveObject(&class, None, &mut found) }?;
        Ok(Self(found.ok_or_else(windows::core::Error::empty)?.cast()?))
    }

    fn call(&self, name: &str, how: DISPATCH_FLAGS, mut given: Vec<VARIANT>) -> Result<VARIANT> {
        let (wide, mut id, mut made) = (HSTRING::from(name), 0, VARIANT::default());
        given.reverse();
        let mut put = -3;
        let putting = how == DISPATCH_PROPERTYPUT || how == DISPATCH_PROPERTYPUTREF;
        let facts = DISPPARAMS { rgvarg: given.as_mut_ptr(), rgdispidNamedArgs: if putting { &mut put } else { std::ptr::null_mut() }, cArgs: given.len() as u32, cNamedArgs: putting as u32 };
        unsafe {
            self.0.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(wide.as_ptr()), 1, 0x400, &mut id)?;
            let mut why = EXCEPINFO::default();
            let done = self.0.Invoke(id, &GUID::zeroed(), 0x400, how, &facts, Some(&mut made), Some(&mut why), None);
            let told = std::mem::ManuallyDrop::into_inner(std::mem::take(&mut why.bstrDescription));
            done.map_err(|error| if told.is_empty() { error } else { windows::core::Error::new(error.code(), told.display().to_string()) })?;
        }
        Ok(made)
    }

    fn given(&self) -> VARIANT {
        self.0.clone().into()
    }

    fn get(&self, name: &str) -> Result<VARIANT> {
        self.call(name, DISPATCH_PROPERTYGET | DISPATCH_METHOD, Vec::new())
    }

    fn part(&self, name: &str) -> Result<Com> {
        Ok(Com(IDispatch::try_from(&self.get(name)?)?))
    }

    fn part_of(&self, name: &str, given: Vec<VARIANT>) -> Result<Com> {
        Ok(Com(IDispatch::try_from(&self.call(name, DISPATCH_PROPERTYGET | DISPATCH_METHOD, given)?)?))
    }

    fn text(&self, name: &str) -> Result<String> {
        Ok(BSTR::try_from(&self.get(name)?)?.display().to_string())
    }

    fn number(&self, name: &str) -> Result<i32> {
        let held = self.get(name)?;
        i32::try_from(&held).or_else(|_| i64::try_from(&held).map(|number| number as i32))
    }

    fn items(&self, first: i32) -> Vec<Com> {
        let many = self.number("Count").unwrap_or(0);
        (first..first + many).filter_map(|at| self.part_of("Item", vec![at.into()]).ok()).collect()
    }
}

fn said(error: windows::core::Error) -> Fault {
    Fault::Wrong(error.message().trim().to_string())
}

pub fn apps() -> Vec<(String, String)> {
    let listed = || -> Result<Vec<(String, String)>> {
        let folder = Com::make("Shell.Application")?.part_of("NameSpace", vec!["shell:AppsFolder".into()])?;
        Ok(folder.part("Items")?.items(0).iter().filter_map(|item| Some((item.text("Name").ok()?, item.text("Path").ok()?))).collect())
    };
    within(20, move || listed().unwrap_or_default()).unwrap_or_default()
}

pub fn selected_files(window: Window) -> Vec<PathBuf> {
    let listed = move || -> Result<Vec<PathBuf>> {
        let shown = Com::make("Shell.Application")?.part("Windows")?.items(0).into_iter().find(|one| one.number("HWND").is_ok_and(|held| held as u32 as Window == window));
        let Some(shown) = shown else { return Ok(Vec::new()) };
        Ok(shown.part("Document")?.part("SelectedItems")?.items(0).iter().filter_map(|item| item.text("Path").ok()).map(PathBuf::from).filter(|path| path.is_file()).collect())
    };
    within(5, move || listed().unwrap_or_default()).unwrap_or_default()
}

pub fn start(how: &str, path: &Path, show: SHOW_WINDOW_CMD) -> Res<()> {
    tree::ready();
    let done = unsafe { ShellExecuteW(None, &HSTRING::from(how), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), show) };
    if done.0 as usize > 32 { Ok(()) } else { wrong(format!("Windows couldn't {how} {}", path.file_name().unwrap_or(path.as_os_str()).to_string_lossy())) }
}

pub fn recycle(paths: &[PathBuf]) -> Res<()> {
    let checked: Vec<PathBuf> = paths.iter().map(|path| safe::check(path)).collect::<Res<_>>()?;
    if checked.is_empty() {
        return Ok(());
    }
    let mut list: Vec<u16> = checked.iter().flat_map(|path| HSTRING::from(path.as_path()).iter().copied().chain([0]).collect::<Vec<_>>()).collect();
    list.push(0);
    let mut plan = SHFILEOPSTRUCTW { wFunc: 3, pFrom: PCWSTR(list.as_ptr()), fFlags: 0x40 | 0x10 | 0x4 | 0x400 | 0x4000, ..Default::default() };
    let failed = unsafe { SHFileOperationW(&mut plan) };
    if failed != 0 || plan.fAnyOperationsAborted.as_bool() || checked.iter().any(|path| path.exists()) {
        return wrong("Windows wouldn't move that to the Recycle Bin");
    }
    Ok(())
}

fn setting(root: HKEY, place: &str, name: Option<&str>) -> Option<String> {
    let (mut held, mut long, name) = ([0u16; 2048], 4096, name.map(HSTRING::from));
    let name = name.as_ref().map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr()));
    unsafe { RegGetValueW(root, &HSTRING::from(place), name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(held.as_mut_ptr() as *mut _), Some(&mut long)) }.ok().ok()?;
    Some(String::from_utf16_lossy(&held[..(long as usize / 2).saturating_sub(1)]))
}

const MICROPHONE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

fn folders(place: &str) -> Vec<String> {
    let (mut key, mut found) = (HKEY::default(), Vec::new());
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(place), None, KEY_READ, &mut key) }.is_err() {
        return found;
    }
    loop {
        let (mut name, mut long) = ([0u16; 512], 512);
        if unsafe { RegEnumKeyExW(key, found.len() as u32, Some(windows::core::PWSTR(name.as_mut_ptr())), &mut long, None, None, None, None) }.is_err() {
            break;
        }
        found.push(String::from_utf16_lossy(&name[..long as usize]));
    }
    let _ = unsafe { RegCloseKey(key) };
    found
}

fn moment(place: &str, name: &str) -> Option<u64> {
    let (mut held, mut long) = (0u64, 8);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(place), &HSTRING::from(name), RRF_RT_REG_QWORD, None, Some(&mut held as *mut u64 as *mut _), Some(&mut long)) }.ok().ok()?;
    Some(held)
}

pub fn microphone_shared() -> bool {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
    let started = (now.saturating_sub(unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }) + 11_644_473_600_000) * 10_000;
    let own = std::env::current_exe().map(|path| path.to_string_lossy().replace('\\', "#").to_lowercase()).unwrap_or_default();
    [MICROPHONE.to_string(), format!(r"{MICROPHONE}\NonPackaged")].iter().any(|place| {
        folders(place).into_iter().filter(|name| name.to_lowercase() != own && !crate::tables::app::NOT_A_CALL.found(name.rsplit('#').next().unwrap_or(name))).any(|name| {
            let place = format!(r"{place}\{name}");
            moment(&place, "LastUsedTimeStop") == Some(0) && moment(&place, "LastUsedTimeStart").is_some_and(|at| at > started)
        })
    })
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn run_entry() -> Option<String> {
    setting(HKEY_CURRENT_USER, RUN, Some("Zephyr"))
}

pub fn set_run_entry(command: Option<&str>) -> Res<()> {
    let (place, name) = (HSTRING::from(RUN), HSTRING::from("Zephyr"));
    let done = match command {
        Some(command) => {
            let text: Vec<u16> = command.encode_utf16().chain([0]).collect();
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &place, &name, REG_SZ.0, Some(text.as_ptr() as *const _), text.len() as u32 * 2) }
        }
        None if run_entry().is_none() => return Ok(()),
        None => unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &place, &name) },
    };
    if done.is_err() { wrong("Windows wouldn't change that") } else { Ok(()) }
}

fn is_locked(folder: &Path) -> bool {
    let Ok(done) = quiet("icacls").arg(folder).output() else { return false };
    let listed = String::from_utf8_lossy(&done.stdout);
    let mine = std::env::var("USERNAME").unwrap_or_default();
    listed.contains(&format!("\\{mine}:(")) && listed.matches(":(").count() == 3 && listed.matches(":(OI)(CI)(F)").count() == 3
}

pub fn lock_folder(folder: &Path) -> bool {
    if is_locked(folder) {
        return true;
    }
    let mine = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default());
    let _ = quiet("icacls").arg(folder).arg("/reset").output();
    let mut change = quiet("icacls");
    change.arg(folder).arg("/inheritance:r");
    for who in [mine.as_str(), "*S-1-5-18", "*S-1-5-32-544"] {
        change.args(["/grant:r", &format!("{who}:(OI)(CI)F")]);
    }
    let _ = change.output();
    is_locked(folder)
}

fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase()
}

pub fn default_browser() -> String {
    let named = setting(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice", Some("ProgId"));
    let command = named.and_then(|id| setting(HKEY_CLASSES_ROOT, &format!(r"{id}\shell\open\command"), None)).unwrap_or_default();
    rx!(r#""([^"]+)"|(\S+)"#).search(&command).map_or(String::new(), |found| file_name(found.get(1).or(found.get(2)).unwrap_or("")))
}

fn links(folder: &Path, found: &mut Vec<PathBuf>) {
    for one in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|one| one.path()) {
        if one.is_dir() {
            links(&one, found);
        } else if one.extension().is_some_and(|end| end.eq_ignore_ascii_case("lnk")) {
            found.push(one);
        }
    }
}

pub fn browser_named(name: &str) -> Option<String> {
    let wanted = name.trim().to_lowercase();
    let first = wanted.split_whitespace().next()?;
    if let Some(open) = win::listed().into_iter().map(win::exe).find(|exe| exe.contains(first)) {
        return Some(open);
    }
    let mut found = Vec::new();
    for root in ["APPDATA", "PROGRAMDATA"] {
        links(&PathBuf::from(std::env::var_os(root)?).join(r"Microsoft\Windows\Start Menu\Programs"), &mut found);
    }
    let shell = Com::make("WScript.Shell").ok()?;
    found.iter().filter(|link| link.file_stem().is_some_and(|stem| stem.to_string_lossy().to_lowercase().contains(&wanted))).find_map(|link| {
        let target = shell.part_of("CreateShortcut", vec![link.to_string_lossy().as_ref().into()]).ok()?.text("TargetPath").ok()?;
        (target.to_lowercase().ends_with(".exe") && Path::new(&target).exists()).then(|| file_name(&target))
    })
}

pub fn sessions() -> Vec<Session> {
    let listed = || -> Result<Vec<Session>> {
        let manager = Manager::RequestAsync()?.join()?;
        let now = manager.GetCurrentSession().and_then(|one| one.SourceAppUserModelId()).ok();
        let mut found = Vec::new();
        for (place, one) in manager.GetSessions()?.into_iter().enumerate() {
            let status = one.GetPlaybackInfo()?.PlaybackStatus()?;
            if matches!(status, Status::Closed | Status::Opened) {
                continue;
            }
            let title = one.TryGetMediaPropertiesAsync().and_then(|held| held.join()).and_then(|held| held.Title()).map_or(String::new(), |title| title.to_string_lossy());
            let app = one.SourceAppUserModelId()?;
            found.push(Session { place, title, playing: status == Status::Playing, current: now.as_ref() == Some(&app), app: app.to_string_lossy().to_lowercase() });
        }
        Ok(found)
    };
    within(3, move || listed().unwrap_or_default()).unwrap_or_default()
}

pub fn steer(chosen: &Session, on: bool) -> bool {
    let (place, app) = (chosen.place, chosen.app.clone());
    let turn = move || -> Result<bool> {
        let listed: Vec<_> = Manager::RequestAsync()?.join()?.GetSessions()?.into_iter().collect();
        let fits = |one: &&_| -> bool { windows::Media::Control::GlobalSystemMediaTransportControlsSession::SourceAppUserModelId(one).is_ok_and(|id| id.to_string_lossy().to_lowercase() == app) };
        let Some(session) = listed.iter().skip(place).chain(&listed).find(fits) else { return Ok(false) };
        if on { session.TryPlayAsync()? } else { session.TryPauseAsync()? }.join()
    };
    within(3, move || turn().unwrap_or(false)).unwrap_or(false)
}

fn volume() -> Result<IAudioEndpointVolume> {
    tree::ready();
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

pub fn muted() -> bool {
    volume().and_then(|held| unsafe { held.GetMute() }).is_ok_and(|is| is.as_bool())
}

pub fn loudness() -> Option<u32> {
    volume().and_then(|held| unsafe { held.GetMasterVolumeLevelScalar() }).ok().map(|part| (part * 100.0).round() as u32)
}

pub fn set_loudness(percent: u32) -> bool {
    volume().and_then(|held| unsafe { held.SetMasterVolumeLevelScalar(percent.min(100) as f32 / 100.0, std::ptr::null()) }).is_ok()
}

pub fn mute(on: bool) {
    let _ = volume().and_then(|held| unsafe { held.SetMute(on, std::ptr::null()) });
}

pub fn scripted(id: &str) -> bool {
    Com::running(id).is_ok()
}

pub fn script(id: &str, code: &str) -> Res<(String, Option<Undo>)> {
    let app = Arc::new(Com::running(id).map_err(|_| Fault::Wrong("That app isn't open".into()))?);
    let run = |app: &Com, name: &str, text: &str| app.call(name, DISPATCH_METHOD, vec![text.into()]);
    if id.to_lowercase().starts_with("autocad") {
        run(&app.part("ActiveDocument").map_err(said)?, "SendCommand", &format!("{}\n", code.trim_end())).map_err(said)?;
        return Ok((String::new(), Some(Box::new(move || run(&app.part("ActiveDocument").map_err(said)?, "SendCommand", "_.U\n").map(drop).map_err(said)))));
    }
    let before = if id.to_lowercase().starts_with("photoshop") && app.part("Documents").and_then(|all| all.number("Count")).is_ok_and(|many| many > 0) {
        app.part("ActiveDocument").and_then(|held| held.part("ActiveHistoryState")).ok()
    } else {
        None
    };
    let told = run(&app, "DoJavaScript", code).map_err(said)?;
    let told = BSTR::try_from(&told).map_or(String::new(), |text| text.display().to_string());
    let back = before.map(|before| -> Undo {
        Box::new(move || {
            let document = app.part("ActiveDocument").map_err(said)?;
            let put = |how| document.call("ActiveHistoryState", how, vec![before.given()]);
            put(DISPATCH_PROPERTYPUT).or_else(|_| put(DISPATCH_PROPERTYPUTREF)).map(drop).map_err(said)
        })
    });
    Ok((told, back))
}

pub fn scan_page() -> Res<Frame> {
    let machine = Com::make("WIA.DeviceManager").and_then(|all| all.part("DeviceInfos")).map(|all| all.items(1)).unwrap_or_default().into_iter().find(|one| one.number("Type").is_ok_and(|kind| kind == 1));
    let Some(machine) = machine else { return wrong("I can't find a scanner. Check that it's on and connected") };
    let page = machine.part("Connect").and_then(|held| held.part_of("Items", vec![1.into()])).map_err(said)?;
    for part in page.part("Properties").map_err(said)?.items(1) {
        if part.number("PropertyID").is_ok_and(|id| matches!(id, 6147 | 6148)) {
            let _ = part.call("Value", DISPATCH_PROPERTYPUT, vec![300.into()]);
        }
    }
    let spare = Spare::new()?;
    let held = spare.at("page.bmp");
    let picture = page.part_of("Transfer", vec!["{B96B3CAB-0728-11D3-9D7B-0000F81EF32E}".into()]).map_err(said)?;
    picture.call("SaveFile", DISPATCH_METHOD, vec![held.to_string_lossy().as_ref().into()]).map_err(said)?;
    super::look::picture_at(&held)
}
