import re
import subprocess
import tempfile
import time
from collections import namedtuple
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

import files
import safe

RATE, LONGEST = 16000, 4 * 3600
QUIET_DB, QUIET_FOR, PAD, SHORTEST = -35, 0.6, 0.15, 0.12
FILLERS = re.compile(r"^(?:u+m+|u+h+|u+h+m+|e+r+m*|h+m+|a+h+)$", re.I)
SHAPES = {"square": (1, 1), "vertical": (9, 16), "portrait": (4, 5), "wide": (16, 9), "landscape": (16, 9)}
EVEN = "crop=trunc(iw/2)*2:trunc(ih/2)*2"
Facts = namedtuple("Facts", "seconds width height rate sound picture")
Word = namedtuple("Word", "text start end")
heard = {}


def program():
    import imageio_ffmpeg
    return imageio_ffmpeg.get_ffmpeg_exe()


def run(arguments, tick=lambda: None, folder=None, longest=7200):
    with tempfile.TemporaryFile() as told:
        job = subprocess.Popen([program(), "-hide_banner", "-nostdin", "-protocol_whitelist", "file,pipe", *map(str, arguments)], stdout=subprocess.DEVNULL, stderr=told, cwd=folder, creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS)
        until = time.monotonic() + longest
        try:
            while True:
                try:
                    job.wait(0.1)
                    break
                except subprocess.TimeoutExpired:
                    tick()
                    if time.monotonic() > until:
                        raise RuntimeError("That took too long, so I stopped") from None
        finally:
            if job.poll() is None:
                job.kill()
                job.wait()
        told.seek(0)
        return job.returncode, told.read().decode("utf-8", "replace")


def facts(path):
    _, told = run(["-i", path], longest=30)
    length = re.search(r"Duration: (\d+):(\d+):([\d.]+)", told)
    video = next((line for line in told.splitlines() if " Video: " in line and "attached pic" not in line), "")
    size, rate = re.search(r"\b(\d{2,5})x(\d{2,5})\b", video), re.search(r"([\d.]+) fps", video)
    if not length and not video:
        raise ValueError(f"I can't read {Path(path).name}")
    if not length:
        _, counted = run(["-i", path, "-map", "0", "-c", "copy", "-f", "null", "-"], longest=120)
        length = (list(re.finditer(r"time=(\d+):(\d+):([\d.]+)", counted)) or [None])[-1]
    seconds = int(length[1]) * 3600 + int(length[2]) * 60 + float(length[3]) if length else 0
    if seconds > LONGEST:
        raise ValueError(f"{Path(path).name} is longer than {LONGEST // 3600} hours")
    wide, tall = (int(size[1]), int(size[2])) if size else (0, 0)
    turned = re.search(r"rotation of (-?\d+)", told)
    if turned and abs(int(turned[1])) % 180 == 90:
        wide, tall = tall, wide
    return Facts(seconds, wide, tall, min(60.0, max(10.0, float(rate[1]))) if rate else 30.0, " Audio: " in told, bool(video))


def finish(arguments, target, tick, folder=None, expected=0, needs=()):
    target = Path(target)
    code, told = run([*arguments, "-n", target], tick, folder)
    if code or not target.exists() or not target.stat().st_size:
        target.unlink(missing_ok=True)
        raise RuntimeError(f"The video tool stopped: {(told.strip().splitlines() or ['no reason given'])[-1][:160]}")
    made = facts(target)
    if expected and abs(made.seconds - expected) > max(1.0, expected * 0.03) or any(not getattr(made, need) for need in needs):
        target.unlink(missing_ok=True)
        raise RuntimeError("The result didn't come out right, so I threw it away")
    return made


def clock(seconds, comma=False):
    whole = max(0, round(seconds * 1000))
    hours, minutes, rest = whole // 3_600_000, whole // 60_000 % 60, whole % 60_000
    if comma:
        return f"{hours:02}:{minutes:02}:{rest // 1000:02},{rest % 1000:03}"
    return f"{hours}:{minutes:02}:{rest // 1000:02}" if hours else f"{minutes}:{rest // 1000:02}"


