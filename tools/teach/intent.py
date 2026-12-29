import re
from pathlib import Path
from zlib import crc32

import numpy as np

SIZE = 2 ** 17
WEIGHTS = Path(__file__).parents[2] / "src/intent.bin"
OPENERS = re.compile(r"^(?:(?:um+|uh+|hm+|oh|ah|yeah|yep|yes|no|nope|okay|ok|alright|all right|so|well|and|but|then|now|also|like|wait|hey|yo|dude|bro|man|damn|actually|look|listen|right|you know|i mean|zephyr)\s+)+(?=\S+ \S)")
STUTTER = re.compile(r"\b(\w[\w']*(?: \w[\w']*){0,3})(?: \1\b)+")


def flat(text):
    text = " ".join(re.sub(r"[^\w\s']", " ", text.lower().replace("\u2019", "'")).split())
    return OPENERS.sub("", STUTTER.sub(r"\1", text))


def parts(text):
    found = [flat(text)] if len(text.split()) < 14 else []
    for sentence in re.split(r"[.?!;:]+(?:\s+|$)", text):
        found.append(flat(sentence))
        pieces = [flat(piece) for piece in sentence.split(",")]
        found += [piece for piece in pieces if len(piece.split()) > 2] if len(pieces) > 1 else []
    return list(dict.fromkeys(part for part in found if part)) or [""]


def traits(part):
    words = ["<", *part.split()[:40], ">"]
    found = ["_".join(words[at:at + count]) for count in (1, 2, 3) for at in range(len(words) - count + 1)]
    found += ["s:" + "_".join(words[1:3]), "s:" + "_".join(words[1:4]), f"n:{min(len(words) - 2, 12)}"]
    for word in words[1:-1]:
        word = f"^{word}$"
        found += ["c:" + word[at:at + 4] for at in range(max(1, len(word) - 3))]
    return np.unique([crc32(trait.encode()) % SIZE for trait in found])


class Intent:
    def __init__(self, weights, bias):
        self.weights, self.bias = weights, bias

    def rate(self, part):
        spots = traits(part)
        return float(self.weights[spots].sum() / np.sqrt(len(spots)) + self.bias)

    def score(self, text):
        return max(self.rate(part) for part in parts(text))
