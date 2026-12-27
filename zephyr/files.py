import csv
import hashlib
import io
import re
import shutil
import time
import zipfile
from collections import Counter
from datetime import datetime
from pathlib import Path

import numpy as np
from PIL import Image, ImageOps

import safe

KINDS = {
    "video": {".mp4", ".mov", ".mkv", ".avi", ".webm", ".m4v", ".wmv", ".mts"}, "audio": {".mp3", ".wav", ".m4a", ".flac", ".ogg", ".aac", ".wma", ".opus"},
    "picture": {".png", ".jpg", ".jpeg", ".webp", ".bmp", ".gif", ".tif", ".tiff"}, "pdf": {".pdf"}, "word": {".docx"}, "spreadsheet": {".xlsx", ".csv"}, "slides": {".pptx"},
    "text": {".txt", ".md", ".srt", ".log", ".json", ".xml", ".html", ".yaml", ".ini"}, "zip": {".zip"},
}
CALLED = {
    "video": "videos?|clips?|recordings?|footage|movies?|vlog", "audio": "audio|songs?|music|podcasts?|sound|voice memos?", "picture": "pictures?|photos?|images?|screenshots?|pics?|receipts?|scans?", "pdf": "pdfs?",
    "word": "word (?:docs?|documents?|files?)|docx", "spreadsheet": "spreadsheets?|excel(?: (?:files?|sheets?))?|csv|xlsx|workbooks?", "slides": "slides?|powerpoints?|presentations?|decks?|pptx", "zip": "zips?|zip files?",
}
PLACES = {"desktop": "Desktop", "documents": "Documents", "downloads": "Downloads", "pictures": "Pictures", "videos": "Videos", "music": "Music"}
SORTED = {"video": "Videos", "audio": "Audio", "picture": "Pictures", "pdf": "PDFs", "word": "Documents", "spreadsheet": "Spreadsheets", "slides": "Presentations", "text": "Text", "zip": "Archives"}
SMALL = {"the", "a", "an", "my", "this", "that", "these", "those", "file", "files", "document", "doc", "folder", "called", "named", "in", "on", "from", "of", "for", "latest", "newest", "last", "recent", "most", "selected", "all", "every", "i", "one", "with", "and", "it", "about", "new"}
NOW = re.compile(r"\b(?:this|these|selected|it|them|those|that)\b", re.I)
LATEST = re.compile(r"\b(?:latest|newest|last|most recent|recent)\b", re.I)
PICTURE_KINDS = {".jpg": "JPEG", ".jpeg": "JPEG", ".png": "PNG", ".webp": "WEBP", ".bmp": "BMP", ".gif": "GIF", ".tif": "TIFF", ".tiff": "TIFF", ".pdf": "PDF"}


def kind_of(path):
    return next((kind for kind, ends in KINDS.items() if Path(path).suffix.lower() in ends), "")


def kind_said(text):
    return next((kind for kind, words in CALLED.items() if re.search(rf"\b(?:{words})\b", text, re.I)), "")


def ending_said(*kinds):
    return rf"[\w)]+\.(?:{'|'.join(sorted(end[1:] for kind in kinds for end in KINDS[kind]))})\b"


def words_of(text):
    return [word for word in re.findall(r"[a-z0-9]+", re.sub(r"([a-z])([A-Z])", r"\1 \2", str(text)).lower()) if word]


def folder(text):
    said = text.lower().strip(" '\"")
    if re.match(r"[a-z]:[\\/]", said):
        path = safe.check(text.strip(" '\""))
        if not path.is_dir():
            raise ValueError("That folder doesn't exist")
        return path
    place = next((name for name in PLACES if re.search(rf"\b{name[:-1]}s?\b", said)), None)
    rest = [word for word in words_of(said) if word not in SMALL and word != place and word != (place or "")[:-1]]
    base = safe.known(place) if place else None
    if base and not rest:
        return safe.check(base)
    found = [Path(entry) for root in ([base] if base else safe.roots()) for entry in root.glob("*/") if set(rest) <= set(words_of(entry.name)) and rest and not safe.why_not(entry)]
    if not found:
        raise ValueError(f"I can't find a folder called {text.strip()[:50]}")
    return min(found, key=lambda path: len(path.name))


def score(wanted, stem):
    low = stem.lower()
    if not any(word[:4] in low for word in wanted):
        return 0
    have = words_of(stem)
    joined = "".join(have)
    return sum(1.0 if word in have else 0.7 if len(word) > 3 and word in joined else 0.6 if len(word) > 3 and any(name.startswith(word[:-1]) for name in have) else 0 for word in wanted) / len(wanted) if wanted else 0


