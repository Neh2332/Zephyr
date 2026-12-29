import base64
import ctypes
import difflib
import io
import math
import os
import re
import subprocess
import threading
import time
import winreg
from collections import namedtuple
from contextlib import contextmanager
from ctypes import wintypes
from pathlib import Path
from types import SimpleNamespace

import comtypes
import mss
import numpy as np
import uiautomation as auto
import win32api
import win32clipboard
import win32con
import win32gui
import win32process
import win32ui
from win32com.client import Dispatch
from PIL import Image, ImageChops, ImageDraw, ImageFilter

import alerts
import alongside
import commands
import desk
import eyes
import files
import history
import kit
import monitors
import pictures
import puzzles
import reflex
import routines
import shield
import store
import safe
import switches
import tools
import workshop
from sharing import KeysHeld, key_event, send

SHOT = (1280, 720)
FRAME = 0.012
KNOWN_AS = {"msedge": "Microsoft Edge", "code": "Visual Studio Code", "olk": "Outlook", "winword": "Word", "powerpnt": "PowerPoint", "windowsterminal": "Terminal"}
VAULTS = {"1password.exe", "bitwarden.exe", "keepass.exe", "keepassxc.exe", "dashlane.exe", "protonpass.exe", "proton pass.exe", "nordpass.exe", "enpass.exe", "lastpass.exe"}
SENDS_ON_ENTER = {"slack.exe", "discord.exe", "teams.exe", "ms-teams.exe", "whatsapp.exe", "whatsapp.root.exe", "telegram.exe", "signal.exe", "messenger.exe", "outlook.exe", "olk.exe", "claude.exe", "chatgpt.exe", "cmd.exe", "powershell.exe", "pwsh.exe", "windowsterminal.exe", "openconsole.exe", "conhost.exe", "tabby.exe", "wezterm-gui.exe", "mintty.exe", "code.exe", "cursor.exe", "windsurf.exe"}
TYPING = re.compile(r"\b(?:type|write|paste|dictate)\b|\bput (?:this|that|it) in\b", re.I)
CHAT_TITLES = re.compile(r"slack|discord|gmail|outlook|whatsapp|messenger|telegram|teams|instagram|linkedin|reddit|chatgpt|claude|checkout|payment|compose|inbox", re.I)
RISKY = re.compile(r"\b(delete|remove|erase|wipe|format|uninstall|discard|don.?t save|overwrite|replace|empty|reset|send|reply|post|publish|submit|share|tweet|buy|pay|purchase|order|checkout|subscribe|donate|transfer|confirm|accept|agree|authorize|allow|sign out|log out|shut ?down|restart|merge|push|commit|deploy|approve|run|execute|always allow)\b", re.I)
UNDOABLE = {"mspaint.exe", "paintdotnet.exe", "photoshop.exe", "notepad.exe", "notepad++.exe", "wordpad.exe", "krita.exe", "figma.exe"} | {f"gimp-{n}.exe" for n in ("2.10", "3.0", "3")}
UNDOABLE_KEYS = UNDOABLE | {"winword.exe", "excel.exe", "powerpnt.exe", "onenote.exe"}
AGENTS = re.compile(r"\b(continue|proceed|start|implement)\b", re.I)
OPENS_A_BOX = re.compile(r"(?:reply|reply all|reply to .+|comment|share|send feedback|format|run (?:and debug|menu))\W*", re.I)
ROWS = {"row", "treeitem", "item", "text", "document"}
EDITORS = {"code.exe", "cursor.exe", "windsurf.exe"}
SENDS = re.compile(r"(?:send|submit|post)(?: (?:message|prompt|reply|now|comment|chat|it|email|text|dm|a message))?(?: (?:ctrl|enter|return|alt)\b.*)?")
SEARCHES = re.compile(r"\b(?:search|find|filter|look up|address|url|password|subject)\b", re.I)
WRITES = re.compile(r"\b(?:message|chat|reply|write|type|ask|prompt|compose|comment|body)\b", re.I)
MAILS = re.compile(r"\b(?:gmail|outlook|proton ?mail|yahoo mail|mail|compose|inbox)\b", re.I)
TERMINALS = {"cmd.exe", "powershell.exe", "pwsh.exe", "windowsterminal.exe", "openconsole.exe", "conhost.exe", "tabby.exe", "wezterm-gui.exe", "mintty.exe"}
TOUCHING = {"trace", "maze", "mash", "react", "recall", "repeat", "order", "send", "switch", "typealong", "type", "fill", "picture", "drag", "chase", "echo"}
LONGEST_READ = 6000
EDITS = re.compile(r"\b(delete|remove|erase|format|replace)\b", re.I)
PAINT = "mspaint.exe"
PAINT_TOOLS = {"Pencil", "Fill with color", "Text", "Eraser", "Color picker", "Magnifier"}
RISKY_KEYS = {"delete", "shift+delete", "ctrl+d", "ctrl+enter", "alt+f4", "win+r", "win+x", "ctrl+w", "ctrl+s"}
KINDS = {50000: "button", 50002: "checkbox", 50003: "combobox", 50004: "edit", 50005: "link", 50006: "image", 50007: "item", 50011: "menuitem", 50013: "radio", 50015: "slider", 50016: "spinner", 50019: "tab", 50020: "text", 50024: "treeitem", 50029: "row", 50030: "document", 50031: "button"}
KEYS = {"enter": 13, "tab": 9, "esc": 27, "escape": 27, "space": 32, "backspace": 8, "delete": 46, "insert": 45, "home": 36, "end": 35, "pageup": 33, "pagedown": 34, "left": 37, "up": 38, "right": 39, "down": 40, "ctrl": 17, "control": 17, "shift": 16, "alt": 18, "win": 91, "printscreen": 44, "plus": 187, "minus": 189, "comma": 188, "period": 190, "slash": 191, "volumemute": 173, "volumedown": 174, "volumeup": 175, "nexttrack": 176, "prevtrack": 177, "playpause": 179, **{f"f{i}": 111 + i for i in range(1, 13)}}
EXTENDED = {33, 34, 35, 36, 37, 38, 39, 40, 45, 46, 91, 173, 174, 175, 176, 177, 179}
LISTED, CHANGES, FOUND, SPARSE = 90, 50, 30, 6
CAPTIONS = {"Minimize", "Maximize", "Restore", "Close", "System"}
FLAT = {"text", "image"}
WATCHED = [code for code in range(1, 0xFF) if code not in (3, 7, 10, 11, 0x87, 0xA3, 0xFF)]
AHEAD = {"trace", "maze", "mash", "react", "recall", "repeat", "order", "typealong", "switch", "open", "focus", "move", "click", "fill", "type", "key", "scroll", "drag", "picture", "chase", "echo"}
SAYING = {"text", "word"}
GO_ON = re.compile(r"(?:continue|next(?: (?:level|round|one|question))?|keep going|got it|ok(?:ay)?)\W*", re.I)
QUIET = {"draw", "wait", "at", "when", "remember", "forget"}
SHAPES = {"circle", "box", "arrow", "note"}
SMALL_WORDS = {"the", "and", "for", "that", "this", "with", "then", "from", "into", "open", "click", "type", "please", "can", "you"}
GOING = re.compile(r"\b(delete|remove|trash|archive)\b|ctrl\+[wd]\b|alt\+f4", re.I)
HARMLESS_KEYS = {"esc", "tab", "shift+tab", "home", "end", "pageup", "pagedown", "left", "right", "up", "down", "ctrl+home", "ctrl+end", "ctrl+c", "ctrl+a", "ctrl+f", "ctrl+l", "f5", "ctrl+r", "ctrl+tab", "ctrl+shift+tab", "win", "win+a", "win+shift+s", "ctrl+plus", "ctrl+minus"}
OPPOSITE = {"volumeup": "volumedown", "volumedown": "volumeup", "volumemute": "volumemute", "playpause": "playpause", "nexttrack": "prevtrack", "prevtrack": "nexttrack", "win+d": "win+d", "f11": "f11", "alt+left": "alt+right", "alt+right": "alt+left", "ctrl+z": "ctrl+y", "ctrl+y": "ctrl+z"}
OFFICE = {"winword.exe", "excel.exe", "powerpnt.exe", "onenote.exe", "acrobat.exe", "acrord32.exe", "foxitpdfeditor.exe", "soffice.bin", "resolve.exe", "photoshop.exe", "afterfx.exe", "adobe premiere pro.exe", "capcut.exe", "notepad.exe", "notepad++.exe"}
HOLDS = {"ctrl": (17, 8), "shift": (16, 4), "alt": (18, 0)}
SNAPS = {"win+up", "win+down", "win+left", "win+right"}
BROWSERS = {"chrome.exe", "msedge.exe", "firefox.exe", "helium.exe", "brave.exe", "opera.exe", "vivaldi.exe"}
CHAT_APPS = {"discord.exe", "slack.exe", "whatsapp.exe", "whatsapp.root.exe", "telegram.exe", "signal.exe", "messenger.exe", "ms-teams.exe", "teams.exe"}
CHAT_SITES = {"discord.com": "/channels/@me/", "web.whatsapp.com": "/", "web.telegram.org": "/", "www.messenger.com": "/t/", "www.instagram.com": "/direct/t/"}
REEL = re.compile(r"https://(?:www\.)?instagram\.com/reels?/([\w-]+)/?(?:\?[^ ]*)?")
SEND_BUTTON = re.compile(r"send(?: (?:now|message|dm|text))?(?: \(enter\))?", re.I)
DIRECT = re.compile(r"(?:(?:oh|yeah|okay|ok|hey|zephyr|please|just|now|can you|could you|would you|go ahead and|go)[, ]+)*((?:send|message|text|dm|share) .+)", re.I)
Element = namedtuple("Element", "kind name value state rect item")
BUTTONS = {"left": (0x201, 0x202, 1), "right": (0x204, 0x205, 2), "middle": (0x207, 0x208, 16)}

user32, kernel32 = ctypes.windll.user32, ctypes.windll.kernel32
user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))


class Stopped(Exception):
    pass


def path_of(hwnd):
    pid = win32process.GetWindowThreadProcessId(hwnd)[1]
    handle = kernel32.OpenProcess(0x1000, False, pid)
    if not handle:
        return ""
    size, name = wintypes.DWORD(1024), ctypes.create_unicode_buffer(1024)
    kernel32.QueryFullProcessImageNameW(handle, 0, name, ctypes.byref(size))
    kernel32.CloseHandle(handle)
    return name.value


def exe_of(hwnd):
    return os.path.basename(path_of(hwnd)).lower()


def cloaked(hwnd):
    hidden = ctypes.c_int()
    ctypes.windll.dwmapi.DwmGetWindowAttribute(hwnd, 14, ctypes.byref(hidden), 4)
    return bool(hidden.value)


def visible_windows():
    found = []

    def visit(hwnd, _):
        if win32gui.IsWindowVisible(hwnd) and not cloaked(hwnd) and win32process.GetWindowThreadProcessId(hwnd)[1] != os.getpid():
            found.append(hwnd)

    win32gui.EnumWindows(visit, None)
    return found


def owner_of(hwnd):
    return win32process.GetWindowThreadProcessId(hwnd)[1]


def parent_of(pid):
    handle = kernel32.OpenProcess(0x1000, False, pid)
    if not handle:
        return 0
    facts = (ctypes.c_size_t * 6)()
    failed = ctypes.windll.ntdll.NtQueryInformationProcess(wintypes.HANDLE(handle), 0, facts, ctypes.sizeof(facts), None)
    kernel32.CloseHandle(handle)
    return 0 if failed else facts[5]


def is_page(hwnd):
    return win32gui.GetClassName(hwnd) == "Chrome_WidgetWin_1" and bool(win32gui.GetWindowLong(hwnd, win32con.GWL_EXSTYLE) & win32con.WS_EX_NOACTIVATE) and exe_of(hwnd) == "msedgewebview2.exe"


def size_of(hwnd):
    left, top, right, bottom = win32gui.GetWindowRect(hwnd)
    return (right - left) * (bottom - top)


def page_of(hwnd):
    if not win32gui.IsWindow(hwnd) or win32gui.GetClassName(hwnd).startswith("Chrome_"):
        return 0
    edge, pid = win32gui.GetWindowRect(hwnd), owner_of(hwnd)
    pages = [w for w in visible_windows() if is_page(w) and inside(win32gui.GetWindowRect(w), edge) and parent_of(owner_of(w)) == pid]
    return max(pages, key=size_of, default=0)


def host_of(hwnd):
    if not hwnd or not win32gui.IsWindow(hwnd) or not is_page(hwnd):
        return hwnd
    edge, pid = win32gui.GetWindowRect(hwnd), parent_of(owner_of(hwnd))
    return next((w for w in visible_windows() if owner_of(w) == pid and inside(edge, win32gui.GetWindowRect(w))), hwnd)


def windows():
    return [w for w in visible_windows() if win32gui.GetWindowText(w) and win32gui.GetClassName(w) != "Progman" and not is_page(w)]


def parse_keys(combo):
    codes = []
    for part in combo.lower().replace(" ", "").split("+"):
        if part in KEYS:
            codes.append(KEYS[part])
        elif len(part) == 1 and part.isalnum():
            codes.append(ord(part.upper()))
        else:
            raise ValueError(f"Unknown key: {part}")
    return codes


def normal_combo(combo):
    parts = combo.lower().replace(" ", "").replace("control", "ctrl").replace("escape", "esc").split("+")
    order = ["ctrl", "alt", "shift", "win"]
    return "+".join([m for m in order if m in parts] + [p for p in parts if p not in order])


def names_in(hwnd, only_text=False, client=None):
    if not win32gui.IsWindow(hwnd):
        return None
    client = client or auto.uiautomation._AutomationClient.instance()
    api, core = client.IUIAutomation, client.UIAutomationCore
    request = api.CreateCacheRequest()
    for prop in (30003, 30005, 30019, 30045):
        request.AddProperty(prop)
    try:
        items = api.ElementFromHandle(page_of(hwnd) or hwnd).FindAllBuildCache(core.TreeScope_Descendants, api.CreatePropertyCondition(30003, 50020) if only_text else api.CreateTrueCondition(), request)
        found = []
        for index in range(min(items.Length, 6000)):
            item = items.GetElement(index)
            words = [" ".join((item.CachedName or "").split())]
            if not only_text and not item.CachedIsPassword:
                words.append(" ".join(str(item.GetCachedPropertyValue(30045) or "").split())[:300])
            found += [w for w in dict.fromkeys(words) if w]
        return found
    except Exception:
        return []


def risk_of_click(name, exe="", kind="button", typed=True):
    if kind in ROWS and len((name or "").split()) > 4 or not typed and OPENS_A_BOX.fullmatch(name or ""):
        return False
    if exe in SENDS_ON_ENTER - {"slack.exe", "discord.exe", "outlook.exe", "olk.exe"} or exe.startswith("t3"):
        if kind not in ROWS and AGENTS.search(name or "") and len((name or "").split()) < 5:
            return True
    return bool(RISKY.search(EDITS.sub("", name or "") if exe in UNDOABLE else name or ""))


def risk_of_keys(combo, exe, title):
    combo = normal_combo(combo)
    if exe in UNDOABLE_KEYS and combo in ("delete", "shift+delete"):
        return False
    if combo in RISKY_KEYS:
        return True
    return combo.split("+")[-1] == "enter" and (exe in SENDS_ON_ENTER or exe.startswith("t3") or bool(CHAT_TITLES.search(title)))


def parse_spot(word):
    pair = re.fullmatch(r"\(?(-?\d+),(-?\d+)\)?", word)
    if pair:
        return {"x": int(pair[1]), "y": int(pair[2])}
    if re.fullmatch(r"\[?\d+\]?", word):
        return {"id": int(word.strip("[]"))}
    raise ValueError(f"{word} is not an element number or x,y")


def parse_step(step):
    verb, _, rest = step.strip().partition(" ") if not step[:5].lower() == "type " else ("type", " ", step[5:])
    verb = verb.lower()
    if verb == "type":
        if not rest:
            raise ValueError("Nothing to type")
        return {"do": "type", "text": rest}
    rest = rest.strip()
    if flip := switches.parse(step):
        return flip
    words = re.sub(r"(\d)\s*,\s*(-?\d)", r"\1,\2", rest).split() if verb != "fill" else rest.split(None, 1)
    if verb in ("open", "focus", "key", "typealong") and rest:
        return {"do": verb, "text": rest}
    if verb == "send" and not rest:
        return {"do": "send"}
    if verb == "autoscroll" and not rest:
        return {"do": "autoscroll"}
    if verb == "click" and words:
        extra = {w.lower() for w in words[1:]}
        return {"do": "click", **parse_spot(words[0]), "button": next((b for b in ("right", "middle") if b in extra), "left"), "count": 2 if "double" in extra else 1}
    if verb == "fill" and words:
        return {"do": "fill", **parse_spot(words[0]), "text": words[1] if len(words) > 1 else ""}
    if verb == "drag" and len(words) >= 2:
        extra = {word.lower() for word in words if word.isalpha()}
        if odd := extra - {"slow", "right", "to", *HOLDS}:
            raise ValueError(f"A drag can't be {sorted(odd)[0]}")
        spots = [parse_spot(word) for word in words if not word.isalpha()]
        if len(spots) < 2:
            raise ValueError("A drag needs a start and an end")
        more = {"path": spots[1:-1], "slow": "slow" in extra, "button": "right" if "right" in extra else "", "hold": [name for name in HOLDS if name in extra]}
        return {"do": "drag", **spots[0], **{f"to_{key}": value for key, value in spots[-1].items()}, **{key: value for key, value in more.items() if value}}
    if verb == "scroll" and words:
        hold = [name for name in HOLDS if name in [word.lower() for word in words]]
        words = [word for word in words if word.lower() not in HOLDS]
        amount = {"down": 5, "up": -5}.get(words[0].lower()) if words else 5
        spot = parse_spot(words[-1]) if len(words) > 1 and re.search(r"\d", words[-1]) else {}
        return {"do": "scroll", "amount": float(words[0]) if amount is None else amount, **spot, **({"hold": hold} if hold else {})}
    if verb == "move":
        away = re.fullmatch(r"(?:the |your )?(.+?) (?:in)?to (?:the |my )?(.+)", rest.lower())
        if away and away[1] in commands.ME:
            named = re.fullmatch(rf"({monitors.NAMED})( {monitors.SHOWN})?", away[2])
            where = named[1] if named and (named[2] or named[1] not in ("left", "right")) else monitors.spot_of(away[2])
            if not where:
                raise ValueError("Say where, such as move Zephyr to middle, to left, or to left monitor")
            return {"do": "bar", "to": where}
        found = re.fullmatch(rf"(.+?)(?: from ({monitors.NAMED})(?: monitor)?)? to ({monitors.NAMED})(?: monitor)?", rest, re.I)
        if not found:
            raise ValueError("Say which window and which monitor, such as move Notepad to left")
        return {"do": "move", "text": found[1], "from": found[2], "to": found[3]}
    if verb == "at":
        return {"do": "at", "alert": alerts.written(rest)}
    if verb == "when":
        found = re.fullmatch(r"(?:(?P<still>still)|(?P<target>.+?) (?P<kind>gone|shows)) (?P<action>tell|do) (?P<text>.+)", rest, re.I | re.S)
        if not found:
            raise ValueError("Write it like: when 12 gone tell The download is done")
        return {"do": "when", "kind": (found["still"] or found["kind"]).lower(), "target": (found["target"] or "").strip(" '\""), "action": found["action"].lower(), "text": found["text"][:500]}
    if verb in ("remember", "forget") and rest:
        return {"do": verb, "text": rest}
    if verb == "tool" and rest:
        return kit.parse(rest)
    if verb == "read":
        return {"do": "read"}
    if verb in ("find", "shot"):
        return {"do": verb, "text": rest}
    if verb == "trace" and rest:
        return {"do": "trace", "strokes": [(kind, [parse_spot(spot) for spot in spots], size) for kind, spots, size in puzzles.shapes(rest)]}
    if verb == "maze" and len(words) == 2:
        return {"do": "maze", **parse_spot(words[0]), **{f"to_{key}": value for key, value in parse_spot(words[1]).items()}}
    if verb == "mash" and words:
        by_key = words[0].lower() == "key" and len(words) > 1
        many = words[2:] if by_key else words[1:]
        return {"do": "mash", **({"text": words[1]} if by_key else parse_spot(words[0])), "count": min(int(many[0]), 2000) if many and many[0].isdigit() else 50}
    if verb == "solve":
        kind, _, given = rest.partition(" ")
        if kind.lower() not in puzzles.KINDS or not given.strip():
            raise ValueError(f"It can solve {', '.join(puzzles.KINDS)}")
        return {"do": "solve", "kind": kind.lower(), "text": given if kind.lower() == "count" else given.strip()}
    if verb == "echo":
        return {"do": "echo", **(parse_spot(words[0]) if words else {}), "count": int(words[1]) if len(words) > 1 and words[1].isdigit() else 0}
    if verb == "chase" and words:
        return {"do": "chase", **parse_spot(words[0]), "count": int(words[1]) if len(words) > 1 and words[1].isdigit() else 0}
    if verb in ("repeat", "order"):
        return {"do": verb, "count": int(words[0]) if words and words[0].isdigit() else 30}
    if verb == "recall" and len(words) > 2:
        spots = [parse_spot(word) for word in words[:3]]
        if any("id" not in spot for spot in spots[1:]):
            raise ValueError("Use element numbers for the buttons, such as recall 12 14 15 or recall 400,300 14 15")
        return {"do": "recall", **spots[0], "known": spots[1]["id"], "new": spots[2]["id"], "count": int(words[3]) if len(words) > 3 and words[3].isdigit() else 500}
    if verb == "react" and len(words) > 2:
        cue, how = words[1].lower(), words[2].lower()
        cue, more = reflex.ALSO.get(cue, cue), words[4:] if how == "key" else words[3:]
        if cue not in reflex.CUES or how not in ("click", "key") or how == "key" and len(words) < 4:
            raise ValueError(f"Write it like: react 12 green click 5, or react any change key space. It can watch for {', '.join(reflex.CUES)}")
        return {"do": "react", **({} if words[0].lower() == "any" else parse_spot(words[0])), "cue": cue, "text": words[3] if how == "key" else "", "count": int(more[0]) if more and more[0].isdigit() else 1}
    if verb == "picture" and rest.startswith("<"):
        return {"do": "picture", "text": rest}
    if verb == "wait":
        return {"do": "wait", "amount": float(words[0]) if words else 1}
    if verb in SHAPES and words:
        return {"do": "draw", "kind": verb, **parse_spot(words[0]), "text": " ".join(words[1:])}
    raise ValueError(f"Unknown step: {step[:60]}")


