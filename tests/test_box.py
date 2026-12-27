from types import SimpleNamespace

import pytest

import commands
import monitors
import pc
from monitors import Monitor
from pc import PC, parse_step


@pytest.mark.parametrize("said, where", [
    ("Move Zephyr into the middle of my screen", ("middle", "screen")), ("move yourself to the bottom right corner", ("bottom right", "")), ("Can you put the box in the center of my left monitor?", ("middle", "left")), ("move the bar to the top", ("top", "")),
    ("move Zephyr to my left monitor", "left"), ("Oh nice. Okay, can you move yourself to the right side of my screen?", ("right", "screen")), ("No, no, move myself to the right side of my screen.", ("right", "screen")),
    ("move Zephyr to left", ("left", "")), ("move Zephyr to the left side of my web browser", ("left", "web browser")), ("move Zephyr to the right side of this window", ("right", "window")),
])
def test_the_box_goes_where_you_say(said, where):
    assert commands.match(said, {})[:2] == ("place", where)


def test_claude_can_move_the_box():
    assert parse_step("move Zephyr to middle") == {"do": "bar", "to": ("middle", "")}
    assert parse_step("move Zephyr to left") == {"do": "bar", "to": ("left", "")}
    assert parse_step("move Zephyr to left monitor")["to"] == parse_step("move Zephyr to the left monitor")["to"] == "left" and parse_step("move Zephyr to main")["to"] == "main"
    assert parse_step("move Zephyr to right side of the screen")["to"] == ("right", "screen")
    assert parse_step("move Notepad to left")["do"] == "move"


def test_spots_are_where_they_say():
    area = -1920, 0, 0, 1040
    assert monitors.spot_in("middle", area, 100) == [-960, 470] and monitors.spot_in("bottom right", area, 100) == [0, 1040] and monitors.spot_in("top", area, 100) == [-960, 0]


def test_the_pointer_carries_the_box(monkeypatch):
    import app
    from PySide6.QtCore import QPoint
    screen = SimpleNamespace(geometry=lambda: SimpleNamespace(topLeft=lambda: QPoint(0, 0)), devicePixelRatio=lambda: 1.0)
    monkeypatch.setattr(app, "QApplication", SimpleNamespace(screenAt=lambda _: screen))
    monkeypatch.setattr(app, "lively", lambda: True)
    clock, settled = [10.0], []
    monkeypatch.setattr("time.monotonic", lambda: clock[0])
    bar = SimpleNamespace(at=QPoint(900, 0), rest_at=None, carried=False, dragging=False, isVisible=lambda: True, width=lambda: 400, settle=lambda: settled.append(1))
    bar.rest_at = bar.at
    bar.pos = lambda: bar.at
    bar.move = lambda x, y: setattr(bar, "at", QPoint(x, y))
    made = SimpleNamespace(bar=bar, pointer=app.Pointer((0, 0)), rest=SimpleNamespace(stop=lambda: None, start=lambda: None), hauling=None, tick=lambda: None)
    made.grip = lambda: app.Interface.grip(made)
    app.Interface.carry_bar(made, lambda: setattr(bar, "rest_at", QPoint(900, 500)))
    assert made.pointer.goal == (1100, 44) and bar.at == QPoint(900, 0)
    seen = []
    for _ in range(100):
        clock[0] += 0.01
        made.pointer.tick()
        app.Interface.haul(made)
        seen.append((bar.at.y(), made.pointer.spot))
    assert bar.at == QPoint(900, 500) and settled and not bar.carried and made.pointer.spot[1] > 520
    assert len({y for y, _ in seen}) > 30 and all(y == 0 or abs(spot[1] - y - 44) < 1 for y, spot in seen)


@pytest.mark.parametrize("said, now", [("Now move it to the right side of the screen.", ("right", "screen")), ("Just move to the left side.", ("left", "")), ("move it to the top of the screen", ("top", "screen"))])
def test_it_still_means_the_box_right_after(said, now):
    assert commands.match(commands.still_the_box(said), {})[:2] == ("place", now)


def test_go_to_the_top_still_means_the_page():
    assert commands.match(commands.still_the_box("go to the top"), {})[1] == ["key ctrl+home"]


