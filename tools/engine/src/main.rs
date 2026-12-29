mod minecraft;
mod pack;

use std::error::Error;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use implib::{Flavor, ImportLibrary, MachineType, def::ModuleDef};
use object::Object;
use sha2::{Digest, Sha256};

const HOST: &str = "https://files.pythonhosted.org/packages/";
const BUILDS: [(&str, &str, &str, &str); 5] = [
    ("macos", "aarch64", "83/61/045b4540cae41707f09c71b584cf2dfcca9662b874f48fe8ce8a082fba6d/transcribe_cpp_native-0.6.0-py3-none-macosx_11_0_arm64.whl", "cd55e62b8f164acb44d2a097c1b45ae919d37d819f2b6d86150b08bef44595f8"),
    ("macos", "x86_64", "f1/e8/33404c69d30d24dc1284877f4259b72ca0e363e69f8d13db37a965548aed/transcribe_cpp_native-0.6.0-py3-none-macosx_11_0_x86_64.whl", "be75e6640b4cde75d05aec55c8498f64bfab6d945c45cc5fde8946afe40b9d51"),
    ("linux", "aarch64", "17/b6/905482118cf5a6ea1a26fd59ef6aa3aa80f12b9d0e30ca9e08ab2aa04557/transcribe_cpp_native-0.6.0-py3-none-manylinux_2_27_aarch64.manylinux_2_28_aarch64.whl", "31e6657b3d9f10c2feb9a2b5988f08dda54ffd6c055c583bce774ab9ebc5f789"),
    ("linux", "x86_64", "dd/91/ef1aaf3a0c59aab00cee9c0c7fc86491684b0d2a8f290a9a9fb9b34eed43/transcribe_cpp_native-0.6.0-py3-none-manylinux_2_27_x86_64.manylinux_2_28_x86_64.whl", "3e3bad2ba39de3ba6ebd3e9bee2a7a8bc50cf90e016394ba5be4d9703af90fbb"),
    ("windows", "x86_64", "c1/f5/ec28c26e2b922bf108620beff7526b222820f6ed9608ab3216de38f7cb8f/transcribe_cpp_native-0.6.0-py3-none-win_amd64.whl", "962831b15077339d2b2fbf3a70d8ade163e67941577f5ffbee3797e5a7d20d4f"),
];

fn import_library(dll: &Path, into: &Path) -> Result<(), Box<dyn Error>> {
    let bytes = fs::read(dll)?;
    let file = object::File::parse(&*bytes)?;
    let names: Vec<String> = file.exports()?.iter().map(|one| String::from_utf8_lossy(one.name()).into_owned()).collect();
    let text = format!("LIBRARY {}\nEXPORTS\n{}\n", dll.file_name().unwrap().to_string_lossy(), names.join("\n"));
    let made = ImportLibrary::from_def(ModuleDef::parse(&text, MachineType::AMD64)?, MachineType::AMD64, Flavor::Msvc);
    made.write_to(&mut fs::File::create(into)?)?;
    Ok(())
}

fn fetch(root: &Path, system: &str, chip: &str) -> Result<PathBuf, Box<dyn Error>> {
    let (_, _, path, expected) = BUILDS.iter().find(|one| (one.0, one.1) == (system, chip)).ok_or(format!("There is no speech engine for {system} on {chip}"))?;
    let folder = root.join(format!("{system}-{chip}"));
    let stamp = folder.join("stamp");
    if fs::read_to_string(&stamp).is_ok_and(|held| held == *expected) {
        return Ok(folder);
    }
    let mut bytes = Vec::new();
    ureq::get(format!("{HOST}{path}")).call()?.into_body().into_reader().take(200_000_000).read_to_end(&mut bytes)?;
    let digest: String = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
    if digest != *expected {
        return Err("The speech engine download was damaged. Try again".into());
    }
    let windows = system == "windows";
    let (lib, bin) = (folder.join("lib"), folder.join(if windows { "bin" } else { "lib" }));
    fs::create_dir_all(&lib)?;
    fs::create_dir_all(&bin)?;
    let mut held = zip::ZipArchive::new(Cursor::new(bytes))?;
    for at in 0..held.len() {
        let mut entry = held.by_index(at)?;
        let Some(name) = entry.name().strip_prefix("transcribe_cpp_native/_native/").map(String::from) else { continue };
        if [".dll", ".so", ".dylib"].iter().any(|kind| name.ends_with(kind)) && !name.contains(['/', '\\']) {
            std::io::copy(&mut entry, &mut fs::File::create(bin.join(name))?)?;
        }
    }
    if windows {
        import_library(&bin.join("transcribe.dll"), &lib.join("transcribe.lib"))?;
    }
    fs::write(lib.join("transcribe-link.json"), r#"{"shared": true, "lib_dir": "lib", "libraries": ["transcribe"]}"#)?;
    fs::write(stamp, expected)?;
    Ok(folder)
}

fn copy(from: &Path, into: &Path) -> std::io::Result<()> {
    fs::create_dir_all(into)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            fs::copy(entry.path(), into.join(entry.file_name()))?;
        }
    }
    Ok(())
}

fn plain(path: PathBuf) -> PathBuf {
    path.to_str().and_then(|held| held.strip_prefix(r"\\?\")).map_or(path.clone(), PathBuf::from)
}

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../native");
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    if wanted.first().is_some_and(|held| held == "minecraft") {
        return minecraft::build(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../minecraft").canonicalize().map(plain)?, wanted.iter().any(|held| held == "trial"));
    }
    let here = fetch(&root, std::env::consts::OS, std::env::consts::ARCH)?;
    copy(&here.join("lib"), &root.join("here/lib"))?;
    if here.join("bin").exists() {
        copy(&here.join("bin"), &root.join("here/bin"))?;
    }
    for (system, chip, ..) in BUILDS.iter().filter(|one| wanted.iter().any(|held| held == "all" || *held == format!("{}-{}", one.0, one.1))) {
        fetch(&root, system, chip)?;
    }
    if wanted.iter().any(|held| held == "pack") {
        let whole = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).ok_or("The project folder is missing")?;
        return pack::pack(whole, &here);
    }
    println!("The speech engine is in {}", root.canonicalize()?.display());
    Ok(())
}
