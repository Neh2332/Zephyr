import numpy as np

STEP, CLOSE = 3, 26
GLOW, DIM = 30, 18


def like(frame, color):
    return (np.abs(frame[::STEP, ::STEP, :3].astype(np.int16) - color) < CLOSE).all(axis=2)


def patches(mask):
    left = set(zip(*(axis.tolist() for axis in np.nonzero(mask))))
    while left:
        edge = [left.pop()]
        top, side = edge[0]
        bottom, right = edge[0]
        while edge:
            y, x = edge.pop()
            top, bottom, side, right = min(top, y), max(bottom, y), min(side, x), max(right, x)
            for near in ((y + dy, x + dx) for dy in (-1, 0, 1) for dx in (-1, 0, 1)):
                if near in left:
                    left.remove(near)
                    edge.append(near)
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
    return max(map(laid_out, found[:8]), key=len, default=[]) or laid_out(sum(found, []))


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
