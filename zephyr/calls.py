import queue
import re
import threading
import time
from ctypes import POINTER, c_int, c_uint, c_void_p, c_wchar_p
from datetime import datetime
from difflib import SequenceMatcher

import comtypes
import comtypes.client
import numpy as np
import pyaudiowpatch

import store

RATE, BLOCK, KEPT = 16000, 512, 90
SPOKEN = re.compile(r"\[(\d+:\d\d:\d\d)\] (Me|Them|Zephyr): (.*)")
STARTED = re.compile(r"\d{4}-\d\d-\d\d \d\d\.\d\d\.\d\d")
WORDS = re.compile(r"[a-z0-9']+")


class Device(comtypes.IUnknown):
    _iid_ = comtypes.GUID("{D666063F-1587-4E43-81F1-B948E807363F}")
    _methods_ = [
        comtypes.COMMETHOD([], comtypes.HRESULT, "Activate", (["in"], c_void_p), (["in"], c_uint), (["in"], c_void_p), (["in"], c_void_p)),
        comtypes.COMMETHOD([], comtypes.HRESULT, "OpenPropertyStore", (["in"], c_uint), (["in"], c_void_p)),
        comtypes.COMMETHOD([], comtypes.HRESULT, "GetId", (["out"], POINTER(c_wchar_p))),
    ]


class Devices(comtypes.IUnknown):
    _iid_ = comtypes.GUID("{A95664D2-9614-4F35-A746-DE8DB63617E6}")
    _methods_ = [
        comtypes.COMMETHOD([], comtypes.HRESULT, "EnumAudioEndpoints", (["in"], c_int), (["in"], c_uint), (["in"], c_void_p)),
        comtypes.COMMETHOD([], comtypes.HRESULT, "GetDefaultAudioEndpoint", (["in"], c_int), (["in"], c_int), (["out"], POINTER(POINTER(Device)))),
    ]


def speaker(role=0):
    try:
        found = comtypes.client.CreateObject(comtypes.GUID("{BCDE0395-E52F-467C-8E3D-C4579291692E}"), interface=Devices)
        return found.GetDefaultAudioEndpoint(0, role).GetId()
    except (OSError, comtypes.COMError):
        return ""


class Slower:
    def __init__(self, rate):
        self.step, self.spot = rate / RATE, 0.0
        taps = 63 if rate > RATE else 1
        reach = np.arange(taps) - taps // 2
        cut = min(1.0, RATE * 0.9 / rate)
        self.filter = (np.sinc(reach * cut) * np.hamming(taps) * cut).astype(np.float32) if taps > 1 else np.ones(1, np.float32)
        self.filter /= self.filter.sum()
        self.tail, self.last = np.zeros(taps - 1, np.float32), np.zeros(1, np.float32)

    def feed(self, sound):
        joined = np.concatenate([self.tail, sound])
        self.tail = joined[len(joined) - len(self.tail):] if len(self.tail) else self.tail
        smooth = np.concatenate([self.last, np.convolve(joined, self.filter, "valid")])
        spots = np.arange(self.spot, len(smooth) - 1, self.step)
        out = np.interp(spots, np.arange(len(smooth)), smooth).astype(np.float32)
        self.spot = (spots[-1] + self.step if len(spots) else self.spot) - (len(smooth) - 1)
        self.last = smooth[-1:]
        return out


