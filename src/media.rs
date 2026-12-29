use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use image::imageops;
use image::{DynamicImage, GrayImage, RgbImage};

use crate::child::{Job, Spare, on_path, quiet, run as run_child};
use crate::fault::{Res, wrong};
use crate::files::{Tick, kind_of};
use crate::images::{self, image_of};
use crate::parts;
use crate::pictures;
use crate::py::{Matcher, brief, cut};
use crate::rx;
use crate::safe::{ending, name_of};
pub use crate::tables::media::{EVEN, FILLERS};
use crate::tables::media::{LONGEST, PAD, QUIET_DB, QUIET_FOR, SHORTEST};

pub const RATE: usize = 16000;
const X264: [&str; 6] = ["-c:v", "libx264", "-preset", "veryfast", "-crf", "18"];
const AAC: [&str; 4] = ["-c:a", "aac", "-b:a", "192k"];

pub type Range = (f64, f64);
pub type Heard = (String, f64, f64);
pub type Hear = std::sync::Arc<dyn Fn(&[f32]) -> Res<Vec<Heard>> + Send + Sync>;

#[derive(Clone, Copy, Debug)]
pub struct Facts {
    pub seconds: f64,
    pub width: u32,
    pub height: u32,
    pub rate: f64,
    pub sound: bool,
    pub picture: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

type Mark = (PathBuf, u64, Option<SystemTime>);
static HEARD: Mutex<Vec<(Mark, Vec<Word>)>> = Mutex::new(Vec::new());

pub fn program() -> Res<PathBuf> {
    parts::ready("ffmpeg").or_else(|| on_path("ffmpeg")).map_or_else(|| parts::get("ffmpeg", &|_| {}), Ok)
}

fn args(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(OsString::from).collect()
}

fn joined_args(parts: impl IntoIterator<Item = Vec<OsString>>) -> Vec<OsString> {
    parts.into_iter().flatten().collect()
}

pub fn run(arguments: &[OsString], tick: Tick, folder: Option<&Path>, longest: u64) -> Res<(i32, String)> {
    let mut command = quiet(program()?);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_4000);
    command.args(["-hide_banner", "-nostdin", "-protocol_whitelist", "file,pipe"]).args(arguments);
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    run_child(command, Duration::from_secs(longest), tick, "That took too long, so I stopped")
}

fn length_in(found: &crate::re::Caps) -> f64 {
    let part = |at: usize| found.at(at).parse::<f64>().unwrap_or(0.0);
    part(1) * 3600.0 + part(2) * 60.0 + part(3)
}

pub fn facts(path: &Path) -> Res<Facts> {
    let calm = || Ok(());
    let file = path.as_os_str().to_os_string();
    let (_, told) = run(&["-i".into(), file.clone()], &calm, None, 30)?;
    let mut seconds = rx!(r"Duration: (\d+):(\d+):([\d.]+)").search(&told).map(|one| length_in(&one));
    let video = told.lines().find(|line| line.contains(" Video: ") && !line.contains("attached pic")).unwrap_or("");
    if seconds.is_none() && video.is_empty() {
        return wrong(format!("I can't read {}", name_of(path)));
    }
    if seconds.is_none() {
        let (_, counted) = run(&joined_args([vec!["-i".into(), file], args(&["-map", "0", "-c", "copy", "-f", "null", "-"])]), &calm, None, 120)?;
        seconds = rx!(r"time=(\d+):(\d+):([\d.]+)").each(&counted).last().map(length_in);
    }
    let seconds = seconds.unwrap_or(0.0);
    if seconds > LONGEST as f64 {
        return wrong(format!("{} is longer than {} hours", name_of(path), LONGEST / 3600));
    }
    let (mut width, mut height) = rx!(r"\b(\d{2,5})x(\d{2,5})\b").search(video).map_or((0, 0), |one| (one.at(1).parse().unwrap_or(0), one.at(2).parse().unwrap_or(0)));
    let turned = rx!(r"rotation of (-?\d+)").search(&told).and_then(|one| one.at(1).parse::<i32>().ok()).unwrap_or(0);
    if turned.abs() % 180 == 90 {
        (width, height) = (height, width);
    }
    let rate = rx!(r"([\d.]+) fps").search(video).and_then(|one| one.at(1).parse::<f64>().ok()).map_or(30.0, |rate| rate.clamp(10.0, 60.0));
    Ok(Facts { seconds, width, height, rate, sound: told.contains(" Audio: "), picture: !video.is_empty() })
}

