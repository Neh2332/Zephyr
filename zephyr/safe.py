import ctypes
import hashlib
import json
import os
import re
import threading
from concurrent.futures import ThreadPoolExecutor
from ctypes import wintypes
from datetime import datetime, timedelta
from pathlib import Path

import store
from memory import SECRET

LOG, KEPT_DAYS, BIGGEST = store.DATA / "activity.jsonl", 90, 200_000_000
FOLDERS = {"desktop": "{B4BFCC3A-DB2C-424C-B029-7FE99A87C641}", "documents": "{FDD39AD0-238F-46AF-ADB4-6C85480369C7}", "downloads": "{374DE290-123F-4565-9164-39C4925E467B}", "pictures": "{33E28130-4E1E-4676-835A-98395C3BC3BB}", "videos": "{18989B1D-99B5-455B-841C-AB7C74E4DDFC}", "music": "{4BD8D571-6D19-48D3-BE97-422220080E43}"}
HIDDEN = re.compile(r"^(?:\.|~\$|\$)|^(?:appdata|node_modules|__pycache__|site-packages|venv|env|dist-info|system volume information|\$recycle\.bin)$", re.I)
SIGN_INS = re.compile(r"(?:^|[ ._-])(?:id_rsa|id_ed25519|passwords?|passwd|credentials?|secrets?|recovery (?:codes?|keys?)|seed phrase|private key|wallet)(?:[ ._-]|$)|\.(?:pem|ppk|pfx|p12|key|kdbx|kdb|env|ovpn|gpg|asc|wallet|rdp)$", re.I)
PROGRAMS = {".exe", ".msi", ".bat", ".cmd", ".ps1", ".vbs", ".js", ".jse", ".wsf", ".scr", ".com", ".lnk", ".reg", ".dll", ".hta", ".jar", ".url", ".appx", ".msix", ".iso", ".cpl", ".pif"}
MASKS = (
    ("email", re.compile(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+")),
    ("card", re.compile(r"\b\d(?:[ -]?\d){12,18}\b")),
    ("id", re.compile(r"\b\d{3}[ -]\d{2}[ -]\d{4}\b|\b\d{3}[ -]\d{3}[ -]\d{3}\b(?![ -]?\d)")),
    ("phone", re.compile(r"(?<![\w-])\+?\d{0,3}[ .-]?\(?\d{3}\)?[ .-]\d{3}[ .-]\d{4}\b")),
    ("number", re.compile(r"\b(?=[A-Z-]*\d)[A-Z]{0,4}-?\d{7,12}\b")),
    ("birth date", re.compile(r"(?<=born )[\w ,/-]{6,18}\d|(?<=DOB[: ])\s*[\d/-]{6,10}|(?<=date of birth[: ])\s*[\d/-]{6,10}", re.I)),
)
writing = threading.Lock()


class Guid(ctypes.Structure):
    _fields_ = [("a", wintypes.DWORD), ("b", wintypes.WORD), ("c", wintypes.WORD), ("d", ctypes.c_ubyte * 8)]


def known(name):
    guid, found = Guid(), ctypes.c_wchar_p()
    ctypes.windll.ole32.CLSIDFromString(FOLDERS[name], ctypes.byref(guid))
    if ctypes.windll.shell32.SHGetKnownFolderPath(ctypes.byref(guid), 0, None, ctypes.byref(found)):
        return Path.home() / name.title()
    try:
        return Path(found.value)
    finally:
        ctypes.windll.ole32.CoTaskMemFree(found)


def roots():
    found = [known(name) for name in FOLDERS] + [Path(os.environ[name]) for name in ("OneDrive", "OneDriveCommercial") if os.environ.get(name)]
    real = list(dict.fromkeys(path.resolve() for path in found if path.is_dir() and path.resolve() != Path(path.anchor)))
    return [path for path in real if not any(other in path.parents for other in real)]


def why_not(path):
    try:
        real = Path(path).resolve()
    except OSError:
        return "I can't reach that file"
    if str(real).startswith("\\\\"):
        return "I don't open files on other computers"
    root = next((root for root in roots() if real == root or root in real.parents), None)
    if not root:
        return "I only work in your Desktop, Documents, Downloads, Pictures, Videos, Music and OneDrive folders"
    if any(HIDDEN.search(part) for part in real.relative_to(root).parts):
        return "I leave hidden folders alone"
    if SIGN_INS.search(real.name):
        return "That file looks like it holds sign-ins or keys, so I leave it alone"
    return ""


def check(path):
    if why := why_not(path):
        raise PermissionError(why)
    return Path(path).resolve()


def walk(folder, most=150000):
    count, waiting = 0, [str(folder)]
    while waiting and count < most:
        try:
            entries = list(os.scandir(waiting.pop()))
        except OSError:
            continue
        for entry in entries:
            try:
                name = entry.name
                if name[0] in ".~$" or entry.stat(follow_symlinks=False).st_file_attributes & 0x406:
                    continue
                if entry.is_dir(follow_symlinks=False):
                    if not HIDDEN.search(name):
                        waiting.append(entry.path)
                else:
                    count += 1
                    yield entry
            except OSError:
                continue


def listing(folders):
    with ThreadPoolExecutor(8) as pool:
        return [entry for found in pool.map(lambda folder: list(walk(folder)), folders) for entry in found]


def fresh(path):
    path = Path(path)
    if path.suffix.lower() in PROGRAMS:
        raise PermissionError("I don't make programs")
    if why := why_not(path):
        raise PermissionError(why)
    made, count = path, 2
    while made.exists():
        made, count = path.with_name(f"{path.stem} ({count}){path.suffix}"), count + 1
    return made


def beside(path, tag, suffix=""):
    path = Path(path)
    return fresh(path.with_name(f"{path.stem}{f' {tag}' if tag else ''}{suffix or path.suffix}"))


def named(text, longest=80):
    said = re.sub(r"[<>:\"/\\|?*\x00-\x1f]", " ", str(text))
    said = " ".join(said.split()).strip(". ")[:longest].strip(". ")
    if not said or re.fullmatch(r"(?:con|prn|aux|nul|com\d|lpt\d)(?:\..*)?", said, re.I):
        raise ValueError("That isn't a name Windows allows")
    return said


class Mask:
    def __init__(self):
        self.on, self.held = False, {}

    def hide(self, text):
        if not self.on:
            return text
        for kind, shape in MASKS:
            text = shape.sub(lambda found: self.stand_in(kind, found[0]), text)
        return text

    def stand_in(self, kind, value):
        taken = next((name for name, held in self.held.items() if held == value), None)
        if not taken:
            taken = f"[{kind} {sum(name.startswith(f'[{kind} ') for name in self.held) + 1}]"
            self.held[taken] = value
        return taken

    def show(self, text):
        for name, value in self.held.items():
            text = text.replace(name, value)
        return text


def tidy(text):
    text = "something private" if SECRET.search(text) else text
    for kind, shape in MASKS:
        text = shape.sub(f"[{kind}]", text)
    return text[:300]


def last_line():
    try:
        with LOG.open("rb") as log:
            log.seek(max(0, LOG.stat().st_size - 4000))
            return json.loads(log.read().decode("utf-8", "replace").strip().splitlines()[-1])
    except (OSError, ValueError, IndexError):
        return {}


def seal(line):
    return hashlib.sha256(json.dumps({key: value for key, value in line.items() if key != "seal"}, sort_keys=True, ensure_ascii=False).encode()).hexdigest()[:24]


def log(what, result="", request=""):
    with writing:
        LOG.parent.mkdir(parents=True, exist_ok=True)
        line = {"at": datetime.now().isoformat(timespec="seconds"), "asked": tidy(request), "did": tidy(what), "result": tidy(result), "before": last_line().get("seal", "")}
        line["seal"] = seal(line)
        with LOG.open("a", encoding="utf-8") as log_file:
            log_file.write(json.dumps(line, ensure_ascii=False) + "\n")


def read_log():
    try:
        lines = LOG.read_text(encoding="utf-8").splitlines()
    except OSError:
        return []
    found = []
    for text in lines:
        try:
            found.append(json.loads(text))
        except ValueError:
            found.append({})
    return found


def untouched(lines=None):
    lines = read_log() if lines is None else lines
    return all(line.get("seal") == seal(line) and (not place or line["before"] == lines[place - 1].get("seal")) for place, line in enumerate(lines))


def trim_log():
    with writing:
        lines, oldest = read_log(), (datetime.now() - timedelta(days=KEPT_DAYS)).isoformat()
        kept = [line for line in lines if line.get("at", "") > oldest]
        if len(kept) < len(lines):
            part = LOG.with_suffix(".tmp")
            part.write_text("".join(json.dumps(line, ensure_ascii=False) + "\n" for line in kept), encoding="utf-8")
            part.replace(LOG)


def copy_log():
    made = fresh(known("documents") / f"Zephyr activity {datetime.now():%Y-%m-%d}.txt")
    made.write_text("\n\n".join(f"{line.get('at', '').replace('T', ' ')}\nAsked: {line.get('asked', '')}\nDid: {line.get('did', '')}\nResult: {line.get('result', '')}" for line in read_log()), encoding="utf-8")
    return made