class Desktop:
    def __init__(self):
        self.heard, self.lock, self.past, self.rest = queue.Queue(), threading.Lock(), [], np.zeros(0, np.float32)
        self.loudest = 0.0

    def open(self):
        self.audio = pyaudiowpatch.PyAudio()
        try:
            device = self.audio.get_default_wasapi_loopback()
            self.name, channels, rate = device["name"], device["maxInputChannels"], int(device["defaultSampleRate"])
            slower = Slower(rate)

            def take(data, *_):
                sound = np.frombuffer(data, np.float32).reshape(-1, channels).mean(axis=1)
                self.feed(slower.feed(sound))
                return None, pyaudiowpatch.paContinue

            self.stream = self.audio.open(format=pyaudiowpatch.paFloat32, channels=channels, rate=rate, input=True, input_device_index=device["index"], frames_per_buffer=rate // 30, stream_callback=take)
        except Exception:
            self.audio.terminate()
            raise
        return self

    def close(self):
        try:
            self.stream.close()
        finally:
            self.audio.terminate()

    def feed(self, sound):
        self.rest = np.concatenate([self.rest, sound])
        while len(self.rest) >= BLOCK:
            block, self.rest = self.rest[:BLOCK], self.rest[BLOCK:]
            self.heard.put(block)
            level = float(np.sqrt(np.mean(block ** 2)))
            self.loudest = max(self.loudest, level)
            with self.lock:
                self.past.append((time.monotonic(), block, level))
                if len(self.past) > KEPT * RATE // BLOCK:
                    del self.past[:200]

    def next_chunk(self):
        try:
            return self.heard.get(timeout=0.3)
        except queue.Empty:
            for _ in range(8):
                self.heard.put(np.zeros(BLOCK, np.float32))
            return self.heard.get()

    def between(self, start, end):
        with self.lock:
            blocks = [(block, level) for at, block, level in self.past if start <= at <= end]
        if not blocks or sum(level > 0.003 for _, level in blocks) < 5:
            return None
        return np.concatenate([block for block, _ in blocks])


def recent_calls(most=50, folder=None, name="Call"):
    folder = folder or store.CALLS
    return sorted(folder.glob(f"{name} *.md"), reverse=True)[:most] if folder.exists() else []


def spell_start(path):
    found = STARTED.search(path.stem)
    if not found:
        return path.stem
    began = datetime.strptime(found[0], "%Y-%m-%d %H.%M.%S")
    days = (datetime.now().date() - began.date()).days
    day = "Today" if days == 0 else "Yesterday" if days == 1 else f"{began:%A, %B} {began.day}" + (f", {began.year}" if began.year != datetime.now().year else "")
    return f"{day} at {began.strftime('%I:%M %p').lstrip('0')}"


def read_notes(path):
    top, _, spoken = path.read_text(encoding="utf-8").partition("\n## Transcript\n")
    length, parts, said = "", [], []
    for line in filter(None, map(str.strip, top.splitlines()[1:])):
        if line.startswith("#"):
            parts.append((line.lstrip("# "), []))
        elif not parts and re.fullmatch(r"\d+ minutes?", line):
            length = line
        else:
            if not parts:
                parts.append(("Summary", []))
            bullet = re.match(r"(?:[-*\u2022]|\d+[.)])\s+(.*)", line)
            parts[-1][1].append((bool(bullet), bullet[1] if bullet else line))
    for at, who, text in SPOKEN.findall(spoken):
        if said and said[-1][1] == who:
            said[-1][2] += " " + text
        else:
            said.append([at.removeprefix("0:"), who, text])
    return length, [part for part in parts if part[1]], said


def same_words(mine, theirs):
    said, heard = WORDS.findall(mine.lower()), WORDS.findall(theirs.lower())
    if not said or not heard:
        return False
    shared = sum(match.size for match in SequenceMatcher(None, said, heard, autojunk=False).get_matching_blocks()) / len(said)
    flat, other = "".join(said), "".join(heard)
    close = sum(match.size for match in SequenceMatcher(None, flat, other, autojunk=False).get_matching_blocks() if match.size > 2) / len(flat)
    return shared >= 0.6 or close >= 0.75


class Call:
    kind, folder, name = "call", "CALLS", "Call"

    def __init__(self):
        self.began, self.clock, self.lines, self.lock = datetime.now(), time.monotonic(), [], threading.Lock()
        folder = getattr(store, self.folder)
        folder.mkdir(parents=True, exist_ok=True)
        self.path = folder / f"{self.name} {self.began:%Y-%m-%d %H.%M.%S}.md"
        self.title = self.heading()
        self.path.write_text(self.title + "\n\n## Transcript\n\n", encoding="utf-8")

    def heading(self):
        return f"# Call on {self.began:%A}, {self.began:%B} {self.began.day} at {self.began.strftime('%I:%M %p').lstrip('0')}"

    def length(self):
        return time.monotonic() - self.clock

    def add(self, who, text):
        spent = int(self.length())
        line = f"[{spent // 3600}:{spent % 3600 // 60:02}:{spent % 60:02}] {who}: {text}"
        with self.lock:
            self.lines.append(line)
            with self.path.open("a", encoding="utf-8") as notes:
                notes.write(line + "\n\n")

    def recent(self, letters=1500):
        with self.lock:
            text = "\n".join(re.sub(r"^\[.+?\] ", "", line) for line in self.lines[-30:])
        return text[-letters:]

    def transcript(self):
        with self.lock:
            joined, last = [], ""
            for line in self.lines:
                who, text = re.match(r"\[.+?\] (Me|Them|Zephyr): (.*)", line, re.S).groups()
                if who == last:
                    joined[-1] += " " + text
                else:
                    joined.append(f"{who}: {text}")
                last = who
        return "\n".join(joined)

    def finish(self, notes):
        minutes = max(1, round(self.length() / 60))
        with self.lock:
            text = f"{self.title}\n\n{minutes} minute{'s' if minutes > 1 else ''}\n\n{notes.strip()}\n\n## Transcript\n\n" + "\n\n".join(self.lines) + "\n"
            fresh = self.path.with_suffix(".tmp")
            fresh.write_text(text, encoding="utf-8")
            fresh.replace(self.path)

    def discard(self):
        self.path.unlink(missing_ok=True)