struct Wanted {
    seconds: f64,
    picture: bool,
    sound: bool,
}

fn finish(arguments: Vec<OsString>, target: &Path, tick: Tick, folder: Option<&Path>, wanted: Wanted) -> Res<Facts> {
    let ran = run(&joined_args([arguments, vec!["-n".into(), target.into()]]), tick, folder, 7200);
    let whole = fs::metadata(target).is_ok_and(|held| held.len() > 0);
    let (code, told) = match ran {
        Ok(done) => done,
        Err(error) => {
            let _ = fs::remove_file(target);
            return Err(error);
        }
    };
    if code != 0 || !whole {
        let _ = fs::remove_file(target);
        return wrong(format!("The video tool stopped: {}", cut(told.trim().lines().last().unwrap_or("no reason given"), 160)));
    }
    let made = facts(target)?;
    if wanted.seconds > 0.0 && (made.seconds - wanted.seconds).abs() > (wanted.seconds * 0.03).max(1.0) || wanted.picture && !made.picture || wanted.sound && !made.sound {
        let _ = fs::remove_file(target);
        return wrong("The result didn't come out right, so I threw it away");
    }
    Ok(made)
}

pub fn clock(seconds: f64) -> String {
    let whole = (seconds * 1000.0).round_ties_even().max(0.0) as u64;
    let (hours, minutes, rest) = (whole / 3_600_000, whole / 60_000 % 60, whole % 60_000 / 1000);
    if hours > 0 { format!("{hours}:{minutes:02}:{rest:02}") } else { format!("{minutes}:{rest:02}") }
}

pub fn clock_exact(seconds: f64) -> String {
    let whole = (seconds * 1000.0).round_ties_even().max(0.0) as u64;
    format!("{:02}:{:02}:{:02},{:03}", whole / 3_600_000, whole / 60_000 % 60, whole % 60_000 / 1000, whole % 1000)
}

fn seconds_of(text: &str) -> f64 {
    text.trim().split(':').fold(0.0, |sum, part| sum * 60.0 + part.parse::<f64>().unwrap_or(0.0))
}

pub fn ranges_in(text: &str, longest: f64) -> Res<Vec<Range>> {
    let shape = rx!(r"(\d+(?::\d\d){0,2}(?:\.\d+)?)\s*(?:-|to|until|through)\s*(\d+(?::\d\d){0,2}(?:\.\d+)?|(?:the )?end)", "i");
    shape.each(text).iter().map(|found| {
        let (first, last) = (found.at(1), found.at(2));
        let (start, end) = (seconds_of(first), if last.to_lowercase().ends_with("end") { longest } else { seconds_of(last) });
        if end <= start || start >= longest { wrong(format!("{first} to {last} isn't in it. It is {} long", clock(longest))) } else { Ok((start, end.min(longest))) }
    }).collect()
}

fn joined(ranges: &[Range]) -> Vec<Range> {
    let mut sorted = ranges.to_vec();
    sorted.sort_by(|one, other| one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1)));
    let mut found: Vec<Range> = Vec::new();
    for (start, end) in sorted {
        match found.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => found.push((start, end)),
        }
    }
    found
}

pub fn without(cuts: &[Range], longest: f64) -> Vec<Range> {
    let (mut kept, mut at) = (Vec::new(), 0.0f64);
    for (start, end) in joined(cuts) {
        if start - at > SHORTEST {
            kept.push((at, start));
        }
        at = at.max(end);
    }
    if longest - at > SHORTEST {
        kept.push((at, longest));
    }
    kept
}

