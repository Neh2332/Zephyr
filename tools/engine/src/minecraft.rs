use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use zip::write::SimpleFileOptions;

use crate::pack::{gather, run};

type Done<T> = Result<T, Box<dyn Error>>;

const GAME: &str = "26.3";
const LOADER: &str = "0.20.1";
const BARITONE: &str = "https://github.com/cabaletta/baritone/releases/download/v1.20.0/baritone-api-fabric-1.20.0.jar";
const BARITONE_SHA: &str = "49adfc063cfbfd0b6f08e9d814359807baa2d1768c0d39d6c5968268547cbca6";

fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes.as_ref().iter().map(|byte| format!("{byte:02x}")).collect()
}

fn fetch(path: PathBuf, url: &str, sha: Option<&str>) -> Done<PathBuf> {
    if !path.exists() {
        fs::create_dir_all(path.parent().ok_or("That path has no folder")?)?;
        let part = path.with_extension("part");
        let mut from = ureq::get(url).call()?.into_body().into_reader().take(200_000_000);
        std::io::copy(&mut from, &mut fs::File::create(&part)?)?;
        fs::rename(part, &path)?;
    }
    if let Some(sha) = sha {
        let bytes = fs::read(&path)?;
        if sha != if sha.len() == 40 { hex(Sha1::digest(&bytes)) } else { hex(Sha256::digest(&bytes)) } {
            return Err(format!("{} has the wrong checksum", path.display()).into());
        }
    }
    Ok(path)
}

fn joined(paths: &[&[PathBuf]]) -> Done<OsString> {
    Ok(std::env::join_paths(paths.concat())?)
}

fn within(folder: &Path) -> Done<Vec<(PathBuf, String)>> {
    let mut found = Vec::new();
    gather(folder, "", &mut found)?;
    Ok(found.into_iter().map(|(path, name)| (path, name.trim_start_matches('/').to_string())).collect())
}

fn jar(into: &Path, folders: &[&Path]) -> Done<()> {
    let mut out = zip::ZipWriter::new(fs::File::create(into)?);
    for folder in folders {
        for (path, name) in within(folder)? {
            out.start_file(name, SimpleFileOptions::default())?;
            out.write_all(&fs::read(path)?)?;
        }
    }
    out.finish()?;
    Ok(())
}

fn fresh(folder: &Path) -> Done<()> {
    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }
    Ok(fs::create_dir_all(folder)?)
}

struct Kit {
    root: PathBuf,
    build: PathBuf,
    game: PathBuf,
    java: PathBuf,
}

impl Kit {
    fn open(root: &Path) -> Done<Self> {
        let home = std::env::home_dir().ok_or("There is no home folder")?;
        let game = std::env::var_os("MC_HOME").map(PathBuf::from).unwrap_or_else(|| std::env::var_os("APPDATA").map_or(home.clone(), PathBuf::from).join(".minecraft"));
        let found = || {
            let mut held: Vec<PathBuf> = fs::read_dir(home.join(".gradle/jdks")).ok()?.flatten().map(|one| one.path()).filter(|one| one.to_string_lossy().contains("25") && one.join("bin").exists()).collect();
            held.sort();
            held.into_iter().next().map(|one| one.join("bin"))
        };
        let java = std::env::var_os("JDK25").map(PathBuf::from).or_else(found).unwrap_or_default();
        let build = root.join("build");
        fs::create_dir_all(&build)?;
        Ok(Self { root: root.into(), build, game, java })
    }

    fn start(&self, tool: &str, listed: &str, args: Vec<OsString>) -> Done<Command> {
        let listed = self.build.join(format!("{listed}.args"));
        let lines: Vec<String> = args.iter().map(|one| format!("\"{}\"", one.to_string_lossy().replace('\\', "/"))).collect();
        fs::write(&listed, lines.join("\n"))?;
        let mut command = Command::new(self.java.join(tool));
        command.arg(format!("@{}", listed.display())).current_dir(&self.root);
        Ok(command)
    }

    fn compiled(&self, name: &str, sources: &str, path: OsString) -> Done<PathBuf> {
        let out = self.build.join(name);
        fresh(&out)?;
        let mut args: Vec<OsString> = ["-encoding", "UTF-8", "-proc:none", "-Xlint:-options", "-cp"].map(OsString::from).into();
        args.extend([path, "-d".into(), out.clone().into()]);
        args.extend(within(&self.root.join(sources))?.into_iter().filter(|(_, name)| name.ends_with(".java")).map(|(path, _)| path.into()));
        run(&mut self.start("javac", "javac", args)?)?;
        Ok(out)
    }