def useful_words(text):
    return {w for w in re.findall(r"[a-z0-9]+", text.lower()) if len(w) > 2 or w.isdigit()} - SMALL_WORDS


def flat(text):
    return " ".join(str(text or "").split())


def chat_url(items):
    pages = [e.value for e in items if e.kind == "document" and "://" in e.value]
    return pages[0] if len(pages) == 1 else ""


def chat_identity(exe, items):
    url, host = shield.split_address(chat_url(items))
    app = exe.split(".")[0].removeprefix("ms-")
    if exe in BROWSERS:
        app = host.split(".")[-2] if host in CHAT_SITES else ""
    if not url or url.scheme != "https" or host not in CHAT_SITES or host.split(".")[-2] != app:
        return app, ""
    path = re.fullmatch(r"/(?:channels/@me|direct/t|t)/([\w.-]{1,80})/?", url.path)
    return app, path[1] if path and host in ("discord.com", "www.instagram.com", "www.messenger.com") else ""


def live_message(box):
    value = flat(box.item.GetCurrentPropertyValue(30045))
    if not value and box.name.lower().startswith("message @"):
        pattern = box.item.GetCurrentPattern(10014)
        if pattern:
            core = auto.uiautomation._AutomationClient.instance().UIAutomationCore
            value = flat(pattern.QueryInterface(core.IUIAutomationTextPattern).DocumentRange.GetText(501))
    return value


def chat_recipient(exe, title, items, box):
    host = ""
    if exe in BROWSERS:
        url, host = shield.split_address(chat_url(items))
        if host not in CHAT_SITES or url.scheme != "https" or not url.path.startswith(CHAT_SITES[host]):
            return ""
    elif exe not in CHAT_APPS:
        return ""
    if not box or SEARCHES.search(box.name) or re.search(r"\b(?:channel|group|thread|comment|reply)\b|#", box.name, re.I):
        return ""
    label = re.fullmatch(r"(?:message|chat with|send (?:a )?message to) @?(.+)", box.name, re.I)
    if (exe == "discord.exe" or host == "discord.com") and not box.name.lower().startswith("message @"):
        return ""
    heading = re.fullmatch(r"@?(.+?) (?:-|–|\|) (?:Discord|Slack|WhatsApp|Telegram|Signal|Messenger|Microsoft Teams|Instagram)(?: - .+)?", title, re.I)
    if label and heading and label[1].casefold() != heading[1].casefold():
        return ""
    if label:
        return label[1]
    return heading[1] if heading and WRITES.search(box.name) else ""


def matches_message(request, recipient, body, original):
    if not re.fullmatch(r"[\w.'-]+(?: [\w.'-]+){0,3}", recipient) or re.search(r"\b(?:and|or|everyone|all|group|here|him|her|them|this|that)\b", recipient, re.I):
        return False
    who = "@?" + re.escape(recipient)
    if re.fullmatch(rf"send (?:(?:this|that|the) message|it) to {who}", request, re.I):
        return body == original
    if re.fullmatch(r"(?:this|that|the) (?:message|reel|file|photo|link)|it", body, re.I):
        return False
    literal = re.escape(body.rstrip("."))
    if not literal:
        return False
    return bool(re.fullmatch(
        rf'(?:(?:(?:message|text|dm) {who}|send {who}(?: (?:a|this|the) message)?|send (?:a |this |the )?message to {who})(?:[:,] | (?:saying |that says )?)["“]?{literal}["”]?|send ["“]?{literal}["”]? to {who})',
        request, re.I))


def gap(one, other):
    return max(one[0] - other[2], other[0] - one[2], one[1] - other[3], other[1] - one[3], 0)


def inside(inner, outer):
    x, y = (inner[0] + inner[2]) // 2, (inner[1] + inner[3]) // 2
    return outer[0] <= x <= outer[2] and outer[1] <= y <= outer[3]


def in_order(found):
    best = []
    for shape, value in ((r"\d{1,3}", int), (r"[A-Z]", ord)):
        marks = [e for e in found if re.fullmatch(shape, e.name)]
        for one in marks:
            alike, run = {}, []
            for e in marks:
                if abs((e.rect[3] - e.rect[1]) - (one.rect[3] - one.rect[1])) <= 4:
                    alike.setdefault(value(e.name), e)
            at = value(one.name)
            while at in alike:
                run.append(alike[at])
                at += 1
            best = max(best, run, key=len)
    return best if len(best) > 2 else []


def without_echoes(found):
    solid = [e for e in found.values() if e.kind not in FLAT and e.kind != "document" and e.name]
    kept = {}
    for key, element in found.items():
        if element.kind in FLAT and any(element.name in e.name and inside(element.rect, e.rect) for e in solid):
            continue
        kept[key] = element
    return kept


def label(number, element, longest=60):
    long = longest * 2 if element.kind == "text" else longest
    line = f"{number} {element.name[:long]}".rstrip() + element.state
    if element.value and element.value != element.name:
        line += f" = {element.value[:80 if '://' in element.value[:12] else 300 if element.kind in ('edit', 'document') else longest]}"
    return line


def listing(pairs, longest=60, group=False):
    alike = {}
    for number, element in pairs if group else ():
        alike.setdefault((element.kind, element.name, element.state, element.value), []).append(number)
    lines, last = [], ""
    for number, element in pairs:
        same = alike.get((element.kind, element.name, element.state, element.value), ())
        if len(same) > 3 and number != same[0]:
            continue
        shown = label(number if len(same) <= 3 else ranges(same).replace(" ", ""), element, longest)
        if element.kind == last:
            lines[-1] += " | " + shown
        else:
            lines.append(f"{element.kind} {shown}")
        last = element.kind
    return lines


def beside(pairs, spots):
    kept = set()
    for spot in spots:
        top, bottom = pairs[spot][1].rect[1], pairs[spot][1].rect[3]
        kept |= {i for i in range(max(0, spot - 3), min(len(pairs), spot + 4)) if i == spot or top <= sum(pairs[i][1].rect[1::2]) / 2 <= bottom}
    return [pairs[i] for i in sorted(kept)]


def differs(before, after):
    if not before or not after:
        return False
    return before.size != after.size or sum(max(low, high) > 24 for low, high in ImageChops.difference(before, after).getextrema()) > 0


def ranges(numbers):
    runs = []
    for number in sorted(numbers):
        if runs and number == runs[-1][1] + 1:
            runs[-1][1] = number
        else:
            runs.append([number, number])
    return ",".join(str(a) if a == b else f"{a}-{b}" for a, b in runs)


def along(start, end, part, bend=0.0):
    part = max(0.0, min(1.0, part))
    eased = part ** 3 * (10 - 15 * part + 6 * part * part)
    across, down = end[0] - start[0], end[1] - start[1]
    lift = 4 * eased * (1 - eased) * bend
    return start[0] + across * eased + down * lift, start[1] + down * eased - across * lift


def curve(points, part):
    if len(points) == 2:
        return along(points[0], points[1], part)
    lengths = [math.dist(one, other) or 1 for one, other in zip(points, points[1:])]
    part = max(0.0, min(1.0, part))
    left, place = part * part * (3 - 2 * part) * sum(lengths), 0
    while place < len(lengths) - 1 and left > lengths[place]:
        left, place = left - lengths[place], place + 1
    share = min(1.0, left / lengths[place])
    before, start, end, after = points[max(0, place - 1)], points[place], points[place + 1], points[min(len(points) - 1, place + 2)]
    return tuple(0.5 * (2 * b + (c - a) * share + (2 * a - 5 * b + 4 * c - d) * share ** 2 + (3 * b - a - 3 * c + d) * share ** 3) for a, b, c, d in zip(before, start, end, after))


def nearest_mark(image, reach=14, largest=44):
    pixels = np.asarray(image.convert("RGB"), np.int16)
    middle, high = pixels.shape[1] // 2, pixels.shape[0] // 2
    plain = np.median(pixels.reshape(-1, 3), axis=0)
    marked = np.abs(pixels - plain).max(axis=2) > 40
    if marked[max(0, high - 3):high + 4, max(0, middle - 3):middle + 4].any() or not marked.any():
        return None
    marked = np.asarray(Image.fromarray(marked).filter(ImageFilter.MaxFilter(5)))
    down, across = np.nonzero(marked)
    far = np.hypot(down - high, across - middle)
    if far.min() > reach:
        return None
    waiting, blob = [(int(down[far.argmin()]), int(across[far.argmin()]))], set()
    while waiting:
        spot = waiting.pop()
        if spot in blob or not (0 <= spot[0] < marked.shape[0] and 0 <= spot[1] < marked.shape[1]) or not marked[spot]:
            continue
        blob.add(spot)
        waiting += [(spot[0] + 1, spot[1]), (spot[0] - 1, spot[1]), (spot[0], spot[1] + 1), (spot[0], spot[1] - 1)]
    top, left = (min(spot[side] for spot in blob) for side in (0, 1))
    bottom, right = (max(spot[side] for spot in blob) for side in (0, 1))
    if max(bottom - top, right - left) > largest or not top or not left or bottom == marked.shape[0] - 1 or right == marked.shape[1] - 1:
        return None
    return (left + right) // 2 - middle, (top + bottom) // 2 - high


