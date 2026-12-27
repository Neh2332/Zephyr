import re
from collections import namedtuple

Bit = namedtuple("Bit", "text rect")
Word = namedtuple("Word", "text top bottom")
STRAIGHT = str.maketrans({"\u2018": "'", "\u2019": "'", "\u201c": '"', "\u201d": '"', "\u2026": "...", "\u00a0": " ", "\u2013": "-", "\u2014": "-"})


def blocks(bits):
    found, words, open_word, last = [], [], "", None
    top = bottom = 0

    def end_word():
        nonlocal open_word
        if open_word:
            words.append(Word(open_word, top, bottom))
        open_word = ""

    def end_block():
        nonlocal words
        end_word()
        if words:
            found.append(words)
        words = []

    for bit in bits:
        text, rect = bit.text.translate(STRAIGHT), bit.rect
        if last:
            tall = max(1, min(last[3] - last[1], rect[3] - rect[1]))
            level = min(last[3], rect[3]) - max(last[1], rect[1]) > tall * 0.5
            if level and -tall * 0.4 < rect[0] - last[2] < tall * 0.17:
                pass
            elif level and 0 <= rect[0] - last[2] < tall * 3 or not level and -tall * 0.5 < rect[1] - last[3] < tall * 1.6:
                end_word()
            else:
                end_block()
        for piece in re.findall(r"\s+|\S+", text):
            if piece.isspace():
                end_word()
            else:
                open_word += piece
                top, bottom = rect[1], rect[3]
        last = rect
    end_block()
    return found


def flat(word):
    return re.sub(r"\W", "", word.lower())


def start_of(found, first):
    wanted = [flat(w) for w in first.translate(STRAIGHT).split() if flat(w)]
    best = None
    for block in found:
        said = [flat(w.text) for w in block]
        for place in range(len(said)):
            same = 0
            while same < len(wanted) and place + same < len(said) and said[place + same] == wanted[same]:
                same += 1
            if same and (not best or (same, len(said) - place) > best[0]):
                best = (same, len(said) - place), [w.text for w in block[place:]]
    return best[1] if best and best[0][0] >= min(len(wanted), 3) else []


def rest_of(found, typed):
    need, best = min(len(typed), 4), None
    for block in found:
        said = [w.text for w in block]
        for end in range(need, len(said) + 1):
            same = 0
            while same < min(end, len(typed), 30) and said[end - 1 - same] == typed[-1 - same]:
                same += 1
            if same >= need:
                score = end < len(said), same
                if not best or score > best[0]:
                    best = score, said[end:]
    return best[1] if best else None
