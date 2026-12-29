use std::path::PathBuf;
use std::sync::Mutex;

use crate::fault::{Res, wrong};
use crate::fetch::pull;
use crate::store;

type Part = (&'static str, &'static str, &'static str, u64, &'static str, &'static str);

const HOST: &str = "https://files.pythonhosted.org/packages/";
const PARTS: [Part; 10] = [
    ("ffmpeg", "windows", "x86_64", 38893844, "c5d528e1daa9c17c71d7a600c31e1a0983ca739a20dd014159b2b7431b0b1ea7", "d9/07/73b19acba7237928a8199c5526d9370b842bf51db457c4cbe835d7d2b9cd/imageio_ffmpeg-0.8.2-py3-none-win_amd64.whl"),
    ("ffmpeg", "macos", "x86_64", 26974745, "f9cbd6416cf0238f0e94167d91b3326b22d4588eeae1fd788c2e7cac9fc0c7c5", "9a/ba/3fec33193ac1ac28eb1a096d753955fa1db6cb09affc9eb935f3f6abbb2f/imageio_ffmpeg-0.8.2-py3-none-macosx_10_13_x86_64.whl"),
    ("ffmpeg", "macos", "aarch64", 22625837, "113f7c0b6ea4bbc67005ddb0d8b63ed27a35b01c13c79ea9c459442f627aa4f3", "dc/4d/6dd3d55215c69761ffcdd5042ac761cc8b70f2777f363e0e7850336523d0/imageio_ffmpeg-0.8.2-py3-none-macosx_12_0_arm64.whl"),
    ("ffmpeg", "linux", "aarch64", 60956994, "adc2265a001ea60b92b11898c01e47a4d1f3ff8443d7d5992c8e907dbfe8da92", "1f/bb/215ed2738b3bc7ecfd2021d6017fcecfdd596615ff2ee4316e04ddd34868/imageio_ffmpeg-0.8.2-py3-none-manylinux_2_28_aarch64.whl"),
    ("ffmpeg", "linux", "x86_64", 67998765, "4749aa8d7c46c0c194373e97d0dba0b8cee66cd1c4fcea84a91ac37d46f79dc1", "5d/14/3b70aad546d18016d41ab45f41046ea0ab857a9b353fdf12f3f07a7a6f15/imageio_ffmpeg-0.8.2-py3-none-manylinux_2_28_x86_64.whl"),
    ("claude", "windows", "x86_64", 161077472, "93705641da3be6169cd3320677a9fede05d81e3ca188e613d7d6de4c4b46ba8c", "b2/57/e637f4c8bf4add7de33727000405f4e9dc814ab8185fd3b51de18fdf3221/claude_agent_sdk-0.2.205-py3-none-win_amd64.whl"),
    ("claude", "macos", "x86_64", 152735222, "fb5b4c846c4eed689276bf4971dacd98370640384d4079b747a36ddb6c471bc1", "53/36/a7d4a1e2f2f4e4da38748db0a3e5050433f0c5288214e8831e1fa3709df3/claude_agent_sdk-0.2.205-py3-none-macosx_11_0_x86_64.whl"),
    ("claude", "macos", "aarch64", 151486669, "d444f2eb02c3af346aed5b34b4631778f4dca2527e5d670125b43efc876391da", "30/d1/955ffaec8f75758d9e6805322be947bc506524ad7af3b16fb3bff854220c/claude_agent_sdk-0.2.205-py3-none-macosx_11_0_arm64.whl"),
    ("claude", "linux", "aarch64", 160586342, "c6e9fb6d6eac3a9b5486aac2e7f34ee13807b5022f869f77199752b62e2f1ade", "89/c6/e9eab4941bb51267313f0577715f2aabbe4caf01ce68b89675c98dd2159f/claude_agent_sdk-0.2.205-py3-none-manylinux_2_17_aarch64.whl"),
    ("claude", "linux", "x86_64", 158380888, "54c62ab2fca0ba1ecb5c6b90949e2bd67a0de24390534252a5170a984974ffa8", "2f/9a/d850ff6fa0a7bea49192bec8320ba8eae0c3d2404c1a44dcff28380104ee/claude_agent_sdk-0.2.205-py3-none-manylinux_2_17_x86_64.whl"),
];

static GETTING: Mutex<()> = Mutex::new(());

fn place(name: &str) -> PathBuf {
    store::at("bin").join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

pub fn ready(name: &str) -> Option<PathBuf> {
    Some(place(name)).filter(|path| path.is_file())
}

fn program_in(name: &str, held: &str) -> bool {
    let file = held.rsplit('/').next().unwrap_or("");
    match name {
        "claude" => held.contains("/_bundled/") && matches!(file, "claude" | "claude.exe"),
        _ => held.contains("/binaries/") && file.starts_with("ffmpeg"),
    }
}

pub fn get(name: &str, progress: &dyn Fn(f64)) -> Res<PathBuf> {
    let _one = GETTING.lock().unwrap_or_else(|held| held.into_inner());
    if let Some(path) = ready(name) {
        return Ok(path);
    }
    let here = (name, std::env::consts::OS, std::env::consts::ARCH);
    let Some(&(_, _, _, size, sha256, from)) = PARTS.iter().find(|one| (one.0, one.1, one.2) == here) else {
        return wrong(format!("I can't get {name} for this computer. Install it, then try again"));
    };
    let target = place(name);
    let (packed, fresh) = (target.with_extension("zip"), target.with_extension("new"));
    std::fs::create_dir_all(store::at("bin"))?;
    let mut done = 0;
    pull(&format!("{HOST}{from}"), &packed, size, sha256, &mut |many| {
        done += many;
        progress(done as f64 / size as f64);
    })?;
    let mut held = zip::ZipArchive::new(std::fs::File::open(&packed)?).map_err(|error| error.to_string())?;
    let Some(inside) = held.file_names().find(|held| program_in(name, held)).map(String::from) else { return wrong("The download didn't hold what it should") };
    std::io::copy(&mut held.by_name(&inside).map_err(|error| error.to_string())?, &mut std::fs::File::create(&fresh)?)?;
    #[cfg(unix)]
    std::fs::set_permissions(&fresh, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    std::fs::rename(fresh, &target)?;
    drop(held);
    let _ = std::fs::remove_file(packed);
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "downloads the real programs"]
    fn real_parts_run() {
        for name in ["ffmpeg", "claude"] {
            let path = get(name, &|_| {}).unwrap();
            let flag = if name == "claude" { "--version" } else { "-version" };
            assert!(crate::child::quiet(path).arg(flag).output().unwrap().status.success(), "{name}");
        }
    }

    #[test]
    fn every_system_has_every_part() {
        for name in ["ffmpeg", "claude"] {
            for (system, chip) in [("windows", "x86_64"), ("macos", "x86_64"), ("macos", "aarch64"), ("linux", "x86_64"), ("linux", "aarch64")] {
                assert_eq!(PARTS.iter().filter(|one| (one.0, one.1, one.2) == (name, system, chip) && one.4.len() == 64).count(), 1);
            }
        }
        assert!(program_in("ffmpeg", "imageio_ffmpeg/binaries/ffmpeg-win-x86_64-v7.1.exe") && !program_in("ffmpeg", "imageio_ffmpeg/binaries/README.md"));
        assert!(program_in("claude", "claude_agent_sdk/_bundled/claude") && !program_in("claude", "claude_agent_sdk/client.py"));
    }
}
