import heapq
import math
import re
from collections import deque

import numpy as np

SYMBOLS = "H He Li Be B C N O F Ne Na Mg Al Si P S Cl Ar K Ca Sc Ti V Cr Mn Fe Co Ni Cu Zn Ga Ge As Se Br Kr Rb Sr Y Zr Nb Mo Tc Ru Rh Pd Ag Cd In Sn Sb Te I Xe Cs Ba La Ce Pr Nd Pm Sm Eu Gd Tb Dy Ho Er Tm Yb Lu Hf Ta W Re Os Ir Pt Au Hg Tl Pb Bi Po At Rn Fr Ra Ac Th Pa U Np Pu Am Cm Bk Cf Es Fm Md No Lr Rf Db Sg Bh Hs Mt Ds Rg Cn Nh Fl Mc Lv Ts Og".split()
ATOMS = {symbol: number for number, symbol in enumerate(SYMBOLS, 1)}
ROMAN = {"I": 1, "V": 5, "X": 10, "L": 50, "C": 100, "D": 500, "M": 1000}
LINES = [(0, 1, 2), (3, 4, 5), (6, 7, 8), (0, 3, 6), (1, 4, 7), (2, 5, 8), (0, 4, 8), (2, 4, 6)]
FLOOR, CELL = 40, 3


def rows_of(text):
    return [row.split() if " " in row.strip() else list(row.strip()) for row in re.split(r"[/\n]", text) if row.strip()]


def roman(letters):
    values = [ROMAN[letter] for letter in letters]
    return sum(-value if any(value < later for later in values[at + 1:at + 2]) else value for at, value in enumerate(values))


def count(text):
    digits = [int(c) for c in text if c.isdecimal()]
    numerals = re.findall(r"[IVXLCDM]+", text)
    atoms = re.findall("|".join(sorted(ATOMS, key=len, reverse=True)), text)
    parts = [f"{len(text)} characters", f"{len(text.split())} words", f"{sum(c.isupper() for c in text)} capitals", f"{sum(c.lower() in 'aeiou' for c in text)} vowels"]
    parts.append(f"digits add to {sum(digits)}")
    if numerals:
        values = [roman(one) for one in numerals]
        parts.append(f"Roman numerals {', '.join(f'{one}={value}' for one, value in zip(numerals, values))} multiply to {math.prod(values)}")
    if atoms:
        parts.append(f"elements {' '.join(atoms)} add to {sum(ATOMS[one] for one in atoms)}")
    return ", ".join(parts)