class PC:
    def __init__(self, show, confirm):
        self.show, self.confirm = show, confirm
        self.stop = threading.Event()
        self.elements, self.hwnd, self.view, self.own_esc = {}, 0, None, 0.0
        self.apps, self.tempo, self.shot, self.pointer = {}, 1.0, SHOT, None
        self.wanted, self.shapes, self.moved, self.sure = set(), [], False, False
        self.began_at, self.used_at, self.sent_at, self.held, self.stepped_from, self.step_at, self.whole = 0.0, 0.0, 0.0, False, 0, 0.0, False
        self.tool, self.early, self.typed, self.agreed, self.only_watching, self.wrote, self.boxed_at = "", None, {}, set(), False, (0, "", 0.0), -1e9
        self.alerts, self.memory, self.mem, self.watch, self.unwatch = None, None, None, lambda found: None, lambda found: None
        self.journal, self.note, self.opened = [], history.Note(""), {}
        self.turned, self.pressed, self.remarks, self.past = {}, set(), [], set()
        self.faces = reflex.Faces()
        self.shield, self.sites, self.kit = shield.Shield(), {}, kit.Kit(self)
        self.direct_sends, self.request, self.reel, self.original = False, "", "", ""
        self.speech_start, self.last_scene, self.previous_scene = None, None, ""
        self.destination = ""
        self.routine, self.explaining = "", False
        self.plan, self.last_contact, self.contact_hint = None, None, ""
        self.follow_contact = None
        self.log = lambda *_: None
        self.forget()

    def forget(self):
        self.numbers, self.known = {}, ({}, 0, None)
        self.seen, self.extra, self.listed, self.pictured = {}, {}, 0, None

    def refuse(self, why):
        if not why or self.sure:
            return
        self.shield.blocks += 1
        self.note.what, self.note.kind = f"Blocked: {self.note.what}", "safe"
        self.show("blocked", why)
        if self.shield.blocks >= shield.MOST_BLOCKS:
            self.stop.set()
        raise shield.Blocked(f"Blocked for the user's safety: {why}. Don't try it another way. Do the rest of what they asked, or say what was blocked.")

    def place(self, hwnd, fresh=False):
        try:
            title, exe = win32gui.GetWindowText(hwnd), exe_of(hwnd)
        except Exception:
            return shield.Place()
        if fresh and exe in BROWSERS and self.alive(hwnd) and self.sites.get(hwnd, ("",))[0] != title:
            self.note_site(hwnd, title, self.scan().values())
        known, site = self.sites.get(hwnd, ("", ""))
        return shield.Place(site if known == title else "", title, exe)

    def note_site(self, hwnd, title, found):
        address = next((e.value for e in found if e.kind == "document" and "://" in e.value[:12]), "")
        self.sites[hwnd] = title, shield.split_address(address)[1] if address else ""

    def saw(self, found):
        try:
            self.note_site(self.hwnd, win32gui.GetWindowText(self.hwnd), found)
        except Exception:
            pass
        self.shield.saw(self.place(self.hwnd), "\n".join(dict.fromkeys(words for e in found for words in (e.name, e.value) if words)))

    def outside(self, hwnd):
        exe = exe_of(hwnd)
        return exe in BROWSERS or exe in SENDS_ON_ENTER - TERMINALS or exe.startswith("t3") or bool(CHAT_TITLES.search(win32gui.GetWindowText(hwnd)))

    def sort_of(self, hwnd):
        if exe_of(hwnd) in TERMINALS:
            return "terminal"
        return "files" if win32gui.GetClassName(hwnd) == "#32770" else ""

    def field_name(self, hwnd):
        try:
            return auto.GetFocusedControl().Name or "" if self.front() == hwnd else ""
        except Exception:
            return ""

    def weigh_text(self, text, hwnd, field=None):
        if self.sure:
            return
        field = self.field_name(hwnd) if field is None else field
        if self.destination == "discord" and exe_of(hwnd) == "discord.exe" and field.lower().startswith("message #"):
            self.refuse("That's a Discord server channel. Open the person's direct message instead")
        self.refuse(self.shield.typing(text, self.place(hwnd, True), field, self.outside(hwnd), self.sort_of(hwnd), self.typed.get(hwnd, "")))
        self.shield.wrote.append(text)

    def weigh_paste(self, hwnd):
        pasted = self.clipboard()
        if self.shield.copied and pasted and not self.sure:
            source, _ = self.shield.copied
            self.shield.saw(source, pasted)
        self.weigh_text(pasted, hwnd)

    def clipboard(self):
        for _ in range(5):
            try:
                win32clipboard.OpenClipboard()
            except Exception:
                time.sleep(0.02)
                continue
            try:
                return win32clipboard.GetClipboardData(win32con.CF_UNICODETEXT) if win32clipboard.IsClipboardFormatAvailable(win32con.CF_UNICODETEXT) else ""
            except Exception:
                return ""
            finally:
                win32clipboard.CloseClipboard()
        return ""

    @property
    def known(self):
        return self.told, self.told_window, self.told_others

    @known.setter
    def known(self, value):
        self.told, self.told_window, self.told_others = value

    def front(self):
        return host_of(win32gui.GetForegroundWindow())

    def speech_context(self):
        try:
            hwnd = win32gui.GetForegroundWindow()
            if hwnd and exe_of(hwnd) not in VAULTS and self.foreign(hwnd):
                return time.monotonic(), hwnd, win32gui.GetWindowText(hwnd)[:80], win32gui.GetCursorPos()
        except win32gui.error:
            return None

    def observe(self):
        start = self.speech_context()
        if self.kit.careful or not start or history.SECRET.search(start[2]):
            return ""
        _, hwnd, title, _ = start
        parts = [title]
        client = auto.uiautomation._AutomationClient.instance()
        api, core = client.IUIAutomation, client.UIAutomationCore
        condition = api.CreateOrCondition(api.CreatePropertyCondition(30008, True), api.CreatePropertyCondition(30079, True))
        props = api.CreateCacheRequest()
        for key in (30003, 30005, 30008, 30019, 30022):
            props.AddProperty(key)
        items = api.ElementFromHandle(hwnd).FindAllBuildCache(core.TreeScope_Descendants, condition, props)
        for n in range(min(12, items.Length)):
            item = items.GetElement(n)
            if item.CachedIsPassword:
                return ""
            kind = KINDS.get(item.CachedControlType)
            name = flat(item.CachedName)[:55]
            if item.CachedIsOffscreen or not kind or not name or history.SECRET.search(name) or shield.CONTACT.search(name):
                continue
            parts.append(f"{'focus' if item.CachedHasKeyboardFocus else 'selected'} {kind}: {name}")
        if self.front() != hwnd or self.kit.careful:
            return ""
        return " | ".join(parts[:4])[:190]

    def quick_target(self, hwnd, target):
        client = auto.uiautomation._AutomationClient.instance()
        api, core = client.IUIAutomation, client.UIAutomationCore
        props = api.CreateCacheRequest()
        props.AddProperty(30005)
        visible = api.CreateAndCondition(api.CreatePropertyCondition(30003, 50000), api.CreatePropertyCondition(30022, False))
        buttons = api.ElementFromHandle(hwnd).FindAllBuildCache(core.TreeScope_Descendants, visible, props)
        labels = commands.QUICK_BUTTONS[target]
        match = None
        for n in range(buttons.Length):
            button = buttons.GetElement(n)
            name = flat(button.CachedName).casefold()
            if name in labels:
                if match is not None:
                    return None
                match = button
        return match

    def quick_click(self, target, start, claim):
        if not start or self.kit.careful or self.front() != start[1] or time.monotonic() - start[0] > 5:
            return False
        _, hwnd, title, _ = start
        try:
            if not self.foreign(hwnd) or exe_of(hwnd) in VAULTS | TERMINALS or history.SECRET.search(title) or re.search(r"\b(?:checkout|payment|purchase|billing|order|subscription|transfer|booking|password|security|delete|uninstall|installing|copying|moving|uploading|downloading)\b", title, re.I):
                return False
            item = self.quick_target(hwnd, target)
            if item is None or not item.CurrentIsEnabled or item.CurrentIsOffscreen:
                return False
            rect = item.CurrentBoundingRectangle
            if rect.right <= rect.left or rect.bottom <= rect.top:
                return False
            point = ((rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2)
            if host_of(win32gui.GetAncestor(win32gui.WindowFromPoint(point), 2)) != hwnd:
                return False
            began = time.monotonic()
            duration = self.travel(point, urgent=True)
            pattern = item.GetCurrentPattern(10000)
            if not pattern:
                return False
            invoke = pattern.QueryInterface(auto.uiautomation._AutomationClient.instance().UIAutomationCore.IUIAutomationInvokePattern)
            time.sleep(max(0, began + duration - time.monotonic()))
            if item.CurrentIsOffscreen or not item.CurrentIsEnabled or host_of(win32gui.GetAncestor(win32gui.WindowFromPoint(point), 2)) != hwnd:
                return False
            if self.front() != hwnd or win32gui.GetWindowText(hwnd)[:80] != title or flat(item.CurrentName).casefold() not in commands.QUICK_BUTTONS[target]:
                return False
        except (comtypes.COMError, OSError, win32gui.error, ValueError):
            return False
        if self.kit.careful or time.monotonic() - start[0] > 5 or not claim():
            return False
        self.show("press", point)
        invoke.Invoke()
        return True

    def predict(self, text):
        found = commands.match(text, self.apps)
        if not found:
            found = commands.chain(commands.clauses(text), self.apps)
        if not found or found[0] != "steps" or not found[1]:
            return None
        step = found[1][0]
        if not all(s.startswith(("open ", "focus ", "move ", "scroll ")) for s in found[1]):
            return None
        plan = SimpleNamespace(words=text.casefold().strip(" ."), found=found, at=time.monotonic(), tab=0, app="")
        if step.startswith("open https://"):
            url = step.split()[1]
            match = self.site_title(url)
            if match:
                for hwnd in windows():
                    if exe_of(hwnd) in BROWSERS and any(match.search(tab.CurrentName or "") for tab in self.browser_tabs(hwnd, match)):
                        plan.tab = hwnd
                        break
        elif step.startswith("open ") and step[5:] in self.apps:
            plan.app = step[5:]
        return plan

    def in_front(self):
        hwnd = self.front()
        if not hwnd or (win32api.GetTickCount() - win32api.GetLastInputInfo()) & 0xFFFFFFFF > 60000 or exe_of(hwnd) in VAULTS:
            return None
        stem = exe_of(hwnd).removesuffix(".exe")
        return (self.app_of(hwnd) or stem, monitors.monitor_of(hwnd).side) if stem else None

    def app_of(self, hwnd):
        stem = commands.short_name(exe_of(hwnd).removesuffix(".exe"))
        if not stem:
            return ""
        flat = lambda name: re.sub(r"[^a-z0-9]", "", name.lower())
        known = [commands.short_name(name) for name in self.apps if flat(commands.short_name(name)) == flat(stem)] or [commands.short_name(name) for name in self.apps if len(flat(stem)) > 3 and flat(commands.short_name(name)).endswith(flat(stem))]
        return min(known, key=len) if known else KNOWN_AS.get(stem, "")

    def called(self, hwnd):
        title = win32gui.GetWindowText(hwnd)
        app = "" if exe_of(hwnd) in BROWSERS else self.app_of(hwnd)
        return (title if app.lower() in title.lower() else f"{app}: {title}")[:40]

    def here(self):
        now = self.front()
        if not self.in_use() and self.foreign(now):
            self.hwnd = now
        elif not self.alive(self.hwnd):
            self.follow()
        return self.hwnd

    def foreign(self, hwnd):
        return bool(hwnd) and win32process.GetWindowThreadProcessId(hwnd)[1] != os.getpid()

    def alive(self, hwnd):
        return bool(hwnd) and win32gui.IsWindow(hwnd) and win32gui.IsWindowVisible(hwnd) and not cloaked(hwnd)

    def notice_user(self):
        now = time.monotonic()
        if now - self.sent_at < 0.08:
            return
        self.held = any(user32.GetAsyncKeyState(code) & 0x8000 for code in WATCHED)
        if self.held:
            self.used_at = now

    def in_use(self):
        return self.used_at > self.began_at

    def wait_for_gap(self):
        start = time.monotonic()
        while self.held or time.monotonic() - self.used_at < (0.3 if time.monotonic() - start < 1.2 else 0.04):
            if time.monotonic() - start > 0.6:
                self.show("act", "Waiting for a gap in your typing")
            self.pause(0.02)

    def reach(self, hwnd):
        self.raise_window(hwnd)
        end = time.monotonic() + 0.4
        while self.front() != hwnd and time.monotonic() < end:
            time.sleep(0.005)
        return self.front() == hwnd

    @contextmanager
    def borrow(self):
        self.wait_for_gap()
        target, users = self.guard(), self.front()
        with KeysHeld():
            try:
                self.sent_at = time.monotonic()
                if users != target and not self.reach(target):
                    raise RuntimeError("Windows would not let me type in that window")
                yield
                self.sent_at = time.monotonic()
            finally:
                if users != target and self.alive(users) and self.front() in (target, 0):
                    self.reach(users)
                self.sent_at = time.monotonic()

    def hand_back(self, users):
        now = self.front()
        if users == self.hwnd or now == users or not self.in_use() or self.used_at > self.step_at or not self.alive(users) or not self.foreign(now):
            return
        self.hwnd = now
        self.sent_at = time.monotonic()
        self.reach(users)

    def begin(self, again=False, gently=False):
        self.routine, self.explaining = "", False
        self.plan, self.contact_hint = None, ""
        self.follow_contact = None
        self.request, self.reel, self.original = "", "", ""
        self.destination, self.speech_start = "", None
        self.previous_scene = self.last_scene[1] if self.last_scene and time.monotonic() - self.last_scene[0] < 90 else ""
        self.last_scene = None
        self.began_at = self.step_at = time.monotonic()
        self.held, self.agreed, self.journal, self.pictured = False, set(), [], None
        self.turned, self.remarks = {}, []
        if again and self.alive(self.hwnd):
            return
        self.typed, self.past = {}, set()
        self.hwnd = now = self.front()
        if now and win32process.GetWindowThreadProcessId(now)[1] != os.getpid():
            return
        target = next((w for w in windows() if not win32gui.IsIconic(w) and win32gui.GetClassName(w) != "Shell_TrayWnd"), None) or win32gui.FindWindow("Progman", None)
        if not gently:
            self.raise_window(target)
            self.pause(0.1)
        self.hwnd = target

    def load_apps(self):
        out = subprocess.run(["powershell", "-NoProfile", "-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | % { $_.Name + \"`t\" + $_.AppID }"], capture_output=True, text=True, encoding="utf-8", creationflags=subprocess.CREATE_NO_WINDOW).stdout
        self.apps = dict(line.split("\t", 1) for line in out.splitlines() if "\t" in line)

    def check(self):
        if self.stop.is_set():
            raise Stopped("The user pressed stop.")

    def pause(self, seconds):
        if self.stop.wait(seconds):
            self.check()

    def travel(self, spot, straight=False, urgent=False):
        gap = math.dist(self.pointer, spot) if self.pointer else 900
        seconds = self.tempo * (0.2 + 0.25 * min(1, gap / 1600)) if gap > 2 else 0
        if urgent:
            seconds = min(seconds, 0.055)
        self.pointer = spot
        self.show("cursor", (spot, seconds, straight))
        return seconds

    def point_control(self, item, hwnd):
        try:
            rect = item.CurrentBoundingRectangle
            if item.CurrentIsOffscreen or not item.CurrentIsEnabled or rect.right <= rect.left or rect.bottom <= rect.top:
                return None
            point = ((rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2)
            self.pause(self.travel(point))
            now = item.CurrentBoundingRectangle
            if not (now.left <= point[0] < now.right and now.top <= point[1] < now.bottom):
                return None
            if self.front() == hwnd and not item.CurrentIsOffscreen and item.CurrentIsEnabled:
                return point
        except (AttributeError, comtypes.COMError, OSError, ValueError):
            return None

    def tap_control(self, item, hwnd, kind="button", check=None):
        point = self.point_control(item, hwnd)
        if not point or check and not check():
            return False
        self.check()
        self.show("press", point)
        return self.use(item, kind, 1)

    def glide_to(self, hwnd):
        if self.alive(hwnd) and not win32gui.IsIconic(hwnd):
            left, top, right, bottom = win32gui.GetWindowRect(hwnd)
            self.travel(((left + right) // 2, (top + bottom) // 2))

    def go_to_box(self, box):
        try:
            edge = box.BoundingRectangle
            left, top, right, bottom = edge.left, edge.top, edge.right, edge.bottom
        except Exception:
            return
        if right - left < 3 or bottom - top < 3 or self.pointer and inside((*self.pointer, *self.pointer), (left, top, right, bottom)):
            return
        self.pause(self.travel((left + min(80, (right - left) // 2), top + min(60, (bottom - top) // 2))))
        self.show("press", self.pointer)

    def frames(self, length, holding=True):
        longest = 0.4 if holding and self.in_use() else 2.0
        count = max(1, min(length, round(min(longest, length * 0.022) * self.tempo / FRAME)))
        return [length * (n + 1) // count for n in range(count)]

    def prepare_send(self, text):
        recent, self.last_contact = self.last_contact, None
        if not self.direct_sends or self.kit.careful:
            return
        match = DIRECT.fullmatch(flat(text).rstrip("."))
        if not match or re.search(r"\b(?:don['’]?t send|do not send|not yet|schedule|unless|before sending|instead|cancel|draft|preview|everyone|all of|ask first|and then)\b", text, re.I):
            return
        self.request = match[1]
        if self.mem and self.mem.on:
            self.resolve_contact(recent)
        site = re.fullmatch(r"((?:message|text|dm|send) @?[\w.'-]+(?: [\w.'-]+){0,2}) (?:on|via|in) (discord|slack|whatsapp|telegram|signal|messenger)[:,]? (.+)", self.request, re.I)
        if site:
            self.request = f"{site[1]} {site[3]}"
            self.destination = site[2].lower()
        if re.search(r"\b(?:reel|this message|that message|the message|it to)\b", self.request, re.I):
            items = self.scan(self.hwnd).values()
            if exe_of(self.hwnd) in BROWSERS and (reel := REEL.fullmatch(chat_url(items))):
                self.reel = reel[1]
            focused = [e.value for e in items if e.kind == "edit" and "focused" in e.state and WRITES.search(e.name)]
            if len(focused) == 1:
                self.original = focused[0]
        if self.follow_contact and "reel" in self.request.lower() and (not self.reel or self.reel == recent[2]):
            self.request = ""
            self.contact_hint = "The previous Reel is unchanged or unavailable. Clarify which item before sending."

    def resolve_contact(self, recent):
        follow = re.fullmatch(r"(?:send|share) (?:him|her|them) (?:this|that) (?:one|reel)(?: too)?", self.request, re.I)
        message = re.fullmatch(r"(?:text|message|dm) (?:him|her|them)[:,]? (.+)", self.request, re.I)
        if follow or message:
            if recent and time.monotonic() - recent[0] < 120:
                person = recent[1]
                app, name = person["app"], person["name"]
                if self.mem.contact(app, name) is person:
                    self.contact_hint = f"Last direct recipient: {name} on {app}. Verify the current target."
                    self.follow_contact, self.destination = person, app
                    self.request = f"Send this reel to {name}" if follow else f"Message {name}: {message[1]}"
                    return
            self.request = ""
            self.contact_hint = "No recent recipient is established. Clarify who they mean."
            return
        matches = [c for c in self.mem.contacts if re.search(rf"(?<!\w){re.escape(c['name'])}(?!\w)", self.request, re.I)]
        if len(matches) == 1:
            person = matches[0]
            self.contact_hint = f"Previously messaged {person['name']} on {person['app']}. Use only if consistent with their request."
        elif len(matches) > 1:
            self.contact_hint = "Multiple saved contacts match. Resolve the app and person first."

    def direct_send(self, hwnd, spot=None):
        request, self.request = self.request, ""
        if not request or not self.direct_sends or self.kit.careful or self.shield.tricky or self.shield.blocks or self.shield.only_looking:
            return False
        if hwnd != self.hwnd or hwnd != self.front() or time.monotonic() - self.began_at > 90:
            return False
        exe, title = exe_of(hwnd), win32gui.GetWindowText(hwnd)
        if exe not in CHAT_APPS | BROWSERS:
            return False
        items = list(self.scan(hwnd).values())
        if self.destination:
            host = shield.split_address(chat_url(items))[1] if exe in BROWSERS else ""
            if self.destination != exe.split(".")[0] and host not in (f"{self.destination}.com", f"web.{self.destination}.com", f"www.{self.destination}.com", f"web.{self.destination}.org"):
                return False
        if any(re.search(r"\b(?:remove attachment|remove file|remove photo|send money|send payment)\b", e.name, re.I) for e in items if e.kind == "button"):
            return False
        buttons = [e for e in items if e.kind == "button" and SEND_BUTTON.fullmatch(e.name)]
        if spot and (len(buttons) != 1 or not inside((*spot, *spot), buttons[0].rect)):
            return False
        boxes = [e for e in items if e.kind == "edit" and (e.value or e.name.lower().startswith("message @")) and not SEARCHES.search(e.name)]
        box = boxes[0] if len(boxes) == 1 else None
        who = chat_recipient(exe, title, items, box)
        if box and who:
            try:
                body = flat(box.value) or live_message(box)
            except (comtypes.COMError, AttributeError, OSError):
                return False
            box = box._replace(value=body)
            if not body or len(body) > 500 or (not spot and "focused" not in box.state) or (spot and gap(box.rect, buttons[0].rect) >= 200):
                return False
            if self.reel and (link := REEL.fullmatch(body)) and link[1] == self.reel and "?" not in body:
                if not self.matches_reel(request, who):
                    return False
            elif history.SECRET.search(body) or shield.SECRET_ASKED.search(body) or shield.SECRET_VALUE.search(body) or shield.CONTACT.search(body) or re.search(r"\d{4,}|@everyone|@here", body, re.I):
                return False
            elif not matches_message(request, who, body, self.original):
                return False
        elif self.reel and spot and not boxes and exe in BROWSERS:
            reel = REEL.fullmatch(chat_url(items))
            if not reel or reel[1] != self.reel or not any(e.name.lower() in ("send to", "share to", "send to:") for e in items):
                return False
            selected = [e.name for e in items if e.state in (" (selected)", " (on)") and e.kind in ("item", "row", "checkbox", "radio")]
            if len(selected) != 1:
                return False
            who = selected[0].lstrip("@")
            if not self.matches_reel(request, who):
                return False
        else:
            return False

        app, thread = chat_identity(exe, items)
        known = self.mem.contact(app, who) if self.mem else None
        if known and known["thread"] and known["thread"] != thread:
            return False
        if self.follow_contact and (known is not self.follow_contact or not thread or thread != known["thread"]):
            return False

        def unchanged():
            if not self.direct_sends or self.kit.careful or self.front() != hwnd or win32gui.GetWindowText(hwnd) != title:
                return False
            try:
                if thread:
                    document = next(e for e in items if e.kind == "document" and e.value == chat_url(items))
                    if document.item.GetCurrentPropertyValue(30045) != document.value:
                        return False
                if box and (live_message(box) != body or flat(box.item.CurrentName) != box.name):
                    return False
                return bool(spot or box.item.CurrentHasKeyboardFocus)
            except Exception:
                return False

        self.check()
        if not unchanged():
            return False
        if not spot and box and len(buttons) == 1 and gap(box.rect, buttons[0].rect) < 200:
            button = buttons[0]
            point = self.point_control(button.item, hwnd)
            if point:
                if not unchanged() or flat(button.item.CurrentName) != button.name or not inside((*point, *point), button.rect):
                    raise PermissionError("The chat changed. I stopped before sending.")
                self.show("press", point)
                spot = point
        if spot:
            if not self.use(buttons[0].item, "button", 1):
                return False
        else:
            self.press([13], unchanged)
        self.commit(f"Send to {who}")
        self.typed.pop(hwnd, None)
        if box and not self.went(box):
            raise RuntimeError("Couldn't verify the send. Don't send it again.")
        self.pause(0.12)
        if self.mem and self.mem.on and not self.kit.careful:
            try:
                person = self.mem.remember_contact(app, who, thread)
                if person:
                    self.last_contact = time.monotonic(), person, self.reel
            except OSError:
                self.remarks.append("The message was sent, but I couldn't save the contact.")
        self.follow()
        return True

    def matches_reel(self, request, who):
        if not re.fullmatch(r"[\w.]{1,30}", who) or who.lower() in ("everyone", "all", "him", "her", "them"):
            return False
        name = "@?" + re.escape(who)
        return bool(re.fullmatch(rf"(?:send|share) (?:(?:this|that|the) reel (?:to|with) {name}|{name} (?:this|that|the) reel)", request, re.I))

    def approve(self, what, detail=""):
        self.request = ""
        if (what, detail) in self.agreed:
            self.commit(what)
            return
        if (not self.sure or self.kit.careful) and not self.confirm(what, detail):
            self.check()
            raise PermissionError(f"The user said no to: {what}. Do not retry it another way.")
        self.check()
        self.commit(what)
        if detail:
            self.agreed.add((what, detail))

    def commit(self, what):
        if not GOING.search(what):
            self.note.kind, self.note.back, self.note.sent = "final", None, "Ctrl+S" not in what

    def guard(self):
        if not self.alive(self.hwnd):
            self.follow()
        now = self.hwnd
        if not self.alive(now):
            raise RuntimeError("That window is closed. Focus another one first.")
        if exe_of(now) in VAULTS:
            raise PermissionError("Password managers are off limits.")
        if win32gui.IsIconic(now):
            win32gui.ShowWindow(now, win32con.SW_SHOWNOACTIVATE)
            self.pause(0.2)
        return now

    def describe(self, action):
        kind, text = action["do"], " ".join(str(action.get("text") or "").split())[:60]
        if kind == "autoscroll":
            return "Scrolling. Say stop to finish"
        if kind in ("click", "fill"):
            name = self.elements[action["id"]].name[:60] if action.get("id") in self.elements else ""
            return f"{'Clicking' if kind == 'click' else 'Filling in'} {name}".strip()
        if kind == "tool":
            return f"Using {action['name']} on {text.partition('|')[0].strip()}" if text else f"Using {action['name']}"
        if kind == "switch":
            return switches.DOING[action["what"], action["on"]]
        return {"open": f"Opening {text}", "focus": f"Switching to {text}", "move": f"Moving {text} to the {action.get('to')} monitor", "type": f"Typing {text}", "key": f"Pressing {text}", "scroll": "Scrolling", "drag": "Dragging", "picture": "Drawing", "chase": "Hitting targets", "react": "Watching for the signal", "recall": "Remembering what came up", "repeat": "Remembering what shows", "order": "Clicking them in order", "echo": "Watching the pattern", "trace": "Drawing", "maze": "Finding the way", "mash": "Pressing it again and again", "solve": "Working it out", "typealong": "Typing what the page shows", "wait": "Waiting", "draw": "Pointing it out", "at": "Setting a reminder", "when": "Keeping an eye on it", "remember": "Remembering that", "forget": "Forgetting that", "send": "Sending it", "bar": "Moving my box"}[kind]

    def follow(self):
        now, open_still = self.front(), self.alive(self.hwnd)
        if now and now != self.hwnd and now != self.stepped_from and win32process.GetWindowThreadProcessId(now)[1] == self.pid:
            self.hwnd = now
        elif not open_still:
            self.hwnd = next((w for w in windows() if win32process.GetWindowThreadProcessId(w)[1] == self.pid), now)

    @property
    def hwnd(self):
        return self.window

    @hwnd.setter
    def hwnd(self, value):
        self.window, self.pid = value, win32process.GetWindowThreadProcessId(value)[1] if value and win32gui.IsWindow(value) else 0

    def carry_out(self, action):
        self.check()
        if self.explaining:
            raise PermissionError("Answer their question about confirmations without taking action.")
        if self.only_watching and (action["do"] in TOUCHING or action["do"] == "key" and normal_combo(action["text"]).split("+")[-1] not in ("esc", "tab", "home", "end", "pageup", "pagedown")):
            raise PermissionError("They only asked to be told when something happens. Use when, and don't type or start anything")
        self.perform(action)

    def perform(self, action):
        what = self.describe(action)
        self.jot(what, action["do"])
        self.show("act", what)
        self.stepped_from, self.step_at = self.front(), time.monotonic()
        getattr(self, "do_" + action["do"])(action)

    def jot(self, what, do=""):
        self.note = history.Note(what, self.hwnd, do)
        self.journal.append(self.note)
        return self.note

    def press_in(self, hwnd, combo):
        if not self.alive(hwnd):
            return
        self.hwnd = hwnd
        self.press(parse_keys(combo))
        self.pause(0.1)

    def shut(self, hwnd, before):
        if not self.alive(hwnd):
            if any(w not in before and exe_of(w) == self.opened.get(hwnd) for w in windows()):
                raise ValueError("The window that opened was replaced by another one")
            return
        name, end = win32gui.GetWindowText(hwnd), time.monotonic() + 2
        win32gui.PostMessage(hwnd, win32con.WM_CLOSE, 0, 0)
        while self.alive(hwnd):
            self.pause(0.03)
            if time.monotonic() > end:
                raise history.StillOpen(f"{name[:60]} is still open. It may be asking whether to save")

    def settle(self, hwnd, placement, rect):
        if not win32gui.IsWindow(hwnd):
            return
        win32gui.SetWindowPlacement(hwnd, (placement[0], win32con.SW_SHOWNOACTIVATE, *placement[2:]))
        monitors.place(hwnd, rect)
        if placement[1] in (win32con.SW_SHOWMAXIMIZED, win32con.SW_SHOWMINIMIZED):
            win32gui.ShowWindow(hwnd, win32con.SW_MAXIMIZE if placement[1] == win32con.SW_SHOWMAXIMIZED else win32con.SW_SHOWMINNOACTIVE)

    def spots_of(self, chosen):
        return [(w, win32gui.GetWindowPlacement(w), win32gui.GetWindowRect(w)) for w in chosen]

    def put_back(self, spots):
        for spot in spots:
            self.settle(*spot)

    def text_box(self):
        try:
            box = auto.GetFocusedControl()
            if box.ControlType != 50004 and box.ClassName != "Edit":
                return None
            field = box.GetPattern(10002)
            return field if field and not field.IsReadOnly and len(field.Value) < 100000 else None
        except Exception:
            return None

    def refill(self, field, before, after, text):
        same = lambda words: words.replace("\r\n", "\n").replace("\r", "\n")
        now = same(field.Value)
        if now == same(before):
            return
        if now == same(after):
            wanted = before
        elif text and now.count(same(text)) == 1:
            wanted = now.replace(same(text), "")
        else:
            raise ValueError("The text has changed since")
        field.SetValue(wanted)
        self.pause(0.05)
        if same(field.Value) != same(wanted):
            raise ValueError("The text can't be put back")

    def ahead(self, step):
        if not self.early:
            self.early = {"steps": [], "error": None, "open": True, "before": self.glimpse()}
        early = self.early
        if not early["open"]:
            return
        try:
            action = parse_step(step)
        except Exception:
            early["open"] = False
            return
        if action["do"] not in AHEAD:
            early["open"] = False
            return
        try:
            self.carry_out(action)
            early["steps"].append(step)
        except BaseException as error:
            early["error"], early["open"] = error, False

    def run(self, steps):
        early, self.early = self.early or {"steps": [], "error": None}, None
        done, self.shapes, self.moved = len(early["steps"]), [], False
        self.remarks = self.remarks if early["steps"] or early["error"] else []
        before = early["before"] if "before" in early else self.glimpse() if steps else None
        try:
            shot = find = ""
            actions, broken = [], None
            for step in steps:
                try:
                    actions.append(parse_step(step))
                except Exception as error:
                    broken = ValueError(f"\"{step[:60]}\" isn't a valid step. {error}")
                    break
            reading = any(a["do"] == "read" for a in actions)
            shot = next((a["text"].lower() if re.fullmatch(rf"screen|all|{monitors.NAMED}", a["text"], re.I) else "window" for a in actions if a["do"] == "shot"), "")
            shot = next((f"near {a['text']}" for a in actions if a["do"] == "shot" and re.fullmatch(r"\[?\d+\]?|\(?\d+\s*,\s*\d+\)?", a["text"])), shot)
            find = " ".join(a["text"] for a in actions if a["do"] == "find")
            actions = [a for a in actions if a["do"] not in ("shot", "find", "read")]
            self.check()
            if early["error"]:
                raise early["error"]
            if early["steps"] != steps[:done]:
                raise RuntimeError("The steps changed while they were running")
            for action in actions[done:]:
                self.carry_out(action)
                done += 1
            if broken:
                raise broken
        except Stopped:
            raise
        except Exception as error:
            if actions and all(a["do"] == "tool" for a in actions):
                return [{"type": "text", "text": "\n".join([*self.remarks, f"Failed: {error}"])}], False
            return self.look(shot, find, f"Did {done} of {len(steps)} steps, then failed: {error}"), False
        if self.shapes:
            self.show("shapes", self.shapes)
        if actions and all(a["do"] == "tool" for a in actions):
            picture = [{"type": "image", "data": self.kit.picture, "mimeType": "image/jpeg"}] if self.kit.picture else []
            return [{"type": "text", "text": "\n".join(self.remarks)}, *picture], True
        if reading:
            self.pause(0.3 if actions else 0)
            return self.read_page(), True
        if actions and all(a["do"] in QUIET - {"draw", "wait"} for a in actions):
            return [{"type": "text", "text": "Done."}], True
        if not actions or all(a["do"] in QUIET for a in actions):
            return self.look(shot, find), True
        end, last = time.monotonic() + 0.7, actions[-1]["do"]
        self.pause(0.08)
        repainted = False
        while not self.remarks and self.scan_changes() == 0 and time.monotonic() < end:
            repainted = differs(before, self.glimpse())
            if repainted:
                break
            self.pause(0.06)
        result = self.look(shot, find)
        if self.remarks:
            result[0]["text"] = " ".join([*dict.fromkeys(self.remarks)]) + "\n" + result[0]["text"]
        if repainted and not self.moved:
            result[0]["text"] = result[0]["text"].replace("No visible change.", "The list is the same, but the picture changed.")
        return result, self.moved or repainted or bool(self.remarks) or last not in ("click", "fill", "drag")

    def read_page(self):
        hwnd = self.here()
        if self.locked():
            return [{"type": "text", "text": "This is a password manager, so its contents are hidden."}]
        lines = []
        self.place(hwnd, True)
        for words in names_in(hwnd, True) or []:
            if words not in lines[-3:]:
                lines.append(words)
        if not lines:
            lines = [e.value for e in self.scan().values() if e.kind in ("document", "edit") and e.value]
        text = shield.clean("\n".join(lines))
        self.shield.saw(self.place(hwnd), text)
        more = f"\n{len(text) - LONGEST_READ} more characters not shown. Use find to search them." if len(text) > LONGEST_READ else ""
        return [{"type": "text", "text": f"{self.headline()}\nText of the window:\n{text[:LONGEST_READ] or 'None that can be read. Ask for a shot.'}{more}"}]

    def words_on_page(self):
        return names_in(self.here(), True) or []

    def grid(self):
        client = auto.uiautomation._AutomationClient.instance()
        api, core = client.IUIAutomation, client.UIAutomationCore
        request = api.CreateCacheRequest()
        for prop in (30005, 30064, 30065):
            request.AddProperty(prop)
        hwnd, best = self.here(), []
        try:
            tables = api.ElementFromHandle(page_of(hwnd) or hwnd).FindAll(core.TreeScope_Descendants, api.CreatePropertyCondition(30030, True))
            for table in (tables.GetElement(at) for at in range(min(tables.Length, 30))):
                cells = table.FindAllBuildCache(core.TreeScope_Descendants, api.CreatePropertyCondition(30029, True), request)
                found = []
                for at in range(min(cells.Length, 20000)):
                    cell = cells.GetElement(at)
                    found.append((cell.GetCachedPropertyValue(30064), cell.GetCachedPropertyValue(30065), " ".join(shield.clean(cell.CachedName).split())))
                best = max(best, found, key=len)
        except Exception:
            return best
        return best

    def glimpse(self):
        picture = self.portrait(self.here())
        return picture and picture.resize((256, 144), Image.BOX)

    def portrait(self, hwnd):
        try:
            left, top, right, bottom = win32gui.GetWindowRect(hwnd)
            wide, tall = right - left, bottom - top
            if self.locked() or not 0 < wide * tall < 40_000_000:
                return None
            window = win32gui.GetWindowDC(hwnd)
            source = win32ui.CreateDCFromHandle(window)
            canvas, bitmap = source.CreateCompatibleDC(), win32ui.CreateBitmap()
            try:
                bitmap.CreateCompatibleBitmap(source, wide, tall)
                canvas.SelectObject(bitmap)
                user32.PrintWindow(hwnd, canvas.GetSafeHdc(), 2)
                return Image.frombuffer("RGB", (wide, tall), bitmap.GetBitmapBits(True), "raw", "BGRX", 0, 1)
            finally:
                win32gui.DeleteObject(bitmap.GetHandle())
                canvas.DeleteDC()
                source.DeleteDC()
                win32gui.ReleaseDC(hwnd, window)
        except Exception:
            return None

    def quick(self, steps, sure=False):
        self.sure, self.kit.why, action = sure, "", {"do": ""}
        try:
            for step in steps:
                self.check()
                action = parse_step(step)
                if action["do"] == "key" and len(steps) > 1:
                    combo = normal_combo(action["text"])
                    self.show("act", self.describe(action))
                    self.jot(self.describe(action), "key")
                    self.shield_key(combo, self.hwnd)
                    self.weigh_key(combo, self.hwnd)
                    self.press_or_click(combo, self.hwnd, parse_keys(combo))
                else:
                    self.perform(action)
        except (Stopped, PermissionError) as error:
            self.kit.why = str(error) if action["do"] == "tool" and not isinstance(error, (Stopped, kit.Refused)) else ""
            raise Stopped("Stopped.")
        except Exception as error:
            return str(error)
        finally:
            self.sure = False
        return ""

    def scan_changes(self):
        now = self.here()
        if now != self.told_window:
            return 1
        return sum(self.told.get(key) != element[:4] for key, element in self.scan().items())

    def browser_parts(self, hwnd, kind, match):
        client = auto.uiautomation._AutomationClient.instance()
        api, core = client.IUIAutomation, client.UIAutomationCore
        root = api.ElementFromHandle(hwnd)
        props = api.CreateCacheRequest()
        props.AddProperty(30005)
        props.AddProperty(30079)
        tabs = root.FindAllBuildCache(core.TreeScope_Descendants, api.CreatePropertyCondition(30003, kind), props)
        for index in range(tabs.Length):
            item = tabs.GetElement(index)
            if not (kind == 50019 and item.GetCachedPropertyValue(30079)) and not match.search(item.CachedName or ""):
                continue
            parent = api.ControlViewWalker.GetParentElement(item)
            while parent and parent.CurrentControlType not in (50030, 50032):
                parent = api.ControlViewWalker.GetParentElement(parent)
            if parent and parent.CurrentControlType == 50032:
                yield item

    def browser_tabs(self, hwnd, match):
        return self.browser_parts(hwnd, 50019, match)

    def browser_button(self, hwnd, label):
        buttons = [item for item in self.browser_parts(hwnd, 50000, re.compile(label, re.I)) if not item.CurrentIsOffscreen and item.CurrentIsEnabled]
        return len(buttons) == 1 and self.tap_control(buttons[0], hwnd, check=lambda: re.fullmatch(label, buttons[0].CurrentName, re.I))

    def visit(self, hwnd, url):
        self.hwnd = hwnd
        if self.in_use() or not self.activate_window(hwnd):
            raise RuntimeError("Wait for the browser to be available")
        if not self.browser_button(hwnd, r"^New tab(?: \(Ctrl\+T\))?$"):
            raise ValueError("Find the browser's new tab button on screen")
        until = time.monotonic() + 0.8
        while time.monotonic() < until and self.front() == hwnd:
            self.pause(0.035)
            fields = [item for item in self.browser_parts(hwnd, 50004, shield.ADDRESS_BAR) if item.CurrentHasKeyboardFocus and not item.CurrentIsPassword]
            if len(fields) == 1:
                break
        else:
            raise ValueError("Check the new tab and locate its address bar")
        field = fields[0]
        ready = lambda: self.front() == hwnd and not self.in_use() and field.CurrentHasKeyboardFocus and not field.CurrentIsPassword
        if not self.tap_control(field, hwnd, "edit", ready) or not ready():
            raise RuntimeError("The address bar lost focus")
        core = auto.uiautomation._AutomationClient.instance().UIAutomationCore
        value = field.GetCurrentPattern(10002).QueryInterface(core.IUIAutomationValuePattern)
        value.SetValue(url)
        self.check()
        if not ready() or value.CurrentValue != url:
            raise RuntimeError("Check the address bar before navigating")
        self.press([13], lambda: ready() and value.CurrentValue == url)
        self.note.kind = "unsure"
        self.pause(0.15)

    def site_title(self, url):
        parsed, host = shield.split_address(url)
        if not parsed or parsed.path not in ("", "/") or parsed.query or parsed.fragment:
            return None
        host = host.removeprefix("www.")
        site = next((label for label, address in commands.SITES.items() if address == host), "")
        if not site:
            return None
        return re.compile(rf"(?:^| [-|–] ){re.escape(site)}(?: - (?:playing audio|muted))?$", re.I)

    def reuse_tab(self, url, browser):
        match = self.site_title(url)
        if not match or re.search(r"\b(?:new|another|separate|fresh) (?:tab|window)\b", self.shield.asked, re.I):
            return False
        host = shield.split_address(url)[1].removeprefix("www.")
        candidates = windows()
        if self.plan and self.plan.tab in candidates:
            candidates.sort(key=lambda w: w != self.plan.tab)
        for hwnd in candidates:
            exe = exe_of(hwnd)
            if exe not in BROWSERS or browser and browser != exe:
                continue
            try:
                tabs = list(self.browser_tabs(hwnd, match))
                current = next((tab for tab in tabs if tab.GetCurrentPropertyValue(30079)), None)
                for tab in sorted(tabs, key=lambda t: t is not current):
                    if not match.search(tab.CurrentName or ""):
                        continue
                    self.check()
                    if not self.activate_window(hwnd):
                        continue
                    if tab is not current and not self.tap_control(tab, hwnd, "tab", lambda: match.search(tab.CurrentName or "")):
                        continue
                    self.pause(0.08)
                    address = chat_url(self.scan(hwnd).values())
                    page, domain = shield.split_address(address)
                    if page and page.scheme == "https" and domain.removeprefix("www.") == host:
                        if not self.in_use() and self.front() != hwnd:
                            self.reach(hwnd)
                        self.hwnd = self.note.hwnd = hwnd
                        self.note.kind = "safe"
                        if tab is current:
                            self.point_control(tab, hwnd)
                        return True
                    if current and current is not tab:
                        self.tap_control(current, hwnd, "tab")
            except (comtypes.COMError, win32gui.error, OSError):
                continue
        return False

    def activate_window(self, hwnd):
        before = self.front()
        if before == hwnd:
            return True
        if self.in_use() or not self.alive(hwnd):
            return False
        name = self.app_of(hwnd) or exe_of(hwnd).removesuffix(".exe")
        tray = win32gui.FindWindow("Shell_TrayWnd", None)
        if tray and name:
            try:
                root = auto.ControlFromHandle(tray)
                buttons = [c for c, _ in auto.WalkControl(root, maxDepth=5) if c.ControlType == 50000 and
                           re.fullmatch(re.escape(name) + r"(?: \([^)]+\))? - 1 running window", c.Name, re.I)]
                if len(buttons) == 1 and self.tap_control(buttons[0].Element, before, check=lambda: not self.in_use()):
                    for _ in range(12):
                        self.pause(0.02)
                        if self.front() == hwnd:
                            return True
            except (comtypes.COMError, OSError, ValueError):
                pass
        if self.in_use():
            return False
        if win32gui.IsIconic(hwnd):
            win32gui.ShowWindow(hwnd, win32con.SW_SHOWNOACTIVATE)
        left, top, right, bottom = win32gui.GetWindowRect(hwnd)
        point = ((left + right) // 2, top + min(14, (bottom - top) // 2))
        self.pause(self.travel(point))
        self.show("press", point)
        return self.reach(hwnd)

    def search_result(self, hwnd, name):
        client = auto.uiautomation._AutomationClient.instance()
        api, core = client.IUIAutomation, client.UIAutomationCore
        root = api.ElementFromHandle(hwnd)
        items = root.FindAll(core.TreeScope_Descendants, api.CreatePropertyCondition(30003, 50007))
        for i in range(items.Length):
            item = items.GetElement(i)
            if self.app_result(item, name):
                return item

    @staticmethod
    def app_result(item, name):
        identity = re.sub("[\ue000\ue001]", "", item.CurrentAutomationId or "")
        label = flat(item.CurrentName).removeprefix("Apps Group,").strip()
        return identity.casefold() == "pp" + name.casefold() and bool(re.match(re.escape(name) + r", (?:App|System|Desktop app)(?:,|$)", label, re.I))

    def through_search(self, name, before):
        if self.in_use() or not before or len(name) > 80 or not name.isprintable() or exe_of(before) in ("searchapp.exe", "searchhost.exe", "searchui.exe"):
            return False
        tray = win32gui.FindWindow("Shell_TrayWnd", None)
        box = tray and win32gui.FindWindowEx(tray, None, "TrayDummySearchControl", None)
        button = box and win32gui.FindWindowEx(box, None, "Button", None)
        if not button or exe_of(tray) != "explorer.exe":
            return False
        left, top, right, bottom = win32gui.GetWindowRect(button)
        point = ((left + right) // 2, (top + bottom) // 2)
        if win32gui.WindowFromPoint(point) != button:
            return False
        pattern = auto.ControlFromHandle(button).GetPattern(10000)
        if not pattern:
            return False
        self.pause(self.travel(point))
        if self.front() != before or self.in_use() or win32gui.WindowFromPoint(point) != button:
            return False
        self.show("press", point)
        pattern.Invoke(waitTime=0)
        until = time.monotonic() + 0.8
        search = None
        try:
            while time.monotonic() < until:
                self.pause(0.015)
                now = win32gui.GetForegroundWindow()
                if now and exe_of(now) in ("searchapp.exe", "searchhost.exe", "searchui.exe"):
                    search = now
                    field = auto.GetFocusedControl()
                    if field and field.AutomationId == "SearchTextBox" and field.ProcessId == owner_of(search):
                        break
            else:
                return False
            if self.in_use() or not field.HasKeyboardFocus or win32gui.GetForegroundWindow() != search:
                return False
            self.check()
            self.sent_at = time.monotonic()
            send([key_event(0, unit, flag) for unit in memoryview(name.encode("utf-16-le")).cast("H") for flag in (4, 6)])
            deadline = time.monotonic() + 0.85
            while time.monotonic() < deadline and win32gui.GetForegroundWindow() == search and not self.in_use():
                self.pause(0.035)
                result = self.search_result(search, name)
                if result:
                    if not self.tap_control(result, search, check=lambda: not self.in_use() and self.app_result(result, name)):
                        return False
                    search = None
                    return True
            return False
        finally:
            if search and not self.in_use() and win32gui.GetForegroundWindow() == search:
                self.own_esc = time.monotonic()
                send([key_event(27, 0, 0), key_event(27, 0, 2)])

    def do_open(self, action):
        name = action["text"].strip().strip("\"'")
        before = self.front()
        page = re.match(r"((?:https?://|www\.)\S+)(?:\s+in\s+(.+))?$", name, re.I)
        existing = windows()
        if page:
            url = page[1] if "://" in page[1] else "https://" + page[1]
            self.refuse(self.shield.link(url))
            browser = self.program(page[2]) if page[2] else None
            if page[2] and not browser:
                raise ValueError(f"No installed browser called {page[2]}")
            exe = os.path.basename(browser).lower() if browser else self.default_browser()
            if self.reuse_tab(url, exe if browser else ""):
                return
            candidates = [w for w in existing if exe_of(w) == exe]
            if not candidates:
                self.do_open({"text": KNOWN_AS.get(exe, exe.removesuffix(".exe"))})
                candidates = [self.hwnd]
            hwnd = before if before in candidates else candidates[0]
            if exe not in BROWSERS or exe_of(hwnd) != exe:
                raise ValueError("Check the browser window before navigating")
            self.visit(hwnd, url)
            return
        elif re.match(r"ms-settings:[\w-]*$", name, re.I):
            raise ValueError("Open Settings by name, then click through to the requested page")
        else:
            if not self.plan or self.plan.app != name or name not in self.apps:
                name = self.find_app(name)
            self.refuse(self.shield.app(name))
        same = [hwnd for hwnd in existing if self.app_of(hwnd).casefold() == commands.short_name(name).casefold()]
        if same and not re.search(r"\b(?:new|another|separate)\b", self.shield.asked):
            chosen = before if before in same else same[0]
            if self.activate_window(chosen):
                self.hwnd = self.note.hwnd = chosen
                self.note.kind = "safe"
                if before == chosen:
                    self.glide_to(chosen)
                return
        if not self.through_search(name, before):
            raise ValueError("No exact Search result. Inspect the taskbar or Start menu and click the installed app.")
        start = time.monotonic()
        while time.monotonic() < start + 5:
            self.pause(0.05)
            now = self.front()
            if not now or exe_of(now) in ("searchapp.exe", "searchhost.exe", "searchui.exe"):
                continue
            if self.app_of(now).casefold() == commands.short_name(name).casefold() or now not in existing and commands.short_name(name).casefold() in win32gui.GetWindowText(now).casefold():
                found = now
                break
        else:
            raise RuntimeError(f"{name or 'The page'} did not come to the front")
        self.hwnd = found
        self.note.hwnd, self.opened[found] = found, exe_of(found)
        if found not in existing:
            self.note.fresh = True
            self.note.sure(lambda: self.shut(found, existing))
        self.pause(0.08)

    def showing_file(self):
        return exe_of(self.front()) in OFFICE

    def names_other_app(self, request):
        said, title = f" {' '.join(re.findall(r'[a-z0-9]+', request.lower()))} ", win32gui.GetWindowText(self.hwnd).lower()
        return any(len(a) > 3 and f" {a.lower()} " in said and a.lower() not in title for a in self.apps)

    def find_app(self, name):
        wanted = name.lower()
        matches = sorted((a for a in self.apps if wanted in a.lower()), key=lambda a: (a.lower() != wanted, not a.lower().startswith(wanted), len(a)))
        if not matches:
            heard = commands.sounds_like(name, self.apps)
            matches = [a for a in self.apps if commands.short_name(a) == heard]
        if not matches:
            named = [a.lower() for a in self.apps if useful_words(a) and useful_words(a) <= self.wanted]
            close = named[:3] or difflib.get_close_matches(wanted, [a.lower() for a in self.apps], 3, 0.6)
            raise ValueError(f"{name} isn't installed on this PC." + (f" Similar names: {', '.join(close)}." if close else ""))
        return matches[0]

    def program(self, name):
        wanted = name.lower().strip()
        for hwnd in windows():
            path = path_of(hwnd)
            if wanted.split()[0] in os.path.basename(path).lower():
                return path
        for root in (os.environ["APPDATA"], os.environ["PROGRAMDATA"]):
            for link in Path(root, r"Microsoft\Windows\Start Menu\Programs").rglob("*.lnk"):
                if wanted in link.stem.lower():
                    path = Dispatch("WScript.Shell").CreateShortcut(str(link)).TargetPath
                    if path.lower().endswith(".exe") and os.path.exists(path):
                        return path
        return ""

    def default_browser(self):
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice") as key:
            prog = winreg.QueryValueEx(key, "ProgId")[0]
        with winreg.OpenKey(winreg.HKEY_CLASSES_ROOT, prog + r"\shell\open\command") as key:
            command = winreg.QueryValueEx(key, "")[0]
        return os.path.basename(re.match(r'"([^"]+)"|(\S+)', command).group(0).strip('"')).lower()

    def raise_window(self, hwnd):
        if win32gui.IsIconic(hwnd):
            win32gui.ShowWindow(hwnd, win32con.SW_RESTORE)
        win32api.keybd_event(0x87, 0, 0, 0)
        win32api.keybd_event(0x87, 0, 2, 0)
        user32.SetForegroundWindow(hwnd)

    def windows_named(self, name):
        wanted, shown = name.lower().strip(), [w for w in windows() if win32gui.GetClassName(w) not in ("Shell_TrayWnd", "Shell_SecondaryTrayWnd", "WorkerW")]
        flat = re.sub(r"[^a-z0-9]", "", wanted)
        return [w for w in shown if wanted in win32gui.GetWindowText(w).lower()] or [w for w in shown if flat and flat in re.sub(r"[^a-z0-9]", "", exe_of(w).removesuffix(".exe"))] or [w for w in shown if wanted in self.called(w).lower()]

    def do_move(self, action):
        among, name = monitors.monitors(), action["text"].lower()
        here = monitors.monitor_of(self.hwnd, among)
        source = monitors.pick(action["from"], here, among) if action["from"] else None
        if name == "this":
            chosen = [self.guard()]
        elif name == "all":
            chosen = [w for w in windows() if not win32gui.IsIconic(w) and win32gui.GetClassName(w) not in ("Shell_TrayWnd", "Shell_SecondaryTrayWnd", "WorkerW", "Progman")]
        else:
            chosen = self.windows_named(action["text"])
        if source:
            chosen = [w for w in chosen if monitors.monitor_of(w, among) == source]
        if not chosen:
            raise ValueError(f"No open window matches {action['text']}" + (f" on the {action['from']} monitor" if source else ""))
        users, end = self.front(), None
        spots = self.spots_of(chosen if name == "all" else chosen[:1])
        self.note.sure(lambda: self.put_back(spots), loose=True)
        for hwnd in chosen if name == "all" else chosen[:1]:
            start = monitors.monitor_of(hwnd, among)
            end = end or monitors.pick(action["to"], start, among)
            if exe_of(hwnd) in VAULTS:
                raise PermissionError("Password managers are off limits.")
            if win32gui.IsIconic(hwnd):
                win32gui.ShowWindow(hwnd, win32con.SW_SHOWNOACTIVATE)
            if start != end:
                self.carry(hwnd, start, end)
        if name != "all":
            self.hwnd = chosen[0]
            if not self.in_use():
                self.raise_window(chosen[0])
        self.pause(0.1)
        if self.in_use() and self.front() != users and self.alive(users) and self.used_at < self.step_at:
            self.reach(users)

    def carry(self, hwnd, start, end):
        first = win32gui.GetWindowRect(hwnd)
        last = monitors.new_rect(first, start, end)
        grip = lambda rect: ((rect[0] + rect[2]) // 2, rect[1] + 14)
        self.pause(self.travel(grip(first)))
        if win32gui.GetWindowPlacement(hwnd)[1] == win32con.SW_SHOWMAXIMIZED:
            self.pause(self.travel(grip(end.work), True))
            monitors.move_maximized(hwnd, start, end)
            return
        seconds, began, part = max(0.2, self.travel(grip(last), True)), time.monotonic(), 0
        try:
            while part < 1:
                part = min(1, (time.monotonic() - began) / seconds)
                left, top = along(first, last, part)
                monitors.place(hwnd, (round(left), round(top), round(left) + first[2] - first[0], round(top) + first[3] - first[1]))
                self.pause(0.012)
        finally:
            monitors.place(hwnd, last)

    def do_focus(self, action):
        match = next(iter(self.windows_named(action["text"])), None)
        if not match:
            raise ValueError(f"No open window matches {action['text']}")
        if self.in_use() and self.front() != match:
            self.hwnd = match
            self.guard()
            self.glide_to(match)
            return
        if not self.activate_window(match):
            raise RuntimeError("Windows would not bring that window to the front")
        self.hwnd = match

    def point(self, action):
        if not self.view:
            raise ValueError("Ask for a shot before using x,y.")
        x, y = action["x"], action["y"]
        if not (0 <= x < self.shot[0] and 0 <= y < self.shot[1]):
            raise ValueError(f"{x},{y} is outside the {self.shot[0]}x{self.shot[1]} shot")
        left, top, width, height = self.view
        return int(left + (x + 0.5) * width / self.shot[0]), int(top + (y + 0.5) * height / self.shot[1])

    def element(self, action):
        if action["id"] not in self.elements:
            self.elements = {self.number(key): element for key, element in self.scan().items()}
        if action["id"] not in self.elements:
            raise ValueError(f"Element {action['id']} is not on the screen now.")
        return self.elements[action["id"]]

    def target(self, action):
        if action.get("id") is not None:
            element = self.element(action)
            self.guard()
            left, top, right, bottom = element.rect
            return ((left + right) // 2, (top + bottom) // 2), element.item, element.kind, element.name
        spot = self.point(action)
        if self.covered(spot) or page_of(self.hwnd):
            around = [e for e in self.scan().values() if e.kind not in FLAT and inside((*spot, *spot), e.rect)]
            best = min(around, key=lambda e: (e.rect[2] - e.rect[0]) * (e.rect[3] - e.rect[1]), default=None)
            return (spot, best.item, best.kind, best.name) if best else self.read_spot(spot)
        return self.named_at(spot) or self.read_spot(spot)

    def named_at(self, spot):
        api = auto.uiautomation._AutomationClient.instance().IUIAutomation
        try:
            item = api.ElementFromPoint(wintypes.POINT(*spot))
            for _ in range(3):
                kind = KINDS.get(item.CurrentControlType)
                if kind and kind not in FLAT:
                    return spot, item, kind, item.CurrentName or ""
                item = api.ControlViewWalker.GetParentElement(item)
        except Exception:
            pass
        return None

    def settle_on(self, spot):
        if exe_of(self.hwnd) in UNDOABLE | {"resolve.exe", "acad.exe", "blender.exe"} or self.whole:
            return spot
        try:
            left, top = spot[0] - 45, spot[1] - 45
            picture = self.portrait(self.hwnd)
            edge = win32gui.GetWindowRect(self.hwnd)
            if not picture or left < edge[0] or top < edge[1] or left + 91 > edge[2] or top + 91 > edge[3]:
                return spot
            moved = nearest_mark(picture.crop((left - edge[0], top - edge[1], left - edge[0] + 91, top - edge[1] + 91)))
        except Exception:
            return spot
        return (spot[0] + moved[0], spot[1] + moved[1]) if moved else spot

    def read_spot(self, spot):
        near = [e for e in [*self.seen.values(), *self.extra.values()] if e.kind == "word" and e.rect[0] - 12 <= spot[0] <= e.rect[2] + 12 and e.rect[1] - 12 <= spot[1] <= e.rect[3] + 12]
        return (spot, None, near[0].kind, near[0].name) if near else (spot, None, "", "")

    def do_draw(self, action):
        if action.get("id") is not None:
            left, top, right, bottom = self.element(action).rect
        else:
            x, y = self.point(action)
            left, top, right, bottom = x - 24, y - 24, x + 24, y + 24
        middle = (left + right) // 2, (top + bottom) // 2
        kind, shape = action["kind"], {"text": action["text"][:120]}
        if kind == "circle":
            shape |= {"kind": "circle", "a": middle, "b": middle, "size": min(max(right - left, bottom - top) // 2 + 10, 160)}
        elif kind == "box":
            shape |= {"kind": "box", "a": (left - 6, top - 6), "b": (right + 6, bottom + 6)}
        elif kind == "arrow":
            screen = win32api.GetMonitorInfo(win32api.MonitorFromPoint(middle, 2))["Monitor"]
            side = -1 if middle[0] > (screen[0] + screen[2]) // 2 else 1
            rise = -1 if middle[1] > (screen[1] + screen[3]) // 2 else 1
            shape |= {"kind": "arrow", "a": (middle[0] + side * 130, middle[1] + rise * 110), "b": (middle[0] + side * 10, middle[1] + rise * 10)}
        else:
            shape |= {"kind": "text", "a": middle, "b": middle}
        self.shapes.append(shape)

    def covered(self, spot):
        top = host_of(win32gui.GetAncestor(win32gui.WindowFromPoint(spot), 2))
        if self.whole or not self.alive(self.hwnd) or top in (self.hwnd, *self.popups()) or win32gui.GetClassName(top) in ("Shell_TrayWnd", "Shell_SecondaryTrayWnd"):
            return False
        return inside((*spot, *spot), win32gui.GetWindowRect(self.hwnd))

    def beneath(self, spot):
        hwnd = self.hwnd
        while True:
            child = win32gui.ChildWindowFromPointEx(hwnd, win32gui.ScreenToClient(hwnd, spot), 1 | 4)
            if not child or child == hwnd:
                return hwnd
            hwnd = child

    def window_at(self, spot):
        if any(e.kind == "document" and shield.HUMAN.fullmatch(e.name) and inside((*spot, *spot), e.rect) for e in self.elements.values()):
            raise PermissionError("That check makes sure a person is here, so only the user may do it. Ask them to")
        if self.covered(spot):
            self.guard()
            return self.page_at(self.hwnd, spot) or self.beneath(spot), self.hwnd
        hwnd = win32gui.WindowFromPoint(spot)
        top = host_of(win32gui.GetAncestor(hwnd, 2))
        if win32process.GetWindowThreadProcessId(top)[1] == os.getpid():
            raise PermissionError("That is the agent's own window.")
        if exe_of(top) in VAULTS:
            raise PermissionError("Password managers are off limits.")
        return self.page_at(top, spot) or hwnd, top

    def page_at(self, top, spot):
        page = page_of(top)
        return page if page and inside((*spot, *spot), win32gui.GetWindowRect(page)) else 0

    def do_click(self, action):
        spot, item, kind, name = self.target(action)
        if action.get("id") is None and (not item or kind in ("", "document")) and not name:
            spot = self.settle_on(spot)
        hwnd, top = self.window_at(spot)
        self.pause(self.travel(spot))
        plainly = (action.get("button") or "left") == "left" and (action.get("count") or 1) == 1
        flip = switches.named(name) if item and kind in ("button", "checkbox", "menuitem") and plainly else None
        if plainly and (now := self.already_flipped(action, item, name, flip)):
            self.note.kind = "safe"
            self.remarks.append(now)
            return
        typed = self.typed.get(top, "")
        risky = risk_of_click(name, exe_of(top), kind, bool(typed))
        if plainly and kind == "tab" and self.routine in ("tab", "tabs") and exe_of(top) in BROWSERS and not self.kit.careful and not self.shield.tricky:
            risky = False
        self.refuse(self.shield.click(name, kind, risky))
        if re.fullmatch(r"(?:copy|cut)\b.{0,20}", name, re.I):
            self.shield.copied = self.place(top), name
        elif re.fullmatch(r"paste\b.{0,20}", name, re.I):
            self.weigh_paste(top)
        if self.note.inside is False and kind in ROWS | {"edit", "tab", "combobox"} and (action.get("button") or "left") == "left":
            self.note.kind = "safe"
        if risky:
            if plainly and kind == "button" and SEND_BUTTON.fullmatch(name) and self.direct_send(top, spot):
                return
            self.approve(f"Click \"{name[:80]}\" in {win32gui.GetWindowText(top)[:60]}", typed)
            self.typed.pop(top, None)
        self.show("press", spot)
        painting = exe_of(top) == PAINT
        if painting and kind in ("button", "item"):
            self.tool = name
        button, count = action.get("button") or "left", min(action.get("count") or 1, 3)
        users, by_mouse = self.front(), is_page(hwnd) and kind == "edit" or kind == "row" and win32gui.GetClassName(hwnd).startswith("Chrome_")
        if top == self.hwnd and users != top and kind == "edit" and not by_mouse and button == "left" and count == 1:
            with self.borrow():
                item.SetFocus() if item else self.post_click(hwnd, spot, button, count)
                time.sleep(0.05)
        elif painting and kind == "item" or by_mouse or not (button == "left" and item and self.use(item, kind, count)):
            self.post_click(hwnd, spot, button, count)
        elif kind == "checkbox" and count == 1:
            self.note.sure(lambda: self.use(item, kind, 1))
        self.pause(0.12)
        self.hand_back(users)
        self.follow()
        if flip:
            self.confirm_flip(*flip, item)

    def already_flipped(self, action, item, name, flip):
        if flip and flip[0] == "full" and self.is_full() == flip[1]:
            self.turned["full"] = flip[1]
            return switches.NOW[flip] + "."
        if not item:
            return ""
        listed, again = self.elements.get(action.get("id")), action.get("id") in self.pressed
        self.pressed.add(action.get("id"))
        try:
            now = " ".join(shield.clean(item.CurrentName).split())[:300]
            if switches.turned_over(name, now):
                return f"\"{name[:60]}\" already says \"{now[:60]}\", so it wasn't pressed."
            state = {0: " (off)", 1: " (on)"}.get(item.GetCurrentPropertyValue(30086), "")
        except Exception:
            return ""
        if again and listed and listed.state in (" (on)", " (off)") and state and state != listed.state:
            return f"\"{name[:60]}\" is already{state.replace('(', '').replace(')', '')}, so it wasn't pressed again."
        return ""

    def holds(self, read, on, longest):
        until = time.monotonic() + longest
        while True:
            if read() == on:
                self.pause(0.25)
                if read() == on:
                    return True
            if time.monotonic() > until:
                return False
            self.pause(0.08)

    def is_full(self):
        now = self.front()
        same = now and win32process.GetWindowThreadProcessId(now)[1] == self.pid
        return switches.covers(self.hwnd) or bool(same) and switches.covers(now)

    def confirm_flip(self, what, on, item):
        if what == "full":
            if not self.holds(self.is_full, on, 2.5):
                return
        else:
            playing = self.session(on)
            if not playing:
                return
            read = lambda: getattr(self.session(on), "playing", None)
            if not self.holds(read, on, 1.5) and not (switches.steer(playing, on) and self.holds(read, on, 1.5)):
                raise RuntimeError("It was pressed, but " + ("nothing started playing" if on else "it is still playing"))
        self.turned[what] = on
        self.remarks.append(switches.NOW[what, on] + ".")

    def session(self, on, about=""):
        return switches.pick(switches.sessions(), on, exe_of(self.hwnd), win32gui.GetWindowText(self.hwnd), about, BROWSERS)

    def control(self, what):
        found = [e for e in self.scan(self.hwnd).values() if e.kind in ("button", "checkbox", "menuitem") and (says := switches.named(e.name)) and says[0] == what]
        marked = [e for e in found if "(" in e.name]
        return marked[0] if marked else found[0] if len(found) == 1 else None

    def press_control(self, control, on):
        spot, users = ((control.rect[0] + control.rect[2]) // 2, (control.rect[1] + control.rect[3]) // 2), self.front()
        self.pause(self.travel(spot))
        try:
            now = switches.named(control.item.CurrentName)
        except Exception:
            now = switches.named(control.name)
        if now and now[1] != on:
            return
        self.show("press", spot)
        if not self.use(control.item, "button", 1):
            self.post_click(self.window_at(spot)[0], spot, "left", 1)
        self.pause(0.12)
        self.hand_back(users)
        self.follow()

    def turn_playing(self, on, about):
        opening = any(n.what.startswith(("Opened", "Clicked", "Switched")) for n in self.journal[:-1])
        until = time.monotonic() + (4 if on and opening else 0)
        while True:
            chosen, control = self.session(on, about), None
            mine = chosen and switches.fits(chosen, exe_of(self.hwnd), win32gui.GetWindowText(self.hwnd))
            if about != "music" and exe_of(self.hwnd) in BROWSERS and not (mine and mine[1]) or not chosen:
                control = self.control("playing")
            if chosen or control or time.monotonic() > until:
                break
            self.pause(0.2)
        if not control and not chosen:
            raise ValueError("I can't see anything to " + ("play" if on else "pause"))

        def read():
            if not control:
                return getattr(self.session(on, about), "playing", None)
            try:
                says = switches.named(control.item.CurrentName)
            except Exception:
                says = None
            return not says[1] if says else getattr(self.session(on, about), "playing", None)

        ways = [lambda: self.press_control(control, on)] if control else [lambda: switches.steer(chosen, on)]
        if control:
            ways.append(lambda: (now := self.session(on, about)) and switches.steer(now, on))
        else:
            ways.append(lambda: (seen := self.control("playing")) and self.press_control(seen, on))
        return read, ways

    def turn_full(self, on):
        press = lambda *codes: lambda: self.press([*codes])
        button = lambda: (seen := self.control("full")) and self.press_control(seen, on)
        seen = None if self.is_full() == on else self.control("full")
        return self.is_full, [button, button] if seen and on else [press(122)] if on else [button, press(27), press(122)]

    def bare(self):
        return win32gui.GetClassName(win32gui.GetForegroundWindow()) in ("Progman", "WorkerW")

    def do_switch(self, action):
        what, on = action["what"], action["on"]
        if what == "mute":
            read, ways = switches.muted, [lambda: switches.mute(on)]
        elif what == "desktop":
            read, ways = self.bare, [lambda: self.press([91, 68])]
        else:
            self.guard()
            read, ways = self.turn_playing(on, action.get("about", "")) if what == "playing" else self.turn_full(on)
        was = read()
        done = was == on
        for way in ways if not done else []:
            if read() != on:
                way()
            if done := self.holds(read, on, 2.5 if what == "full" else 1.5):
                break
        self.follow()
        if not done:
            raise RuntimeError({"playing": "It won't start playing" if on else "It is still playing", "full": "It didn't go full screen" if on else "It is still full screen"}.get(what, "It didn't change"))
        self.turned[what] = on
        self.remarks.append(switches.NOW[what, on] + ".")
        if was == on:
            self.note.kind = "safe"
        elif what == "desktop":
            self.note.sure(lambda: self.press([91, 68]))
        else:
            self.note.sure(lambda: self.do_switch({**action, "on": not on}))

    def make_good(self, say, request):
        claimed = switches.claim(say, request, win32gui.GetWindowText(self.hwnd) if self.hwnd else "")
        if not claimed:
            return ""
        try:
            self.carry_out({"do": "switch", "what": claimed[0], "on": claimed[1], "about": ""})
        except Stopped:
            raise
        except Exception as error:
            return str(error)
        if self.note.kind == "safe" and self.note in self.journal:
            self.journal.remove(self.note)
        return ""

    def use(self, item, kind, count):
        core = auto.uiautomation._AutomationClient.instance().UIAutomationCore
        wanted = {"item": "SelectionItem", "tab": "SelectionItem", "radio": "SelectionItem", "treeitem": "SelectionItem", "row": "SelectionItem", "checkbox": "Toggle", "combobox": "ExpandCollapse"}.get(kind, "Invoke")
        if count > 1:
            wanted = "Invoke"
        if kind in ("edit", "document") and count == 1:
            if kind == "document":
                return False
            item.SetFocus()
            return True
        number, method = {"Invoke": (10000, "Invoke"), "SelectionItem": (10010, "Select"), "Toggle": (10015, "Toggle"), "ExpandCollapse": (10005, "Expand")}[wanted]
        pattern = item.GetCurrentPattern(number)
        if not pattern:
            return False
        getattr(pattern.QueryInterface(getattr(core, f"IUIAutomation{wanted}Pattern")), method)()
        return True

    def post(self, hwnd, message, wparam, spot):
        x, y = win32gui.ScreenToClient(hwnd, spot)
        win32gui.PostMessage(hwnd, message, wparam, (y & 0xFFFF) << 16 | (x & 0xFFFF))

    def post_click(self, hwnd, spot, button, count):
        self.check()
        down, up, held = BUTTONS[button]
        self.post(hwnd, 0x200, 0, spot)
        for number in range(count):
            self.post(hwnd, down + (2 if number == 1 else 0), held, spot)
            self.post(hwnd, up, 0, spot)

    def do_echo(self, action):
        if action.get("id") is not None or "x" in action:
            self.do_click(action)
        owner = self.guard()
        if self.front() != owner and not self.in_use():
            self.raise_window(owner)
        left, top, right, bottom = win32gui.GetWindowRect(owner)
        screen = monitors.info_of(owner)["Monitor"]
        left, top, right, bottom = max(left, screen[0]), max(top, screen[1]), min(right, screen[2]), min(bottom, screen[3])
        box = {"left": left, "top": top, "width": right - left, "height": bottom - top}
        began, rounds, board, last = time.monotonic(), 0, None, None
        with mss.MSS() as grabber:
            def grab(part=(0, 0, box["width"], box["height"])):
                wide, tall = part[2] - part[0], part[3] - part[1]
                return np.frombuffer(grabber.grab({"left": left + part[0], "top": top + part[1], "width": wide, "height": tall}).bgra, np.uint8).reshape(tall, wide, 4)

            while time.monotonic() - began < 1800 and rounds < (action["count"] or 1000):
                board, order = self.watch_tiles(grab, board, last)
                if not order:
                    break
                self.show("act", f"Repeating {len(order)}")
                for number in order:
                    x, y, size = board.tiles[number]
                    spot = left + x + size // 2, top + y + size // 2
                    hwnd, top_one = self.window_at(spot)
                    if top_one != owner:
                        raise RuntimeError("Another window is in front of the game")
                    self.show("cursor", (spot, 0.05, True))
                    self.pointer = spot
                    self.post_click(hwnd, spot, "left", 1)
                    self.pause(0.14)
                rounds, last = rounds + 1, order[-1]
                self.show("act", "Watching the pattern")
        if not rounds:
            raise RuntimeError("No tiles lit up")

    def watch_tiles(self, grab, board, last):
        order, on, dark, other = [], set(), 0, 0
        began = changed = looked = there = time.monotonic()
        if board and last is not None:
            on = set(board.lit(grab(board.area())))
        while (now := time.monotonic()) - began < 180:
            self.check()
            if not board or now - looked > 0.15:
                found, looked = reflex.Board(grab()), now
                there = now if found.tiles else there
                if not order and (board and now - there > 2 or now - began > 6):
                    break
                if not found.tiles and not order:
                    self.pause(0.02)
                    continue
                before, other = other, len(found.tiles)
                if board and other == len(board.tiles):
                    board.tiles = found.tiles
                elif other and (not order or other == before):
                    board, on, order = found, set(), []
            was, on = on, board.lit(grab(board.area()))
            if last is not None and last not in on and now - began > 0.3:
                last = None
            order += sorted(on - was - {last})
            if on - {last}:
                changed, dark = now, 0
            else:
                dark += 1
            if order and dark > 8 and now - changed > 0.7:
                board.follow(grab())
                break
            time.sleep(0.002)
        return board, order

    def do_chase(self, action):
        first, _, _, name = self.target(action)
        if self.covered(first):
            self.raise_window(self.hwnd)
            self.pause(0.2)
        owner = self.window_at(first)[1]
        self.refuse(self.shield.click(name, "button", risk_of_click(name, exe_of(owner))))
        if risk_of_click(name, exe_of(owner)):
            self.approve(f"Click \"{name[:80]}\" again and again in {win32gui.GetWindowText(owner)[:60]}")
        left, top, right, bottom = win32gui.GetWindowRect(owner)
        screen = monitors.info_of(owner)["Monitor"]
        left, top, right, bottom = max(left, screen[0]), max(top, screen[1]), min(right, screen[2]), min(bottom, screen[3])
        box = {"left": left, "top": top, "width": right - left, "height": bottom - top}
        began = seen = time.monotonic()
        hits, stuck, clicked, clicked_at = 0, 0, None, 0.0
        with mss.MSS() as grabber:
            grab = lambda: np.frombuffer(grabber.grab(box).bgra, np.uint8).reshape(box["height"], box["width"], 4)
            color, size = reflex.learn(grab(), (first[0] - left, first[1] - top))
            while hits < (action["count"] or 1000):
                self.check()
                now = time.monotonic()
                if now - seen > 2.5 or now - began > 90 or (clicked and win32gui.GetForegroundWindow() != owner and self.covered(clicked)):
                    break
                spots = [(x + left, y + top) for x, y in reflex.find(grab(), color, size)]
                fresh = [s for s in spots if not clicked or now - clicked_at > 0.3 or math.dist(s, clicked) > max(size) / 3]
                if not fresh:
                    time.sleep(0.001)
                    continue
                spot = min(fresh, key=lambda s: math.dist(s, clicked or first))
                hwnd, top_one = self.window_at(spot)
                stuck = stuck + 1 if clicked and math.dist(spot, clicked) < 4 else 0
                if stuck == 5:
                    raise RuntimeError("The target stays there when I click it")
                if top_one != owner:
                    break
                self.post_click(hwnd, spot, "left", 1)
                self.pointer = spot
                self.show("cursor", (spot, 0.04, True))
                hits, clicked, clicked_at, seen = hits + 1, spot, time.monotonic(), time.monotonic()
        if not hits:
            raise RuntimeError("No target like that is showing")

    def own_boxes(self, within):
        found = []

        def look(hwnd, _):
            if win32gui.IsWindowVisible(hwnd) and not self.foreign(hwnd):
                left, top, right, bottom = win32gui.GetWindowRect(hwnd)
                if not win32gui.GetWindowLong(hwnd, win32con.GWL_EXSTYLE) & win32con.WS_EX_TRANSPARENT:
                    found.append((left - within[0], top - within[1], right - within[0], bottom - within[1]))
        win32gui.EnumWindows(look, None)
        return found

    def watched_box(self, action, spot, edge):
        around = self.element(action).rect if action.get("id") is not None else (spot[0] - 30, spot[1] - 30, spot[0] + 30, spot[1] + 30)
        left, top, right, bottom = max(around[0], spot[0] - 60, edge[0]), max(around[1], spot[1] - 60, edge[1]), min(around[2], spot[0] + 60, edge[2]), min(around[3], spot[1] + 60, edge[3])
        if right - left < 3 or bottom - top < 3:
            raise ValueError("That spot isn't on the screen")
        return left, top, right, bottom

    def weigh_reaction(self, name, combo, owner):
        exe, title = exe_of(owner), win32gui.GetWindowText(owner)
        if combo:
            self.refuse("You didn't ask for a command to be run" if exe in TERMINALS else "")
            self.shield_key(combo, owner)
            if risk_of_keys(combo, exe, title):
                self.approve(f"Press {combo.title()} at the signal in {title[:60]}")
            return
        risk = risk_of_click(name, exe, "button")
        self.refuse(self.shield.click(name, "button", risk))
        if risk:
            self.approve(f"Click \"{name[:80]}\" at the signal in {title[:60]}")

    def do_react(self, action):
        anywhere, cue, combo = action.get("id") is None and "x" not in action, action["cue"], normal_combo(action["text"]) if action["text"] else ""
        spot, _, _, name = (None, None, "", "") if anywhere else self.target(action)
        owner, codes = self.guard(), parse_keys(combo) if combo else []
        if self.front() != owner and (anywhere or combo and not self.in_use()) or spot and self.covered(spot):
            self.raise_window(owner)
            self.pause(0.2)
        hwnd = 0
        if spot:
            hwnd, owner = self.window_at(spot)
        self.weigh_reaction(name, combo, owner)
        edge, screen = win32gui.GetWindowRect(owner), monitors.info_of(owner)["Monitor"]
        edge = max(edge[0], screen[0]), max(edge[1], screen[1]), min(edge[2], screen[2]), min(edge[3], screen[3])
        box = edge if anywhere else self.watched_box(action, spot, edge)
        rest = (edge[0] + 40, edge[3] - 40) if anywhere else (box[2] + 40, box[3] + 40)
        self.pause(self.travel(rest))
        eye = reflex.AnyCue(cue, self.own_boxes(box)) if anywhere else reflex.SpotCue(cue)
        part = {"left": box[0], "top": box[1], "width": box[2] - box[0], "height": box[3] - box[1]}

        def answer(at, target):
            if combo:
                self.press(codes)
            else:
                self.post_click(target, at, "left", 1)

        hits, began = 0, time.monotonic()
        seen = began
        with mss.MSS() as grabber:
            while hits < action["count"]:
                self.check()
                now = time.monotonic()
                if now - seen > 60 or now - began > 600 or not self.alive(owner):
                    break
                told = eye.see(np.frombuffer(grabber.grab(part).bgra, np.uint8).reshape(part["height"], part["width"], 4), now)
                if told == "act":
                    if anywhere and not combo:
                        spot = box[0] + eye.spot[0], box[1] + eye.spot[1]
                        hwnd, top = self.window_at(spot)
                        if top != owner:
                            break
                        self.weigh_reaction((self.named_at(spot) or ("",))[-1], "", owner)
                    answer(spot, hwnd)
                    hits, seen = hits + 1, time.monotonic()
                    self.show("press", spot or rest)
                    self.show("act", f"Reacted {hits} time{'s' * (hits > 1)}")
                elif told == "next":
                    self.weigh_reaction((self.named_at(spot) or ("",))[-1], combo, owner)
                    answer(spot, hwnd)
                    seen = time.monotonic()
                else:
                    time.sleep(0.001)
        signal = "changed" if cue == "change" else f"turned {cue}"
        if not hits:
            raise RuntimeError(f"Nothing {signal} there in {round(time.monotonic() - began)} seconds. It may need to be started first")
        if hits < action["count"]:
            self.remarks.append(f"Reacted {hits} of {action['count']} times, then nothing {signal} again.")
        self.follow()

    def in_place_of(self, was, found, others):
        off = lambda e: min(abs(e.rect[0] - was.rect[0]), abs(e.rect[0] + e.rect[2] - was.rect[0] - was.rect[2]) // 2) + abs(e.rect[1] + e.rect[3] - was.rect[1] - was.rect[3]) // 2
        close = [e for e in found if e.kind == was.kind and e.name and e.name not in others and off(e) < 60]
        return min(close, key=off, default=None)

    def face_at(self, spot):
        with mss.MSS() as grabber:
            return self.faces.name(np.frombuffer(grabber.grab({"left": spot[0] - 48, "top": spot[1] - 48, "width": 96, "height": 96}).bgra, np.uint8).reshape(96, 96, 4))

    def press_now(self, button):
        at, users = ((button.rect[0] + button.rect[2]) // 2, (button.rect[1] + button.rect[3]) // 2), self.front()
        self.show("cursor", (at, 0.05, True))
        self.pointer = at
        if not button.item or not self.use(button.item, "button", 1):
            self.post_click(self.window_at(at)[0], at, "left", 1)
        self.show("press", at)
        self.hand_back(users)

    def onward(self, found, owner, there):
        button = next((e for e in found if e.kind == "button" and GO_ON.fullmatch(e.name) and (e.name, e.rect) not in there), None)
        if button:
            there.add((button.name, button.rect))
            self.weigh_reaction(button.name, "", owner)
            self.press_now(button)
            self.pause(0.1)
        return bool(button)

    def do_repeat(self, action):
        owner, held, count, sent, there = self.guard(), {}, 0, 0.0, None
        moved = began = time.monotonic()
        while count < action["count"] and time.monotonic() - moved < 60:
            self.check()
            found = {self.number(key): e for key, e in self.scan(owner).items()}
            now = {(e.name, e.rect) for e in found.values()}
            there = now if there is None else there & now
            shown = {e.name: e for e in found.values() if e.kind in SAYING and e.name}
            box = next((n for n, e in found.items() if e.kind == "edit" and not shield.ADDRESS_BAR.search(e.name) and not shield.SEARCH_BOX.search(e.name)), None)
            gone = [e for name, e in held.items() if name not in shown] if box else []
            if gone:
                answer = max(gone, key=lambda e: e.rect[3] - e.rect[1]).name
                self.elements = found
                self.do_fill({"do": "fill", "id": box, "text": answer})
                self.do_key({"do": "key", "text": "enter"})
                held, count, sent = {}, count + 1, time.monotonic()
                moved = sent
                self.show("act", f"Remembered {count}")
            elif box:
                if sent and found[box].value and time.monotonic() - sent > 1.5:
                    raise RuntimeError(f"Typed {found[box].value[:60]}, but enter didn't hand it in")
                if not held and not sent and time.monotonic() - began > 6:
                    raise RuntimeError("The answer box was already up, so what showed went by before I looked. Start it again in the same call")
                self.pause(0.03)
            elif self.onward(found.values(), owner, there):
                held, moved = {}, time.monotonic()
            else:
                moved = moved if shown.keys() == held.keys() else time.monotonic()
                held = shown
                self.pause(0.03)
        if not count:
            raise RuntimeError("Nothing showed and then went away here")
        self.told = {}
        self.remarks.append(f"Wrote back {count}.")

    def do_order(self, action):
        owner, count, last, steady, there = self.guard(), 0, None, None, None
        self.weigh_reaction("1", "", owner)
        moved = time.monotonic()
        while count < action["count"] and time.monotonic() - moved < 8:
            self.check()
            found = self.scan(owner)
            found = [*found.values(), *self.unlabelled(found).values()]
            now = {(e.name, e.rect) for e in found}
            there = now if there is None else there & now
            row = in_order(found)
            board = [(e.name, e.rect) for e in row]
            if board and board == steady and board != last:
                for element in row:
                    spot = (element.rect[0] + element.rect[2]) // 2, (element.rect[1] + element.rect[3]) // 2
                    hwnd, top = self.window_at(spot)
                    if top != owner:
                        raise RuntimeError("Another window is in the way")
                    self.show("cursor", (spot, 0.03, True))
                    self.pointer = spot
                    self.post_click(hwnd, spot, "left", 1)
                    self.pause(0.04)
                count, last, moved = count + 1, board, time.monotonic()
                self.show("act", f"Clicked {len(row)} in order")
            elif not board and self.onward(found, owner, there):
                last, moved = None, time.monotonic()
            else:
                last = last if board else None
                self.pause(0.05)
            steady = board
        if not count:
            raise RuntimeError("I can't see numbers or letters to click in order")
        self.told = {}
        self.remarks.append(f"Clicked {count} set{'s' * (count > 1)} in order.")

    def do_recall(self, action):
        known, new = (self.element({"id": action[key]}) for key in ("known", "new"))
        shown = self.element(action) if action.get("id") is not None else None
        spot = None if shown else self.point(action)
        owner, names = self.guard(), {known.name, new.name}
        for button in (known, new):
            self.weigh_reaction(button.name, "", owner)
        if spot and self.covered(spot):
            self.raise_window(owner)
            self.pause(0.2)
        came, last, before, count, kinds = set(self.past), None, None, 0, {e.kind for e in (shown, known, new) if e}
        self.faces = self.faces if self.past else reflex.Faces()
        began = moved = time.monotonic()
        while count < action["count"] and time.monotonic() - began < 1800:
            self.check()
            found = self.scan(owner)
            found = [*found.values(), *(self.unlabelled(found).values() if "word" in kinds else ())]
            now, buttons = self.face_at(spot) if spot else getattr(self.in_place_of(shown, found, names), "name", ""), [next((e for e in found if (e.kind, e.name) == (b.kind, b.name)), None) for b in (known, new)]
            words = sorted(e.name for e in found)
            if not now or not all(buttons) or now == last and words == before:
                if time.monotonic() - moved > 2.5:
                    break
                self.pause(0.03)
                continue
            if now == last and time.monotonic() - moved < 1.2:
                self.pause(0.03)
                continue
            button = buttons[0 if now in came else 1]
            came.add(now)
            self.press_now(button)
            count, last, before, moved = count + 1, now, words, time.monotonic()
            self.show("act", f"Remembering, {len(came)} so far")
        if not count:
            raise RuntimeError("Nothing to answer is showing there")
        self.past = came if count >= action["count"] else set()
        self.told = {}
        self.remarks.append(f"Answered {count}.")

    def do_picture(self, action):
        hwnd = self.guard()
        if exe_of(hwnd) != PAINT:
            with pictures.lent(pictures.render(action["text"])):
                self.press([17, 86])
                self.pause(0.4)
            return
        size = next((found for e in self.scan().values() if e.kind == "text" and (found := re.fullmatch(r"\D*(\d+)\D+(\d+)\D*px\D*", e.name))), None)
        picture = pictures.render(action["text"], (min(int(size[1]), 4000), min(int(size[2]), 4000)) if size else pictures.SIZE)
        left, top, right, bottom = win32gui.GetWindowRect(hwnd)
        self.pause(self.travel(((left + right) // 2, (top + bottom) // 2)))
        with pictures.lent(picture):
            pictures.tell(hwnd, pictures.SELECT_ALL)
            pictures.tell(hwnd, pictures.PASTE)
        self.note.sure(lambda: self.press_in(hwnd, "ctrl+z"))
        self.take_pencil()
        self.pause(0.1)

    def take_pencil(self):
        pencil = next((e for e in self.scan().values() if e.name == "Pencil"), None)
        if pencil:
            users = self.front()
            self.use(pencil.item, "button", 1)
            self.tool = "Pencil"
            self.pause(0.1)
            self.hand_back(users)

    def draw_strokes(self, strokes):
        placed = [(self.window_at(tuple(map(round, points[0]))), points) for points in strokes]
        if any(self.window_at(tuple(map(round, spot)))[1] != top for (_, top), points in placed for spot in points[::max(1, len(points) // 8)]):
            raise RuntimeError("That goes outside the window")
        for (hwnd, _), points in placed:
            path = [tuple(map(round, spot)) for spot in puzzles.along(points)]
            self.pause(self.travel(path[0]))
            self.post(hwnd, 0x200, 0, path[0])
            self.post(hwnd, 0x201, 1, path[0])
            spot = path[0]
            try:
                for spot in path:
                    self.check()
                    self.post(hwnd, 0x200, 1, spot)
                    self.show("cursor", (spot, 0.008, True))
                    time.sleep(0.006)
            finally:
                self.post(hwnd, 0x202, 0, spot)
            self.pointer = spot
            self.pause(0.03)
        self.follow()

    def do_trace(self, action):
        hwnd, strokes = self.guard(), []
        if exe_of(hwnd) == PAINT and not self.tool and not any(e.name in PAINT_TOOLS and e.state for e in self.scan().values()):
            self.take_pencil()
        for _, spots, size in action["strokes"]:
            points = [self.target(spot)[0] for spot in spots]
            if size:
                scale = self.view[2] / self.shot[0] if self.view else 1
                points = puzzles.around(points[0], size[0] * scale, size[1] * scale)
            strokes.append(points)
        self.draw_strokes(strokes)

    def do_maze(self, action):
        start, end = self.target(action)[0], self.target({key[3:]: value for key, value in action.items() if key.startswith("to_")})[0]
        owner = self.window_at(start)[1]
        left, top, right, bottom = win32gui.GetWindowRect(owner)
        screen = monitors.info_of(owner)["Monitor"]
        left, top, right, bottom = max(left, screen[0]), max(top, screen[1]), min(right, screen[2]), min(bottom, screen[3])
        with mss.MSS() as grabber:
            frame = np.frombuffer(grabber.grab({"left": left, "top": top, "width": right - left, "height": bottom - top}).bgra, np.uint8).reshape(bottom - top, right - left, 4)
        path = puzzles.way(frame, (start[0] - left, start[1] - top), (end[0] - left, end[1] - top))
        self.draw_strokes([[(x + left, y + top) for x, y in path]])

    def do_mash(self, action):
        if action.get("text"):
            owner, codes = self.guard(), parse_keys(normal_combo(action["text"]))
            self.weigh_reaction("", normal_combo(action["text"]), owner)
            for _ in range(action["count"]):
                if self.guard() != owner:
                    break
                self.press(codes)
            return
        spot, _, _, name = self.target(action)
        hwnd, owner = self.window_at(spot)
        self.weigh_reaction(name, "", owner)
        self.pause(self.travel(spot))
        for number in range(action["count"]):
            if number % 10 == 0 and (not self.alive(owner) or self.window_at(spot)[1] != owner):
                self.remarks.append(f"Pressed it {number} times, then something else was there.")
                break
            self.post_click(hwnd, spot, "left", 1)
            self.pause(0.015)
        self.follow()

    def do_solve(self, action):
        self.remarks.append(puzzles.KINDS[action["kind"]](action["text"]) + ".")

    def do_drag(self, action):
        if exe_of(self.hwnd) == PAINT and not self.tool and not any(e.name in PAINT_TOOLS and e.state for e in self.scan().values()):
            self.take_pencil()
        start = self.target(action)[0]
        end = self.target({key[3:]: value for key, value in action.items() if key.startswith("to_")})[0]
        hwnd, source = self.window_at(start)
        landing = self.window_at(end)[1]
        self.refuse(self.shield.dragging(source, landing, self.outside(landing)))
        points = [start, *(self.target(dict(spot))[0] for spot in action.get("path", [])), end]
        for between in points[1:-1]:
            self.window_at(between)
        down, up, held = BUTTONS[action.get("button") or "left"]
        self.pause(self.travel(start))
        with self.holding(action.get("hold")) as flags:
            self.post(hwnd, 0x200, flags, start)
            self.post(hwnd, down, held | flags, start)
            spot = start
            try:
                self.trace(points, action.get("slow"), lambda at: self.post(hwnd, 0x200, held | flags, at))
                spot = end
            finally:
                self.post(hwnd, up, flags, spot)
        if exe_of(self.hwnd) == PAINT:
            painted = self.hwnd
            self.note.sure(lambda: self.press_in(painted, "ctrl+z"))
        self.follow()

    def trace(self, points, slow, move):
        lengths = [math.dist(one, other) or 1 for one, other in zip(points, points[1:])]
        length, corners = sum(lengths), [(sum(lengths[:at]), points[at]) for at in range(1, len(lengths))]
        seconds = max(0.18, self.tempo * (0.2 + 0.25 * min(4, length / 1600))) * (5 if slow else 1)
        if len(points) == 2:
            self.show("cursor", (points[1], seconds, True))
        began, part = time.monotonic(), 0
        while part < 1:
            self.pause(0.012)
            part = min(1, (time.monotonic() - began) / seconds)
            while corners and part * part * (3 - 2 * part) * length > corners[0][0]:
                move(tuple(round(v) for v in corners.pop(0)[1]))
            spot = tuple(round(v) for v in curve(points, part))
            if len(points) > 2:
                self.show("cursor", (spot, 0.012, True))
            move(spot)
        self.pointer = points[-1]

    @contextmanager
    def holding(self, names):
        if not names:
            yield 0
            return
        codes = [HOLDS[name][0] for name in names]
        with self.borrow():
            send([key_event(code, 0, 0) for code in codes])
            try:
                time.sleep(0.03)
                yield sum(HOLDS[name][1] for name in names)
                time.sleep(0.03)
            finally:
                send([key_event(code, 0, 2) for code in reversed(codes)])

    def do_autoscroll(self, action):
        if self.only_watching or not commands.AUTO_SCROLL.search(self.shield.asked) or self.shield.tricky or re.search(r"\b(?:don.?t|never|avoid|do not|stop)\s+(?:start\s+)?(?:auto|doom|keep|scroll)", self.shield.asked, re.I):
            raise PermissionError("Continuous scrolling needs an explicit request")
        owner = self.guard()
        browser = exe_of(owner) in BROWSERS

        def location():
            if browser:
                return shield.split_address(chat_url(self.scan(owner).values()))[1]
            return win32gui.GetWindowText(owner)

        start = location()
        if not start:
            raise ValueError("Check the destination before starting continuous scrolling")
        self.note.kind = "safe"
        while self.front() == owner and not self.in_use():
            self.check()
            if location() != start or self.front() != owner:
                break
            self.do_scroll({"amount": 3, "owner": owner})
            self.pause(5)

    def do_scroll(self, action):
        if action.get("id") is not None or action.get("x") is not None:
            spot = self.target(action)[0]
        else:
            left, top, right, bottom = win32gui.GetWindowRect(self.guard())
            spot = (left + right) // 2, (top + bottom) // 2
        hwnd, top = self.window_at(spot)
        self.pause(self.travel(spot))
        if action.get("owner") and (self.front() != action["owner"] or top != action["owner"] or self.in_use()):
            raise Stopped("The scrolling window changed.")
        delta = int(max(-30, min(30, action["amount"])) * -120)
        with self.holding(action.get("hold")) as flags:
            win32gui.PostMessage(hwnd, 0x20A, (delta & 0xFFFF) << 16 | flags, (spot[1] & 0xFFFF) << 16 | (spot[0] & 0xFFFF))
        self.pause(0.1)

    def await_focus(self, item):
        until = time.monotonic() + 0.4
        while item and self.front() == self.hwnd and time.monotonic() < until:
            try:
                if item.CurrentHasKeyboardFocus:
                    return
            except Exception:
                return
            self.pause(0.02)

    def do_fill(self, action):
        _, item, _, field = self.target(action)
        self.weigh_text(action["text"], self.guard(), field or None)
        if self.set_value(action):
            return
        self.do_click({key: value for key, value in action.items() if key in ("id", "x", "y")})
        self.await_focus(item)
        self.guard()
        self.press([17, 65])
        self.typed.pop(self.hwnd, None)
        self.do_type(action) if action["text"] else self.press([8])

    def find_box(self, hwnd):
        if not self.chats(hwnd):
            return
        try:
            focused = auto.GetFocusedControl()
            if focused and focused.ControlType in (50003, 50004):
                return
            boxes = [e for e in self.scan(hwnd).values() if e.kind == "edit" and not SEARCHES.search(e.name)]
            if len(boxes) == 1:
                left, top, right, bottom = boxes[0].rect
                spot = ((left + right) // 2, (top + bottom) // 2)
                self.pause(self.travel(spot))
                self.show("press", spot)
                boxes[0].item.SetFocus()
                self.await_focus(boxes[0].item)
        except comtypes.COMError:
            return

    def do_type(self, action):
        text = action["text"].replace("\r\n", "\n")
        hwnd = self.guard()
        self.weigh_text(text, hwnd)
        exe, sends = exe_of(hwnd), risk_of_keys("enter", exe_of(hwnd), win32gui.GetWindowText(hwnd))
        softly = sends and exe not in TERMINALS
        if sends and "\n" in (text if not softly else text[-1:]):
            self.approve(f"{'Type and run' if exe in TERMINALS else 'Type and send'} in {win32gui.GetWindowText(hwnd)[:60]}", (self.typed.pop(hwnd, "") + text).strip())
        else:
            self.typed[hwnd] = self.typed.get(hwnd, "") + text
            self.wrote = hwnd, self.typed[hwnd], time.monotonic()
        ending = softly and text.endswith("\n") and exe not in EDITORS
        text = text[:-1] if ending else text
        events, lines = [], text.split("\n")
        for line_number, line in enumerate(lines):
            if line_number:
                enter = [key_event(13, 0, 0), key_event(13, 0, 2)]
                last = line_number == len(lines) - 1 and not line
                events += [[key_event(16, 0, 0), *enter, key_event(16, 0, 2)] if softly and not last else enter]
            events += [[key_event(0, unit, 4), key_event(0, unit, 6)] for unit in memoryview(line.encode("utf-16-le")).cast("H")]
        box, before = None, ""
        for start in range(0, len(events), 400):
            with self.borrow():
                if not start:
                    self.find_box(hwnd)
                if not start and (box := self.text_box()):
                    before = box.Value
                focused = auto.GetFocusedControl()
                if focused and focused.GetPropertyValue(30019):
                    raise PermissionError("That is a password box. Ask the user to type it.")
                if focused and not start:
                    self.go_to_box(focused)
                part, sent = events[start:start + 400], 0
                for upto in self.frames(len(part)):
                    self.check()
                    if self.front() != hwnd:
                        raise RuntimeError("Another window came to the front, so I stopped typing")
                    send([event for pair in part[sent:upto] for event in pair])
                    sent, self.sent_at = upto, time.monotonic()
                    time.sleep(FRAME)
                time.sleep(0.04)
        if ending:
            self.enter_and_check(hwnd)
        if box and self.note.kind == "unsure":
            try:
                after = box.Value
            except Exception:
                return
            self.note.sure(lambda: self.refill(box, before, after, text))

    def words_shown(self):
        client = auto.uiautomation._AutomationClient.instance()
        api, core = client.IUIAutomation, client.UIAutomationCore
        request = api.CreateCacheRequest()
        for prop in (30001, 30005):
            request.AddProperty(prop)
        left, top, right, bottom = win32gui.GetWindowRect(self.hwnd)
        shown = api.CreateAndCondition(api.CreatePropertyCondition(30003, 50020), api.CreatePropertyCondition(30022, False))
        items = api.ElementFromHandle(self.hwnd).FindAllBuildCache(core.TreeScope_Descendants, shown, request)
        bits = []
        for index in range(min(items.Length, 5000)):
            item = items.GetElement(index)
            box, text = item.CachedBoundingRectangle, item.CachedName or ""
            if text and box.right > box.left and box.left < right and box.right > left and box.top < bottom and box.bottom > top:
                bits.append(alongside.Bit(text, (box.left, box.top, box.right, box.bottom)))
        return alongside.blocks(bits)

    def do_typealong(self, action):
        owner = self.guard()
        self.refuse("You didn't ask for a command to be run" if exe_of(owner) in TERMINALS else "")
        left = alongside.start_of(self.words_shown(), action["text"])
        if not left:
            raise ValueError("Those words aren't on the page as text")
        typed, began = [], time.monotonic()
        while left and time.monotonic() - began < 600:
            some = left[:6]
            self.send_letters((" " if typed else "") + " ".join(some), owner)
            typed += some
            self.show("act", f"Typing along, {len(typed)} words")
            waited = time.monotonic()
            left = alongside.rest_of(self.words_shown(), typed)
            while not left and time.monotonic() - waited < 1.2:
                self.pause(0.08)
                left = alongside.rest_of(self.words_shown(), typed)
        self.typed.pop(owner, None)

    def send_letters(self, text, owner):
        with self.borrow():
            focused = auto.GetFocusedControl()
            if focused and focused.GetPropertyValue(30019):
                raise PermissionError("That is a password box. Ask the user to type it.")
            if focused:
                self.go_to_box(focused)
            for unit in memoryview(text.encode("utf-16-le")).cast("H"):
                self.check()
                if self.front() != owner:
                    raise RuntimeError("Another window came to the front, so I stopped typing")
                send([key_event(0, unit, 4), key_event(0, unit, 6)])
                self.sent_at = time.monotonic()
                time.sleep(0.004)
            time.sleep(0.03)

    def set_value(self, action):
        users = self.front()
        if users == self.here() or action.get("id") is None:
            return False
        spot, item, kind, name = self.target(action)
        if not item or kind != "edit":
            return False
        if item.CurrentIsPassword:
            raise PermissionError("That is a password box. Ask the user to type it.")
        self.pause(self.travel(spot))
        self.show("press", spot)
        try:
            core = auto.uiautomation._AutomationClient.instance().UIAutomationCore
            field = item.GetCurrentPattern(10002).QueryInterface(core.IUIAutomationValuePattern)
            before = field.CurrentValue
            for upto in self.frames(len(action["text"]), holding=False):
                field.SetValue(action["text"][:upto])
                self.pause(FRAME)
            self.pause(0.05)
            worked = field.CurrentValue == action["text"]
            if worked:
                self.note.sure(lambda: self.refill(auto.ValuePattern(pattern=field), before, action["text"], ""))
                self.typed[self.hwnd] = action["text"]
                self.wrote = self.hwnd, action["text"], time.monotonic()
        except (Stopped, PermissionError):
            raise
        except Exception:
            worked = False
        self.hand_back(users)
        return worked

    def routine_key(self, hwnd, combo):
        if not self.routine or self.kit.careful or self.shield.only_looking or self.shield.tricky or self.shield.blocks:
            return False
        exe = exe_of(hwnd)
        if self.routine == "save" and combo == "ctrl+s" and exe in EDITORS | UNDOABLE_KEYS:
            return True
        if exe not in BROWSERS:
            return False
        if combo == "ctrl+w" and self.routine in ("tab", "tabs"):
            if self.routine == "tab":
                self.routine = ""
            return True
        if combo == "enter" and self.routine == "navigate":
            field = self.field_name(hwnd)
            return bool(shield.ADDRESS_BAR.search(field) or re.match(r"^search\b", field, re.I))
        return (combo, self.routine) in {("ctrl+d", "bookmark"), ("alt+f4", "window"), ("ctrl+s", "save")}

    def do_key(self, action):
        hwnd = self.guard()
        if exe_of(hwnd) == PAINT and normal_combo(action["text"]) in ("ctrl+a", "ctrl+v"):
            self.tool = ""
        combo = normal_combo(action["text"])
        if combo == "ctrl+w" and self.routine in ("tab", "tabs") and exe_of(hwnd) not in BROWSERS and self.sure:
            raise PermissionError("No browser tab is focused.")
        codes, what = parse_keys(combo), switches.KEYS.get(combo)
        typing = len(combo) == 1 or combo == "space"
        if what in self.turned and not (typing and self.text_box()) and (what == "playing" or self.is_full() == self.turned[what]):
            self.note.kind = "safe"
            self.remarks.append(switches.NOW[what, self.turned[what]] + f", so {combo} wasn't pressed.")
            return
        self.shield_key(combo, hwnd)
        self.weigh_key(combo, hwnd)
        if risk_of_keys(combo, exe_of(hwnd), win32gui.GetWindowText(hwnd)) and not self.routine_key(hwnd, combo):
            if combo == "enter" and self.direct_send(hwnd):
                return
            sending = combo.split("+")[-1] == "enter"
            detail = self.written() if sending else ""
            unseen = ". I can't read what is in the box" if sending and not detail else ""
            self.approve(f"Press {combo.title()} in {win32gui.GetWindowText(hwnd)[:60]}{unseen}", detail)
            if sending:
                self.typed.pop(hwnd, None)
            if combo == "enter" and exe_of(hwnd) not in TERMINALS | EDITORS:
                self.enter_and_check(hwnd)
                return
        self.press_or_click(combo, hwnd, codes)
        self.pause(0.12)
        self.follow()
        if what == "full" and not typing:
            before = self.turned.get("full")
            self.pause(0.6)
            if self.is_full() and not before:
                self.turned["full"] = True

    def press_or_click(self, combo, hwnd, codes):
        if self.front() == hwnd and exe_of(hwnd) in BROWSERS and not self.in_use() and win32gui.IsWindow(hwnd):
            labels = {"ctrl+t": r"^New tab(?: \(Ctrl\+T\))?$", "ctrl+r": r"^Reload(?: this page)?(?: \(Ctrl\+R\))?$",
                      "alt+left": r"^Back(?: \(Alt\+Left\))?$", "alt+right": r"^Forward(?: \(Alt\+Right\))?$"}
            if combo in labels and self.browser_button(hwnd, labels[combo]):
                return
            if combo == "ctrl+w":
                client = auto.uiautomation._AutomationClient.instance()
                api, core = client.IUIAutomation, client.UIAutomationCore
                tabs = list(self.browser_tabs(hwnd, re.compile(r"(?!)")))
                if len(tabs) == 1:
                    tab = tabs[0]
                    buttons = tab.FindAll(core.TreeScope_Descendants, api.CreatePropertyCondition(30003, 50000))
                    for i in range(buttons.Length):
                        button = buttons.GetElement(i)
                        if re.fullmatch(r"Close(?: tab)?(?: \(Ctrl\+W\))?", button.CurrentName or "", re.I) and not button.CurrentIsOffscreen:
                            if self.tap_control(button, hwnd, check=lambda: tab.GetCurrentPropertyValue(30079) and not self.in_use()):
                                return
                            raise RuntimeError("The selected tab changed before I could close it")
        self.press(codes)

    def do_bar(self, action):
        was = store.load_settings()["place"]
        self.note.sure(lambda: self.show("putback", was), loose=True)
        if said := self.place_box(action["to"]):
            raise ValueError(f"{said}, so nothing moved")

    def place_box(self, to):
        moved = SimpleNamespace(done=threading.Event(), said="", trouble="")
        self.show("place", (self.room_for_box(*to) if isinstance(to, tuple) else to, moved))
        moved.done.wait(1)
        if moved.trouble:
            raise ValueError(moved.trouble)
        self.boxed_at = time.monotonic()
        return moved.said

    def room_for_box(self, spot, where):
        if where == "screen" or not where and not re.search("left|right", spot):
            return spot, "", []
        if re.fullmatch(monitors.NAMED, where):
            return spot, where, []
        shell = ("Shell_TrayWnd", "Shell_SecondaryTrayWnd", "WorkerW", "Progman")
        wide = lambda w: win32gui.GetWindowRect(w)[2] - win32gui.GetWindowRect(w)[0]
        usable = [w for w in windows() if not win32gui.IsIconic(w) and win32gui.GetClassName(w) not in shell and wide(w) > 400 and not win32gui.GetWindowLong(w, win32con.GWL_EXSTYLE) & win32con.WS_EX_TOOLWINDOW]
        if where == "window":
            usable = [self.hwnd] if self.hwnd in usable else usable[:1]
        elif re.fullmatch(r"(?:web |internet )?browser", where):
            usable = [w for w in usable if exe_of(w) in BROWSERS][:1]
        elif where:
            usable = [w for w in self.windows_named(where) if w in usable][:1]
        elif self.hwnd in usable:
            usable = [self.hwnd, *(w for w in usable if w != self.hwnd)]
        if where and not usable:
            raise ValueError(f"I can't see a window called {where}")
        return spot, "" if not where else "there", [win32gui.GetWindowRect(w) for w in usable]

    def draft(self, hwnd, wrote=""):
        self.hwnd, found = hwnd, self.scan(hwnd)
        sends = [e for e in found.values() if e.kind == "button" and SENDS.fullmatch(" ".join(re.findall(r"\w+", e.name.lower())))]
        beside_box = lambda box: min((e for e in sends if gap(e.rect, box.rect) < 200), key=lambda e: gap(e.rect, box.rect), default=None)
        boxes = [e for e in found.values() if e.kind == "edit" and flat(e.value) and not SEARCHES.search(e.name)]
        known = exe_of(hwnd) in SENDS_ON_ENTER - EDITORS
        boxes = [e for e in boxes if known or WRITES.search(e.name) or beside_box(e)]
        words = flat(wrote or self.typed.get(hwnd, ""))[:1900]
        rank = lambda e: ("focused" in e.state, bool(words) and words in flat(e.value), beside_box(e) is not None)
        box = max(boxes, key=rank, default=None)
        return box, box and beside_box(box)

    def still_there(self, box):
        try:
            return flat(box.value) in flat(shield.clean(live_message(box)))
        except Exception:
            return any(e.kind == "edit" and flat(e.value) == flat(box.value) for e in self.scan(self.hwnd).values())

    def went(self, box, longest=1.2):
        until = time.monotonic() + longest
        while self.still_there(box):
            if time.monotonic() > until:
                return False
            self.pause(0.05)
        return True

    def click_send(self, box, button):
        users, spot = self.front(), ((button.rect[0] + button.rect[2]) // 2, (button.rect[1] + button.rect[3]) // 2)
        self.pause(self.travel(spot))
        if not self.still_there(box):
            return True
        self.show("press", spot)
        if not self.use(button.item, "button", 1):
            self.post_click(self.window_at(spot)[0], spot, "left", 1)
        self.pause(0.12)
        self.hand_back(users)
        return self.went(box, 2.5)

    def enter_and_check(self, hwnd):
        box, _ = self.draft(hwnd)
        self.press([13])
        self.pause(0.12)
        self.follow()
        if not box or MAILS.search(win32gui.GetWindowText(hwnd)) or not self.alive(hwnd) or self.went(box):
            return
        self.hwnd = hwnd
        now, button = self.draft(hwnd, box.value)
        if not now or flat(now.value) != flat(box.value):
            return
        if button and self.click_send(now, button):
            return
        if button or WRITES.search(now.name):
            raise RuntimeError("It wasn't sent. The message is still in the box")

    def do_send(self, action):
        hwnd = self.guard()
        if exe_of(hwnd) in TERMINALS:
            self.do_key({"do": "key", "text": "enter"})
            return
        self.refuse(self.shield.sending())
        if self.direct_send(hwnd):
            return
        box, button = self.draft(hwnd)
        there, words, at = self.wrote
        if not box and there != hwnd and self.alive(there) and exe_of(there) not in TERMINALS | VAULTS and time.monotonic() - at < 600:
            self.hwnd = hwnd = there
            box, button = self.draft(hwnd, words)
            box = box if box and flat(words)[:1900] in flat(box.value) else None
        if not box:
            raise ValueError("I can't see a message waiting to be sent")
        title = win32gui.GetWindowText(hwnd)
        self.approve(f"Send this in {title[:60]}", box.value)
        self.typed.pop(hwnd, None)
        by_button = button and (MAILS.search(title) or "ctrl" in button.name.lower() or SEND_BUTTON.fullmatch(button.name))
        if not by_button:
            if "focused" not in box.state:
                spot = (box.rect[0] + min(80, (box.rect[2] - box.rect[0]) // 2), (box.rect[1] + box.rect[3]) // 2)
                self.pause(self.travel(spot))
                self.show("press", spot)
                with self.borrow():
                    box.item.SetFocus()
                    time.sleep(0.05)
                    send([key_event(13, 0, 0), key_event(13, 0, 2)])
                    time.sleep(0.05)
            else:
                self.press([13])
            if self.went(box):
                return
            now, button = self.draft(hwnd, box.value)
            if not now or flat(now.value) != flat(box.value):
                return
            box = now
        if not button or not self.click_send(box, button):
            raise RuntimeError("It wasn't sent. The message is still in the box")

    def shield_key(self, combo, hwnd):
        if self.sure:
            return
        parts = combo.split("+")
        if combo in ("ctrl+c", "ctrl+x", "ctrl+insert"):
            self.shield.copied = self.place(hwnd, True), combo
        elif combo in ("ctrl+v", "ctrl+shift+v", "shift+insert"):
            self.weigh_paste(hwnd)
        elif len(parts[-1]) == 1 and set(parts[:-1]) <= {"shift"} or combo == "space":
            letter = " " if combo == "space" else parts[-1]
            self.weigh_text(letter, hwnd)
            self.typed[hwnd] = self.typed.get(hwnd, "") + letter
        elif parts[-1] == "enter":
            exe = exe_of(hwnd)
            if exe in TERMINALS:
                self.refuse(self.shield.command(self.typed.pop(hwnd, "")))
            elif exe in BROWSERS and shield.ADDRESS_BAR.search(self.field_name(hwnd)):
                box = self.text_box()
                self.refuse(self.shield.address(box.Value if box else self.typed.get(hwnd, "")))
                self.typed.pop(hwnd, None)
            if risk_of_keys(combo, exe, win32gui.GetWindowText(hwnd)):
                self.refuse(self.shield.sending())

    def weigh_key(self, combo, hwnd):
        note, exe = self.note, exe_of(hwnd)
        note.inside = exe in UNDOABLE_KEYS
        if combo in HARMLESS_KEYS:
            note.kind = "safe"
        elif combo in SNAPS:
            spots = self.spots_of([hwnd])
            note.sure(lambda: self.put_back(spots))
        elif combo in OPPOSITE:
            note.sure(lambda: self.press_in(hwnd, OPPOSITE[combo]))
        elif combo == "ctrl+w" and exe in BROWSERS:
            note.sure(lambda: self.press_in(hwnd, "ctrl+shift+t"))
        elif combo == "ctrl+s":
            note.kind = "final"

    def press(self, codes, verify=None):
        self.check()
        if 27 in codes:
            self.own_esc = time.monotonic()
        extra = {code: 1 if code in EXTENDED else 0 for code in codes}
        events = [key_event(code, 0, extra[code]) for code in codes] + [key_event(code, 0, 2 | extra[code]) for code in reversed(codes)]
        if 91 in codes or all(code >= 173 for code in codes):
            self.sent_at = time.monotonic()
            send(events)
            return
        with self.borrow():
            if verify and not verify():
                raise PermissionError("The chat changed. I stopped before pressing Enter.")
            send(events)
            time.sleep(0.05)

    def agent_threads(self):
        window = next((w for w in windows() if exe_of(w).startswith("t3")), 0)
        names = names_in(window) or [] if window else []
        busy = list(dict.fromkeys(m[1] for name in names if (m := re.fullmatch(r"(.+), Working, [^,]+", name))))
        showing = next((m[1] for name in names if (m := re.fullmatch(r"Message (.+)", name)) and m[1] in busy), "")
        return window, busy, showing

    def do_at(self, action):
        self.refuse(self.shield.later(action["alert"]["text"]) if action["alert"].get("kind") == "do" else "")
        with history.kept(self.note, self.alerts, "items"):
            self.alerts.add(action["alert"])

    def do_when(self, action):
        self.refuse(self.shield.later(action["text"]) if action["action"] == "do" else "")
        hwnd, target = self.here(), action["target"]
        if action["kind"] != "still" and re.fullmatch(r"\d+", target):
            target = self.element({"id": int(target)}).name
        names = names_in(hwnd) or []
        if action["kind"] == "gone" and target.lower() not in (n.lower() for n in names):
            close = [n for n in names if target.lower() in n.lower()]
            if not close:
                raise ValueError(f"{target} isn't showing now, so there is nothing to wait for")
            target = min(close, key=len)
        thread = re.fullmatch(r"(.+), Working, [^,]+", target) if exe_of(hwnd).startswith("t3") else None
        kind, target = ("thread", thread[1]) if thread else (action["kind"], target)
        watch = alerts.Watch(hwnd, kind, target, action["action"], action["text"], win32gui.GetWindowText(hwnd)[:40])
        self.watch(watch)
        self.note.sure(lambda: self.unwatch(watch), loose=True)

    def do_remember(self, action):
        self.refuse(self.shield.keep(action["text"]))
        with history.kept(self.note, self.memory, "facts"):
            self.memory.keep(action["text"])

    def do_forget(self, action):
        self.refuse(self.shield.drop())
        with history.kept(self.note, self.memory, "facts"):
            gone = self.memory.drop(action["text"])
        if not gone:
            raise ValueError("Nothing remembered matches that")

    def written(self):
        typed = self.typed.get(self.hwnd, "")
        boxes = [e for e in self.scan().values() if e.kind == "edit" and e.value]
        box = next((e for e in boxes if "focused" in e.state), None)
        shown = box.value if box else ""
        flat = " ".join(typed.split())
        if flat and (not shown or " ".join(shown.split())[:1900] in flat or flat in " ".join(shown.split()) and len(shown) < len(flat) * 1.1):
            return typed
        return shown or typed

    def do_tool(self, action):
        self.remarks.append(self.kit.run(action))

    def do_wait(self, action):
        self.pause(min(action["amount"], 5))

    def look(self, shot="", find="", note=""):
        self.check()
        self.here()
        lines = [note] if note else []
        lines += self.read_elements(find)
        content = []
        if shot:
            told, data = self.picture(shot)
            lines += told
            content += [{"type": "image", "data": data, "mimeType": "image/jpeg"}] if data else []
        return [{"type": "text", "text": "\n".join(lines)}] + content

    def glance(self):
        self.check()
        self.here()
        self.told, self.told_window, self.told_others, self.elements = {}, self.hwnd, self.others(), {}
        return [{"type": "text", "text": f"{self.headline()}\nOther windows: {'; '.join(self.told_others) or 'none'}\nContents not listed, because the request seems to be about something else."}]

    def chats(self, hwnd):
        exe = exe_of(hwnd)
        return exe in SENDS_ON_ENTER - TERMINALS - EDITORS or exe.startswith("t3")

    def goes_to(self, request):
        if not TYPING.search(request) or any(e.kind == "edit" and not SEARCHES.search(e.name) or e.kind == "document" and exe_of(self.hwnd) not in BROWSERS for e in self.elements.values()):
            return ""
        open_now, (last, _, at) = [w for w in windows() if w != self.hwnd], self.wrote
        if last in open_now and time.monotonic() - at < 1800 and exe_of(last) not in TERMINALS:
            return self.app_of(last) or self.called(last)
        chats = [w for w in open_now if self.chats(w)]
        return self.app_of(chats[0]) or self.called(chats[0]) if len(chats) == 1 else ""

    def headline(self):
        return f"Window: {win32gui.GetWindowText(self.hwnd)[:80]} ({exe_of(self.hwnd)}){self.where(self.hwnd)}"

    def where(self, hwnd):
        spot = monitors.label(monitors.monitor_of(hwnd))
        return f" [{spot} monitor]" if spot else ""

    def others(self):
        among = monitors.monitors()
        side = {w: monitors.monitor_of(w, among).side for w in windows()} if len(among) > 1 else {}
        return [self.called(w) + (f" [{side[w]}]" if side.get(w) else "") for w in windows() if w != self.hwnd and win32gui.GetClassName(w) not in ("Shell_TrayWnd", "WorkerW")][:10]

    def locked(self):
        return exe_of(self.hwnd) in VAULTS

    def popups(self):
        pid, found = win32process.GetWindowThreadProcessId(self.hwnd)[1], []
        for hwnd in visible_windows():
            if hwnd == self.hwnd or win32process.GetWindowThreadProcessId(hwnd)[1] != pid:
                continue
            left, top, right, bottom = win32gui.GetWindowRect(hwnd)
            if (win32gui.GetWindow(hwnd, 4) == self.hwnd or win32gui.GetClassName(hwnd) == "#32768") and right - left > 8 and bottom - top > 8:
                found.append(hwnd)
        return found

    def scan(self, window=0):
        client = auto.uiautomation._AutomationClient.instance()
        api, core = client.IUIAutomation, client.UIAutomationCore
        request = api.CreateCacheRequest()
        for prop in (30000, 30001, 30003, 30005, 30008, 30011, 30013, 30019, 30045, 30079, 30086, 30096):
            request.AddProperty(prop)
        found, seen, hwnd = {}, set(), window or self.here()
        bars = [w for w in (win32gui.FindWindow("Shell_TrayWnd", None), win32gui.FindWindow("Shell_SecondaryTrayWnd", None)) if w and w != hwnd] if self.wants_taskbar else []
        for source in [page_of(hwnd) or hwnd, *self.popups(), *bars]:
            try:
                items = api.ElementFromHandle(source).FindAllBuildCache(core.TreeScope_Descendants, api.CreatePropertyCondition(30022, False), request)
                edge = win32gui.GetWindowRect(source)
            except Exception:
                continue
            for index in range(min(items.Length, 3000)):
                try:
                    self.take_in(items.GetElement(index), source, edge, found, seen)
                except comtypes.COMError:
                    continue
        return without_echoes(found)

    def take_in(self, item, source, edge, found, seen):
        kind, box = KINDS.get(item.CachedControlType), item.CachedBoundingRectangle
        rect = box.left, box.top, box.right, box.bottom
        name = " ".join(shield.clean(item.CachedName).split())[:300]
        if not kind or rect[2] - rect[0] < 3 or rect[3] - rect[1] < 3 or not inside(rect, edge):
            return
        if not name and kind in ("button", "menuitem", "link", "image"):
            name = self.name_for(item)
        if not name and kind not in ("edit", "document", "combobox") or (kind, name, rect) in seen:
            return
        seen.add((kind, name, rect))
        value = "" if item.CachedIsPassword else " ".join(shield.clean(item.GetCachedPropertyValue(30045)).split())[:2000]
        state = ""
        if kind == "checkbox" or item.GetCachedPropertyValue(30086) == 1:
            state = {0: " (off)", 1: " (on)"}.get(item.GetCachedPropertyValue(30086), "")
        elif kind == "button" and (item.GetCachedPropertyValue(30096) or 0) & 8:
            state = " (on)"
        elif kind in ("item", "tab", "radio", "treeitem", "row") and item.GetCachedPropertyValue(30079) is True:
            state = " (selected)"
        if kind in ("edit", "document") and item.GetCachedPropertyValue(30008) is True:
            state = " (focused)"
        made = item.GetCachedPropertyValue(30000)
        key = (source, tuple(made)) if isinstance(made, (tuple, list)) and made else (source, kind, name, rect)
        found[key] = Element(kind, name, value, state, rect, item)

    def name_for(self, item):
        told = " ".join(shield.clean(item.GetCachedPropertyValue(30013)).split())[:60]
        made = "" if told else " ".join(files.words_of(re.sub(r"[_\W]+", " ", str(item.GetCachedPropertyValue(30011) or ""))))
        made = "" if re.search(r"\d{2}|[a-f\d]{8}", made) else re.sub(r"\b(?:btn|button|icon|img|image|id|ctl|control|part|radix|react|view)\b", " ", made)
        name = told or " ".join(made.split())[:40]
        return name if name and self.wanted & useful_words(name) else ""

    @property
    def wants_taskbar(self):
        return bool(self.wanted & {"taskbar", "tray", "bottom", "icon", "corner", "clock", "wifi", "volume", "battery", "start", "bluetooth", "notifications"})

    def number(self, key):
        return self.numbers.setdefault(key, len(self.numbers) + 1)

    def scene(self, pairs, title):
        if self.kit.careful:
            self.last_scene = None
            return ""
        hints = []
        for state in ("focused", "selected"):
            labels = [f"{e.kind} {e.name[:55]}" for _, e in pairs if state in e.state and e.name and not history.SECRET.search(e.name)]
            if labels:
                hints.append(f"{state}: " + ", ".join(labels[:3]))
        start, self.speech_start = self.speech_start, None
        if start and time.monotonic() - start[0] < 30:
            _, hwnd, caption, point = start
            if hwnd == self.hwnd and caption == win32gui.GetWindowText(hwnd)[:80]:
                under = [(n, e) for n, e in pairs if e.name and e.kind != "document" and inside((*point, *point), e.rect)]
                if under:
                    number, element = min(under, key=lambda pair: (pair[1].rect[2] - pair[1].rect[0]) * (pair[1].rect[3] - pair[1].rect[1]))
                    if not history.SECRET.search(element.name):
                        hints.append(f"pointer at speech start: {number} {element.name[:55]}")
            elif caption and not history.SECRET.search(caption):
                hints.append(f"window at speech start: {caption}")
        summary = "; ".join(hints)
        if not history.SECRET.search(title) and not self.shield.tricky:
            self.last_scene = time.monotonic(), f"{title} {summary}".strip()[:260]
        return summary

    def read_elements(self, find=""):
        self.elements, self.pressed = {}, set()
        others, lines = self.others(), [self.headline()]
        if self.locked():
            self.last_scene, self.previous_scene, self.speech_start = None, "", None
            self.forget()
            return lines + ["This is a password manager, so its contents are hidden."]
        found = self.scan()
        self.listed, self.seen = len(found), self.unlabelled(found)
        found = {**found, **self.seen}
        self.saw(found.values())
        before, same = self.told, self.told_window == self.hwnd and bool(self.told)
        pairs, fresh = [], []
        for key, element in found.items():
            old = before.get(key)
            number = self.number(key)
            self.elements[number] = element
            pairs.append((number, element))
            if old != element[:4]:
                fresh.append((number, element))
        if hints := self.scene(pairs, lines[0]):
            lines.append("Current context: " + hints)
        gone = [self.numbers[key] for key in before if key not in found] if same else []
        again = self.past & {e.name for _, e in fresh} if same else set()
        if same:
            self.past |= {old[1] for old in before.values() if old[0] in SAYING and old[1]} - {e.name for e in found.values()}
        self.moved = not same or bool(fresh or gone)
        self.extra = self.extra if same and not self.moved else {}
        self.elements.update({self.number(key): element for key, element in self.extra.items()})
        self.told, self.told_window = {key: element[:4] for key, element in found.items()}, self.hwnd
        if others != self.told_others:
            lines.append("Other windows: " + ("; ".join(others) or "none"))
            self.told_others = others
        lines += self.report(pairs, [(number, e._replace(state=f"{e.state} (shown before)") if e.kind in SAYING and e.name in again else e) for number, e in fresh], gone, same)
        if find:
            words = useful_words(find) or {find.lower().strip()}
            scores = [len(words & useful_words(f"{e.name} {e.value}")) or any(w in f"{e.name} {e.value}".lower() for w in words) * 0.5 for _, e in pairs]
            best = max(scores, default=0)
            if not best and not self.seen and (seen := self.eye(self.portrait(self.hwnd), found, eyes.BROAD)):
                self.saw(seen)
                pairs = [(number, e) for number, e in self.keep_seen(seen).items() if e.kind == "word"]
                scores = [len(words & useful_words(e.name)) or any(w in e.name.lower() for w in words) * 0.5 for _, e in pairs]
                best = max(scores, default=0)
            hits = beside(pairs, [i for i, score in enumerate(scores) if score and score >= best][:FOUND])
            lines += ["Found:", *listing(hits, 300)] if hits else [f"Nothing matches {find}."]
        return lines

    def report(self, pairs, fresh, gone, same):
        lines = []
        if not pairs:
            return lines + ["No readable elements here. Ask for a shot."]
        if same and len(fresh) <= max(8, len(pairs) * 0.6):
            if not fresh and not gone:
                return lines + ["No visible change."]
            lines += ["Changed:", *listing(fresh[:CHANGES])] if fresh else []
            if len(fresh) > CHANGES:
                lines.append(f"{len(fresh) - CHANGES} more changes. Use find to search them.")
            if gone:
                lines.append("Gone: " + ranges(gone))
            return lines
        chosen = self.choose(pairs)
        lines += listing(chosen, group=True)
        if len(chosen) < len(pairs):
            lines.append(f"{len(pairs) - len(chosen)} more not listed. Use find to search them.")
        return lines

    def choose(self, pairs):
        if len(pairs) <= LISTED:
            return pairs

        def worth(pair):
            element = pair[1]
            hits = len(self.wanted & useful_words(element.name))
            return hits * 4 + {"edit": 5, "text": 0, "image": 0, "word": 1, "shape": 1}.get(element.kind, 2)

        scores = [worth(pair) for pair in pairs]
        named = [i for i, pair in enumerate(pairs) if self.wanted & useful_words(pair[1].name)]
        top = max((scores[i] for i in named), default=0)
        near = {number for number, _ in beside(pairs, [i for i in named if scores[i] == top][:10])}
        order = sorted(range(len(pairs)), key=lambda i: (pairs[i][0] not in near, -scores[i]))
        return [pairs[i] for i in sorted(order[:LISTED])]

    def area(self, whole):
        left, top, right, bottom = monitors.info_of(self.hwnd)["Monitor"]
        if whole == "all":
            rects = [m.rect for m in monitors.monitors()]
            return min(r[0] for r in rects), min(r[1] for r in rects), max(r[2] for r in rects), max(r[3] for r in rects)
        if whole and whole != "screen" and len(monitors.monitors()) > 1:
            return monitors.pick(whole, monitors.monitor_of(self.hwnd)).rect
        if whole:
            return left, top, right, bottom
        boxes = [win32gui.GetWindowRect(w) for w in [self.hwnd, *self.popups()]]
        box = max(left, min(b[0] for b in boxes)), max(top, min(b[1] for b in boxes)), min(right, max(b[2] for b in boxes)), min(bottom, max(b[3] for b in boxes))
        return box if box[2] - box[0] > 40 and box[3] - box[1] > 40 else (left, top, right, bottom)

    def unlabelled(self, found):
        real = [e for e in found.values() if e.kind != "document" and e.name not in CAPTIONS]
        page = next((e.rect for e in found.values() if e.kind == "document" and "://" in e.value[:12]), None)
        if exe_of(self.hwnd) in TERMINALS or any(len(e.value) > 200 and "://" not in e.value[:12] for e in found.values()):
            return {}
        if len(real) >= SPARSE and not (page and sum(inside(e.rect, page) for e in real) < SPARSE - 2):
            return {}
        picture = self.portrait(self.hwnd)
        return {self.seen_key(e): e for e in self.eye(picture, found)} if picture else {}

    def eye(self, image, found, most=0, view=None):
        if not image or self.locked():
            return []
        left, top = view or self.corner()
        size, room = image.width * image.height, most or eyes.usual(*image.size) * 0.4
        solid = [e.rect for e in found.values() if e.kind != "document" and (e.rect[2] - e.rect[0]) * (e.rect[3] - e.rect[1]) < size / 4]
        local = [(x1 - left, y1 - top, x2 - left, y2 - top) for x1, y1, x2, y2 in solid if x2 > left and y2 > top and x1 < left + image.width and y1 < top + image.height]
        seen = []
        for kind, name, rect in eyes.look(image, local):
            element = Element(kind, shield.clean(name)[:200], "", "", (rect[0] + left, rect[1] + top, rect[2] + left, rect[3] + top), None)
            room -= eyes.tokens(element.name) + 3
            if room < 0:
                break
            seen.append(element)
        return seen

    def corner(self):
        return win32gui.GetWindowRect(self.hwnd)[:2]

    def seen_key(self, element):
        x, y = element.rect[0] + element.rect[2], element.rect[1] + element.rect[3]
        for key, old in [*self.seen.items(), *self.extra.items()]:
            if old[:2] == element[:2] and abs(old.rect[0] + old.rect[2] - x) < 24 and abs(old.rect[1] + old.rect[3] - y) < 24:
                return key
        return "seen", self.hwnd, element.kind, element.name, element.rect

    def keep_seen(self, found):
        self.extra = {self.seen_key(element): element for element in found}
        numbered = {self.number(key): element for key, element in self.extra.items()}
        self.elements.update(numbered)
        return numbered

    def close_to(self, kind):
        if not kind.startswith("near "):
            return None
        action = parse_spot(re.sub(r"\s", "", kind[5:]))
        if "id" not in action:
            return self.point(action)
        left, top, right, bottom = self.element(action).rect
        return (left + right) // 2, (top + bottom) // 2

    def picture(self, kind, about=""):
        close = self.close_to(kind)
        whole = "" if close or kind == "window" else kind
        image, view = self.capture(whole)
        edge = view[0], view[1], view[0] + image.width, view[1] + image.height
        usual, part, what = eyes.usual(*image.size), edge, f"the whole {whole}" if whole else "the active window"
        named, piece = eyes.place_named(about) if whole and whole != "all" else ("", None)
        if close:
            part, what = eyes.around(close, edge), f"a close-up around {kind[5:]}"
        elif piece:
            part, what = eyes.cut(edge, piece), f"the {named} of the {whole}"
        local = part[0] - view[0], part[1] - view[1], part[2] - view[0], part[3] - view[1]
        image, lines, spent = image.crop(local), [], sum(eyes.tokens(e.name) + 3 for e in self.seen.values())
        last, self.pictured = self.pictured, (what, part, image)
        if last and last[:2] == (what, part):
            changed = eyes.changed_part(last[2], image)
            if not changed:
                return ["The picture is the same as the last shot."], ""
            if changed != (0, 0, *image.size):
                part, what = (part[0] + changed[0], part[1] + changed[1], part[0] + changed[2], part[1] + changed[3]), f"only the part of {what} that changed"
                image = image.crop(changed)
        if not whole and not self.seen:
            known, real = set(self.elements), {number: e for number, e in self.elements.items() if e.kind not in ("word", "shape")}
            seen = self.keep_seen(self.eye(image, real, eyes.usual(*image.size) * 0.3, part[:2]))
            if fresh := [pair for pair in seen.items() if pair[0] not in known]:
                spent = sum(eyes.tokens(e.name) + 3 for _, e in fresh)
                self.saw([e for _, e in fresh])
                lines += ["Also in the picture:", *listing(fresh)]
        room = max(min(usual, eyes.CLEAR), usual - spent)
        data = self.pack(image, (part[0], part[1], image.width, image.height), room)
        return [*lines, f"Shot is {self.shot[0]}x{self.shot[1]}, {what}."], data

    def capture(self, whole=""):
        self.shield.pictures = True
        self.whole = whole
        picture = None if whole or self.front() == self.hwnd else self.portrait(self.hwnd)
        if picture:
            return picture, (*win32gui.GetWindowRect(self.hwnd)[:2], *picture.size)
        left, top, right, bottom = self.area(whole)
        hidden = threading.Event()
        self.show("hide", hidden)
        try:
            hidden.wait(0.3)
            ctypes.windll.dwmapi.DwmFlush()
            ctypes.windll.dwmapi.DwmFlush()
            with mss.MSS() as grabber:
                raw = grabber.grab({"left": left, "top": top, "width": right - left, "height": bottom - top})
        finally:
            self.show("unhide", None)
        image = Image.frombytes("RGB", raw.size, raw.bgra, "raw", "BGRX")
        brush = ImageDraw.Draw(image)
        for hwnd in windows():
            if exe_of(hwnd) in VAULTS and not win32gui.IsIconic(hwnd):
                x1, y1, x2, y2 = win32gui.GetWindowRect(hwnd)
                brush.rectangle((x1 - left, y1 - top, x2 - left, y2 - top), fill="black")
        return image, (left, top, right - left, bottom - top)

    def pack(self, image, view, room=0):
        self.view, self.shot = view, eyes.fit(*image.size, room) if room else eyes.within(*image.size)
        out = io.BytesIO()
        (image if self.shot == image.size else image.resize(self.shot, Image.LANCZOS)).save(out, "JPEG", quality=75)
        return base64.b64encode(out.getvalue()).decode()