def find(text, kind="", most=8, selected=lambda: []):
    text = text.strip(" '\"")
    if re.match(r"[a-z]:[\\/]", text, re.I):
        path = safe.check(text)
        if not path.is_file():
            raise ValueError("That file doesn't exist")
        return [path]
    if re.fullmatch(r"[^|]+\.[a-z0-9]{2,4}", text, re.I):
        same = [entry for entry in safe.listing(safe.roots()) if entry.name.lower() == text.lower()]
        if same:
            return [Path(entry.path) for entry in sorted(same, key=lambda entry: -entry.stat().st_mtime)][:most]
    kind = kind or kind_said(text)
    if kind == "text":
        kind = ""
    fits = lambda path: not kind or kind_of(path) == kind
    exact = Path(text).suffix.lower() if re.search(r"\.[a-z0-9]{2,4}$", text, re.I) else ""
    named_kinds = "|".join(CALLED.values())
    bare = re.sub(rf"\b(?:{named_kinds})\b", " ", Path(text).stem if exact else text, flags=re.I)
    place = next((name for name in PLACES if re.search(rf"\b(?:in|on|from) (?:my |the )?{name}\b", text, re.I)), None)
    wanted = [word for word in words_of(bare) if word not in SMALL and word != place]
    if NOW.search(text) and (chosen := [safe.check(path) for path in selected()]) and not wanted:
        if good := [path for path in chosen if fits(path)]:
            return good
    if not wanted and not LATEST.search(text) and not place:
        wanted = [word for word in words_of(text) if word not in SMALL]
    found = []
    ends = {exact} if exact else KINDS.get(kind)
    for entry in safe.listing([safe.known(place)] if place else safe.roots()):
        stem, dot, end = entry.name.rpartition(".")
        if ends and f".{end.lower()}" not in ends or safe.SIGN_INS.search(entry.name):
            continue
        value = score(wanted, stem if dot else entry.name) if wanted else 1
        if value >= 0.6:
            found.append((value, entry.stat().st_mtime, Path(entry.path)))
    found.sort(key=lambda one: one[:2], reverse=True)
    return list(dict.fromkeys(path for _, _, path in found))[:most]


def one(text, kind="", selected=lambda: []):
    found = find(text, kind, selected=selected)
    if not found:
        raise ValueError(f"I can't find {text.strip()[:60] or 'that file'}")
    return found[0]


def spell(path, now=None):
    seen, day = path.stat(), datetime.fromtimestamp(path.stat().st_mtime)
    size = f"{seen.st_size / 1e6:.1f} MB" if seen.st_size > 1e6 else f"{max(1, seen.st_size // 1000)} KB"
    return f"{path.name} ({path.parent.name}, {day:%d %b %Y}, {size})"


def rename(paths, how):
    how, pairs = how.strip(), []
    swap = re.fullmatch(r"(?:replace )?(.+?) (?:with|to|->) (.*)", how, re.I) if re.match(r"replace ", how, re.I) else None
    for place, path in enumerate(sorted(paths, key=lambda path: (path.stat().st_mtime, path.name.lower())), 1):
        if swap:
            stem = re.sub(re.escape(swap[1]), lambda _: swap[2], path.stem, flags=re.I)
        elif "{" in how:
            stem = how.replace("{n}", f"{place:0{max(2, len(str(len(paths))))}}").replace("{name}", path.stem).replace("{date}", f"{datetime.fromtimestamp(path.stat().st_mtime):%Y-%m-%d}")
        else:
            stem = how if len(paths) == 1 else f"{how} {place:0{max(2, len(str(len(paths))))}}"
        if stem.lower().endswith(path.suffix.lower()):
            stem = stem[:-len(path.suffix)] if path.suffix else stem
        target = path.with_name(safe.named(stem) + path.suffix)
        if target != path:
            pairs.append((path, target))
    return pairs


def move(pairs):
    done = []
    try:
        for before, after in pairs:
            safe.check(before), safe.check(after)
            after.parent.mkdir(parents=True, exist_ok=True)
            if after.exists() and str(after).lower() != str(before).lower():
                after = safe.fresh(after)
            shutil.move(before, after)
            done.append((before, after))
    except Exception:
        put_back(done)
        raise
    return done


def put_back(pairs):
    for before, after in reversed(pairs):
        if after.exists() and (not before.exists() or str(before).lower() == str(after).lower()):
            before.parent.mkdir(parents=True, exist_ok=True)
            shutil.move(after, before)
    for home in {after.parent for before, after in pairs if after.parent != before.parent}:
        if home.is_dir() and not any(home.iterdir()):
            home.rmdir()


def sort_folder(place, how="type"):
    pairs = []
    for path in [entry for entry in Path(place).iterdir() if entry.is_file() and not safe.why_not(entry)]:
        if path.name.lower() == "desktop.ini" or path.suffix.lower() in {".crdownload", ".part", ".tmp", ".lnk", ".url"}:
            continue
        home = f"{datetime.fromtimestamp(path.stat().st_mtime):%Y-%m}" if "date" in how or "month" in how else SORTED.get(kind_of(path), "Programs" if path.suffix.lower() in safe.PROGRAMS else "Other")
        pairs.append((path, safe.fresh(path.parent / home / path.name) if path.suffix.lower() not in safe.PROGRAMS else path.parent / home / path.name))
    return [(before, after) for before, after in pairs if not after.exists()]