def seconds_of(text):
    parts = [float(part) for part in text.strip().split(":")]
    return sum(part * 60 ** place for place, part in enumerate(reversed(parts)))


def ranges_in(text, longest):
    found = []
    for first, last in re.findall(r"(\d+(?::\d\d){0,2}(?:\.\d+)?)\s*(?:-|to|until|through)\s*(\d+(?::\d\d){0,2}(?:\.\d+)?|(?:the )?end)", text, re.I):
        start, end = seconds_of(first), longest if last.lower().endswith("end") else seconds_of(last)
        if end <= start or start >= longest:
            raise ValueError(f"{first} to {last} isn't in it. It is {clock(longest)} long")
        found.append((start, min(end, longest)))
    return found


def joined(ranges, gap=0.0):
    found = []
    for start, end in sorted(ranges):
        if found and start <= found[-1][1] + gap:
            found[-1] = found[-1][0], max(found[-1][1], end)
        else:
            found.append((start, end))
    return found


def without(cuts, longest):
    kept, at = [], 0.0
    for start, end in joined(cuts):
        if start - at > SHORTEST:
            kept.append((at, start))
        at = max(at, end)
    return kept + [(at, longest)] if longest - at > SHORTEST else kept


def silences(path, seconds, tick=lambda: None, level=QUIET_DB, least=QUIET_FOR):
    code, told = run(["-i", path, "-vn", "-af", f"silencedetect=noise={level}dB:d={least}", "-f", "null", "-"], tick)
    if code:
        raise RuntimeError("I couldn't listen to that file")
    starts = [float(found) for found in re.findall(r"silence_start: (-?[\d.]+)", told)]
    ends = [float(found) for found in re.findall(r"silence_end: ([\d.]+)", told)]
    found = [(max(0.0, start), ends[place] if place < len(ends) else seconds) for place, start in enumerate(starts)]
    return [(start + (PAD if start > 0.05 else 0), end - (PAD if end < seconds - 0.05 else 0)) for start, end in found if end - start > PAD * 2 + 0.05]


def within(ranges):
    if len(ranges) == 1:
        return f"gte(t,{ranges[0][0]:.5f})*lt(t,{ranges[0][1]:.5f})"
    half = len(ranges) // 2
    return f"if(lt(t,{ranges[half][0]:.5f}),{within(ranges[:half])},{within(ranges[half:])})"


def choose(path, kept, target, tick=lambda: None, extra="", folder=None):
    about = facts(path)
    if not kept:
        raise ValueError("That would cut everything out")
    frame = 1 / about.rate if about.picture else 0.001
    kept = [(round(start / frame) * frame, round(end / frame) * frame) for start, end in kept]
    test, heard_test = within([(start - frame / 2, end - frame / 2) for start, end in kept]), within(kept)
    parts = []
    if about.picture:
        parts.append(f"[0:v:0]fps={about.rate:g},select='{test}',setpts=N/({about.rate:g}*TB),{extra or EVEN},format=yuv420p[v]")
    if about.sound:
        parts.append(f"[0:a:0]aresample=48000:async=1,asetnsamples=n=64:p=0,aselect='{heard_test}',asetpts=N/SR/TB[a]")
    with tempfile.TemporaryDirectory(prefix="zephyr") as spare:
        plan = Path(spare) / "plan.txt"
        plan.write_text(";".join(parts), encoding="utf-8")
        shape = ["-/filter_complex", plan, *(["-map", "[v]", "-c:v", "libx264", "-preset", "veryfast", "-crf", "18"] if about.picture else []), *(["-map", "[a]"] if about.sound else [])]
        return finish(["-v", "error", "-i", path, *shape, *sound_as(target), "-movflags", "+faststart"] if Path(target).suffix.lower() in (".mp4", ".mov", ".m4a") else ["-v", "error", "-i", path, *shape, *sound_as(target)], target, tick, folder, sum(end - start for start, end in kept), ("picture",) * about.picture + ("sound",) * about.sound)


