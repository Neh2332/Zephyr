import math
import time
from contextlib import nullcontext

import comtypes
import pytest
from PIL import Image, ImageDraw

import brain
import pc
import skills
from pc import PC, parse_step


@pytest.fixture
def hands(monkeypatch):
    made = PC(lambda kind, data: shown.append((kind, data)), lambda *_: True)
    shown, made.sent = [], []
    made.shown, made.tempo = shown, 0.0
    made.view, made.shot, made.window = (0, 0, 1000, 1000), (1000, 1000), 5
    monkeypatch.setattr(pc, "exe_of", lambda _: "app.exe")
    for name, does in {"target": lambda action: (made.point(action), None, "", ""), "window_at": lambda _: (7, 5), "post": lambda hwnd, message, wparam, spot: made.sent.append((message, wparam, spot)), "guard": lambda: 5, "follow": lambda: None, "outside": lambda _: False, "borrow": nullcontext}.items():
        monkeypatch.setattr(made, name, does)
    made.keys = []
    monkeypatch.setattr(pc, "send", lambda events: made.keys.extend((event.body.key.vk, event.body.key.flags) for event in events))
    return made


@pytest.mark.parametrize("step,wanted", [
    ("drag 1 2", {"do": "drag", "id": 1, "to_id": 2}),
    ("drag 1,2 to 30,40", {"do": "drag", "x": 1, "y": 2, "to_x": 30, "to_y": 40}),
    ("drag 1,2 5,9 30,40 slow", {"do": "drag", "x": 1, "y": 2, "path": [{"x": 5, "y": 9}], "to_x": 30, "to_y": 40, "slow": True}),
    ("drag 4 5 right shift", {"do": "drag", "id": 4, "to_id": 5, "button": "right", "hold": ["shift"]}),
    ("scroll 5", {"do": "scroll", "amount": 5.0}),
    ("scroll -5 ctrl 12", {"do": "scroll", "amount": -5.0, "id": 12, "hold": ["ctrl"]}),
])
def test_steps_for_the_mouse(step, wanted):
    assert parse_step(step) == wanted


@pytest.mark.parametrize("step", ["drag 1", "drag slow 1", "drag 1 2 sideways", "drag"])
def test_a_drag_that_makes_no_sense_is_refused(step):
    with pytest.raises(ValueError):
        parse_step(step)


def test_a_curve_goes_through_every_point_and_ends_exactly(hands):
    hands.do_drag(parse_step("drag 100,100 200,300 400,100 500,300"))
    spots = [spot for message, _, spot in hands.sent if message == 0x200]
    assert hands.sent[1][0] == 0x201 and hands.sent[-1] == (0x202, 0, (500, 300))
    assert all(min(math.dist(spot, point) for spot in spots) < 25 for point in ((100, 100), (200, 300), (400, 100), (500, 300)))
    assert spots[-1] == (500, 300) and any(kind == "cursor" for kind, _ in hands.shown)


def test_a_busy_pc_never_makes_a_drag_skip_a_corner(hands, monkeypatch):
    monkeypatch.setattr(hands, "pause", lambda _: time.sleep(0.12))
    hands.do_drag(parse_step("drag 100,100 200,300 400,100 500,300"))
    spots = [spot for message, _, spot in hands.sent if message == 0x200]
    assert [spots.index(point) for point in ((200, 300), (400, 100), (500, 300))] == sorted(spots.index(point) for point in ((200, 300), (400, 100), (500, 300)))


def test_keys_held_in_a_drag_are_always_let_go(hands, monkeypatch):
    hands.do_drag(parse_step("drag 100,100 300,300 shift alt"))
    assert hands.keys == [(16, 0), (18, 0), (18, 2), (16, 2)]
    assert all(wparam & 4 for message, wparam, _ in hands.sent if message == 0x201)
    hands.keys.clear()
    monkeypatch.setattr(hands, "trace", lambda *_: (_ for _ in ()).throw(pc.Stopped("stop")))
    with pytest.raises(pc.Stopped):
        hands.do_drag(parse_step("drag 100,100 300,300 ctrl"))
    assert hands.keys == [(17, 0), (17, 2)] and hands.sent[-1][0] == 0x202


