use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::child::quiet;
use crate::fault::{Res, wrong};
use crate::store;

pub const NAME: &str = if cfg!(target_os = "macos") { "Zephyr.app" } else { "Zephyr" };

const PROGRAM: &str = if cfg!(windows) {
    "Zephyr.exe"
} else if cfg!(target_os = "macos") {
    "Contents/MacOS/zephyr"
} else {
    "zephyr"
};

#[cfg(windows)]
const SHORTCUTS: &str = r"
$shell = New-Object -ComObject WScript.Shell
foreach ($folder in [Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop')) {
    $link = $shell.CreateShortcut(($folder + '\Zephyr.lnk'))
    $link.TargetPath = $env:ZEPHYR_EXE
    $link.WorkingDirectory = Split-Path $env:ZEPHYR_EXE
    $link.Description = 'Talk to your PC'
    $link.Save()
}
";

pub fn leave(code: i32) -> ! {
    #[cfg(unix)]
    unsafe {
        libc::_exit(code)
    }
    #[cfg(not(unix))]
    std::process::exit(code)
}

pub fn home() -> PathBuf {
    if cfg!(windows) {
        store::DATA.parent().unwrap_or(&store::DATA).join("Programs").join(NAME)
    } else if cfg!(target_os = "macos") {
        store::home().join("Applications").join(NAME)
    } else {
        store::home().join(".local/lib").join(NAME)
    }
}

pub fn program_in(root: &Path) -> PathBuf {
    root.join(PROGRAM)
}

pub fn root() -> Option<PathBuf> {
    let program = dunce::canonicalize(std::env::current_exe().ok()?).ok()?;
    let root = program.ancestors().nth(PROGRAM.split('/').count())?;
    Some(root.into())
}

pub struct Alone {
    _lock: File,
    listener: TcpListener,
}

pub fn alone() -> Option<Alone> {
    fs::create_dir_all(&*store::DATA).ok()?;
    let lock = File::options().create(true).truncate(false).write(true).open(store::at("zephyr.lock")).ok()?;
    lock.try_lock().ok()?;
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    fs::write(store::at("zephyr.port"), listener.local_addr().ok()?.port().to_string()).ok()?;
    Some(Alone { _lock: lock, listener })
}

impl Alone {
    pub fn answer(self, tell: impl Fn(&str) + Send + 'static) {
        std::thread::spawn(move || {
            let whole = self;
            for one in whole.listener.incoming().flatten() {
                let _ = one.set_read_timeout(Some(Duration::from_secs(1)));
                let mut line = String::new();
                if BufReader::new(std::io::Read::take(&one, 64)).read_line(&mut line).is_ok() {
                    let _ = (&one).write_all(env!("CARGO_PKG_VERSION").as_bytes());
                    tell(line.trim());
                }
            }
        });
    }
}

pub fn ask(word: &str) -> Option<String> {
    let port: u16 = fs::read_to_string(store::at("zephyr.port")).ok()?.trim().parse().ok()?;
    let mut line = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(500)).ok()?;
    line.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    line.write_all(format!("{word}\n").as_bytes()).ok()?;
    std::io::read_to_string(line).ok().filter(|said| !said.is_empty())
}

