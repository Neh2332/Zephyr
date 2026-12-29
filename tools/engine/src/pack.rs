use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use zip::write::SimpleFileOptions;

const ABOUT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Zephyr</string>
<key>CFBundleIdentifier</key><string>com.zephyr.app</string>
<key>CFBundleExecutable</key><string>zephyr</string>
<key>CFBundleIconFile</key><string>zephyr</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>VERSION</string>
<key>CFBundleVersion</key><string>VERSION</string>
<key>LSMinimumSystemVersion</key><string>15.0</string>
<key>LSUIElement</key><true/>
<key>NSHighResolutionCapable</key><true/>
<key>NSMicrophoneUsageDescription</key><string>Zephyr listens for what you ask it to do. The sound stays on this Mac.</string>
<key>NSAudioCaptureUsageDescription</key><string>Zephyr writes down both sides of a call when you turn on call mode.</string>
<key>NSAppleEventsUsageDescription</key><string>Zephyr controls apps when you ask it to.</string>
</dict></plist>
"#;

type Done<T> = Result<T, Box<dyn Error>>;

pub fn run(command: &mut Command) -> Done<()> {
    if command.status()?.success() { Ok(()) } else { Err(format!("{} failed", command.get_program().display()).into()) }
}

fn icon(picture: &[u8]) -> Vec<u8> {
    let long = |size: usize| (size as u32).to_be_bytes();
    [b"icns".as_slice(), &long(picture.len() + 16), b"ic08", &long(picture.len() + 8), picture].concat()
}

pub fn gather(from: &Path, at: &str, found: &mut Vec<(PathBuf, String)>) -> Done<()> {
    let mut held: Vec<PathBuf> = fs::read_dir(from)?.map(|one| one.map(|one| one.path())).collect::<Result<_, _>>()?;
    held.sort();
    for one in held {
        let name = format!("{at}/{}", one.file_name().unwrap_or_default().to_string_lossy());
        if one.is_dir() {
            gather(&one, &name, found)?;
        } else {
            found.push((one, name));
        }
    }
    Ok(())
}

pub fn pack(root: &Path, engine: &Path) -> Done<()> {
    let version = fs::read_to_string(root.join("Cargo.toml"))?.lines().find_map(|line| line.strip_prefix("version = ")).ok_or("Cargo.toml has no version")?.trim_matches('"').to_string();
    let flags: Vec<String> = [std::env::home_dir(), Some(root.into())].into_iter().flatten().map(|one| format!("--remap-path-prefix={}=.", one.display())).collect();
    run(Command::new("cargo").args(["build", "--release", "--bin", "zephyr"]).current_dir(root).env("CARGO_ENCODED_RUSTFLAGS", flags.join("\u{1f}")))?;
    let built = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), |held| root.join(held)).join("release");
    let (windows, mac) = (cfg!(windows), cfg!(target_os = "macos"));
    let name = if mac { "Zephyr.app" } else { "Zephyr" };
    let (dist, whole) = (root.join("dist"), root.join("dist").join(name));
    let _ = fs::remove_dir_all(&whole);
    let (programs, libraries) = if mac { (whole.join("Contents/MacOS"), whole.join("Contents/Frameworks")) } else { (whole.clone(), whole.clone()) };
    fs::create_dir_all(&programs)?;
    fs::copy(built.join(if windows { "zephyr.exe" } else { "zephyr" }), programs.join(if windows { "Zephyr.exe" } else { "zephyr" }))?;
    super::copy(&engine.join(if windows { "bin" } else { "lib" }), &libraries)?;
    let _ = fs::remove_file(libraries.join("transcribe-link.json"));
    if windows {
        let system = PathBuf::from(std::env::var("SystemRoot")?).join("System32");
        for name in ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"] {
            fs::copy(system.join(name), libraries.join(name))?;
        }
    }
    if mac {
        let picture = fs::read(root.join("src/assets/zephyr.png"))?;
        fs::create_dir_all(whole.join("Contents/Resources"))?;
        fs::write(whole.join("Contents/Resources/zephyr.icns"), icon(&picture))?;
        fs::write(whole.join("Contents/Info.plist"), ABOUT.replace("VERSION", &version))?;
        run(Command::new("codesign").args(["--force", "--deep", "--sign", "-"]).arg(&whole))?;
    } else {
        fs::copy(root.join("LICENSE"), whole.join("LICENSE"))?;
        fs::copy(root.join("src/assets/zephyr.png"), whole.join("zephyr.png"))?;
    }
    let mut files = Vec::new();
    gather(&whole, name, &mut files)?;
    let packed = dist.join(format!("zephyr-{}-{}.zip", std::env::consts::OS, std::env::consts::ARCH));
    let mut out = zip::ZipWriter::new(fs::File::create(&packed)?);
    for (path, name) in files {
        let runs = path.parent() == Some(programs.as_path()) && matches!(path.extension(), None) && !name.ends_with("LICENSE");
        out.start_file(name, SimpleFileOptions::default().unix_permissions(if runs { 0o755 } else { 0o644 }))?;
        out.write_all(&fs::read(path)?)?;
    }
    out.finish()?;
    println!("Packed {} and {}", whole.display(), packed.display());
    Ok(())
}

#[test]
fn an_icon_holds_its_picture() {
    let made = icon(&[7; 10]);
    assert_eq!(&made[..8], b"icns\0\0\0\x1a");
    assert_eq!(&made[8..16], b"ic08\0\0\0\x12");
}
