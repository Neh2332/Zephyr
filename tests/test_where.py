import time
from types import SimpleNamespace

import pytest

import brain
import pc
from flow import Preview
from pc import PC, Element

OPEN = {1: ("chrome.exe", "Reports - Helium"), 2: ("t3 code (nightly).exe", "Garden / watering plan"), 3: ("notepad.exe", "notes - Notepad"), 4: ("windowsterminal.exe", "PowerShell")}


def box(name, kind="edit", state=""):
    return Element(kind, name, "", state, (0, 0, 200, 30), None)


@pytest.fixture
def hands(monkeypatch):
    made = PC(lambda *_: None, lambda *_: True)
    made.apps, made.hwnd, made.elements, made.open = {"T3 Code (Nightly)": "", "Notepad": "", "Google Chrome": ""}, 1, {}, dict(OPEN)
    monkeypatch.setattr(pc, "windows", lambda: list(made.open))
    monkeypatch.setattr(pc, "exe_of", lambda hwnd: made.open[hwnd][0])
    monkeypatch.setattr(pc.win32gui, "GetWindowText", lambda hwnd: made.open[hwnd][1])
    monkeypatch.setattr(pc.win32gui, "GetClassName", lambda hwnd: "Window")
    monkeypatch.setattr(pc.monitors, "monitors", lambda: [None])
    return made


def test_open_windows_are_listed_with_the_app_they_belong_to(hands):
    assert hands.others() == ["T3 Code: Garden / watering plan", "notes - Notepad", "Terminal: PowerShell"]
    assert hands.windows_named("T3 Code: Garden / watering plan") == hands.windows_named("T3 Code") == hands.windows_named("watering plan") == [2]
    hands.hwnd = 2
    assert hands.others()[0] == "Reports - Helium"


def test_context_follows_pointer_and_selection_without_copying_drafts(hands):
    hands.speech_start = time.monotonic(), 1, OPEN[1][1], (20, 10)
    pairs = [(1, box("Page", "document")), (2, box("Send", "button")), (3, box("Message @Dana", state=" (focused)")._replace(value="private draft", rect=(80, 30, 100, 60))), (4, box("Reports", "tab", " (selected)"))]
    scene = hands.scene(pairs, "Browser")
    assert "pointer at speech start: 2 Send" in scene and "focused: edit Message @Dana" in scene and "selected: tab Reports" in scene
    assert "private draft" not in hands.last_scene[1]
    hands.alive = lambda _: True
    hands.begin(again=True)
    assert "Reports" in hands.previous_scene
    hands.last_scene = time.monotonic() - 120, "old screen"
    hands.begin(again=True)
    assert not hands.previous_scene
    hands.kit.careful = True
    assert not hands.scene(pairs, "Browser") and not hands.last_scene


def test_speech_pointer_is_not_reused_after_a_tab_change(hands):
    hands.speech_start = time.monotonic(), 1, "Other page", (20, 10)
    scene = hands.scene([(1, box("Delete", "button"))], "Browser")
    assert "Other page" in scene and "Delete" not in scene


def test_live_context_is_bounded_and_preparation_does_not_act(hands):
    preview = Preview(hands)
    preview.words = "Open Notepad"
    states = iter(["first", "second", "second", "third", "fourth"])
    hands.observe = lambda: next(states)
    calls = []
    preview.stopped.wait = lambda _: calls.append(True) or (len(calls) == 5 and preview.stopped.set())
    preview.observe()
    changes, plan = preview.finish("Open Notepad.")
    assert changes == ("second", "third", "fourth")
    assert plan.app == "Notepad" and not hands.journal
    assert preview.finish("Open Calculator")[1] is None
    plan.at -= 7
    assert preview.finish("Open Notepad")[1] is None
    assert hands.predict("send it") is None and hands.predict("delete my photos") is None
    assert hands.predict("Open Notepad and then scroll down").found[1] == ["open Notepad", "scroll 6"]


def test_prediction_prioritizes_matching_tab_but_rechecks_location(hands, monkeypatch):
    hands.open[7] = ("firefox.exe", "video")
    tab = SimpleNamespace(CurrentName="Video - YouTube", GetCurrentPropertyValue=lambda _: True)
    hands.browser_tabs = lambda h, _: [tab] if h == 7 else []
    plan = hands.predict("go to YouTube")
    assert plan.tab == 7 and not hands.journal
    hands.plan = plan
    checked = []
    hands.pause = lambda _: None
    monkeypatch.setattr(pc.win32gui, "IsIconic", lambda _: False)
    hands.scan = lambda h: checked.append(h) or {1: box("Page", "document")._replace(value="https://example.org/")}
    assert not hands.reuse_tab("https://youtube.com", "") and checked == [7]