fn wait_for(longest: u64, mut good: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(longest);
    while !good() {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    true
}

fn closed() -> bool {
    #[cfg(windows)]
    if crate::os::windows::ask_the_old_one(false) {
        return false;
    }
    let Ok(lock) = File::options().create(true).truncate(false).write(true).open(store::at("zephyr.lock")) else { return true };
    lock.try_lock().is_ok()
}

fn close_running() -> Res<()> {
    ask("quit");
    #[cfg(windows)]
    crate::os::windows::ask_the_old_one(true);
    if wait_for(15, closed) { Ok(()) } else { wrong("Zephyr didn't close. Quit it and try again") }
}

fn copy_all(from: &Path, to: &Path) -> Res<()> {
    fs::create_dir_all(to)?;
    for one in fs::read_dir(from)? {
        let one = one?;
        let target = to.join(one.file_name());
        if one.file_type()?.is_dir() {
            copy_all(&one.path(), &target)?;
        } else {
            fs::copy(one.path(), target)?;
        }
    }
    Ok(())
}

fn beside(root: &Path, end: &str) -> PathBuf {
    root.with_file_name(format!("{NAME}.{end}"))
}

fn moved(from: &Path, to: &Path) -> Res<()> {
    let _ = fs::remove_dir_all(to);
    let last = std::cell::RefCell::new(None);
    let done = wait_for(10, || fs::rename(from, to).map_err(|error| *last.borrow_mut() = Some(error)).is_ok());
    if done { Ok(()) } else { wrong(last.take().map_or_else(String::new, |error| error.to_string())) }
}

fn start(root: &Path, updated: &str) -> bool {
    let mut command = quiet(program_in(root));
    command.env("ZEPHYR_UPDATED", updated).current_dir(root).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let Ok(mut child) = command.spawn() else { return false };
    let gone = std::cell::Cell::new(false);
    wait_for(30, || {
        gone.set(!matches!(child.try_wait(), Ok(None)));
        gone.get() || ask("hello").is_some()
    }) && !gone.get()
}

pub fn install() -> Res<()> {
    let (Some(from), to) = (root(), home()) else { return wrong("I can't tell where this copy is") };
    if from == to {
        return wrong("This copy is already installed");
    }
    if from.join("deps").exists() {
        return wrong("Run this from a packed copy. Make one with cargo pack");
    }
    let (fresh, old, bad) = (beside(&to, "new"), beside(&to, "old"), beside(&to, "bad"));
    let _ = fs::remove_dir_all(&fresh);
    copy_all(&from, &fresh)?;
    close_running()?;
    let before = to.exists();
    if before {
        moved(&to, &old)?;
    }
    if let Err(error) = moved(&fresh, &to) {
        if before {
            moved(&old, &to)?;
        }
        return Err(error);
    }
    shortcuts(&to)?;
    if start(&to, if before { "1" } else { "" }) {
        let _ = fs::remove_dir_all(&old);
        return Ok(());
    }
    let _ = close_running();
    if !before {
        return wrong("Zephyr was installed but didn't start. Look at zephyr.log in its data folder");
    }
    moved(&to, &bad)?;
    moved(&old, &to)?;
    start(&to, "failed");
    wrong("The new version did not start, so the previous one is back")
}

#[cfg(windows)]
fn shortcuts(root: &Path) -> Res<()> {
    quiet("powershell").args(["-NoProfile", "-Command", SHORTCUTS]).env("ZEPHYR_EXE", program_in(root)).status()?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn shortcuts(_root: &Path) -> Res<()> {
    Ok(())
}

#[cfg(target_os = "linux")]
fn shortcuts(root: &Path) -> Res<()> {
    let share = store::home().join(".local/share");
    let (menu, icons, bin) = (share.join("applications"), share.join("icons/hicolor/256x256/apps"), store::home().join(".local/bin"));
    for folder in [&menu, &icons, &bin] {
        fs::create_dir_all(folder)?;
    }
    fs::copy(root.join("zephyr.png"), icons.join("zephyr.png"))?;
    fs::write(menu.join("zephyr.desktop"), entry(&program_in(root)))?;
    let link = bin.join("zephyr");
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(program_in(root), link)?;
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
fn entry(program: &Path) -> String {
    let quoted = program.to_string_lossy().replace('\\', r"\\\\").replace('"', r#"\\""#).replace('$', r"\\$").replace('`', r"\\`").replace('%', "%%");
    format!("[Desktop Entry]\nType=Application\nName=Zephyr\nComment=Talk to your computer\nExec=\"{quoted}\"\nIcon=zephyr\nCategories=Utility;\nStartupNotify=false\n")
}

#[cfg(any(target_os = "macos", test))]
fn agent_file(program: &Path) -> String {
    let safe = program.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>Label</key><string>com.zephyr.start</string><key>ProgramArguments</key><array><string>{safe}</string></array><key>RunAtLoad</key><true/></dict></plist>\n")
}

#[cfg(not(windows))]
fn start_file() -> PathBuf {
    if cfg!(target_os = "macos") {
        store::home().join("Library/LaunchAgents/com.zephyr.start.plist")
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| store::home().join(".config"), PathBuf::from).join("autostart/zephyr.desktop")
    }
}

#[cfg(not(windows))]
pub fn starts_with_computer() -> bool {
    start_file().is_file()
}

#[cfg(not(windows))]
pub fn start_with_computer(on: bool) -> Res<()> {
    let file = start_file();
    if !on {
        if file.exists() {
            fs::remove_file(file)?;
        }
        return Ok(());
    }
    fs::create_dir_all(file.parent().unwrap_or(&file))?;
    let program = std::env::current_exe()?;
    #[cfg(target_os = "macos")]
    let text = agent_file(&program);
    #[cfg(not(target_os = "macos"))]
    let text = entry(&program);
    Ok(fs::write(file, text)?)
}

#[cfg(windows)]
pub fn starts_with_computer() -> bool {
    crate::os::windows::run_entry().is_some_and(|held| !held.is_empty())
}

#[cfg(windows)]
pub fn start_with_computer(on: bool) -> Res<()> {
    let program = std::env::current_exe()?;
    crate::os::windows::set_run_entry(on.then(|| format!("\"{}\"", program.display())).as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_copy_reaches_the_first() {
        let first = alone().unwrap();
        assert!(alone().is_none());
        let (send, heard) = std::sync::mpsc::channel();
        first.answer(move |word| send.send(word.to_string()).unwrap());
        assert_eq!(ask("settings").as_deref(), Some(env!("CARGO_PKG_VERSION")));
        assert_eq!(heard.recv_timeout(Duration::from_secs(2)).unwrap(), "settings");
        assert!(alone().is_none());
    }

    #[test]
    fn copies_and_moves_whole_folders() {
        let spare = crate::child::Spare::new().unwrap();
        let from = spare.path().join("a");
        fs::create_dir_all(from.join("b")).unwrap();
        fs::write(from.join("b/c"), "x").unwrap();
        copy_all(&from, &spare.path().join("d")).unwrap();
        moved(&spare.path().join("d"), &spare.path().join("e")).unwrap();
        assert_eq!(fs::read_to_string(spare.path().join("e/b/c")).unwrap(), "x");
    }

    #[test]
    fn start_entries_are_quoted() {
        assert!(entry(Path::new("/a b/100%/zephyr")).contains("Exec=\"/a b/100%%/zephyr\"\n"));
        assert!(agent_file(Path::new("/a&b/zephyr")).contains("<string>/a&amp;b/zephyr</string>"));
    }
}