def test_a_right_drag_uses_the_right_button(hands):
    hands.do_drag(parse_step("drag 100,100 300,300 right"))
    assert hands.sent[1][0] == 0x204 and hands.sent[-1][0] == 0x205


def dots(*spots, size=8):
    image = Image.new("RGB", (91, 91), "white")
    for x, y in spots:
        ImageDraw.Draw(image).ellipse((x - size, y - size, x + size, y + size), fill="black")
    return image


def test_a_click_just_beside_a_small_icon_lands_on_it():
    across, down = pc.nearest_mark(dots((61, 45)))
    assert abs(across - 16) < 2 and abs(down) < 2


@pytest.mark.parametrize("image", [dots((45, 45)), dots(), dots((80, 80)), dots((66, 45), size=30)])
def test_a_click_is_left_alone_when_nothing_small_is_near(image):
    assert pc.nearest_mark(image) is None


class Thing:
    CachedControlType, CachedIsPassword, CachedBoundingRectangle = 50000, False, type("Box", (), {"left": 10, "top": 10, "right": 40, "bottom": 40})

    def __init__(self, name="", told="", made=""):
        self.CachedName, self.values = name, {30013: told, 30011: made}

    def GetCachedPropertyValue(self, number):
        return self.values.get(number)


@pytest.mark.parametrize("thing,wanted,name", [
    (Thing(told="Crop image"), {"crop"}, "Crop image"), (Thing(made="btnExportVideo"), {"export"}, "export video"),
    (Thing(made="btnExportVideo"), {"crop"}, None), (Thing(made="radix-83ac91ff"), {"radix"}, None), (Thing(), {"crop"}, None),
])
def test_icons_without_a_label_are_named_only_when_asked_for(hands, thing, wanted, name):
    hands.wanted, found = wanted, {}
    hands.take_in(thing, 5, (0, 0, 100, 100), found, set())
    assert [element.name for element in found.values()] == ([name] if name else [])


class Gone(Thing):
    @property
    def CachedControlType(self):
        raise comtypes.COMError(-2147220991, "gone", None)


def test_one_thing_vanishing_never_loses_the_rest(hands, monkeypatch):
    items = [Thing("Save"), Gone("Old"), Thing("Open")]
    items[2].CachedBoundingRectangle = type("Box", (), {"left": 50, "top": 10, "right": 80, "bottom": 40})
    group = type("Items", (), {"Length": 3, "GetElement": lambda self, index: items[index]})()
    root = type("Root", (), {"FindAllBuildCache": lambda *_: group})()
    api = type("Api", (), {"CreateCacheRequest": lambda _: type("Request", (), {"AddProperty": lambda *_: None})(), "ElementFromHandle": lambda *_: root, "CreatePropertyCondition": lambda *_: None})()
    client = type("Client", (), {"IUIAutomation": api, "UIAutomationCore": type("Core", (), {"TreeScope_Descendants": 4})})()
    monkeypatch.setattr(pc.auto.uiautomation._AutomationClient, "instance", lambda: client)
    monkeypatch.setattr(pc.win32gui, "GetWindowRect", lambda _: (0, 0, 100, 100))
    monkeypatch.setattr(pc, "page_of", lambda _: 0)
    monkeypatch.setattr(hands, "popups", lambda: [])
    assert [element.name for element in hands.scan(5).values()] == ["Save", "Open"]


def test_app_tips_are_short_and_said_once():
    told = set()
    assert "ctrl+b" in skills.tip("split this clip", "Window: Edit (resolve.exe)", told)
    assert not skills.tip("split this clip", "Window: Edit (resolve.exe)", told)
    assert "drag takes" in skills.tip("drag that slider slowly", "Window: Files (explorer.exe)", told)
    assert not skills.tip("open the news", "Window: Files (explorer.exe)", set())
    assert max(len(text) for _, text in skills.APPS.values()) < 160 and len(brain.PROMPT) <= 5520


def test_every_key_in_a_tip_is_one_zephyr_can_press():
    import re
    for _, text in skills.APPS.values():
        for combo in re.findall(r"\b(?:ctrl|shift|alt)\+[\w+]+", text):
            assert pc.parse_keys(combo)
