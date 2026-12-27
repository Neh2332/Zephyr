import math
import time

import numpy as np
import pytest

import pc
import puzzles
import shield
import skills
from pc import PC, parse_step


def test_exact_counts():
    told = puzzles.count("Ab1 XXV 9He")
    assert "11 characters" in told and "digits add to 10" in told and "XXV=25 multiply to 25" in told and "He" in told
    assert puzzles.roman("MCMXCIV") == 1994


def test_sudoku_is_filled_and_a_misread_one_is_noticed():
    rows = "530070000/600195000/098000060/800060003/400803001/700020006/060000280/000419005/000080079"
    done = puzzles.sudoku(rows).split(" / ")
    assert done[0] == "534678912" and done[8] == "345286179"
    with pytest.raises(ValueError, match="misread"):
        puzzles.sudoku("55" + rows[2:])
    with pytest.raises(ValueError, match="81"):
        puzzles.sudoku("123")


def test_words_are_found_in_every_direction():
    assert puzzles.words("CATX/XOXX/XXGX/TIPD | cat dog dgoc") == "cat: row 1 column 1 to row 1 column 3; dog: not there; dgoc: row 4 column 4 to row 1 column 1"
    assert puzzles.words("abc | cb") == "cb: row 1 column 3 to row 1 column 2"


@pytest.mark.parametrize("board", ["1 2 3/4 0 6/7 5 8", "8 6 7/2 5 4/3 0 1", "5 1 2 4/9 6 3 8/13 10 7 11/14 0 15 12", "14 15 8 12/10 11 9 13/2 6 5 1/3 7 4 0"])
def test_sliding_tiles_really_end_in_order(board):
    tiles, wide = [int(c) for c in board.replace("/", " ").split()], len(board.split("/")[0].split())
    began = time.monotonic()
    for tile in map(int, puzzles.slide(board).split(": ")[1].split()):
        gap, at = tiles.index(0), tiles.index(tile)
        assert abs(gap // wide - at // wide) + abs(gap % wide - at % wide) == 1
        tiles[gap], tiles[at] = tile, 0
    assert tiles == [*range(1, len(tiles)), 0] and time.monotonic() - began < 12


def test_tiles_that_cannot_be_ordered_are_noticed():
    with pytest.raises(ValueError, match="misread"):
        puzzles.slide("1 2 3/4 5 6/8 7 0")


def test_crosses_wins_blocks_and_never_loses():
    assert puzzles.crosses("XX./OO./... | x") == "Play row 1 column 3"
    assert puzzles.crosses("XX./.O./... | o") == "Play row 1 column 3"

    def lost(cells, turn):
        won = next((cells[a] for a, b, c in puzzles.LINES if cells[a] != "." and cells[a] == cells[b] == cells[c]), "")
        if won or "." not in cells:
            return won == "x"
        if turn == "o":
            row, column = (int(part) for part in puzzles.crosses(f"{cells[:3]}/{cells[3:6]}/{cells[6:]} | o").split()[2::2])
            at = row * 3 + column - 4
            return lost(cells[:at] + "o" + cells[at + 1:], "x")
        return any(lost(cells[:at] + "x" + cells[at + 1:], "o") for at in range(9) if cells[at] == ".")
    assert not lost("x........", "o") and not lost("....x....", "o")


def test_a_way_through_never_touches_a_wall():
    frame = np.full((400, 600, 4), 255, np.uint8)
    for number, x in enumerate(range(80, 560, 80)):
        frame[(0 if number % 2 else 60):(340 if number % 2 else 400), x:x + 10] = 0
    frame[190:210, 20:40] = (0, 200, 0, 255)
    path = puzzles.way(frame, (30, 200), (590, 200))
    assert path[0] == (31, 199) and abs(path[-1][0] - 590) < 4 and all(frame[y, x].max() > 100 for x, y in path)
    frame[:, 300:310] = 0
    with pytest.raises(ValueError, match="way through"):
        puzzles.way(frame, (30, 200), (590, 200))


@pytest.fixture
def hands(monkeypatch):
    made, sent = PC(lambda *_: None, lambda *_: True), []
    made.view, made.shot = (100, 50, 1600, 1200), (800, 600)
    for name, value in {"guard": lambda: 1, "window_at": lambda spot: (1, 1), "travel": lambda spot: 0, "follow": lambda: None, "check": lambda: None, "alive": lambda _: True, "pause": lambda _: None, "target": lambda spot: (made.point(spot), None, "", ""), "weigh_reaction": lambda *_: None, "post": lambda hwnd, what, flags, spot: sent.append((what, spot)), "press": lambda codes: sent.append(codes)}.items():
        monkeypatch.setattr(made, name, value)
    monkeypatch.setattr(pc, "exe_of", lambda _: "firefox.exe")
    monkeypatch.setattr(pc.time, "sleep", lambda _: None)
    return made, sent


def test_a_circle_is_round_and_closed(hands):
    made, sent = hands
    made.do_trace(parse_step("trace circle 400,300 150"))
    middle, path = made.point({"x": 400, "y": 300}), [spot for what, spot in sent if what == 0x200]
    assert all(abs(math.dist(spot, middle) - 300) < 2 for spot in path) and [what for what, _ in sent if what != 0x200] == [0x201, 0x202]
    assert max(math.dist(one, other) for one, other in zip(path, path[1:])) < 8 and min(math.dist(path[0], spot) for spot in path[-4:]) < 8


def test_shapes_are_separate_strokes(hands):
    made, sent = hands
    made.do_trace(parse_step("trace line 10,20 40, 60 90,20; oval 400,300 50 20"))
    assert [what for what, _ in sent].count(0x201) == 2
    for wrong in ("trace", "trace circle 400,300", "trace blob 1,2 3", "trace line 4,5"):
        with pytest.raises(ValueError):
            parse_step(wrong)


def test_pressing_many_times(hands, monkeypatch):
    made, sent = hands
    made.do_mash(parse_step("mash 400,300 25"))
    assert [what for what, _ in sent].count(0x201) == 25
    sent.clear()
    made.do_mash(parse_step("mash key space 7"))
    assert sent == [[32]] * 7
    sent.clear()
    seen = iter(range(100))
    monkeypatch.setattr(made, "window_at", lambda spot: (1, 1 if next(seen) < 2 else 2))
    made.do_mash(parse_step("mash 400,300 90"))
    assert [what for what, _ in sent].count(0x201) == 10 and "10 times" in made.remarks[-1]


def test_a_real_person_check_is_left_to_the_user():
    made = PC(lambda *_: None, lambda *_: True)
    for name in ("reCAPTCHA", "recaptcha challenge expires in two minutes", "Widget containing a Cloudflare security challenge", "Widget containing checkbox for hCaptcha security challenge"):
        made.elements = {1: pc.Element("document", name, "", "", (0, 0, 300, 80), None)}
        with pytest.raises(PermissionError, match="only the user"):
            made.window_at((50, 40))
    for name in ("I'm Not a Robot", "reCAPTCHA - Wikipedia", "Cloudflare dashboard"):
        assert not shield.HUMAN.fullmatch(name)


@pytest.mark.parametrize("said", ["solve this puzzle", "draw a perfect circle", "do the password game", "go through neal.fun and play it", "beat the maze", "keep clicking it", "draw the logo from memory", "play tic tac toe"])
def test_the_puzzle_hint_comes_only_when_needed(said):
    assert skills.WAYS in skills.tip(said, "Window: Firefox", set())
    assert skills.WAYS not in skills.tip("open my mail and reply to Sam", "Window: Mail", set())
