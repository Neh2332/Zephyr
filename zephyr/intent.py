import re
import time
from collections import deque
from datetime import datetime
from difflib import SequenceMatcher
from functools import cached_property
from pathlib import Path
from zlib import crc32

import numpy as np

import store

SIZE = 2 ** 17
WEIGHTS = Path(__file__).parent / "intent.npz"
IN_USE, ALONE, IN_CHAT = -4.0, -2.5, -1.5
WARM, CHAT_MEMORY, SAID_AGAIN, KEPT = 120, 60, 25, 100
PLAINLY = re.compile(r"(?:open up|open|launch|click|scroll|search|google|type|minimize|maximize|zoom|refresh|mute|unmute|pause|copy|paste|highlight|screenshot|take a screenshot|go to|go back|close (?:this|that|the) (?:tab|window|page|app)|switch to|remind me|set (?:a|an) (?:timer|alarm|reminder))\b")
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


def alike(one, other):
    return SequenceMatcher(None, flat(one), flat(other)).ratio() > 0.8


class Ear:
    def __init__(self, changed=lambda: None):
        self.changed, self.on = changed, True
        self.lines, self.skipped, self.used_at = deque(maxlen=3), deque(maxlen=20), -1e9
        self.yes = store.read_json(store.HEARD).get("yes", [])

    @cached_property
    def intent(self):
        with np.load(WEIGHTS) as saved:
            return Intent(saved["weights"].astype(np.float32), float(saved["bias"]))

    def used(self):
        self.used_at = time.monotonic()
        self.lines.clear()

    def for_me(self, text):
        if not self.on:
            return True
        now, score = time.monotonic(), self.intent.score(text)
        chatty = sum(rated < -1 for at, rated in self.lines if now - at < CHAT_MEMORY)
        cut = IN_USE if now - self.used_at < WARM and chatty < 3 else IN_CHAT if chatty > 1 else ALONE
        again = any(now - line["heard"] < SAID_AGAIN and alike(text, line["text"]) for line in self.skipped)
        if score > cut or again or any(PLAINLY.match(part) for part in parts(text)) or any(alike(text, said) for said in self.yes):
            self.lines.append((now, score))
            return True
        self.lines.append((now, score))
        self.skipped.append({"text": text, "heard": now, "at": datetime.now()})
        self.changed()
        return False

    def mine(self, line):
        if line in self.skipped:
            self.skipped.remove(line)
        self.yes = [*(said for said in self.yes if said != line["text"]), line["text"]][-KEPT:]
        store.write_json(store.HEARD, {"yes": self.yes})
        self.used()
        self.changed()

    def forget(self):
        self.yes = []
        self.skipped.clear()
        store.write_json(store.HEARD, {"yes": []})
        self.changed()
