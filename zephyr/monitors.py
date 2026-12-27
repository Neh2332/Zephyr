import re
import time
from collections import namedtuple

import win32api
import win32con
import win32gui

Monitor = namedtuple("Monitor", "rect work main side")
NAMED = r"(?:non[- ]?main|not main|secondary|second|other|side|main|primary|left|right)"
SPOT = re.compile(r"(?:the )?(?:very |dead |exact )?(?P<spot>(?:middle|cent(?:er|re)|top|bottom|left|right)(?:[ -](?:middle|cent(?:er|re)|left|right))?)(?:[ -]hand)?(?: side| corner| edge)?(?: (?:of|on|in) (?:my |the |this |that |your )?(?P<of>.+))?", re.I)
SHOWN = r"(?:screen|monitor|display)"


def steady(read):
    for wait in (0.05, 0.2, 0.6):
        try:
            return read()
        except win32api.error:
            time.sleep(wait)
    return read()


def info_of(hwnd):
    return steady(lambda: win32api.GetMonitorInfo(win32api.MonitorFromWindow(hwnd, 2)))


def monitors():
    found = steady(lambda: sorted((win32api.GetMonitorInfo(handle) for handle, _, _ in win32api.EnumDisplayMonitors()), key=lambda m: m["Monitor"][0]))
    last = len(found) - 1
    return [Monitor(m["Monitor"], m["Work"], bool(m["Flags"] & 1), "" if not last else "left" if n == 0 else "right" if n == last else "middle") for n, m in enumerate(found)]


def spot_of(text):
    found = SPOT.fullmatch(text.strip())
    if not found:
        return None
    words = re.sub(r"cent(?:er|re)", "middle", found["spot"].lower()).replace("-", " ")
    of = (found["of"] or "").lower().strip()
    shown = re.fullmatch(rf"(?:({NAMED}) )?{SHOWN}", of)
    if shown:
        return words, shown[1] or "screen"
    return None if re.search(rf"\b{SHOWN}\b", of) else (words, "window" if of in ("window", "app", "page") else of)


def spot_in(spot, area, tall, half=0):
    left, top, right, bottom = area
    across = left + half if "left" in spot else right - half if "right" in spot else (left + right) // 2
    down = top if "top" in spot else bottom if "bottom" in spot else (top + bottom - tall) // 2
    return [across, down]


def inside_of(rect, area):
    return area[0] <= (rect[0] + rect[2]) // 2 < area[2] and area[1] <= (rect[1] + rect[3]) // 2 < area[3]


def monitor_of(hwnd, among=None):
    rect = info_of(hwnd)["Monitor"]
    among = among or monitors()
    return next((m for m in among if m.rect == rect), among[0])


def label(monitor):
    return "" if not monitor.side else f"{monitor.side}, {'main' if monitor.main else 'non-main'}"


def pick(name, current=None, among=None):
    among, name = among or monitors(), re.sub(r"[- ]", "", name.lower())
    if len(among) < 2:
        raise ValueError("Only one monitor is connected.")
    if name in ("main", "primary"):
        return next(m for m in among if m.main)
    if name in ("left", "right"):
        return among[0 if name == "left" else -1]
    if name in ("other", "side") and current:
        return next(m for m in among if m != current)
    return next(m for m in among if not m.main)


def new_rect(rect, start, end):
    left, top, right, bottom = rect
    if rect == start.rect:
        return end.rect
    wide, tall = min(right - left, end.work[2] - end.work[0]), min(bottom - top, end.work[3] - end.work[1])
    spare = [max(0, start.work[2] - start.work[0] - (right - left)), max(0, start.work[3] - start.work[1] - (bottom - top))]
    room = [end.work[2] - end.work[0] - wide, end.work[3] - end.work[1] - tall]
    share = [min(1, max(0, (left - start.work[0]) / spare[0])) if spare[0] else 0, min(1, max(0, (top - start.work[1]) / spare[1])) if spare[1] else 0]
    x, y = round(end.work[0] + room[0] * share[0]), round(end.work[1] + room[1] * share[1])
    return x, y, x + wide, y + tall


def place(hwnd, rect):
    win32gui.SetWindowPos(hwnd, 0, rect[0], rect[1], rect[2] - rect[0], rect[3] - rect[1], win32con.SWP_NOZORDER | win32con.SWP_NOACTIVATE | 0x4000)


def move_maximized(hwnd, start, end):
    flags, _, low, high, normal = win32gui.GetWindowPlacement(hwnd)
    win32gui.SetWindowPlacement(hwnd, (flags, win32con.SW_SHOWNOACTIVATE, low, high, normal))
    place(hwnd, new_rect(win32gui.GetWindowRect(hwnd), start, end))
    win32gui.ShowWindow(hwnd, win32con.SW_MAXIMIZE)
