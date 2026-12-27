import colorsys
import logging
import math
import re
from collections import namedtuple
from concurrent.futures import ThreadPoolExecutor

import numpy as np
from PIL import Image

PATCH, BOX, LONGEST = 28, (1280, 720), 2000
WORDS, SHAPES, BUSY = 45, 24, 60
BROAD, CLEAR = 4000, 600
CELL, EDGE = 4, 26
SMALL, LARGE = 12, 320
Seen = namedtuple("Seen", "kind name rect")
PLACES = (
    ("top left", re.compile(r"\b(?:top|upper)[ -]left\b", re.I), (0, 0, 0.55, 0.55)),
    ("top right", re.compile(r"\b(?:top|upper)[ -]right\b", re.I), (0.45, 0, 1, 0.55)),
    ("bottom left", re.compile(r"\b(?:bottom|lower)[ -]left\b", re.I), (0, 0.45, 0.55, 1)),
    ("bottom right", re.compile(r"\b(?:bottom|lower)[ -]right\b", re.I), (0.45, 0.45, 1, 1)),
    ("bottom", re.compile(r"\b(?:taskbar|system tray)\b", re.I), (0, 0.8, 1, 1)),
)
reader = ThreadPoolExecutor(1)
engine = None


def tiles(width, height):
    return math.ceil(width / PATCH) * math.ceil(height / PATCH)


def within(width, height, box=BOX):
    scale = min(1, box[0] / width, box[1] / height)
    return max(1, round(width * scale)), max(1, round(height * scale))


def usual(width, height):
    return tiles(*within(width, height))


def fit(width, height, room):
    room = max(1, room)
    scale = min(1.0, LONGEST / max(width, height), math.sqrt(room * PATCH * PATCH / (width * height)) * 1.05)
    while True:
        size = max(1, round(width * scale)), max(1, round(height * scale))
        if tiles(*size) <= room or size == (1, 1):
            return size
        scale *= 0.99


def tokens(text):
    return math.ceil(len(text) / 3)


def place_named(request):
    named = [(name, part) for name, pattern, part in PLACES if pattern.search(request)]
    return named[0] if len(named) == 1 else ("", None)


def cut(rect, part):
    left, top, right, bottom = rect
    wide, tall = right - left, bottom - top
    return round(left + wide * part[0]), round(top + tall * part[1]), round(left + wide * part[2]), round(top + tall * part[3])


