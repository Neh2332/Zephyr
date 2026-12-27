import ctypes
import logging
import re
from collections import namedtuple
from concurrent.futures import ThreadPoolExecutor
from ctypes import wintypes

import comtypes
import win32con
import win32gui
from comtypes import COMMETHOD, GUID, HRESULT

import monitors

Session = namedtuple("Session", "place app title playing current")
PLAYING, PAUSED = 4, 5
WHOLE = r"(?:full ?-?screen|fullscreen)"
STEPS = {
    "play": ("playing", True), "resume": ("playing", True), "pause": ("playing", False), "full screen": ("full", True), "fullscreen": ("full", True),
    "exit full screen": ("full", False), "exit fullscreen": ("full", False), "mute": ("mute", True), "unmute": ("mute", False), "show desktop": ("desktop", True),
}
SAYS = {("playing", True): "play", ("playing", False): "pause", ("full", True): "full screen", ("full", False): "exit full screen", ("mute", True): "mute", ("mute", False): "unmute", ("desktop", True): "show desktop"}
NOW = {("playing", True): "It is playing", ("playing", False): "It is paused", ("full", True): "It is full screen", ("full", False): "It is out of full screen", ("mute", True): "The sound is off", ("mute", False): "The sound is on", ("desktop", True): "The desktop is showing"}
DOING = {("playing", True): "Playing it", ("playing", False): "Pausing it", ("full", True): "Making it full screen", ("full", False): "Leaving full screen", ("mute", True): "Muting the sound", ("mute", False): "Unmuting the sound", ("desktop", True): "Showing the desktop"}
WHAT = r"(?: (?:the|this|that|my|it))?(?: youtube| netflix| spotify)?(?: (?P<what>video|clip|movie|show|episode|film|stream|music|song|track|playlist|podcast|audio))?(?: again| back up)?"
PLAY = re.compile(rf"(?:play|resume|unpause|continue playing|keep playing|hit play(?: on)?|press play(?: on)?|(?:start|continue|restart)(?= (?:\w+ )*(?:video|clip|movie|music|song|podcast)\b)){WHAT}")
PAUSE = re.compile(rf"(?:pause|hit pause(?: on)?|press pause(?: on)?|stop playing|stop(?= (?:\w+ )*(?:video|clip|movie|music|song|podcast)\b)){WHAT}")
FULL = re.compile(rf"(?:go |make |put |turn |set )?(?:it |this |that |(?:the |this |that |my )?(?:youtube )?(?:video|movie|clip|show|stream) )?(?:go )?(?:in ?to |in |on )?(?:a )?{WHOLE}(?: mode)?(?: (?:it|this|that|(?:the |this |that |my )?(?:youtube )?(?:video|movie|clip|show|stream)))?")
UNFULL = re.compile(rf"(?:(?:exit|leave|close|quit|stop|get out of|go out of|come out of|take (?:it|this|that) out of|turn off|undo) (?:the )?|un-?){WHOLE}(?: mode)?(?: (?:it|this|that|the video))?")
MUTE = re.compile(r"mute(?: (?:it|this|that|the (?:sound|volume|pc|computer)|my (?:pc|computer)|everything))?")
UNMUTE = re.compile(r"(?:unmute|turn (?:the )?sound back on)(?: (?:it|this|that|the (?:sound|volume|pc|computer)|my (?:pc|computer)|everything))?")
DESKTOP = re.compile(r"(?:show|show me|go to) (?:the |my )?desktop|minimi[sz]e (?:everything|all(?: (?:the |my )?windows)?)")
PAIRS = [(r"play|resume|start playing", r"pause|playing"), (rf"(?:enter |view |go )?{WHOLE}", rf"(?:exit|leave|close) {WHOLE}"), (r"mute", r"unmute"), (r"start", r"stop"), (r"show", r"hide"), (r"expand", r"collapse"), (r"follow", r"unfollow|following"), (r"subscribe", r"unsubscribe|subscribed"), (r"like", r"unlike|liked"), (r"save", r"unsave|saved"), (r"pin", r"unpin"), (r"lock", r"unlock"), (r"turn on", r"turn off"), (r"enable", r"disable"), (r"connect", r"disconnect"), (r"open", r"close"), (r"join", r"leave")]
BUTTON = re.compile(rf"(?:(?P<play>play|resume)|(?P<pause>pause)|(?P<leave>(?:exit|leave|close) {WHOLE})|(?P<full>(?:enter |view |go )?{WHOLE}))(?: (?:video|mode|view))?", re.I)
WATCHED = re.compile(r"\b(?:videos?|songs?|music|youtube|spotify|netflix|twitch|movies?|episodes?|clips?|podcasts?|trailers?|playlists?|streams?|tracks?|albums?)\b", re.I)
KEYS = {"f11": "full", "alt+enter": "full", "f": "full", "k": "playing", "space": "playing", "playpause": "playing"}
worker = ThreadPoolExecutor(1)


