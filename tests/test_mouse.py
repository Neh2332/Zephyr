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


RED, GREEN, BLUE = (54, 38, 206), (106, 219, 75), (209, 135, 43)


def flat_frame(color, size=(60, 60)):
    import numpy as np
    return np.full((*size, 3), color, np.uint8)


def watch(eye, *scenes):
    told, now = [], 0.0
    for color, seconds in scenes:
        for _ in range(round(seconds / 0.01)):
            now += 0.01
            if said := eye.see(flat_frame(color), now):
                told.append((said, round(now, 2)))
    return told


@pytest.mark.parametrize("cue", ["green", "change"])
def test_a_signal_is_answered_on_the_first_frame_and_screens_between_rounds_are_passed(cue):
    import reflex
    eye = reflex.SpotCue(cue)
    told = watch(eye, (RED, 2), (GREEN, 0.05), (BLUE, 1), (RED, 3), (GREEN, 0.05), (RED, 2), (GREEN, 0.05))
    assert [said for said, _ in told] == ["act", "next", "act", "act"] and told[0][1] == 2.01 and told[2][1] == 6.06


def test_other_colors_are_never_taken_for_the_signal():
    import reflex
    assert watch(reflex.SpotCue("green"), (BLUE, 1), (RED, 2), ((0, 200, 255), 1), ((200, 200, 200), 1)) == []


def test_something_new_is_found_anywhere_but_what_was_there_is_not():
    import reflex
    eye, frame = reflex.AnyCue("red", [(0, 0, 90, 90)]), flat_frame((255, 255, 255), (600, 900))
    frame[500:560, 700:800] = RED
    assert eye.see(frame, 0) == ""
    frame = frame.copy()
    frame[10:60, 10:60] = RED
    assert eye.see(frame, 0.01) == ""
    frame = frame.copy()
    frame[200:240, 300:340] = RED
    assert eye.see(frame, 0.02) == "act" and abs(eye.spot[0] - 320) < 6 and abs(eye.spot[1] - 220) < 6
    assert eye.see(frame, 0.03) == ""


def test_the_react_step_is_read():
    assert parse_step("react 12 green click 5") == {"do": "react", "id": 12, "cue": "green", "text": "", "count": 5}
    assert parse_step("react 40,50 grey key space 3") == {"do": "react", "x": 40, "y": 50, "cue": "gray", "text": "space", "count": 3}
    assert parse_step("react any change click") == {"do": "react", "cue": "change", "text": "", "count": 1}
    for wrong in ("react 12 shiny click", "react 12 green", "react 12 green key"):
        with pytest.raises(ValueError):
            parse_step(wrong)


def test_a_risky_button_is_still_asked_about_before_reacting(monkeypatch):
    import pc
    asked = []
    made = pc.PC(lambda *_: None, lambda what, detail="": asked.append(what))
    made.shield.begin("click buy now as soon as it turns green")
    monkeypatch.setattr(pc, "exe_of", lambda _: "firefox.exe")
    with pytest.raises(PermissionError):
        made.weigh_reaction("Buy now", "", 0)
    assert len(asked) == 1


def test_words_that_came_up_are_remembered_exactly(monkeypatch):
    import random
    import pc
    made, told = pc.PC(lambda *_: None, lambda *_: True), []
    pool, dice = [f"word{n}" for n in range(60)], random.Random(4)
    order = [dice.choice(pool) for _ in range(300)]

    def scan(*_):
        at = len(told)
        texts = [("text", f"Score {at}", (0, 0, 90, 20)), *([("text", order[at], (400, 200, 500, 240)), ("button", "SEEN", (380, 300, 440, 330)), ("button", "NEW", (460, 300, 520, 330))] if at < len(order) else [("text", "Game over", (400, 60, 500, 90))])]
        return {n: pc.Element(kind, name, "", "", rect, name) for n, (kind, name, rect) in enumerate(texts)}
    clock = iter(range(10**6))
    monkeypatch.setattr(pc.time, "monotonic", lambda: next(clock) * 0.2)
    for name, value in {"scan": scan, "guard": lambda: 1, "front": lambda: 1, "weigh_reaction": lambda *_: None, "hand_back": lambda _: None, "pause": lambda _: None, "use": lambda item, *_: told.append(item) or True}.items():
        monkeypatch.setattr(made, name, value)
    made.elements = scan()
    made.do_recall(parse_step("recall 1 2 3"))
    assert told == ["SEEN" if word in order[:at] else "NEW" for at, word in enumerate(order)]
    assert made.remarks == ["Answered 300."] and not made.past