def sound_as(target):
    return {".mp3": ["-c:a", "libmp3lame", "-q:a", "2"], ".wav": ["-c:a", "pcm_s16le"], ".flac": ["-c:a", "flac"], ".ogg": ["-c:a", "libvorbis", "-q:a", "6"]}.get(Path(target).suffix.lower(), ["-c:a", "aac", "-b:a", "192k"])


def ending_for(path):
    end = Path(path).suffix.lower()
    return end if end in (".mp4", ".mov", ".mkv", ".m4v", ".mp3", ".wav", ".m4a", ".flac") else ".mp4" if files.kind_of(path) == "video" else ".m4a"


def listen(path, read, tick=lambda: None, progress=lambda share: None):
    path = Path(path)
    seen = path.stat()
    mark = str(path).lower(), seen.st_size, seen.st_mtime
    if mark in heard:
        return heard[mark]
    about = facts(path)
    if not about.sound:
        raise ValueError(f"{path.name} has no sound")
    job = subprocess.Popen([program(), "-hide_banner", "-nostdin", "-v", "error", "-protocol_whitelist", "file,pipe", "-i", str(path), "-map", "0:a:0", "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW)
    words, rest, at = [], np.zeros(0, np.float32), 0
    try:
        while True:
            tick()
            piece = job.stdout.read((RATE * 55 - len(rest)) * 4)
            sound = np.concatenate([rest, np.frombuffer(piece[:len(piece) // 4 * 4], np.float32)])
            if not len(sound):
                break
            cut = len(sound) if len(sound) < RATE * 55 else quiet_spot(sound)
            chunk, rest = sound[:cut], sound[cut:]
            if len(chunk) > RATE // 5 and np.abs(chunk).max() > 0.002:
                words += [Word(text.strip(), start + at / RATE, end + at / RATE) for text, start, end in read(chunk.copy()) if text.strip()]
            at += len(chunk)
            progress(min(1.0, at / RATE / max(1, about.seconds)))
            if not piece:
                break
    finally:
        if job.poll() is None:
            job.kill()
        job.wait()
    if len(heard) > 4:
        heard.pop(next(iter(heard)))
    heard[mark] = words
    return words


def quiet_spot(sound):
    step, start = RATE // 50, len(sound) - RATE * 20
    loud = np.sqrt(np.mean(sound[start:len(sound) // step * step][:(len(sound) - start) // step * step].reshape(-1, step) ** 2, axis=1))
    smooth = np.convolve(loud, np.ones(15) / 15, "same")[8:-8]
    return start + (int(np.argmin(smooth)) + 8) * step


def lines_of(words, most=84, longest=6.0, gap=0.8):
    found, now = [], []
    for word in words:
        if now and (word.start - now[-1].end > gap or sum(len(one.text) + 1 for one in now) + len(word.text) > most or word.end - now[0].start > longest or re.search(r"[.!?]$", now[-1].text) and sum(len(one.text) + 1 for one in now) > 24):
            found.append(now)
            now = []
        now.append(word)
    found += [now] if now else []
    lines = [Word(" ".join(one.text for one in line), line[0].start, max(line[-1].end, line[0].start + 0.6)) for line in found]
    return [line._replace(end=min(line.end + 0.3, lines[place + 1].start) if place + 1 < len(lines) and lines[place + 1].start > line.start + 0.1 else line.end) for place, line in enumerate(lines)]


def two_rows(text, wide=42):
    if len(text) <= wide or " " not in text:
        return text
    spots = [spot.start() for spot in re.finditer(" ", text)]
    middle = min(spots, key=lambda spot: abs(spot - len(text) / 2))
    return f"{text[:middle]}\n{text[middle + 1:]}"


def write_srt(lines, target):
    Path(target).write_text("\n".join(f"{place}\n{clock(line.start, True)} --> {clock(line.end, True)}\n{two_rows(line.text)}\n" for place, line in enumerate(lines, 1)), encoding="utf-8")


def burn(path, lines, target, tick=lambda: None):
    about = facts(path)
    if not about.picture:
        raise ValueError("Captions can only be put on a video")
    with tempfile.TemporaryDirectory(prefix="zephyr") as spare:
        write_srt(lines, Path(spare) / "words.srt")
        look = f"Fontname=Segoe UI Semibold,Fontsize={16 if about.width >= about.height else 11},Outline=1.4,Shadow=0,MarginV={22 if about.width >= about.height else 70}"
        return finish(["-v", "error", "-i", path, "-vf", f"{EVEN},subtitles=words.srt:force_style='{look}',format=yuv420p", "-map", "0:v:0", "-map", "0:a:0?", "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-c:a", "aac", "-b:a", "192k"], target, tick, spare, about.seconds, ("picture",))


def clean(path, target, tick=lambda: None):
    about = facts(path)
    if not about.sound:
        raise ValueError(f"{Path(path).name} has no sound")
    return finish(["-v", "error", "-i", path, *(["-map", "0:v:0", "-c:v", "copy"] if about.picture else []), "-map", "0:a:0", "-af", "highpass=f=70,afftdn=nr=12:nf=-35:tn=1,loudnorm=I=-16:TP=-1.5:LRA=11,aresample=48000", *sound_as(target)], target, tick, expected=about.seconds, needs=("sound",))


def stills(path, moments, size=(320, 320), tick=lambda: None):
    found = []
    with tempfile.TemporaryDirectory(prefix="zephyr") as spare:
        for place, at in enumerate(moments):
            tick()
            still = Path(spare) / f"{place}.png"
            run(["-v", "error", "-ss", f"{at:.3f}", "-i", path, "-frames:v", "1", "-vf", f"scale={size[0]}:{size[1]}:force_original_aspect_ratio=decrease", "-n", still], tick)
            if still.exists():
                with Image.open(still) as image:
                    found.append((at, image.convert("RGB")))
    return found


def sheet(path, count=12, start=0.0, end=None, tick=lambda: None):
    about = facts(path)
    if not about.picture:
        raise ValueError(f"{Path(path).name} has no picture")
    end = min(end or about.seconds, about.seconds)
    shown = stills(path, [start + (end - start) * (place + 0.5) / count for place in range(count)], tick=tick)
    if not shown:
        raise ValueError(f"I can't see into {Path(path).name}")
    wide, tall = shown[0][1].size
    across = 4 if wide >= tall else 6
    board = Image.new("RGB", (across * wide, -(-len(shown) // across) * tall))
    for place, (at, image) in enumerate(shown):
        spot = place % across * wide, place // across * tall
        board.paste(image, spot)
        brush = ImageDraw.Draw(board)
        brush.rectangle((spot[0], spot[1], spot[0] + 62, spot[1] + 22), fill="black")
        brush.text((spot[0] + 5, spot[1] + 2), clock(at), fill="white", font_size=17)
    return board


def busiest(path, about, wide, tick=lambda: None, start=0.0, end=None):
    end = end or about.seconds
    shown = [np.asarray(image.convert("L").filter(ImageFilter.BoxBlur(2)), np.float32) for _, image in stills(path, [start + (end - start) * (place + 0.5) / 10 + shift for place in range(10) for shift in (0, 0.25)], tick=tick)]
    if len(shown) < 4:
        return 0.5
    pairs = [np.abs(shown[place] - shown[place + 1]) for place in range(0, len(shown) - 1, 2)]
    moving = np.mean([np.where(pair > 8, pair, 0) for pair in pairs], axis=0).sum(axis=0)
    window = max(1, round(len(moving) * wide / about.width))
    if moving.sum() < shown[0].size * 0.02 or window >= len(moving):
        return 0.5
    held = np.convolve(moving, np.ones(window), "valid")
    best = np.flatnonzero(held > held.max() * 0.97)
    return float(best.mean()) / max(1, len(held) - 1)


def vertical(path, target, ranges=(), tick=lambda: None):
    about = facts(path)
    if not about.picture:
        raise ValueError(f"{Path(path).name} has no picture")
    if about.width / about.height <= 9 / 16 * 1.02 and not ranges:
        raise ValueError(f"{Path(path).name} is vertical already")
    wide = min(about.width, round(about.height * 9 / 16) // 2 * 2)
    side = busiest(path, about, wide, tick, *(ranges[0] if ranges else ()))
    crop = f"crop={wide}:{about.height}:{round((about.width - wide) * side)}:0,scale=1080:1920:flags=lanczos,setsar=1" if wide < about.width else "scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920,setsar=1"
    return choose(path, list(ranges) or [(0.0, about.seconds)], target, tick, crop)


def resized(how):
    how = how.lower()
    pair, share, side = re.search(r"(\d{2,5})\s*(?:x|by|\u00d7)\s*(\d{2,5})", how), re.search(r"(\d{1,3})\s*(?:%|percent)", how), re.search(r"(\d{2,5})", how)
    if "half" in how or share:
        part = 0.5 if not share else min(1.0, max(0.01, int(share[1]) / 100))
        return lambda image: image.resize((max(1, round(image.width * part)), max(1, round(image.height * part))), Image.LANCZOS)
    if pair or side:
        box = (int(pair[1]), int(pair[2])) if pair else (int(side[1]), 100000) if "tall" not in how and "high" not in how else (100000, int(side[1]))

        def fit(image):
            image = image.copy()
            image.thumbnail(box, Image.LANCZOS)
            return image
        return fit
    raise ValueError("Say a size, such as 1080 wide, 800 by 600 or half")


def cropped(how):
    how = how.lower()
    ratio = re.search(r"(\d{1,2})\s*(?:x|by|:|to)\s*(\d{1,2})\b", how)
    shape = (int(ratio[1]), int(ratio[2])) if ratio else next((size for name, size in SHAPES.items() if name in how), None)
    if not shape or 0 in shape:
        raise ValueError("Say a shape, such as square, 16 by 9 or vertical")

    def cut(image):
        wide, tall = min(image.width, image.height * shape[0] / shape[1]), min(image.height, image.width * shape[1] / shape[0])
        left, top = (image.width - wide) / 2, (image.height - tall) / 2
        return image.crop((round(left), round(top), round(left + wide), round(top + tall)))
    return cut


def cut_out(image):
    image = image.convert("RGBA")
    colors = np.asarray(image.convert("RGB"), np.int16)
    edge = np.concatenate([colors[0], colors[-1], colors[:, 0], colors[:, -1]])
    plain = np.median(edge, axis=0)
    if (np.abs(edge - plain).max(axis=1) < 28).mean() < 0.85:
        raise ValueError("I can only remove a background that is one plain colour")
    near = np.abs(colors - plain).max(axis=2)
    mask = Image.fromarray(np.where(near < 28, 255, 0).astype(np.uint8)).convert("L")
    framed = Image.new("L", (mask.width + 2, mask.height + 2), 255)
    framed.paste(mask, (1, 1))
    ImageDraw.floodfill(framed, (0, 0), 128)
    outside = np.asarray(framed)[1:-1, 1:-1] == 128
    alpha = Image.fromarray(np.where(outside, 0, 255).astype(np.uint8)).convert("L").filter(ImageFilter.GaussianBlur(0.7))
    kept = np.minimum(np.asarray(alpha), np.asarray(image)[:, :, 3])
    if not 0.01 < (kept > 128).mean() < 0.995:
        raise ValueError("I can't tell the subject from the background there")
    image.putalpha(Image.fromarray(kept))
    return image


def quoted(words, wanted):
    said, target = [re.sub(r"\W", "", word.text.lower()) for word in words], [re.sub(r"\W", "", word) for word in wanted.lower().split()]
    target = [word for word in target if word]
    if not target or not words:
        return None
    from difflib import SequenceMatcher
    best, spot = 0.0, None
    for size in {len(target), len(target) + 1, max(1, len(target) - 1)}:
        for at in range(max(1, len(said) - size + 1)):
            if said[at] != target[0] and said[min(len(said), at + size) - 1] != target[-1]:
                continue
            score = SequenceMatcher(None, said[at:at + size], target, autojunk=False).ratio()
            if score > best:
                best, spot = score, (at, min(len(said), at + size))
    return spot if best >= 0.75 else None
