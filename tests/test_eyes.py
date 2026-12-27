import math

import pytest
from PIL import Image, ImageDraw, ImageFont

import brain
import eyes
from pc import PC, Element

SKY = "#26303a"


def blank(size=(1920, 1080), colour=SKY):
    image = Image.new("RGB", size, colour)
    return image, ImageDraw.Draw(image)


@pytest.fixture
def canvas(monkeypatch):
    image, brush = blank()
    brush.ellipse((400, 500, 480, 580), fill="red")
    brush.ellipse((900, 500, 980, 580), fill="blue")
    brush.text((820, 200), "New game", fill="white", font=ImageFont.truetype("segoeui.ttf", 40))
    made = PC(lambda *_: None, lambda *_: True)
    made.world, made.hwnd = image, 7
    monkeypatch.setattr("pc.exe_of", lambda hwnd: "game.exe")
    monkeypatch.setattr("pc.win32gui.GetWindowText", lambda hwnd: "Game")
    for name, value in {"headline": "Window: Game", "others": [], "locked": False, "corner": (100, 50), "here": 7, "scan": {}}.items():
        monkeypatch.setattr(made, name, lambda value=value: value)
    monkeypatch.setattr(made, "portrait", lambda hwnd: made.world)
    monkeypatch.setattr(made, "capture", lambda whole="": (made.world, (100, 50, 1920, 1080)))
    return made


@pytest.mark.parametrize("width, height", [(1920, 1080), (1920, 1032), (3840, 2160), (800, 600), (640, 364), (3840, 300), (300, 2400), (41, 41)])
def test_a_picture_never_costs_more_than_its_room(width, height):
    for room in (eyes.usual(width, height), 600, 300, 40):
        size = eyes.fit(width, height, room)
        assert eyes.tiles(*size) <= room and max(size) <= eyes.LONGEST
        assert size[0] <= width and size[1] <= height
        assert max(size) < 60 or math.isclose(size[0] / size[1], width / height, rel_tol=0.05)


def test_a_full_picture_costs_what_it_did():
    assert eyes.usual(1920, 1080) == 1196 and eyes.within(1920, 1080) == (1280, 720)


def test_a_close_up_stays_inside_the_window():
    for spot in ((0, 0), (1919, 1079), (960, 540)):
        left, top, right, bottom = eyes.around(spot, (0, 0, 1920, 1080))
        assert left >= 0 and top >= 0 and right <= 1920 and bottom <= 1080 and (right - left, bottom - top) == (640, 364)
    assert eyes.around((5, 5), (0, 0, 300, 200)) == (0, 0, 300, 200)


def test_only_the_changed_part_is_found():
    before, _ = blank((800, 600))
    after, brush = blank((800, 600))
    assert eyes.changed_part(before, after) is None
    brush.rectangle((100, 100, 140, 140), fill="white")
    assert eyes.changed_part(before, after) == (76, 76, 165, 165)
    brush.rectangle((10, 10, 780, 580), fill="white")
    assert eyes.changed_part(before, after) == (0, 0, 800, 600)


def test_shapes_get_a_colour_and_a_place():
    image, brush = blank()
    wanted = {}
    for place, (name, colour) in enumerate((("red", "red"), ("blue", "blue"), ("yellow", "yellow"), ("white", "white"), ("orange", "orange"))):
        x = 200 + 160 * place
        brush.ellipse((x, 300, x + 80, 380), fill=colour)
        brush.rectangle((x, 600, x + 60, 660), fill=colour)
        wanted[f"{name} circle"], wanted[f"{name} square"] = (x + 40, 340), (x + 30, 630)
    found = dict(eyes.shapes(image))
    assert set(found) == set(wanted)
    for name, (x, y) in wanted.items():
        left, top, right, bottom = found[name]
        assert abs((left + right) / 2 - x) <= 2 and abs((top + bottom) / 2 - y) <= 2


def test_things_already_listed_are_not_found_twice():
    image, brush = blank()
    brush.ellipse((300, 300, 380, 380), fill="red")
    assert eyes.shapes(image) and not eyes.shapes(image, [(290, 290, 390, 390)])


def test_a_photo_full_of_detail_names_nothing():
    image, brush = blank()
    for x in range(40, 1880, 60):
        for y in range(40, 1040, 60):
            brush.ellipse((x, y, x + 30, y + 30), fill="white")
    assert eyes.shapes(image) == []


def test_words_with_a_gap_are_apart():
    line = [("New", (0, 0, 40, 20)), ("game", (46, 0, 100, 20)), ("Quit", (300, 0, 340, 20))]
    assert eyes.phrases(line) == [("New game", (0, 0, 100, 20)), ("Quit", (300, 0, 340, 20))]