def sudoku(text):
    grid = [0 if cell in "0._-" else int(cell) for row in rows_of(text) for cell in row]
    if len(grid) != 81:
        raise ValueError(f"A sudoku has 81 cells, not {len(grid)}. Write 9 rows with 0 for a blank")
    near = [{other for other in range(81) if other != at and (other // 9 == at // 9 or other % 9 == at % 9 or (other // 27, other % 9 // 3) == (at // 27, at % 9 // 3))} for at in range(81)]
    if any(grid[at] and any(grid[at] == grid[other] for other in near[at]) for at in range(81)):
        raise ValueError("The same number is twice in a row, column or box, so a cell was misread")

    def fill():
        best = min(((at, {*range(1, 10)} - {grid[other] for other in near[at]}) for at in range(81) if not grid[at]), key=lambda one: len(one[1]), default=None)
        if not best:
            return True
        for value in sorted(best[1]):
            grid[best[0]] = value
            if fill():
                return True
        grid[best[0]] = 0
        return False
    if not fill():
        raise ValueError("That sudoku has no answer, so a cell was misread")
    return " / ".join("".join(map(str, grid[at:at + 9])) for at in range(0, 81, 9))


def words(text):
    letters, _, wanted = text.partition("|")
    grid = [[cell.lower() for cell in row] for row in rows_of(letters)]
    found = []
    for word in re.findall(r"[^\W\d_]+", wanted.lower()):
        spots = ((y, x, dy, dx) for y, row in enumerate(grid) for x in range(len(row)) for dy in (-1, 0, 1) for dx in (-1, 0, 1) if dy or dx)
        at = next(((y, x, y + dy * (len(word) - 1), x + dx * (len(word) - 1)) for y, x, dy, dx in spots if all(0 <= y + dy * n < len(grid) and 0 <= x + dx * n < len(grid[y + dy * n]) and grid[y + dy * n][x + dx * n] == letter for n, letter in enumerate(word))), None)
        found.append(f"{word}: row {at[0] + 1} column {at[1] + 1} to row {at[2] + 1} column {at[3] + 1}" if at else f"{word}: not there")
    if not found:
        raise ValueError("Write the rows of letters, then |, then the words")
    return "; ".join(found)


def slide(text):
    rows = rows_of(text)
    wide, start = len(rows[0]) if rows else 0, tuple(0 if cell in "0._-" else int(cell) for row in rows for cell in row)
    if wide < 2 or any(len(row) != wide for row in rows) or sorted(start) != list(range(len(start))):
        raise ValueError("Write every row, with each number once and 0 for the gap")
    goal, order = (*range(1, len(start)), 0), [tile for tile in start if tile]
    swaps = sum(one > other for at, one in enumerate(order) for other in order[at + 1:])
    if (swaps + (0 if wide % 2 else len(rows) - 1 - start.index(0) // wide)) % 2:
        raise ValueError("Those tiles can't be put in order, so one was misread")
    away = lambda tiles: sum(abs(at // wide - (tile - 1) // wide) + abs(at % wide - (tile - 1) % wide) for at, tile in enumerate(tiles) if tile)
    weight, came, waiting = 1 if len(start) <= 9 else 3, {start: (None, 0, 0)}, [(away(start), start)]
    while waiting:
        tiles = heapq.heappop(waiting)[1]
        if tiles == goal:
            break
        if len(came) > 600000:
            raise ValueError("That one takes too long to work out")
        gap, steps = tiles.index(0), came[tiles][2] + 1
        for at in (gap - wide, gap + wide, *((gap - 1,) if gap % wide else ()), *((gap + 1,) if gap % wide < wide - 1 else ())):
            if 0 <= at < len(tiles):
                new = list(tiles)
                new[gap], new[at] = new[at], 0
                new = tuple(new)
                if new not in came or steps < came[new][2]:
                    came[new] = tiles, tiles[at], steps
                    heapq.heappush(waiting, (steps + weight * away(new), new))
    moves, tiles = [], goal
    while came[tiles][0]:
        moves.append(str(came[tiles][1]))
        tiles = came[tiles][0]
    return f"Click tiles in this order: {' '.join(reversed(moves))}" if moves else "It is already in order"


def crosses(text):
    board, _, me = text.partition("|")
    cells, me = ["" if cell in "._-0123456789" else cell.lower() for row in rows_of(board) for cell in row], me.strip().lower() or "x"
    if len(cells) != 9 or me not in ("x", "o") or not {*cells} <= {"", "x", "o"}:
        raise ValueError("Write 3 rows with . for an empty cell, then | and x or o for your side")
    them = "o" if me == "x" else "x"

    def worth(turn, depth):
        if any(cells[a] and cells[a] == cells[b] == cells[c] for a, b, c in LINES):
            return (depth - 10 if turn == me else 10 - depth), None
        free = [at for at in range(9) if not cells[at]]
        if not free:
            return 0, None
        scores = []
        for at in free:
            cells[at] = turn
            scores.append((worth(them if turn == me else me, depth + 1)[0], at))
            cells[at] = ""
        return (max if turn == me else min)(scores, key=lambda one: one[0])
    best = worth(me, 0)[1]
    return "The game is over" if best is None else f"Play row {best // 3 + 1} column {best % 3 + 1}"


KINDS = {"count": count, "sudoku": sudoku, "words": words, "slide": slide, "crosses": crosses}


def shapes(text):
    strokes = []
    for part in filter(None, (one.strip() for one in text.split(";"))):
        kind, *rest = re.sub(r"\s*,\s*", ",", part.lower()).split()
        size = {"circle": 1, "oval": 2}.get(kind)
        if size and len(rest) == size + 1 and all(one.replace(".", "", 1).isdigit() for one in rest[1:]):
            strokes.append((kind, rest[:1], [float(one) for one in rest[1:]] * (2 // size)))
        elif kind == "line" and len(rest) > 1:
            strokes.append((kind, rest, None))
        else:
            raise ValueError("Write it like: trace circle X,Y RADIUS; oval X,Y WIDE TALL; line X,Y X,Y X,Y")
    if not strokes or len(strokes) > 200:
        raise ValueError("Give between 1 and 200 shapes")
    return strokes


def around(middle, wide, tall):
    many = max(24, int(math.pi * (wide + tall) / 5))
    return [(middle[0] + wide * math.sin(2 * math.pi * at / many), middle[1] - tall * math.cos(2 * math.pi * at / many)) for at in range(many + 2)]


def along(points, step=5):
    path = [points[0]]
    for one, other in zip(points, points[1:]):
        parts = max(1, round(math.dist(one, other) / step))
        path += [(one[0] + (other[0] - one[0]) * at / parts, one[1] + (other[1] - one[1]) * at / parts) for at in range(1, parts + 1)]
    return path


def way(frame, start, end):
    small = frame[::CELL, ::CELL, :3].astype(np.int16)
    first, last = ((spot[1] // CELL, spot[0] // CELL) for spot in (start, end))
    close = np.concatenate([small[max(0, y - 14):y + 15, max(0, x - 14):x + 15].reshape(-1, 3) for y, x in (first, last)])
    colors, many = np.unique(close >> 4, axis=0, return_counts=True)
    floor = np.median(close[(close >> 4 == colors[many.argmax()]).all(axis=1)], axis=0)
    marks = [np.abs(small - color).max(axis=2) < FLOOR for color in (floor, small[first], small[last])]
    free = marks[0] | marks[1] | marks[2]
    layers = [free]
    for _ in range(5):
        room = np.pad(layers[-1], 1)
        layers.append(room[1:-1, 1:-1] & room[:-2, 1:-1] & room[2:, 1:-1] & room[1:-1, :-2] & room[1:-1, 2:])
    ends = np.zeros_like(free)
    for y, x in (first, last):
        ends[max(0, y - 5):y + 6, max(0, x - 5):x + 6] = True
    for layer in reversed(layers):
        open_, came, edge = layer | free & ends, {first: None}, deque([first])
        while edge and last not in came:
            y, x = edge.popleft()
            for spot in ((y - 1, x), (y + 1, x), (y, x - 1), (y, x + 1)):
                if 0 <= spot[0] < open_.shape[0] and 0 <= spot[1] < open_.shape[1] and spot not in came and open_[spot]:
                    came[spot] = y, x
                    edge.append(spot)
        if last in came:
            path, spot = [], last
            while spot:
                path.append((spot[1] * CELL + 1, spot[0] * CELL + 1))
                spot = came[spot]
            return path[::-1]
    raise ValueError("I can't find a way through between those two points")