pub fn silences(path: &Path, seconds: f64, tick: Tick) -> Res<Vec<Range>> {
    let look = format!("silencedetect=noise={QUIET_DB}dB:d={QUIET_FOR}");
    let (code, told) = run(&joined_args([vec!["-i".into(), path.into()], args(&["-vn", "-af", &look, "-f", "null", "-"])]), tick, None, 7200)?;
    if code != 0 {
        return wrong("I couldn't listen to that file");
    }
    let every = |shape: &crate::re::Re| -> Vec<f64> { shape.each(&told).iter().filter_map(|one| one.at(1).parse().ok()).collect() };
    let (starts, ends) = (every(rx!(r"silence_start: (-?[\d.]+)")), every(rx!(r"silence_end: ([\d.]+)")));
    let found = starts.iter().enumerate().map(|(place, start)| (start.max(0.0), ends.get(place).copied().unwrap_or(seconds)));
    Ok(found.filter(|(start, end)| end - start > PAD * 2.0 + 0.05).map(|(start, end)| (start + if start > 0.05 { PAD } else { 0.0 }, end - if end < seconds - 0.05 { PAD } else { 0.0 })).collect())
}

fn within(ranges: &[Range]) -> String {
    if let [(start, end)] = ranges {
        return format!("gte(t,{start:.5})*lt(t,{end:.5})");
    }
    let (left, right) = ranges.split_at(ranges.len() / 2);
    format!("if(lt(t,{:.5}),{},{})", right[0].0, within(left), within(right))
}

pub fn choose(path: &Path, kept: &[Range], target: &Path, tick: Tick, extra: &str) -> Res<Facts> {
    let about = facts(path)?;
    if kept.is_empty() {
        return wrong("That would cut everything out");
    }
    let frame = if about.picture { 1.0 / about.rate } else { 0.001 };
    let kept: Vec<Range> = kept.iter().map(|(start, end)| ((start / frame).round_ties_even() * frame, (end / frame).round_ties_even() * frame)).collect();
    let early: Vec<Range> = kept.iter().map(|(start, end)| (start - frame / 2.0, end - frame / 2.0)).collect();
    let (mut parts, mut shape) = (Vec::new(), Vec::new());
    if about.picture {
        let rate = brief(about.rate);
        parts.push(format!("[0:v:0]fps={rate},select='{}',setpts=N/({rate}*TB),{},format=yuv420p[v]", within(&early), if extra.is_empty() { EVEN } else { extra }));
        shape.extend(args(&["-map", "[v]"]).into_iter().chain(args(&X264)));
    }
    if about.sound {
        parts.push(format!("[0:a:0]aresample=48000:async=1,asetnsamples=n=64:p=0,aselect='{}',asetpts=N/SR/TB[a]", within(&kept)));
        shape.extend(args(&["-map", "[a]"]));
    }
    let (spare, plan) = (Spare::new()?, parts.join(";"));
    let plan = if plan.len() < 20_000 {
        args(&["-filter_complex", &plan])
    } else {
        fs::write(spare.at("plan.txt"), plan)?;
        vec!["-/filter_complex".into(), spare.at("plan.txt").into()]
    };
    let quick = if [".mp4", ".mov", ".m4a"].contains(&ending(target).as_str()) { args(&["-movflags", "+faststart"]) } else { Vec::new() };
    let wanted = Wanted { seconds: kept.iter().map(|(start, end)| end - start).sum(), picture: about.picture, sound: about.sound };
    finish(joined_args([args(&["-v", "error", "-i"]), vec![path.into()], plan, shape, sound_as(target), quick]), target, tick, None, wanted)
}

fn sound_as(target: &Path) -> Vec<OsString> {
    args(match ending(target).as_str() {
        ".mp3" => &["-c:a", "libmp3lame", "-q:a", "2"],
        ".wav" => &["-c:a", "pcm_s16le"],
        ".flac" => &["-c:a", "flac"],
        ".ogg" => &["-c:a", "libvorbis", "-q:a", "6"],
        _ => &AAC,
    })
}

pub fn ending_for(path: &Path) -> String {
    let end = ending(path);
    if [".mp4", ".mov", ".mkv", ".m4v", ".mp3", ".wav", ".m4a", ".flac"].contains(&end.as_str()) { end } else if kind_of(path) == "video" { ".mp4".into() } else { ".m4a".into() }
}

