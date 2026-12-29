use std::path::Path;

use crate::child::{on_path, quiet};
use crate::fault::{Fault, Res, wrong};
use crate::files;
use crate::frame::Frame;
use crate::images;

pub fn said(program: &str, given: &[&str]) -> Option<String> {
    let held = quiet(on_path(program)?).args(given).output().ok()?;
    held.status.success().then(|| String::from_utf8_lossy(&held.stdout).trim().to_string())
}

pub fn printer() -> Option<String> {
    let held = quiet(on_path("lpstat")?).arg("-d").env("LC_ALL", "C").output().ok()?;
    String::from_utf8_lossy(&held.stdout).trim().strip_prefix("system default destination: ").map(String::from)
}

pub fn print_file(path: &Path, copies: usize) -> Res<()> {
    if printer().is_none() {
        return wrong("This computer has no printer set up");
    }
    if !matches!(files::kind_of(path), "pdf" | "picture") && path.extension().is_none_or(|end| end != "txt") {
        let office = on_path("soffice").or_else(|| on_path("libreoffice")).or_else(|| Some("/Applications/LibreOffice.app/Contents/MacOS/soffice".into()).filter(|path: &std::path::PathBuf| path.is_file()));
        let Some(office) = office else { return wrong("Printing that kind of file needs LibreOffice") };
        let done = (0..copies).all(|_| quiet(&office).args(["--headless", "-p"]).arg(path).status().is_ok_and(|ended| ended.success()));
        return if done { Ok(()) } else { wrong("The printer refused that") };
    }
    match said("lp", &["-n", &copies.to_string(), "-o", "fit-to-page", "--", &path.to_string_lossy()]) {
        Some(_) => Ok(()),
        None => wrong("The printer refused that"),
    }
}

pub fn scan_page() -> Res<Frame> {
    let Some(program) = on_path("scanimage") else { return wrong("Scanning needs the SANE tools, which have scanimage") };
    let held = quiet(program).args(["--format=png", "--resolution=300"]).output()?;
    if !held.status.success() || held.stdout.is_empty() {
        return wrong("I can't find a scanner. Check that it's on and connected");
    }
    let page = image::load_from_memory(&held.stdout).map_err(|error| Fault::Wrong(format!("The scan couldn't be read: {error}")))?;
    Ok(images::frame_of(&page))
}