def spoken(said):
    for shape, name in ((UNFULL, "exit full screen"), (FULL, "full screen"), (PAUSE, "pause"), (PLAY, "play"), (UNMUTE, "unmute"), (MUTE, "mute"), (DESKTOP, "show desktop")):
        if found := shape.fullmatch(said):
            what = found.groupdict().get("what")
            sort = "music" if what in ("music", "song", "track", "playlist") else "video" if what else ""
            return f"{name} {sort}".strip(), {"full screen": "Full screen", "exit full screen": "Out of full screen", "play": "Playing", "pause": "Paused", "mute": "Muted", "unmute": "Sound is on", "show desktop": "Done"}[name]
    return None


def parse(step):
    said = " ".join(step.lower().split())
    name = next((name for name in sorted(STEPS, key=len, reverse=True) if said == name or name in ("play", "pause", "resume") and re.fullmatch(rf"{name}(?: the)? (?:music|video|song|it)", said)), None)
    if not name:
        return None
    what, on = STEPS[name]
    return {"do": "switch", "what": what, "on": on, "about": "music" if re.search(r"music|song", said) else ""}


def plain(name):
    return re.sub(r"\s*\([^)]*\)|\s+keyboard shortcut.*", "", name).strip().lower()


def named(name):
    found = BUTTON.fullmatch(plain(name))
    if not found:
        return None
    return ("playing", bool(found["play"])) if found["play"] or found["pause"] else ("full", bool(found["full"]))


def turned_over(before, now):
    before, now = plain(before), plain(now)
    if before == now:
        return False
    leads = lambda words, name: re.match(rf"(?:{words})\b", name)
    return any(leads(one, before) and not leads(other, before) and leads(other, now) or leads(other, before) and leads(one, now) and not leads(other, now) for one, other in PAIRS)


def claim(say, request, title=""):
    if re.search(WHOLE, request, re.I) and re.search(rf"^{WHOLE}|\b(?:is|it's|'s|now|went|made|put|set|in|exited|left|out of)\b[^.]*\b{WHOLE}", say, re.I):
        return "full", not re.search(r"\b(?:exit(?:ed)?|left|leaving|out of|no longer|not|isn't|off)\b", say, re.I)
    if not WATCHED.search(f"{request} {title}"):
        return None
    if re.search(r"\bpaused\b", say, re.I) and re.search(r"\b(?:pause|stop)\b", request, re.I):
        return "playing", False
    if re.search(r"\b(?:play|playing|watch|resume|unpause|listen|put on)\b", request, re.I) and re.search(r"^(?:now )?(?:playing|resumed|pressed play)\b|\b(?:is|it's|'s|now|started|resumed|pressed)\b[^.]*\bplay(?:ing)?\b", say, re.I) and not re.search(r"\b(?:not|isn't|won't|can't)\b", say, re.I):
        return "playing", True
    return None


def off_thread(work, *args):
    try:
        return worker.submit(work, *args).result(3)
    except Exception:
        logging.exception("Windows couldn't say what is playing")
        return None