pub fn listen(path: &Path, hear: &Hear, tick: Tick, progress: &dyn Fn(f64)) -> Res<Vec<Word>> {
    let seen = fs::metadata(path)?;
    let mark: Mark = (path.into(), seen.len(), seen.modified().ok());
    if let Some(held) = HEARD.lock().unwrap().iter().find(|held| held.0 == mark) {
        return Ok(held.1.clone());
    }
    let about = facts(path)?;
    if !about.sound {
        return wrong(format!("{} has no sound", name_of(path)));
    }
    let mut command = quiet(program()?);
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-protocol_whitelist", "file,pipe", "-i"]).arg(path).args(["-map", "0:a:0", "-ac", "1", "-ar", "16000", "-f", "f32le", "-"]);
    let mut job = Job(command.stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?);
    let mut source = job.0.stdout.take().ok_or("I couldn't listen to that file")?;
    let (mut words, mut sound, mut at) = (Vec::new(), Vec::<f32>::new(), 0usize);
    loop {
        tick()?;
        let mut piece = Vec::new();
        source.by_ref().take(((RATE * 55 - sound.len()) * 4) as u64).read_to_end(&mut piece)?;
        sound.extend(piece.as_chunks::<4>().0.iter().map(|one| f32::from_le_bytes([one[0], one[1], one[2], one[3]])));
        if sound.is_empty() {
            break;
        }
        let split = if sound.len() < RATE * 55 { sound.len() } else { quiet_spot(&sound) };
        let chunk: Vec<f32> = sound.drain(..split).collect();
        if chunk.len() > RATE / 5 && chunk.iter().any(|one| one.abs() > 0.002) {
            let start = at as f64 / RATE as f64;
            words.extend(hear(&chunk)?.into_iter().filter(|one| !one.0.trim().is_empty()).map(|(text, from, to)| Word { text: text.trim().into(), start: from + start, end: to + start }));
        }
        at += chunk.len();
        progress((at as f64 / RATE as f64 / about.seconds.max(1.0)).min(1.0));
        if piece.is_empty() {
            break;
        }
    }
    let mut held = HEARD.lock().unwrap();
    if held.len() > 4 {
        held.remove(0);
    }
    held.push((mark, words.clone()));
    Ok(words)
}

fn quiet_spot(sound: &[f32]) -> usize {
    let (step, start) = (RATE / 50, sound.len() - RATE * 20);
    let loud: Vec<f64> = sound[start..].chunks_exact(step).map(|part| (part.iter().map(|one| (*one as f64).powi(2)).sum::<f64>() / step as f64).sqrt()).collect();
    let smooth = |at: usize| loud[at - 7..=at + 7].iter().sum::<f64>();
    let best = (8..loud.len() - 8).min_by(|one, other| smooth(*one).total_cmp(&smooth(*other))).unwrap_or(loud.len() / 2);
    start + best * step
}

pub fn lines_of(words: &[Word], most: usize, longest: f64) -> Vec<Word> {
    let size = |line: &[Word]| line.iter().map(|one| one.text.chars().count() + 1).sum::<usize>();
    let (mut found, mut now): (Vec<Vec<Word>>, Vec<Word>) = (Vec::new(), Vec::new());
    for word in words {
        if let (Some(first), Some(last)) = (now.first(), now.last())
            && (word.start - last.end > 0.8 || size(&now) + word.text.chars().count() > most || word.end - first.start > longest || last.text.ends_with(['.', '!', '?']) && size(&now) > 24) {
                found.push(std::mem::take(&mut now));
            }
        now.push(word.clone());
    }
    if !now.is_empty() {
        found.push(now);
    }
    let mut lines: Vec<Word> = found.iter().map(|line| Word { text: line.iter().map(|one| one.text.as_str()).collect::<Vec<_>>().join(" "), start: line[0].start, end: line[line.len() - 1].end.max(line[0].start + 0.6) }).collect();
    for place in 0..lines.len() {
        if let Some(next) = lines.get(place + 1).map(|next| next.start).filter(|next| *next > lines[place].start + 0.1) {
            lines[place].end = (lines[place].end + 0.3).min(next);
        }
    }
    lines
}

fn two_rows(text: &str) -> String {
    let long = text.chars().count();
    let middle = text.char_indices().enumerate().filter(|(_, (_, letter))| *letter == ' ').min_by_key(|(place, _)| (2 * place).abs_diff(long)).map(|(_, (at, _))| at);
    match middle {
        Some(at) if long > 42 => format!("{}\n{}", &text[..at], &text[at + 1..]),
        _ => text.into(),
    }
}