    fn libraries(&self) -> Done<(Vec<PathBuf>, String)> {
        let version: Value = serde_json::from_slice(&fs::read(self.game.join(format!("versions/{GAME}/{GAME}.json")))?)?;
        let loader = fetch(self.build.join("loader.json"), &format!("https://meta.fabricmc.net/v2/versions/loader/{GAME}/{LOADER}/profile/json"), None)?;
        let loader: Value = serde_json::from_slice(&fs::read(loader)?)?;
        let word = |held: &Value| held.as_str().unwrap_or_default().to_string();
        let mut paths = vec![self.game.join(format!("versions/{GAME}/{GAME}.jar"))];
        for one in loader["libraries"].as_array().ok_or("The loader lists no libraries")? {
            let full = word(&one["name"]);
            let [group, name, version] = full.split(':').collect::<Vec<_>>()[..] else { return Err(format!("{full} is not a library name").into()) };
            let file = format!("{name}-{version}.jar");
            let url = format!("{}{}/{name}/{version}/{file}", word(&one["url"]), group.replace('.', "/"));
            paths.push(fetch(self.build.join("libs").join(file), &url, one["sha256"].as_str())?);
        }
        let here = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "osx" } else { "linux" };
        for one in version["libraries"].as_array().ok_or("The game lists no libraries")? {
            if one["rules"].as_array().is_some_and(|rules| !rules.iter().any(|rule| rule["os"]["name"] == here)) {
                continue;
            }
            let file = &one["downloads"]["artifact"];
            let path = self.game.join("libraries").join(word(&file["path"]));
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if !name.contains("arm64") {
                paths.push(if path.exists() { path } else { fetch(self.build.join("libs").join(name), &word(&file["url"]), file["sha1"].as_str())? });
            }
        }
        Ok((paths, word(&loader["mainClass"])))
    }

    fn trial(&self, paths: &[PathBuf], main: &str, mods: [&Path; 2], tests: &Path) -> Done<()> {
        let sandbox = self.build.join("sandbox");
        fresh(&sandbox.join("mods"))?;
        for one in mods {
            fs::copy(one, sandbox.join("mods").join(one.file_name().unwrap_or_default()))?;
        }
        jar(&sandbox.join("mods/trial.jar"), &[tests, &self.root.join("trial")])?;
        fs::write(sandbox.join("options.txt"), "onboardAccessibility:false\nrenderDistance:8\nsimulationDistance:6\nmaxFps:60\nsoundCategory_master:0.0\npauseOnLostFocus:false\n")?;
        let assets = std::env::var_os("MC_ASSETS").unwrap_or_else(|| self.game.join("assets").into());
        let mut args: Vec<OsString> = ["-Xmx3G", "--enable-native-access=ALL-UNNAMED", "--add-exports", "java.base/jdk.internal.misc=ALL-UNNAMED", "-cp"].map(OsString::from).into();
        args.extend([joined(&[paths])?, main.into()]);
        args.extend(["--username", "ZephyrTest", "--version", GAME, "--gameDir"].map(OsString::from));
        args.extend([sandbox.clone().into(), "--assetsDir".into(), assets]);
        args.extend(["--assetIndex", "34", "--accessToken", "0", "--width", "1000", "--height", "620"].map(OsString::from));
        let mut game = self.start("java", "trial", args)?.current_dir(&sandbox).env("ZEPHYR_DATA", sandbox.join("zephyr")).spawn()?;
        let limit = std::env::var("TRIAL_SECONDS").ok().and_then(|held| held.parse().ok()).unwrap_or(1500);
        let began = Instant::now();
        while game.try_wait()?.is_none() {
            if began.elapsed() > Duration::from_secs(limit) {
                game.kill()?;
                return Err("The trial took too long".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        println!("{}", fs::read_to_string(sandbox.join("trial.txt"))?);
        Ok(())
    }
}

pub fn build(root: &Path, trial: bool) -> Done<()> {
    let kit = Kit::open(root)?;
    let (paths, main) = kit.libraries()?;
    let baritone = fetch(kit.build.join("baritone-api-fabric-1.20.0.jar"), BARITONE, Some(BARITONE_SHA))?;
    let with = [baritone.clone()];
    let out = kit.compiled("classes", "src", joined(&[&paths, &with])?)?;
    let tests = kit.compiled("tests", "test", joined(&[std::slice::from_ref(&out), &paths, &with])?)?;
    let path = joined(&[&[out.clone(), tests.clone()], &paths])?;
    run(&mut kit.start("java", "java", vec!["-ea".into(), "-cp".into(), path, "zephyr.link.Checks".into()])?)?;
    let made = kit.build.join("zephyr-link-1.0.0.jar");
    jar(&made, &[&out, &root.join("resources")])?;
    let bytes = fs::read(&baritone)?;
    let name = baritone.file_name().unwrap_or_default().to_string_lossy();
    let index = json!({
        "formatVersion": 1, "game": "minecraft", "versionId": "1.0.0", "name": "Zephyr Minecraft",
        "files": [{
            "path": format!("mods/{name}"), "hashes": { "sha1": hex(Sha1::digest(&bytes)), "sha512": hex(Sha512::digest(&bytes)) },
            "env": { "client": "required", "server": "unsupported" }, "downloads": [BARITONE], "fileSize": bytes.len(),
        }],
        "dependencies": { "minecraft": GAME, "fabric-loader": LOADER },
    });
    let mut whole = zip::ZipWriter::new(fs::File::create(kit.build.join(format!("Zephyr-Minecraft-{GAME}.mrpack")))?);
    whole.start_file("modrinth.index.json", SimpleFileOptions::default())?;
    whole.write_all(index.to_string().as_bytes())?;
    whole.start_file("overrides/mods/zephyr-link-1.0.0.jar", SimpleFileOptions::default())?;
    whole.write_all(&fs::read(&made)?)?;
    whole.finish()?;
    println!("Built {}", made.display());
    if trial { kit.trial(&paths, &main, [&baritone, &made], &tests) } else { Ok(()) }
}