def around(spot, rect, size=(640, 364)):
    left, top, right, bottom = rect
    wide, tall = min(size[0], right - left), min(size[1], bottom - top)
    x = min(max(spot[0] - wide // 2, left), right - wide)
    y = min(max(spot[1] - tall // 2, top), bottom - tall)
    return x, y, x + wide, y + tall


def changed_part(before, after, margin=24, most=0.45):
    if before.size != after.size:
        return (0, 0, *after.size)
    gap = np.abs(np.asarray(before, np.int16) - np.asarray(after, np.int16)).max(axis=2) > 24
    rows, columns = np.flatnonzero(gap.any(axis=1)), np.flatnonzero(gap.any(axis=0))
    if not len(rows):
        return None
    left, top = max(0, int(columns[0]) - margin), max(0, int(rows[0]) - margin)
    right, bottom = min(after.width, int(columns[-1]) + margin + 1), min(after.height, int(rows[-1]) + margin + 1)
    small = (right - left) * (bottom - top) <= after.width * after.height * most
    return (left, top, right, bottom) if small else (0, 0, *after.size)


def start_engine():
    global engine
    from winrt.windows.media.ocr import OcrEngine
    engine = engine or OcrEngine.try_create_from_user_profile_languages()
    if not engine and (known := list(OcrEngine.available_recognizer_languages)):
        engine = OcrEngine.try_create_from_language(known[0])
    return engine


def recognize(image):
    from winrt.windows.graphics.imaging import BitmapPixelFormat, SoftwareBitmap
    from winrt.windows.storage.streams import DataWriter
    if not start_engine():
        return []
    writer = DataWriter()
    writer.write_bytes(image.convert("RGBA").tobytes("raw", "BGRA"))
    bitmap = SoftwareBitmap.create_copy_from_buffer(writer.detach_buffer(), BitmapPixelFormat.BGRA8, image.width, image.height)
    lines = []
    for line in engine.recognize_async(bitmap).get().lines:
        boxes = [(word.text, word.bounding_rect) for word in line.words]
        lines.append([(text, (box.x, box.y, box.x + box.width, box.y + box.height)) for text, box in boxes])
    return lines


def phrases(line):
    groups = []
    for text, box in line:
        tall = box[3] - box[1]
        if groups and box[0] - groups[-1][1][2] < 1.1 * max(tall, groups[-1][1][3] - groups[-1][1][1]):
            words, last = groups[-1]
            groups[-1] = f"{words} {text}", (min(last[0], box[0]), min(last[1], box[1]), max(last[2], box[2]), max(last[3], box[3]))
        else:
            groups.append((text, box))
    return [(text, tuple(round(side) for side in box)) for text, box in groups if re.search(r"\w\w|[A-NP-WYZa-np-wyz1-9]", text) or box[3] - box[1] < 24 and re.search(r"\w", text)]


def read(image):
    try:
        lines = reader.submit(recognize, image).result(4)
    except Exception:
        logging.exception("The words in the picture couldn't be read")
        return []
    return [group for line in lines for group in phrases(line)]


def runs(row):
    edges = np.flatnonzero(np.diff(np.concatenate(([0], row.view(np.int8), [0]))))
    return list(zip(edges[::2].tolist(), edges[1::2].tolist()))


def blobs(grid):
    parent, boxes, above = [], [], []

    def root(item):
        while parent[item] != item:
            parent[item] = parent[parent[item]]
            item = parent[item]
        return item

    for y, row in enumerate(grid):
        here = []
        for start, end in runs(row):
            mine = len(parent)
            parent.append(mine)
            boxes.append([start, y, end, y + 1])
            for low, high, other in above:
                if low <= end and high >= start:
                    parent[root(other)] = root(mine)
            here.append((start, end, mine))
        above = here
    joined = {}
    for item, box in enumerate(boxes):
        whole = joined.setdefault(root(item), list(box))
        whole[:] = min(whole[0], box[0]), min(whole[1], box[1]), max(whole[2], box[2]), max(whole[3], box[3])
    return [tuple(box) for box in joined.values()]


def colour(pixel):
    red, green, blue = (float(part) / 255 for part in pixel)
    hue, light, strong = colorsys.rgb_to_hls(red, green, blue)
    if light > 0.93:
        return "white"
    if light < 0.09:
        return "black"
    if strong < 0.18 or max(red, green, blue) - min(red, green, blue) < 0.09:
        return "gray"
    degrees = hue * 360
    if 12 <= degrees < 45 and light < 0.36:
        return "brown"
    return next(name for limit, name in ((12, "red"), (42, "orange"), (68, "yellow"), (165, "green"), (195, "teal"), (255, "blue"), (290, "purple"), (342, "pink"), (361, "red")) if degrees < limit)


def tight(pixels):
    rim = np.concatenate((pixels[0], pixels[-1], pixels[:, 0], pixels[:, -1]))
    apart = np.abs(pixels.astype(np.int16) - np.median(rim, axis=0)).max(axis=2) > EDGE
    rows, columns = np.flatnonzero(apart.any(axis=1)), np.flatnonzero(apart.any(axis=0))
    if not len(rows):
        return 0, 0, pixels.shape[1], pixels.shape[0]
    return int(columns[0]), int(rows[0]), int(columns[-1]) + 1, int(rows[-1]) + 1


def called(pixels):
    tall, wide = pixels.shape[:2]
    middle = np.median(pixels[tall * 2 // 5:tall * 3 // 5 + 1, wide * 2 // 5:wide * 3 // 5 + 1].reshape(-1, 3), axis=0)
    same = np.abs(pixels.astype(np.int16) - middle).max(axis=2) < 40
    share, slim = float(same.mean()), max(wide, tall) / min(wide, tall)
    if share < 0.42:
        flat = pixels.reshape(-1, 3)
        vivid = flat[flat.max(axis=1).astype(np.int16) - flat.min(axis=1) > 60]
        return f"{colour(np.median(vivid, axis=0))} icon" if len(vivid) > len(flat) * 0.08 else "icon"
    if slim < 1.2 and 0.7 < share < 0.86 and not any(same[y, x] for y in (0, -1) for x in (0, -1)):
        return f"{colour(middle)} circle"
    if share >= 0.86:
        return f"{colour(middle)} {'square' if slim < 1.2 else 'box'}"
    return f"{colour(middle)} shape"


def shapes(image, taken=()):
    step = 2 if image.width * image.height > 900_000 else 1
    small = np.asarray(image.reduce(step) if step > 1 else image, np.int16)
    cell = CELL // step if step > 1 else CELL
    tall, wide = small.shape[0] // cell * cell, small.shape[1] // cell * cell
    if not tall or not wide:
        return []
    edges = np.zeros(small.shape[:2], bool)
    edges[:, 1:] |= np.abs(np.diff(small, axis=1)).max(axis=2) > EDGE
    edges[1:] |= np.abs(np.diff(small, axis=0)).max(axis=2) > EDGE
    grid = edges[:tall, :wide].reshape(tall // cell, cell, wide // cell, cell).any(axis=(1, 3))
    size = cell * step
    for left, top, right, bottom in taken:
        grid[max(0, top // size - 1):bottom // size + 2, max(0, left // size - 1):right // size + 2] = False
    full, found = np.asarray(image), []
    for left, top, right, bottom in blobs(grid):
        rect = left * size, top * size, min(image.width, right * size), min(image.height, bottom * size)
        across, down = rect[2] - rect[0], rect[3] - rect[1]
        if SMALL <= across <= LARGE and SMALL <= down <= LARGE and max(across, down) / min(across, down) <= 5:
            found.append(rect)
    outer = [rect for rect in found if not any(other != rect and other[0] <= rect[0] and other[1] <= rect[1] and other[2] >= rect[2] and other[3] >= rect[3] for other in found)] if len(found) < 400 else []
    if len(outer) > BUSY:
        return []
    named = []
    for left, top, right, bottom in sorted(outer, key=lambda rect: (rect[1] // 24, rect[0]))[:SHAPES]:
        inner = tight(full[top:bottom, left:right])
        rect = left + inner[0], top + inner[1], left + inner[2], top + inner[3]
        named.append((called(full[rect[1]:rect[3], rect[0]:rect[2]]), rect))
    return named


def look(image, taken=()):
    words = read(image)[:WORDS]
    clear = [(text, box) for text, box in words if not any(rect[0] - 2 <= (box[0] + box[2]) / 2 <= rect[2] + 2 and rect[1] - 2 <= (box[1] + box[3]) / 2 <= rect[3] + 2 for rect in taken)]
    marks = shapes(image, [*taken, *(box for _, box in words)])
    return sorted([Seen("word", text, box) for text, box in clear] + [Seen("shape", name, box) for name, box in marks], key=lambda seen: (seen.kind == "shape", seen.rect[1] // 16, seen.rect[0]))
