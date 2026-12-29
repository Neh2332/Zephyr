#![cfg_attr(windows, windows_subsystem = "windows")]

use zephyr::{install, os, store, ui};

#[cfg(windows)]
fn log_to(file: std::fs::File) {
    use std::os::windows::io::IntoRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::{STD_ERROR_HANDLE, SetStdHandle};
    let _ = unsafe { SetStdHandle(STD_ERROR_HANDLE, HANDLE(file.into_raw_handle())) };
}

#[cfg(unix)]
fn log_to(file: std::fs::File) {
    use std::os::fd::AsRawFd;
    unsafe { libc::dup2(file.as_raw_fd(), 2) };
}

#[cfg(windows)]
fn introduce() {
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows::core::{s, w};
    unsafe extern "C" {
        fn _putenv_s(name: windows::core::PCSTR, value: windows::core::PCSTR) -> i32;
    }
    unsafe {
        _putenv_s(s!("GGML_VK_DISABLE_HOST_VISIBLE_VIDMEM"), s!("1"));
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("Zephyr"));
    }
}

#[cfg(unix)]
fn introduce() {
    unsafe { std::env::set_var("GGML_VK_DISABLE_HOST_VISIBLE_VIDMEM", "1") };
}

fn answer(said: Result<String, String>) -> ! {
    #[cfg(windows)]
    let _ = unsafe { windows::Win32::System::Console::AttachConsole(windows::Win32::System::Console::ATTACH_PARENT_PROCESS) };
    match said {
        Ok(text) => {
            println!("{text}");
            std::process::exit(0)
        }
        Err(text) => {
            eprintln!("{text}");
            std::process::exit(1)
        }
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--version") => answer(Ok(format!("Zephyr {}", env!("CARGO_PKG_VERSION")))),
        Some("--install") => answer(install::install().map(|()| "Zephyr is installed and running".into()).map_err(|error| error.to_string())),
        Some("--quit") => {
            install::ask("quit");
            return;
        }
        _ => {}
    }
    introduce();
    let Some(alone) = install::alone() else {
        install::ask("settings");
        return;
    };
    match std::fs::File::create(store::at("zephyr.log")) {
        Ok(file) => log_to(file),
        Err(error) => eprintln!("The log couldn't be opened: {error}"),
    }
    if let Err(error) = os::machine().map_err(|error| error.to_string()).and_then(|os| ui::run(os, alone)) {
        eprintln!("Zephyr stopped: {error}");
        install::leave(1);
    }
    install::leave(0);
}
