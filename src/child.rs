use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::alerts;
use crate::fault::{Res, wrong};
use crate::files::Tick;

const MOST_HELD: usize = 1_000_000;

pub fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.stdin(Stdio::null());
    command
}

pub fn on_path(name: &str) -> Option<PathBuf> {
    let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let more = if cfg!(target_os = "macos") { vec!["/opt/homebrew/bin".into(), "/usr/local/bin".into()] } else { Vec::new() };
    std::env::split_paths(&std::env::var_os("PATH")?).chain(more).map(|home| home.join(&name)).find(|path| path.is_file())
}

pub struct Job(pub Child);

impl Job {
    pub fn end(&mut self) {
        if matches!(self.0.try_wait(), Ok(Some(_))) {
            return;
        }
        let id = self.0.id().to_string();
        let mut sweep = if cfg!(windows) { quiet("taskkill") } else { quiet("kill") };
        if cfg!(windows) { sweep.args(["/PID", &id, "/T", "/F"]) } else { sweep.args(["-KILL", "--", &format!("-{id}")]) };
        let _ = sweep.stdout(Stdio::null()).stderr(Stdio::null()).status();
        let _ = self.0.kill();
        let _ = self.0.wait();
    }

    pub fn until(&mut self, longest: Duration, tick: Tick, why: &str) -> Res<ExitStatus> {
        let start = Instant::now();
        loop {
            if let Some(ended) = self.0.try_wait()? {
                return Ok(ended);
            }
            tick()?;
            if start.elapsed() > longest {
                return wrong(why);
            }
            thread::sleep(Duration::from_millis(40));
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.end();
    }
}

fn gather(mut source: impl Read + Send + 'static, held: Arc<Mutex<Vec<u8>>>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut block = [0; 65536];
        while let Ok(size @ 1..) = source.read(&mut block) {
            let mut held = held.lock().unwrap();
            held.extend_from_slice(&block[..size]);
            let extra = held.len().saturating_sub(MOST_HELD);
            held.drain(..extra);
        }
    })
}

pub fn run(mut command: Command, longest: Duration, tick: Tick, why: &str) -> Res<(i32, String)> {
    let held = Arc::new(Mutex::new(Vec::new()));
    let mut job = Job(command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?);
    let readers = [job.0.stdout.take().map(|out| gather(out, held.clone())), job.0.stderr.take().map(|out| gather(out, held.clone()))];
    let ended = job.until(longest, tick, why)?;
    let patience = Instant::now();
    while readers.iter().flatten().any(|one| !one.is_finished()) && patience.elapsed() < Duration::from_secs(1) {
        thread::sleep(Duration::from_millis(5));
    }
    let said = String::from_utf8_lossy(&held.lock().unwrap()).trim().to_string();
    Ok((ended.code().unwrap_or(-1), said))
}

pub struct Spare(PathBuf);

impl Spare {
    pub fn new() -> Res<Self> {
        let path = std::env::temp_dir().join(format!("zephyr-{}-{}", std::process::id(), alerts::short_id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Spare {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