@pytest.mark.parametrize("name,host", [("Music - YouTube", "www.youtube.com"), ("Inbox - Gmail", "mail.google.com"), ("Instagram", "www.instagram.com")])
def test_open_uses_an_existing_tab_and_checks_the_site(hands, monkeypatch, name, host):
    tab = SimpleNamespace(CurrentName=name, GetCurrentPropertyValue=lambda _: False)
    hands.browser_tabs = lambda *_: [tab]
    hands.front = lambda: 1
    hands.default_browser = lambda: "chrome.exe"
    hands.pause = hands.glide_to = lambda _: None
    hands.scan = lambda _: {1: box("Page", "document")._replace(value=f"https://{host}/watch?v=123")}
    selected = []
    hands.use = lambda t, kind, n: selected.append(t) or True
    monkeypatch.setattr(pc.win32gui, "IsIconic", lambda _: False)
    monkeypatch.setattr(pc.os, "startfile", lambda *_args, **_kwargs: pytest.fail("duplicate tab"))
    hands.do_open({"text": "https://" + host.removeprefix("www.")})
    assert selected == [tab] and hands.hwnd == 1


def test_reuse_respects_browser_new_tab_deep_link_and_wrong_host(hands, monkeypatch):
    taken = []
    tab = SimpleNamespace(CurrentName="YouTube", GetCurrentPropertyValue=lambda _: False)
    current = SimpleNamespace(CurrentName="Reports", GetCurrentPropertyValue=lambda _: True)
    hands.browser_tabs = lambda *_: [current, tab]
    hands.use = lambda item, *_: taken.append(item) or True
    hands.pause = lambda _: None
    hands.scan = lambda _: {1: box("Page", "document")._replace(value="https://youtube.com.example.org/")}
    monkeypatch.setattr(pc.win32gui, "IsIconic", lambda _: False)
    assert not hands.reuse_tab("https://youtube.com/results?search_query=x", "")
    assert not hands.reuse_tab("https://youtube.com", "firefox.exe")
    hands.shield.begin("Open YouTube in a new tab")
    assert not hands.reuse_tab("https://youtube.com", "") and not taken
    hands.shield.begin("Go to YouTube")
    assert not hands.reuse_tab("https://youtube.com", "") and taken == [tab, current]


@pytest.mark.parametrize("said", ["Yeah, type this in", "write that in for me", "okay put this in, what's next", "paste it"])
def test_the_place_to_type_is_worked_out_on_the_pc(hands, said):
    assert hands.goes_to(said) == "T3 Code"
    hands.elements = {1: box("Search")}
    assert hands.goes_to(said) == "T3 Code"
    hands.elements = {1: box("Your name")}
    assert hands.goes_to(said) == ""


def test_the_last_window_typed_in_wins_until_it_is_old_or_closed(hands):
    hands.wrote = 3, "milk", time.monotonic()
    assert hands.goes_to("type this in") == "Notepad"
    hands.wrote = 3, "milk", time.monotonic() - 3600
    assert hands.goes_to("type this in") == "T3 Code"
    hands.wrote = 9, "milk", time.monotonic()
    assert hands.goes_to("type this in") == "T3 Code"
    hands.wrote = 4, "dir", time.monotonic()
    assert hands.goes_to("type this in") == "T3 Code"


def test_no_place_is_guessed_between_two_chats_or_for_other_requests(hands):
    assert hands.goes_to("what does this say") == ""
    hands.open[5] = "slack.exe", "general"
    assert hands.goes_to("type this in") == ""


class Field:
    def __init__(self):
        self.focused = 0

    def SetFocus(self):
        self.focused += 1


@pytest.mark.parametrize("hwnd, kind, names, taken", [(2, 50030, ["Ask anything", "Search threads"], 1), (2, 50004, ["Ask anything"], 0), (2, 50030, ["Ask anything", "Notes"], 0), (1, 50030, ["Ask anything"], 0)])
def test_the_cursor_goes_to_the_only_message_box(hands, monkeypatch, hwnd, kind, names, taken):
    field = Field()
    monkeypatch.setattr(pc.auto, "GetFocusedControl", lambda: type("Focused", (), {"ControlType": kind})())
    hands.scan = lambda _: {name: box(name)._replace(item=field) for name in names}
    hands.await_focus = lambda _: None
    hands.find_box(hwnd)
    assert field.focused == taken


def test_claude_is_told_where_to_type(hands, tmp_path):
    import asyncio
    made = brain.Brain(hands, lambda *_: None, lambda *_: "", tmp_path)

    async def sent(said, **more):
        return [part async for part in made.message(said, [{"type": "text", "text": "Window: Reports"}], **more)][0]["message"]["content"][0]["text"]

    assert "If they name no place, type it in T3 Code." in asyncio.run(sent("yeah type this in"))
    assert "name no place" not in asyncio.run(sent("scroll down"))
    assert "name no place" not in asyncio.run(sent("type this in", telling="Undo it"))