def test_a_bare_window_is_read_off_the_picture(canvas):
    listed = "\n".join(canvas.read_elements())
    assert "New game" in listed and "red circle" in listed and "blue circle" in listed
    number = next(n for n, e in canvas.elements.items() if e.name == "red circle")
    canvas.guard = lambda: 7
    spot, item, kind, name = canvas.target({"id": number})
    assert item is None and kind == "shape" and abs(spot[0] - 540) <= 2 and abs(spot[1] - 590) <= 2
    assert "No visible change." in canvas.read_elements()


def test_a_full_window_is_left_alone(canvas, monkeypatch):
    many = {n: Element("button", f"Button {n}", "", "", (n * 50, 0, n * 50 + 40, 30), None) for n in range(12)}
    monkeypatch.setattr(canvas, "scan", lambda: many)
    monkeypatch.setattr(canvas, "portrait", lambda hwnd: pytest.fail("no picture was needed"))
    canvas.read_elements()
    assert not canvas.seen


def test_words_in_a_picture_keep_a_risky_spot_risky(canvas):
    canvas.world, brush = blank()
    brush.text((820, 200), "Delete everything", fill="white", font=ImageFont.truetype("segoeui.ttf", 40))
    canvas.read_elements()
    rect = next(iter(canvas.seen.values())).rect
    assert canvas.read_spot(((rect[0] + rect[2]) // 2, (rect[1] + rect[3]) // 2))[3] == "Delete everything"
    assert canvas.read_spot((0, 0)) == ((0, 0), None, "", "")


def test_the_guard_hears_what_is_read_off_a_picture(canvas, monkeypatch):
    heard = []
    monkeypatch.setattr(canvas.shield, "saw", lambda place, text: heard.append(text))
    canvas.read_elements()
    assert "New game" in heard[0]


def test_a_password_manager_is_never_read(canvas, monkeypatch):
    monkeypatch.setattr(canvas, "locked", lambda: True)
    monkeypatch.setattr(canvas, "portrait", lambda hwnd: pytest.fail("that window is private"))
    assert "hidden" in canvas.read_elements()[-1] and not canvas.seen


def test_find_reads_the_picture_when_the_list_has_nothing(canvas, monkeypatch):
    many = {n: Element("button", f"Button {n}", "", "", (n * 50, 0, n * 50 + 40, 30), None) for n in range(12)}
    monkeypatch.setattr(canvas, "scan", lambda: many)
    assert "word 13 New game" in "\n".join(canvas.read_elements("new game"))
    assert canvas.elements[13].name == "New game"


def test_words_and_picture_together_cost_no_more(canvas):
    listed = canvas.read_elements()
    lines, data = canvas.picture("window")
    words = sum(eyes.tokens(e.name) + 3 for e in canvas.seen.values())
    assert data and listed and eyes.tiles(*canvas.shot) + words <= eyes.usual(1920, 1080)


def test_the_same_picture_is_not_sent_twice(canvas):
    canvas.read_elements()
    canvas.picture("window")
    assert canvas.picture("window") == (["The picture is the same as the last shot."], "")
    canvas.world = canvas.world.copy()
    ImageDraw.Draw(canvas.world).ellipse((1500, 800, 1560, 860), fill="green")
    lines, data = canvas.picture("window")
    assert data and "only the part" in lines[-1] and eyes.tiles(*canvas.shot) < 60
    x, y = canvas.shot[0] // 2, canvas.shot[1] // 2
    spot = canvas.point({"x": x, "y": y})
    assert abs(spot[0] - 1630) <= 3 and abs(spot[1] - 880) <= 3


def test_a_close_up_maps_back_to_the_screen(canvas):
    canvas.read_elements()
    number = next(n for n, e in canvas.elements.items() if e.name == "blue circle")
    lines, _ = canvas.picture(f"near {number}")
    assert "close-up" in lines[-1] and eyes.tiles(*canvas.shot) <= 299
    spot = canvas.point({"x": canvas.shot[0] // 2, "y": canvas.shot[1] // 2})
    assert abs(spot[0] - 1040) <= 2 and abs(spot[1] - 590) <= 2


def test_a_named_corner_is_all_that_is_sent(canvas):
    lines, _ = canvas.picture("screen", "what is that thing in the bottom right corner")
    assert "bottom right of the screen" in lines[-1] and eyes.tiles(*canvas.shot) < 1196
    left, top, _, _ = canvas.view
    assert left > 900 and top > 500


def test_a_picture_is_skipped_when_the_words_were_read(canvas, monkeypatch, tmp_path):
    made = brain.Brain(canvas, lambda *_: None, lambda *_: "", tmp_path)
    monkeypatch.setattr(canvas, "names_other_app", lambda request: False)
    assert len(made.first_look("start a new game")) == 1
    assert len(made.first_look("carry on with it")) == 2
    canvas.pictured = None
    assert len(made.first_look("what does the red circle look like")) == 2
    canvas.pictured = None
    assert len(made.first_look("click the red circle")) == 1


def test_the_instructions_have_not_grown():
    assert len(brain.PROMPT) <= 5575