pub fn write_srt(lines: &[Word], target: &Path) -> Res<()> {
    let written: Vec<String> = lines.iter().enumerate().map(|(place, line)| format!("{}\n{} --> {}\n{}\n", place + 1, clock_exact(line.start), clock_exact(line.end), two_rows(&line.text))).collect();
    Ok(fs::write(target, written.join("\n"))?)
}

pub fn burn(path: &Path, lines: &[Word], target: &Path, tick: Tick) -> Res<Facts> {
    let about = facts(path)?;
    if !about.picture {
        return wrong("Captions can only be put on a video");
    }
    let spare = Spare::new()?;
    write_srt(lines, &spare.at("words.srt"))?;
    let (size, margin) = if about.width >= about.height { (16, 22) } else { (11, 70) };
    let font = if cfg!(windows) { "Segoe UI Semibold" } else if cfg!(target_os = "macos") { "Helvetica Neue" } else { "DejaVu Sans" };
    let look = format!("{EVEN},subtitles=words.srt:force_style='Fontname={font},Fontsize={size},Outline=1.4,Shadow=0,MarginV={margin}',format=yuv420p");
    let shape = joined_args([args(&["-v", "error", "-i"]), vec![path.into()], args(&["-vf", &look, "-map", "0:v:0", "-map", "0:a:0?"]), args(&X264), args(&AAC)]);
    finish(shape, target, tick, Some(spare.path()), Wanted { seconds: about.seconds, picture: true, sound: false })
}

pub fn clean(path: &Path, target: &Path, tick: Tick) -> Res<Facts> {
    let about = facts(path)?;
    if !about.sound {
        return wrong(format!("{} has no sound", name_of(path)));
    }
    let picture = if about.picture { args(&["-map", "0:v:0", "-c:v", "copy"]) } else { Vec::new() };
    let sound = args(&["-map", "0:a:0", "-af", "highpass=f=70,afftdn=nr=12:nf=-35:tn=1,loudnorm=I=-16:TP=-1.5:LRA=11,aresample=48000"]);
    finish(joined_args([args(&["-v", "error", "-i"]), vec![path.into()], picture, sound, sound_as(target)]), target, tick, None, Wanted { seconds: about.seconds, picture: false, sound: true })
}

fn stills(path: &Path, moments: &[f64], tick: Tick) -> Res<Vec<(f64, DynamicImage)>> {
    let (spare, mut found) = (Spare::new()?, Vec::new());
    for (place, at) in moments.iter().enumerate() {
        tick()?;
        let still = spare.at(&format!("{place}.png"));
        run(&joined_args([args(&["-v", "error", "-ss", &format!("{at:.3}"), "-i"]), vec![path.into()], args(&["-frames:v", "1", "-vf", "scale=320:320:force_original_aspect_ratio=decrease", "-n"]), vec![still.clone().into()]]), tick, None, 120)?;
        if still.exists() {
            found.push((*at, images::open(&still)?));
        }
    }
    Ok(found)
}

pub fn sheet(path: &Path, count: usize, start: f64, end: Option<f64>, tick: Tick) -> Res<RgbImage> {
    let about = facts(path)?;
    if !about.picture {
        return wrong(format!("{} has no picture", name_of(path)));
    }
    let end = end.unwrap_or(about.seconds).min(about.seconds);
    let moments: Vec<f64> = (0..count).map(|place| start + (end - start) * (place as f64 + 0.5) / count as f64).collect();
    let shown = stills(path, &moments, tick)?;
    let Some((wide, tall)) = shown.first().map(|one| (one.1.width(), one.1.height())) else { return wrong(format!("I can't see into {}", name_of(path))) };
    let across = if wide >= tall { 4 } else { 6 };
    let mut board = RgbImage::new(across * wide, (shown.len() as u32).div_ceil(across) * tall);
    for (place, (at, image)) in shown.iter().enumerate() {
        let (left, top) = (place as u32 % across * wide, place as u32 / across * tall);
        imageops::replace(&mut board, &image.to_rgb8(), left as i64, top as i64);
        let label = pictures::render(&format!("<svg viewBox='0 0 62 22'><rect width='62' height='22'/><text x='5' y='17' font-size='16' font-family='sans-serif' fill='#ffffff'>{}</text></svg>", clock(*at)), (62, 22))?;
        imageops::replace(&mut board, &image_of(&label).to_rgb8(), left as i64, top as i64);
    }
    Ok(board)
}

