import numpy as np

STEP, CLOSE = 3, 26
GLOW, DIM = 30, 18
HUES = {"red": (345, 15), "orange": (15, 45), "yellow": (45, 70), "green": (70, 170), "blue": (170, 255), "purple": (255, 295), "pink": (295, 345)}
ALSO = {"grey": "gray", "cyan": "blue", "teal": "blue", "violet": "purple", "magenta": "pink", "gold": "yellow", "lime": "green", "any": "change", "changes": "change"}
CUES = (*HUES, "white", "black", "gray", "change")
APART, SHARE, ENOUGH = 40, 0.35, 16
STEADY, RESULT, STUCK = 0.15, 0.7, 1.5


def like(frame, color):
    return (np.abs(frame[::STEP, ::STEP, :3].astype(np.int16) - color) < CLOSE).all(axis=2)


def patches(mask):
    edges = np.diff(np.pad(mask, ((0, 0), (1, 1))).astype(np.int8), axis=1)
    rows, starts = np.nonzero(edges == 1)
    runs = list(zip(rows.tolist(), starts.tolist(), (np.nonzero(edges == -1)[1] - 1).tolist()))
    boxes, home, above = [], [], 0

    def top_of(run):
        while home[run] != run:
            home[run] = home[home[run]]
            run = home[run]
        return run

    for run, (y, side, right) in enumerate(runs):
        home.append(run)
        boxes.append((side, y, right, y))
        while above < run and (runs[above][0] < y - 1 or runs[above][0] == y - 1 and runs[above][2] < side - 1):
            above += 1
        near = above
        while near < run and runs[near][0] == y - 1 and runs[near][1] <= right + 1:
            one, other = top_of(near), top_of(run)
            if one != other:
                home[other] = one
                boxes[one] = (*map(min, boxes[one][:2], boxes[other][:2]), *map(max, boxes[one][2:], boxes[other][2:]))
            near += 1
    for run in range(len(runs)):
        if home[run] == run:
            side, top, right, bottom = boxes[run]
            yield side * STEP, top * STEP, (right + 1) * STEP, (bottom + 1) * STEP


def learn(frame, spot):
    x, y = spot
    around = frame[max(0, y - 4):y + 5, max(0, x - 4):x + 5, :3].reshape(-1, 3)
    color = np.median(around, axis=0).astype(np.int16)
    holding = [p for p in patches(like(frame, color)) if p[0] - STEP <= x <= p[2] + STEP and p[1] - STEP <= y <= p[3] + STEP]
    if not holding:
        raise ValueError("There is no target at that point")
    box = min(holding, key=lambda p: (p[2] - p[0]) * (p[3] - p[1]))
    if box[2] - box[0] > 400 or box[3] - box[1] > 400:
        raise ValueError("That point is background, not a target. Give the middle of a target")
    return color, (box[2] - box[0], box[3] - box[1])


