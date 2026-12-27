import time

import pytest

import brain
import pc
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
