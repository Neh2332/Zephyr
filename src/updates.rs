use std::path::Path;

use serde_json::Value;

use crate::child::quiet;
use crate::fault::{Res, wrong};
use crate::fetch;
use crate::install;
use crate::store;

const LATEST: &str = "https://api.github.com/repos/Neh2332/Zephyr/releases/latest";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    from: String,
    size: u64,
    sha256: String,
}

pub fn installed() -> bool {
    install::root().is_some_and(|root| root == install::home())
}

fn parts(version: &str) -> Option<[u32; 3]> {
    let held: Vec<u32> = version.trim_start_matches('v').split('.').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    held.try_into().ok()
}

fn newer(answer: &Value, running: &str, wanted: &str) -> Option<Release> {
    let version = answer["tag_name"].as_str()?;
    if parts(version)? <= parts(running)? {
        return None;
    }
    let asset = answer["assets"].as_array()?.iter().find(|one| one["name"] == wanted)?;
    Some(Release {
        version: version.trim_start_matches('v').into(),
        from: asset["browser_download_url"].as_str().filter(|from| from.starts_with("https://"))?.into(),
        size: asset["size"].as_u64()?,
        sha256: asset["digest"].as_str()?.strip_prefix("sha256:")?.into(),
    })
}

pub fn waiting() -> Res<Option<Release>> {
    let mut answer = match fetch::agent().get(LATEST).header("accept", "application/vnd.github+json").call() {
        Ok(answer) => answer,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(error) => return wrong(format!("Check your internet ({error})")),
    };
    let held: Value = answer.body_mut().with_config().limit(4 << 20).read_to_string().ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    Ok(newer(&held, env!("CARGO_PKG_VERSION"), &format!("zephyr-{}-{}.zip", std::env::consts::OS, std::env::consts::ARCH)))
}

pub fn unpack(packed: &Path, into: &Path) -> Res<()> {
    let _ = std::fs::remove_dir_all(into);
    let mut held = zip::ZipArchive::new(std::fs::File::open(packed)?).map_err(|error| error.to_string())?;
    held.extract(into).map_err(|error| error.to_string())?;
    Ok(())
}

pub fn install(release: &Release) -> Res<()> {
    let folder = store::at("update");
    std::fs::create_dir_all(&folder)?;
    let packed = folder.join("release.zip");
    fetch::pull(&release.from, &packed, release.size, &release.sha256, &mut |_| {})?;
    let fresh = folder.join("fresh");
    unpack(&packed, &fresh)?;
    let program = install::program_in(&fresh.join(install::NAME));
    if !program.is_file() {
        return wrong("The new version is missing its program");
    }
    let log = std::fs::File::create(store::at("update.log"))?;
    quiet(program).arg("--install").stdout(log.try_clone()?).stderr(log).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_newer_release_for_this_computer_counts() {
        let answer = |tag: &str| json!({ "tag_name": tag, "assets": [{ "name": "zephyr-linux-x86_64.zip", "size": 5, "digest": "sha256:ab", "browser_download_url": "https://x/y" }] });
        let found = newer(&answer("v2.10.0"), "2.9.1", "zephyr-linux-x86_64.zip").unwrap();
        assert_eq!((found.version.as_str(), found.sha256.as_str()), ("2.10.0", "ab"));
        assert_eq!(newer(&answer("v2.9.1"), "2.9.1", "zephyr-linux-x86_64.zip"), None);
        assert_eq!(newer(&answer("v3.0.0"), "2.9.1", "zephyr-macos-x86_64.zip"), None);
        assert_eq!(newer(&answer("nightly"), "2.9.1", "zephyr-linux-x86_64.zip"), None);
    }
}
