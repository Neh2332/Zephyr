import json
import os
import subprocess
import sys
import threading
import winreg
from datetime import date, timedelta
from pathlib import Path

import pywintypes
import win32cred

import tongues

DATA = Path(os.environ["LOCALAPPDATA"]) / "Zephyr"
SETTINGS = DATA / "settings.json"
USAGE = DATA / "usage.json"
HEARD = DATA / "heard.json"
TONE = DATA / "tone.json"
PLAN = DATA / "plan.json"
LEARNED = DATA / "learned.json"
ALERTS = DATA / "reminders.json"
MEMORY = DATA / "memory.json"
HISTORY = DATA / "history.json"
CALLS = DATA / "calls"
MINDS = DATA / "masterminds"
TASTE = DATA / "taste.json"
MEM = DATA / "zephyr-mem.json"
ROUTINES = DATA / "routines.json"
TASK = DATA / "task.json"
PROGRESS = DATA / "progress.json"
TODO = DATA / "todo.json"
STYLE = DATA / "style.json"
CHIME = DATA / "chime.wav"
KEY_NAME = "Zephyr Claude API key"
RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"
DEFAULTS = {
    "speed": "Balanced",
    "theme": "Dark",
    "shortcut": "Ctrl+Shift+Space",
    "talk_key": "Right Ctrl",
    "instructions": "",
    "place": None,
    "microphone": "",
    "silence": "Normal",
    "tidy_speech": True,
    "instant": True,
    "flow": True,
    "live_context": True,
    "screenshots": "When needed",
    "chime": True,
    "hearing": "Best",
    "learn": True,
    "only_mine": True,
    "claude": "plan",
    "language": "English",
    "words": "",
    "mail": "Gmail",
    "careful": False,
    "direct_sends": False,
    "log": True,
}
SILENCE = {"Quick": 0.55, "Normal": 0.8, "Patient": 1.4}
TALK_KEYS = {"Right Ctrl": 0xA3, "Right Alt": 0xA5, "F8": 0x77, "F9": 0x78}
SHORTCUTS = {"Ctrl+Shift+Space": 6, "Ctrl+Alt+Space": 3}
SPEEDS = ("Deliberate", "Balanced", "Fast")
HEARING = ("Best", "Light")
SCREENSHOTS = ("When needed", "Always")
CHOICES = {"speed": SPEEDS, "theme": ("Dark", "Light"), "shortcut": SHORTCUTS, "talk_key": TALK_KEYS, "silence": SILENCE, "screenshots": SCREENSHOTS, "hearing": HEARING, "claude": ("plan", "key"), "language": tuple(tongues.NAMES), "mail": ("Gmail", "Outlook", "Outlook for work")}
writing = threading.Lock()


def read_json(path):
    try:
        found = json.loads(path.read_text(encoding="utf-8"))
        return found if isinstance(found, dict) else {}
    except (OSError, ValueError):
        return {}


def write_json(path, value):
    with writing:
        path.parent.mkdir(parents=True, exist_ok=True)
        fresh = path.with_suffix(".tmp")
        fresh.write_text(json.dumps(value, indent=2, ensure_ascii=False), encoding="utf-8")
        fresh.replace(path)


def is_locked(folder):
    listed = subprocess.run(["icacls", str(folder)], capture_output=True, text=True, errors="replace", creationflags=subprocess.CREATE_NO_WINDOW).stdout
    return f"\\{os.environ['USERNAME']}:(" in listed and listed.count(":(") == listed.count(":(OI)(CI)(F)") == 3


def lock_folder(folder):
    if is_locked(folder):
        return True
    mine = f"{os.environ['USERDOMAIN']}\\{os.environ['USERNAME']}"
    grants = [part for who in (mine, "*S-1-5-18", "*S-1-5-32-544") for part in ("/grant:r", f"{who}:(OI)(CI)F")]
    for change in (["/reset"], ["/inheritance:r", *grants]):
        subprocess.run(["icacls", str(folder), *change], capture_output=True, creationflags=subprocess.CREATE_NO_WINDOW)
    return is_locked(folder)


def load_settings():
    saved = read_json(SETTINGS)
    settings = {key: saved.get(key, value) for key, value in DEFAULTS.items()}
    for key, value in DEFAULTS.items():
        if (key in CHOICES and settings[key] not in CHOICES[key]) or (value is not None and type(settings[key]) is not type(value)):
            settings[key] = value
    return settings


def own_words(settings):
    return [word for word in dict.fromkeys(" ".join(part.split())[:40] for part in settings["words"].replace("\n", ",").split(",")) if word][:60]


def save_settings(settings):
    write_json(SETTINGS, settings)


def load_key():
    try:
        return win32cred.CredRead(KEY_NAME, win32cred.CRED_TYPE_GENERIC)["CredentialBlob"].decode("utf-16-le")
    except pywintypes.error:
        return ""


def save_key(key):
    if key:
        win32cred.CredWrite({"Type": win32cred.CRED_TYPE_GENERIC, "TargetName": KEY_NAME, "UserName": "Zephyr", "CredentialBlob": key, "Persist": win32cred.CRED_PERSIST_LOCAL_MACHINE})
    elif load_key():
        win32cred.CredDelete(KEY_NAME, win32cred.CRED_TYPE_GENERIC)


def add_usage(spent):
    days = read_json(USAGE)
    today = days.setdefault(date.today().isoformat(), {})
    for key, value in {"tasks": 1, **spent}.items():
        today[key] = today.get(key, 0) + value
    write_json(USAGE, {day: days[day] for day in sorted(days)[-60:]})


def usage_since(days_back):
    first, total = (date.today() - timedelta(days=days_back)).isoformat(), {}
    for day, spent in read_json(USAGE).items():
        if day >= first and isinstance(spent, dict):
            for key, value in spent.items():
                total[key] = total.get(key, 0) + value
    return total


def launch_command():
    return f'"{sys.executable}"' if getattr(sys, "frozen", False) else ""


def starts_with_windows():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as key:
            return bool(winreg.QueryValueEx(key, "Zephyr")[0])
    except OSError:
        return False


def start_with_windows(on):
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY, 0, winreg.KEY_SET_VALUE) as key:
        if on and launch_command():
            winreg.SetValueEx(key, "Zephyr", 0, winreg.REG_SZ, launch_command())
        else:
            try:
                winreg.DeleteValue(key, "Zephyr")
            except OSError:
                pass