LEFT, MAIN = Monitor((-1920, 130, 0, 1210), (-1920, 130, 0, 1170), False, "left"), Monitor((0, 0, 1920, 1080), (0, 0, 1920, 1040), True, "right")
CHAT, BROWSER, SMALL = (-1928, 122, 8, 1178), (-8, -8, 1928, 1048), (500, 200, 1500, 900)


def lands(monkeypatch, spot, name, rects, on=MAIN):
    import bar
    from PySide6.QtCore import QRect
    screens = {m: SimpleNamespace(availableGeometry=lambda m=m: QRect(m.work[0], m.work[1], m.work[2] - m.work[0], m.work[3] - m.work[1]), geometry=lambda m=m: QRect(m.rect[0], m.rect[1], 1920, 1080), devicePixelRatio=lambda: 1.0) for m in (LEFT, MAIN)}
    monkeypatch.setattr(bar, "monitors", lambda: [LEFT, MAIN])
    monkeypatch.setattr(bar, "monitor_of", lambda _: on)
    monkeypatch.setattr(bar, "pick", lambda name, here: monitors.pick(name, here, [LEFT, MAIN]))
    put = []
    made = SimpleNamespace(winId=lambda: 1, motion=SimpleNamespace(springs={"tall": SimpleNamespace(goal=60)}), screen_of=screens.get, put=put.append)
    bar.Bar.put_at(made, spot, name, rects)
    return put[0]


def test_left_and_right_stay_on_the_monitor_the_box_is_on(monkeypatch):
    assert lands(monkeypatch, "left", "", [CHAT, BROWSER])[0] == 0
    assert lands(monkeypatch, "right", "", [CHAT, BROWSER])[0] == 1919
    assert lands(monkeypatch, "left", "", [CHAT])[0] == 0
    assert lands(monkeypatch, "left", "", [CHAT, BROWSER], on=LEFT)[0] == -1920


def test_the_box_sits_inside_a_smaller_window(monkeypatch):
    left, right = lands(monkeypatch, "left", "", [SMALL])[0], lands(monkeypatch, "right", "", [SMALL])[0]
    assert 500 < left < 1000 < right < 1500


def test_a_named_window_can_be_on_the_other_monitor(monkeypatch):
    assert lands(monkeypatch, "left", "there", [CHAT])[0] == -1920 and lands(monkeypatch, "left", "left", [])[0] == -1920


def test_every_spot_on_the_screen_is_a_different_place(monkeypatch):
    spots = ("middle", "left", "right", "top", "bottom", "top left", "top right", "bottom left", "bottom right")
    assert len({tuple(lands(monkeypatch, spot, "", [])) for spot in spots}) == len(spots)


@pytest.mark.parametrize("said, trouble", [("I'm already there", ""), ("", "Only one monitor is connected.")])
def test_moved_is_only_said_when_it_moved(said, trouble):
    def show(kind, data):
        if kind == "place":
            data[1].said, data[1].trouble = said, trouble
            data[1].done.set()
    hands = PC(show, lambda *_: True)
    with pytest.raises(ValueError, match="already there|Only one"):
        hands.do_bar({"to": ("top", "screen")})


def test_the_browser_is_found_by_that_name(monkeypatch):
    exes = {1: "t3code.exe", 2: "chrome.exe", 3: "notepad.exe", 4: "overlay.exe"}
    rects = {1: CHAT, 2: BROWSER, 3: SMALL, 4: MAIN.rect}
    monkeypatch.setattr(pc, "windows", lambda: [4, 1, 2, 3])
    monkeypatch.setattr(pc, "exe_of", exes.get)
    for name, does in {"IsIconic": lambda _: False, "GetClassName": lambda _: "App", "GetWindowRect": rects.get, "GetWindowLong": lambda w, _: 0x80 if w == 4 else 0}.items():
        monkeypatch.setattr(pc.win32gui, name, does)
    hands = PC(lambda *_: None, lambda *_: True)
    hands.hwnd = 3
    assert hands.room_for_box("left", "web browser") == ("left", "there", [BROWSER])
    assert hands.room_for_box("left", "")[2] == [SMALL, CHAT, BROWSER] and hands.room_for_box("left", "window")[2] == [SMALL]
    assert hands.room_for_box("left", "screen") == ("left", "", [])