def test_text_that_returns_is_marked(monkeypatch):
    import pc
    made, words = pc.PC(lambda *_: None, lambda *_: True), []
    monkeypatch.setattr(made, "scan", lambda *_: {**{n: pc.Element("button", f"B{n}", "", "", (n, 0, n + 9, 9), None) for n in range(12)}, "w": pc.Element("text", words[-1], "", "", (0, 50, 90, 70), None)})
    for name, value in {"others": lambda: [], "headline": lambda: "Window", "locked": lambda: False, "unlabelled": lambda _: {}, "saw": lambda _: None}.items():
        monkeypatch.setattr(made, name, value)
    seen = []
    for word in ("apple", "pear", "plum", "apple"):
        words.append(word)
        seen.append("\n".join(made.read_elements()))
    assert "(shown before)" not in "".join(seen[:3]) and "apple (shown before)" in seen[3]


@pytest.mark.parametrize("said,which", [("do the verbal memory test", "recall"), ("have you seen it before or is it new", "recall"), ("do the reaction test", "react"), ("click as soon as it turns green", "react")])
def test_quick_and_memory_tasks_get_one_hint(said, which):
    told = set()
    assert f"{which}" in skills.tip(said, "Window: Page", told) and which in told
    assert not skills.tip(said, "Window: Page", told) and not skills.tip("open notepad", "Window: Page", set())


def test_pictures_that_came_up_are_known_again():
    import numpy as np
    import reflex
    made, faces = np.random.default_rng(3), reflex.Faces()
    tiles = [np.kron(made.integers(0, 255, (4, 4, 3)), np.ones((24, 24, 1))).astype(np.uint8) for _ in range(12)]
    order = [0, 1, 0, 2, 3, 1, *range(12), 5]
    names = [(faces.name(tiles[at]), faces.name(np.clip(tiles[at].astype(int) + 2, 0, 255).astype(np.uint8)))[1] for at in order]
    assert len(set(names)) == 12 and all((names[a] == names[b]) == (order[a] == order[b]) for a in range(len(order)) for b in range(len(order)))
    assert faces.name(np.full((96, 96, 3), 200, np.uint8)) == faces.name(np.full((96, 96, 3), 200, np.uint8)) == ""


def test_numbers_and_letters_are_put_in_order():
    import pc
    at = lambda name, x, tall=40: pc.Element("button", name, "", "", (x, 0, x + 40, tall), None)
    found = [at("3", 0), at("1", 50), at("12", 400, 20), at("2", 100), at("4", 150), at("Go", 200), at("2", 300, 20)]
    assert [e.name for e in pc.in_order(found)] == ["1", "2", "3", "4"]
    assert [e.name for e in pc.in_order([at("C", 0), at("A", 50), at("B", 90)])] == ["A", "B", "C"]
    assert pc.in_order([at("1", 0), at("2", 50)]) == []


def test_only_a_new_button_moves_on_never_an_ad(monkeypatch):
    import pc
    made, pressed = pc.PC(lambda *_: None, lambda *_: True), []
    for name, value in {"weigh_reaction": lambda *_: None, "press_now": pressed.append, "pause": lambda _: None}.items():
        monkeypatch.setattr(made, name, value)
    one = lambda kind, name, x: pc.Element(kind, name, "", "", (x, 0, x + 40, 20), None)
    ad, link, real = one("button", "Continue", 0), one("link", "Next", 50), one("button", "Continue", 100)
    assert not made.onward([ad, link], 1, {("Continue", ad.rect)}) and made.onward([ad, link, real], 1, {("Continue", ad.rect)})
    assert pressed == [real]


def test_what_showed_and_went_away_is_typed_back_every_round(monkeypatch):
    import pc
    made, typed, spot = pc.PC(lambda *_: None, lambda *_: True), [], {"n": 0, "ad": 0}
    one = lambda kind, name, tall=20: pc.Element(kind, name, "", "", (0, 0, 90, tall), None)
    numbers = ["7", "42", "905"]

    def scan(*_):
        level, page = divmod(spot["n"], 3)
        if level >= len(numbers):
            return {"t": one("text", "Finished")}
        page = [[one("text", numbers[level], 80), one("text", "Get ready")], [one("edit", "Answer"), one("text", "What was it?")], [one("text", "Level done"), one("button", "NEXT")]][page]
        spot["n"] += page[0].name == numbers[level] and spot["ad"] > 1
        spot["ad"] += 1
        return dict(enumerate(page + [one("button", "Continue", 33)] * (spot["ad"] > 1)))
    clock = iter(range(10**6))
    monkeypatch.setattr(pc.time, "monotonic", lambda: next(clock) * 0.2)

    def step(it):
        spot["n"] += getattr(it, "name", "") != "Continue"
    for name, value in {"scan": scan, "guard": lambda: 1, "weigh_reaction": lambda *_: None, "pause": lambda _: None, "press_now": step, "do_fill": lambda action: typed.append(action["text"]), "do_key": step}.items():
        monkeypatch.setattr(made, name, value)
    made.do_repeat(parse_step("repeat"))
    assert typed == numbers and made.remarks == ["Wrote back 3."]
    monkeypatch.setattr(made, "scan", lambda *_: {"b": one("edit", "Answer")})
    began = pc.time.monotonic()
    with pytest.raises(RuntimeError, match="already up"):
        made.do_repeat(parse_step("repeat"))
    assert pc.time.monotonic() - began < 10