fn busiest(path: &Path, about: &Facts, wide: u32, tick: Tick, start: f64, end: f64) -> Res<f64> {
    let moments: Vec<f64> = (0..10).flat_map(|place| [0.0, 0.25].map(|shift| start + (end - start) * (place as f64 + 0.5) / 10.0 + shift)).collect();
    let shown: Vec<GrayImage> = stills(path, &moments, tick)?.into_iter().map(|(_, image)| imageops::blur(&image.to_luma8(), 1.4)).collect();
    if shown.len() < 4 {
        return Ok(0.5);
    }
    let (across, pairs) = (shown[0].width() as usize, shown.as_chunks::<2>().0.iter().collect::<Vec<_>>());
    let mut moving = vec![0.0f64; across];
    for pair in pairs.iter().filter(|pair| pair[0].dimensions() == pair[1].dimensions()) {
        for (at, (one, other)) in pair[0].iter().zip(pair[1].iter()).enumerate() {
            let change = one.abs_diff(*other);
            if change > 8 {
                moving[at % across] += change as f64 / pairs.len() as f64;
            }
        }
    }
    let window = ((across as f64 * wide as f64 / about.width as f64).round_ties_even() as usize).max(1);
    if moving.iter().sum::<f64>() < shown[0].len() as f64 * 0.02 || window >= across {
        return Ok(0.5);
    }
    let held: Vec<f64> = moving.windows(window).map(|part| part.iter().sum()).collect();
    let most = held.iter().copied().fold(0.0, f64::max) * 0.97;
    let best: Vec<usize> = (0..held.len()).filter(|at| held[*at] > most).collect();
    Ok(best.iter().sum::<usize>() as f64 / best.len() as f64 / (held.len() - 1).max(1) as f64)
}

pub fn vertical(path: &Path, target: &Path, ranges: &[Range], tick: Tick) -> Res<Facts> {
    let about = facts(path)?;
    if !about.picture || about.height == 0 {
        return wrong(format!("{} has no picture", name_of(path)));
    }
    if about.width as f64 / about.height as f64 <= 9.0 / 16.0 * 1.02 && ranges.is_empty() {
        return wrong(format!("{} is vertical already", name_of(path)));
    }
    let wide = about.width.min((about.height as f64 * 9.0 / 16.0).round_ties_even() as u32 / 2 * 2);
    let whole = [(0.0, about.seconds)];
    let ranges = if ranges.is_empty() { &whole[..] } else { ranges };
    let side = busiest(path, &about, wide, tick, ranges[0].0, ranges[0].1)?;
    let crop = if wide < about.width {
        format!("crop={wide}:{}:{}:0,scale=1080:1920:flags=lanczos,setsar=1", about.height, ((about.width - wide) as f64 * side).round_ties_even())
    } else {
        "scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920,setsar=1".into()
    };
    choose(path, ranges, target, tick, &crop)
}