def picture(path, target, change=lambda image: image):
    with Image.open(path) as opened:
        if opened.width * opened.height > 200_000_000:
            raise ValueError(f"{path.name} is too large")
        image = ImageOps.exif_transpose(opened)
        if image.mode.startswith("I;16"):
            image = Image.fromarray((np.asarray(image) >> 8).astype(np.uint8))
        image = change(image.convert("RGB") if image.mode == "CMYK" else image)
        shape = PICTURE_KINDS[target.suffix.lower()]
        if shape in ("JPEG", "PDF", "BMP") and image.mode != "RGB":
            image = image.convert("RGBA")
            image = Image.alpha_composite(Image.new("RGBA", image.size, "white"), image).convert("RGB")
        image.save(target, shape, **({"quality": 92} if shape in ("JPEG", "WEBP") else {}))
    return target


def same_files(place, tick=lambda: None):
    sizes = {}
    for entry in safe.walk(place):
        if entry.stat().st_size and not safe.SIGN_INS.search(entry.name):
            sizes.setdefault(entry.stat().st_size, []).append(Path(entry.path))
    groups = {}
    for paths in sizes.values():
        if len(paths) > 1:
            for path in paths:
                tick()
                digest = hashlib.sha256()
                try:
                    with path.open("rb") as source:
                        while block := source.read(1 << 20):
                            digest.update(block)
                except OSError:
                    continue
                groups.setdefault(digest.hexdigest(), []).append(path)
    return [sorted(paths, key=lambda path: path.stat().st_mtime) for paths in groups.values() if len(paths) > 1]


def pack(paths, target):
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as bundle:
        names = Counter()
        for path in paths:
            names[path.name] += 1
            bundle.write(path, path.name if names[path.name] == 1 else f"{path.stem} ({names[path.name]}){path.suffix}")
    return target


def plain_text(path):
    held = Path(path).read_bytes()
    if held[:2] in (b"\xff\xfe", b"\xfe\xff"):
        return held.decode("utf-16", "replace")
    if b"\0" in held:
        raise ValueError(f"{Path(path).name} isn't really text")
    try:
        return held.decode("utf-8-sig")
    except UnicodeDecodeError:
        return held.decode("cp1252", "replace")


def read_rows(path):
    text = plain_text(path)
    try:
        shape = csv.Sniffer().sniff(text[:4000], ",;\t|")
    except csv.Error:
        shape = csv.excel
    return [row for row in csv.reader(io.StringIO(text, newline=""), delimiter=shape.delimiter, skipinitialspace=shape.skipinitialspace) if any(cell.strip() for cell in row)]


def search_inside(text, read, kind="", seconds=8, tick=lambda: None):
    wanted, until, found, looked = [word for word in words_of(text) if word not in SMALL], time.monotonic() + seconds, [], 0
    if not wanted:
        raise ValueError("Say which words to look for")
    ends = KINDS[kind] if kind else set().union(*(KINDS[name] for name in ("pdf", "word", "spreadsheet", "slides", "text")))
    listed = sorted((entry for entry in safe.listing(safe.roots()) if f".{entry.name.rpartition('.')[2].lower()}" in ends and entry.stat().st_size < 20_000_000 and not safe.SIGN_INS.search(entry.name)), key=lambda entry: -entry.stat().st_mtime)
    for path in (Path(entry.path) for entry in listed):
        if time.monotonic() > until:
            break
        tick()
        looked += 1
        try:
            inside = read(path)
        except Exception:
            continue
        low = inside.lower()
        if all(word in low for word in wanted):
            at = min(low.find(word) for word in wanted)
            found.append((path, " ".join(inside[max(0, at - 60):at + 100].split())))
            if len(found) >= 6:
                break
    return found, looked, len(listed)


def unpack(path, tick=lambda: None):
    home, made = safe.fresh(path.with_suffix("")) if not path.with_suffix("").exists() else safe.fresh(path.with_name(f"{path.stem} unpacked")), []
    with zipfile.ZipFile(path) as bundle:
        inside = [item for item in bundle.infolist() if not item.is_dir()]
        if sum(item.file_size for item in inside) > 2_000_000_000 or len(inside) > 5000:
            raise ValueError(f"{path.name} is too large to unpack")
        for item in inside:
            parts = [safe.named(part) for part in Path(item.filename.replace("\\", "/")).parts if part not in ("..", "/", "\\") and ":" not in part]
            if not parts or Path(parts[-1]).suffix.lower() in safe.PROGRAMS or item.flag_bits & 1:
                continue
            tick()
            target = safe.fresh(home.joinpath(*parts))
            target.parent.mkdir(parents=True, exist_ok=True)
            with bundle.open(item) as source, target.open("xb") as out:
                shutil.copyfileobj(source, out)
            made.append(target)
    if not made:
        raise ValueError(f"There is nothing I can unpack in {path.name}")
    return made
