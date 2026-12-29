use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::fault::{Fault, Res, wrong};

pub struct Source {
    pub name: &'static str,
    pub from: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

pub fn hexed(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn agent() -> ureq::Agent {
    let made = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(30))).timeout_recv_response(Some(Duration::from_secs(30))).user_agent("Mozilla/5.0");
    #[cfg(not(target_os = "linux"))]
    let made = made.tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build());
    made.build().into()
}

fn offline(error: impl std::fmt::Display) -> Fault {
    Fault::Wrong(format!("The download didn't work. Check your internet and try again ({error})"))
}

pub fn missing<'s>(folder: &Path, wanted: &'s [Source]) -> Vec<&'s Source> {
    wanted.iter().filter(|one| std::fs::metadata(folder.join(one.name)).map(|held| held.len()).ok() != Some(one.size)).collect()
}

pub fn pull(from: &str, target: &Path, size: u64, sha256: &str, more: &mut dyn FnMut(u64)) -> Res<()> {
    let part = PathBuf::from(format!("{}.part", target.display()));
    let answer = agent().get(from).call().map_err(offline)?;
    let mut source = answer.into_body().into_with_config().limit(size + 1).reader();
    let (mut file, mut digest, mut block) = (std::fs::File::create(&part)?, Sha256::new(), vec![0u8; 1 << 20]);
    loop {
        let many = source.read(&mut block).map_err(offline)?;
        if many == 0 {
            break;
        }
        file.write_all(&block[..many])?;
        digest.update(&block[..many]);
        more(many as u64);
    }
    drop(file);
    if hexed(&digest.finalize()) != sha256 {
        std::fs::remove_file(&part)?;
        return wrong("The download was damaged. Check your internet and start Zephyr again");
    }
    Ok(std::fs::rename(part, target)?)
}

pub fn fetch(folder: &Path, wanted: &[Source], progress: &dyn Fn(f64)) -> Res<()> {
    std::fs::create_dir_all(folder)?;
    let names = missing(folder, wanted);
    let total: u64 = names.iter().map(|one| one.size).sum();
    let mut done = 0u64;
    for one in names {
        pull(one.from, &folder.join(one.name), one.size, one.sha256, &mut |many| {
            done += many;
            progress(done as f64 / total as f64);
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn downloads_are_checked_before_they_are_kept() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address: &'static str = Box::leak(format!("http://{}/x", server.local_addr().unwrap()).into_boxed_str());
        std::thread::spawn(move || {
            for one in server.incoming().take(2) {
                let mut one = one.unwrap();
                let _ = one.read(&mut [0; 2000]);
                let _ = one.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
            }
        });
        let spare = crate::child::Spare::new().unwrap();
        let good = [Source { name: "a", from: address, size: 5, sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824" }];
        let bad = [Source { name: "b", from: address, size: 5, sha256: "00" }];
        let last = std::cell::Cell::new(0.0);
        fetch(spare.path(), &good, &|share| last.set(share)).unwrap();
        assert!(missing(spare.path(), &good).is_empty() && last.get() == 1.0);
        assert!(fetch(spare.path(), &bad, &|_| {}).is_err());
        assert_eq!(std::fs::read_dir(spare.path()).unwrap().count(), 1);
    }
}