pub fn quoted(words: &[Word], wanted: &str) -> Option<(usize, usize)> {
    let bare = |text: &str| rx!(r"\W").sub("", &text.to_lowercase());
    let said: Vec<String> = words.iter().map(|word| bare(&word.text)).collect();
    let target: Vec<String> = wanted.split_whitespace().map(bare).filter(|word| !word.is_empty()).collect();
    if target.is_empty() || said.is_empty() {
        return None;
    }
    let (mut best, mut spot) = (0.0, None);
    for size in crate::py::unique([target.len(), target.len() + 1, (target.len() - 1).max(1)]) {
        for at in 0..(said.len() + 1).saturating_sub(size).max(1) {
            let end = said.len().min(at + size);
            if said[at] != target[0] && said[end - 1] != target[target.len() - 1] {
                continue;
            }
            let score = Matcher::new(&said[at..end], &target, false).ratio();
            if score > best {
                (best, spot) = (score, Some((at, end)));
            }
        }
    }
    spot.filter(|_| best >= 0.75)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calm() -> Res<()> {
        Ok(())
    }

    #[test]
    fn ranges_and_clocks() {
        assert_eq!(ranges_in("0:10-0:40, 1:00 to the end", 90.0).unwrap(), [(10.0, 40.0), (60.0, 90.0)]);
        assert_eq!((clock_exact(3725.5), clock(65.0)), ("01:02:05,500".into(), "1:05".into()));
        assert!(ranges_in("2:00-2:10", 60.0).is_err());
        assert_eq!(without(&[(1.0, 2.0), (1.5, 3.0)], 5.0), [(0.0, 1.0), (3.0, 5.0)]);
    }

    #[test]
    fn video_is_cut_captioned_and_turned() {
        if program().is_err() {
            eprintln!("skipped: no ffmpeg here");
            return;
        }
        let spare = Spare::new().unwrap();
        let clip = spare.at("talk.mp4");
        let beep = "sine=frequency=440:sample_rate=48000:duration=9,volume='if(between(t,2,4)+between(t,6,7.5),0,0.6)':eval=frame";
        let made = quiet(program().unwrap()).args(["-v", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25:duration=9", "-f", "lavfi", "-i", beep, "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-c:a", "aac"]).arg(&clip).status().unwrap();
        assert!(made.success());
        let about = facts(&clip).unwrap();
        assert!((about.seconds - 9.0).abs() < 0.2 && (about.width, about.height) == (320, 180) && about.sound && about.picture);
        let quiet_parts = silences(&clip, about.seconds, &calm).unwrap();
        assert_eq!(quiet_parts.len(), 2);
        let short = choose(&clip, &without(&quiet_parts, about.seconds), &spare.at("cut.mp4"), &calm, "").unwrap();
        assert!(5.9 < short.seconds && short.seconds < 6.7, "{short:?}");
        let many: Vec<Range> = (0..88).map(|place| (place as f64 * 0.1, place as f64 * 0.1 + 0.06)).collect();
        choose(&clip, &many, &spare.at("many.mp4"), &calm, "").unwrap();
        let hear: Hear = std::sync::Arc::new(|_| Ok([("Um,", 0.2, 0.5), ("hello", 0.6, 1.0), ("everyone.", 1.0, 1.6), ("Plant", 4.2, 4.6), ("the", 4.6, 4.8), ("tomatoes.", 4.8, 5.6), ("Goodbye", 7.7, 8.4)].map(|one| (one.0.into(), one.1, one.2)).to_vec()));
        let words = listen(&clip, &hear, &calm, &|_| {}).unwrap();
        assert_eq!(quoted(&words, "plant the tomatoes"), Some((3, 6)));
        let lines = lines_of(&words, 84, 6.0);
        assert_eq!(lines.len(), 3);
        write_srt(&lines, &spare.at("talk.srt")).unwrap();
        assert!(fs::read_to_string(spare.at("talk.srt")).unwrap().contains("00:00:04,200 --> "));
        assert!(burn(&clip, &lines, &spare.at("captions.mp4"), &calm).unwrap().picture);
        let tall = vertical(&clip, &spare.at("vertical.mp4"), &[(1.0, 3.0)], &calm).unwrap();
        assert!((tall.width, tall.height) == (1080, 1920) && 1.8 < tall.seconds && tall.seconds < 2.2);
        assert!(clean(&clip, &spare.at("clean.mp4"), &calm).unwrap().picture);
        assert_eq!(sheet(&clip, 12, 0.0, None, &calm).unwrap().dimensions(), (1280, 540));
        fs::write(spare.at("fake.mp4"), "#EXTM3U\n#EXT-X-TARGETDURATION:5\n#EXTINF:5,\nhttp://127.0.0.1:9/a.ts\n#EXT-X-ENDLIST\n").unwrap();
        assert!(facts(&spare.at("fake.mp4")).and_then(|_| silences(&spare.at("fake.mp4"), 5.0, &calm)).is_err());
        assert!(run(&joined_args([args(&["-re", "-i"]), vec![clip.into()], args(&["-f", "null", "-"])]), &|| Err(crate::fault::Fault::Stopped), None, 60).is_err_and(|error| error.is_stop()));
    }
}