def read_sessions():
    from winrt.windows.media.control import GlobalSystemMediaTransportControlsSessionManager as Manager
    manager = Manager.request_async().get()
    now, found = manager.get_current_session(), []
    for place, session in enumerate(manager.get_sessions()):
        status = session.get_playback_info().playback_status
        if status not in (2, 3, PLAYING, PAUSED):
            continue
        try:
            title = session.try_get_media_properties_async().get().title or ""
        except Exception:
            title = ""
        app = session.source_app_user_model_id or ""
        found.append(Session(place, app.lower(), title, status == PLAYING, bool(now) and app == now.source_app_user_model_id))
    return found


def turn(chosen, on):
    from winrt.windows.media.control import GlobalSystemMediaTransportControlsSessionManager as Manager
    listed = list(Manager.request_async().get().get_sessions())
    session = next((s for s in listed[chosen.place:] + listed if (s.source_app_user_model_id or "").lower() == chosen.app), None)
    return bool(session and (session.try_play_async() if on else session.try_pause_async()).get())


def sessions():
    return off_thread(read_sessions) or []


def steer(chosen, on):
    return off_thread(turn, chosen, on)


def fits(session, exe, window):
    stem = exe.removesuffix(".exe").lower()
    return bool(stem) and stem in session.app, bool(session.title) and session.title.lower()[:60] in window.lower()


def pick(found, on, exe, window, about="", browsers=()):
    if not found:
        return None
    online = lambda s: any(name.removesuffix(".exe") in s.app for name in browsers)
    return max(found, key=lambda s: (about == "music" and not online(s), fits(s, exe, window)[1], fits(s, exe, window)[0], s.playing != on, s.current))


def covers(hwnd):
    if not hwnd or not win32gui.IsWindow(hwnd) or win32gui.GetClassName(hwnd) in ("Progman", "WorkerW", "Shell_TrayWnd"):
        return False
    left, top, right, bottom = win32gui.GetWindowRect(hwnd)
    edge = monitors.info_of(hwnd)["Monitor"]
    framed = win32gui.GetWindowLong(hwnd, win32con.GWL_STYLE) & win32con.WS_CAPTION == win32con.WS_CAPTION
    return not framed and left <= edge[0] and top <= edge[1] and right >= edge[2] and bottom >= edge[3]


class Volume(comtypes.IUnknown):
    _iid_ = GUID("{5CDF2C82-841E-4546-9722-0CF74078229A}")
    _methods_ = [COMMETHOD([], HRESULT, name) for name in ("Watch", "Unwatch", "Channels", "SetLevel", "SetScalar", "Level", "Scalar", "SetChannelLevel", "SetChannelScalar", "ChannelLevel", "ChannelScalar")] + [
        COMMETHOD([], HRESULT, "SetMute", (["in"], wintypes.BOOL, "on"), (["in"], ctypes.POINTER(GUID), "about")),
        COMMETHOD([], HRESULT, "GetMute", (["out"], ctypes.POINTER(wintypes.BOOL), "on")),
    ]


class Speaker(comtypes.IUnknown):
    _iid_ = GUID("{D666063F-1587-4E43-81F1-B948E807363F}")
    _methods_ = [COMMETHOD([], HRESULT, "Activate", (["in"], ctypes.POINTER(GUID), "kind"), (["in"], wintypes.DWORD, "where"), (["in"], ctypes.c_void_p, "extra"), (["out"], ctypes.POINTER(ctypes.POINTER(comtypes.IUnknown)), "made"))]


class Speakers(comtypes.IUnknown):
    _iid_ = GUID("{A95664D2-9614-4F35-A746-DE8DB63617E6}")
    _methods_ = [COMMETHOD([], HRESULT, "List"), COMMETHOD([], HRESULT, "Usual", (["in"], wintypes.DWORD, "flow"), (["in"], wintypes.DWORD, "role"), (["out"], ctypes.POINTER(ctypes.POINTER(Speaker)), "found"))]


def volume():
    found = comtypes.CoCreateInstance(GUID("{BCDE0395-E52F-467C-8E3D-C4579291692E}"), Speakers, comtypes.CLSCTX_ALL)
    return found.Usual(0, 1).Activate(ctypes.byref(Volume._iid_), comtypes.CLSCTX_ALL, None).QueryInterface(Volume)


def muted():
    return bool(volume().GetMute())


def mute(on):
    volume().SetMute(on, None)
