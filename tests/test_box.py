from types import SimpleNamespace

import pytest

import commands
import monitors
from pc import parse_step


@pytest.mark.parametrize("said, where", [
    ("Move Zephyr into the middle of my screen", ("middle", "")), ("move yourself to the bottom right corner", ("bottom right", "")), ("Can you put the box in the center of my left monitor?", ("middle", "left")), ("move the bar to the top", ("top", "")),
    ("move Zephyr to my left monitor", "left"),
])
def test_the_box_goes_where_you_say(said, where):
    assert commands.match(said, {})[:2] == ("place", where)


def test_claude_can_move_the_box():
    assert parse_step("move Zephyr to middle") == {"do": "bar", "to": ("middle", "")}
    assert parse_step("move Zephyr to left") == {"do": "bar", "to": "left"}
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