def find(frame, color, size):
    mask = like(frame, color)
    if mask.sum() > 40000:
        return []
    return [((a + c) // 2, (b + d) // 2) for a, b, c, d in patches(mask) if 0.7 * size[0] - STEP <= c - a <= 1.35 * size[0] + STEP and 0.7 * size[1] - STEP <= d - b <= 1.35 * size[1] + STEP]


def grid(frame):
    small = frame[::STEP, ::STEP, :3] >> 3
    codes = (small[..., 0].astype(np.int32) << 10) | (small[..., 1].astype(np.int32) << 5) | small[..., 2]
    values, counts = np.unique(codes, return_counts=True)
    found = []
    for value in values[np.argsort(-counts)][:12]:
        found.append([])
        for left, top, right, bottom in patches(codes == value):
            wide, tall = right - left, bottom - top
            if 36 <= wide <= 320 and 0.8 < wide / tall < 1.25:
                found[-1].append((left, top, wide, tall))
    return max([*map(laid_out, found[:8]), laid_out(sum(found, []))], key=len)


def laid_out(shapes):
    best = max(([s for s in shapes if abs(s[2] - wide) <= 2 * STEP and abs(s[3] - tall) <= 2 * STEP] for _, _, wide, tall in shapes[:12]), key=len, default=[])
    if len(best) < 4:
        return []
    size = best[0][2]
    columns, rows = (joined((s[axis] for s in best), size / 2) for axis in (0, 1))
    if len(columns) < 2 or len(rows) < 2 or len(columns) * len(rows) > 100 or len(best) < 0.5 * len(columns) * len(rows):
        return []
    return [(x, y, size) for y in rows for x in columns]


def joined(values, near):
    kept = []
    for value in sorted(values):
        if not kept or value - kept[-1] > near:
            kept.append(value)
    return kept


class Board:
    def __init__(self, frame):
        self.tiles, self.rest, self.on = grid(frame), None, set()

    def area(self):
        size = self.tiles[0][2]
        return self.tiles[0][0], self.tiles[0][1], self.tiles[-1][0] + size, self.tiles[-1][1] + size

    def follow(self, frame):
        now = grid(frame)
        if len(now) == len(self.tiles):
            self.tiles = now

    def lit(self, part):
        left, top, _, _ = self.area()
        colors = np.array([np.median(part[y - top + size // 5:y - top + size // 3, x - left + size // 5:x - left + size // 3, :3].reshape(-1, 3), axis=0) for x, y, size in self.tiles])
        if self.rest is None:
            usual = np.median(colors, axis=0)
            alike = np.abs(colors - usual).max(axis=1) < GLOW
            self.rest = np.broadcast_to(usual, colors.shape) if alike.mean() > 0.5 else colors
        change = colors - self.rest
        apart = np.abs(change - np.median(change, axis=0)).max(axis=1)
        self.on = {number for number, much in enumerate(apart) if much > (DIM if number in self.on else GLOW)}
        return self.on


def shade(frame, name):
    blue, green, red = (frame[..., at].astype(np.int16) for at in range(3))
    high, low = np.maximum(np.maximum(red, green), blue), np.minimum(np.minimum(red, green), blue)
    spread = high - low
    if name == "white":
        return low > 215
    if name == "black":
        return high < 45
    if name == "gray":
        return (spread < 25) & (low >= 45) & (high <= 215)
    vivid = (spread * 4 >= high) & (high > 50)
    spread = np.maximum(spread, 1)
    hue = np.where(high == red, (green - blue) / spread, np.where(high == green, 2 + (blue - red) / spread, 4 + (red - green) / spread)) * 60 % 360
    first, last = HUES[name]
    return vivid & ((hue >= first) & (hue < last) if first < last else (hue >= first) | (hue < last))


def differs(one, other):
    return np.abs(one.astype(np.int16) - other).max(axis=2) > APART


class Steady:
    def __init__(self):
        self.last, self.since = None, 0.0

    def held(self, frame, now):
        if self.last is None or self.last.shape != frame.shape or differs(frame, self.last).sum() >= ENOUGH:
            self.last, self.since = frame, now
        return now - self.since


class SpotCue:
    def __init__(self, cue):
        self.cue, self.rest, self.before, self.shown = cue, None, None, None
        self.steady, self.gone, self.pressed = Steady(), False, False

    def showing(self, frame):
        if self.cue != "change":
            return shade(frame, self.cue).mean() >= SHARE
        return self.rest is not None and differs(frame, self.rest).mean() >= SHARE

    def see(self, frame, now):
        frame = frame[..., :3]
        held, middle = self.steady.held(frame, now), np.median(frame.reshape(-1, 3), axis=0)
        alike = lambda color: color is not None and np.abs(middle - color).max() < APART
        on = self.showing(frame)
        if self.shown is not None:
            self.gone = self.gone or not (on if self.cue != "change" else alike(self.shown))
            if alike(self.before) and not on:
                self.shown = None
            elif not (self.cue != "change" and self.gone and on):
                if not self.pressed and held > (RESULT if self.gone else STUCK):
                    self.pressed = True
                    return "next"
                return ""
        if on:
            self.shown, self.gone, self.pressed = middle, False, False
            return "act"
        self.before = middle
        if self.rest is None and held >= STEADY:
            self.rest = frame
        return ""


class AnyCue:
    def __init__(self, cue, hidden=()):
        self.cue, self.hidden, self.base, self.steady, self.spot = cue, hidden, None, Steady(), None

    def see(self, frame, now):
        frame = frame[::STEP, ::STEP, :3]
        if self.cue == "change":
            if self.base is None:
                self.base = frame if self.steady.held(self.clear(frame.copy()), now) >= STEADY else None
                return ""
            fresh = self.clear(differs(frame, self.base))
        else:
            showing = self.clear(shade(frame, self.cue))
            self.base = showing if self.base is None else self.base & showing
            fresh = showing & ~self.base
        down, across = np.nonzero(fresh)
        if len(down) < ENOUGH:
            return ""
        nearest = np.hypot(down - np.median(down), across - np.median(across)).argmin()
        self.spot = int(across[nearest]) * STEP, int(down[nearest]) * STEP
        self.base, self.steady = None if self.cue == "change" else showing, Steady()
        return "act"

    def clear(self, seen):
        for left, top, right, bottom in self.hidden:
            seen[max(0, top // STEP):max(0, bottom // STEP + 1), max(0, left // STEP):max(0, right // STEP + 1)] = 0
        return seen


class Faces:
    def __init__(self):
        self.kept, self.last = [], None

    def name(self, frame):
        tall, wide = frame.shape[0] // 12, frame.shape[1] // 12
        small = frame[:tall * 12, :wide * 12, :3].reshape(12, tall, 12, wide, 3).mean(axis=(1, 3))
        still, self.last = self.last is not None and np.abs(small - self.last).max() < 6, small
        if not still or np.ptp(small, axis=(0, 1)).max() < 8:
            return ""
        found = next((number for number, one in enumerate(self.kept) if np.abs(one - small).mean() < 5 and np.abs(one - small).max() < 40), None)
        if found is None:
            found = len(self.kept)
            self.kept.append(small)
        return f"picture {found}"
