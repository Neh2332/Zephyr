import csv
import html
import io
import json
import random
import re
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path

import numpy as np
import scipy.sparse as sparse
from sklearn.linear_model import LogisticRegression

HERE = Path(__file__).parent
sys.path[:0] = [str(HERE), str(HERE.parent / "zephyr")]

import phrases
from intent import SIZE, WEIGHTS, Intent, flat, parts, traits

SOURCES = {
    "massive": "https://amazon-massive-nlu-dataset.s3.amazonaws.com/amazon-massive-dataset-1.1.tar.gz",
    "ami": "https://groups.inf.ed.ac.uk/ami/AMICorpusAnnotations/ami_public_manual_1.6.2.zip",
    "icsi": "https://groups.inf.ed.ac.uk/ami/ICSICorpusAnnotations/ICSI_core_NXT.zip",
    "clinc": "https://raw.githubusercontent.com/clinc/oos-eval/master/data/data_full.json",
    "swda": "https://github.com/cgpotts/swda/raw/master/swda.zip",
}
SMALL_TALK = set("yes no maybe greeting goodbye thank_you what_is_your_name who_made_you how_old_are_you are_you_a_bot where_are_you_from do_you_have_pets fun_fact meaning_of_life who_do_you_work_for what_are_your_hobbies tell_joke change_user_name change_ai_name user_name cancel repeat oos".split())
WORTH = {"meeting": 0.4, "assistant": 1.0, "task": 1.0, "chat": 0.8, "question": 0.7}
WORD, FIELD, PAUSE = re.compile(r"<w ([^>]*)>([^<]*)</w>"), re.compile(r'(\w+)="([^"]*)"'), 0.6
rng = random.Random(5)


def fetch(folder):
    folder.mkdir(parents=True, exist_ok=True)
    for name, link in SOURCES.items():
        if not (folder / name).exists():
            print("Downloading", name)
            urllib.request.urlretrieve(link, folder / name)


def spoken(data):
    lines, current, last = [], [], 0.0
    for fields, word in WORD.findall(data.decode("latin-1")):
        fields, word = dict(FIELD.findall(fields)), html.unescape(word).strip()
        if fields.get("punc") or not re.search(r"\w", word):
            if current and word[:1] in tuple(".,?!"):
                current[-1] += word[0]
            continue
        try:
            start, end = float(fields["starttime"]), float(fields.get("endtime") or fields["starttime"])
        except (KeyError, ValueError):
            start = end = last
        if current and start - last > PAUSE:
            lines.append(" ".join(current))
            current = []
        current.append(word)
        last = max(start, end)
    return [*lines, " ".join(current)] if current else lines


def meetings(folder):
    found = []
    for name, inside in (("ami", "words/"), ("icsi", "ICSI/Words/")):
        with zipfile.ZipFile(folder / name) as saved:
            for path in saved.namelist():
                if path.startswith(inside) and path.endswith(".xml"):
                    found += [part for line in spoken(saved.read(path)) for part in parts(line) if len(part.split()) > 1 or rng.random() < 0.1]
    rng.shuffle(found)
    return found[:90000]


def assistant(folder):
    with tarfile.open(folder / "massive") as saved:
        return [flat(json.loads(line)["utt"]) for line in saved.extractfile("1.1/data/en-US.jsonl").read().decode().splitlines()]


def questions(folder):
    asked = sorted({tuple(pair) for pairs in json.loads((folder / "clinc").read_text(encoding="utf-8")).values() for pair in pairs if pair[1] not in SMALL_TALK})
    kinds = sorted({kind for _, kind in asked})
    held = set(random.Random(2).sample(kinds, len(kinds) // 2))
    return [text for text, kind in asked if kind not in held], [text for text, kind in asked if kind in held]


def phone_calls(folder):
    found = []
    with zipfile.ZipFile(folder / "swda") as saved:
        for path in saved.namelist():
            if path.endswith(".utt.csv") and not path.startswith("__"):
                for row in csv.DictReader(io.StringIO(saved.read(path).decode("utf-8", "replace"))):
                    text = re.sub(r"\{\w |[{}\[\]/+#]|<[^>]*>|\(\(|\)\)|\*.*$|-+(?=\s|$)", "", row["text"])
                    if len(text.split()) > 1 and re.search(r"\w", text):
                        found.append(" ".join(text.split()).strip(" ,"))
    return rng.sample(found, 8000)


def table(lines):
    rows, columns, values = [], [], []
    for row, line in enumerate(lines):
        spots = traits(line)
        rows += [row] * len(spots)
        columns += spots.tolist()
        values += [1 / np.sqrt(len(spots))] * len(spots)
    return sparse.csr_matrix((np.array(values, np.float32), (rows, columns)), (len(lines), SIZE))


def main():
    folder = Path(sys.argv[1])
    fetch(folder)
    asked, held = questions(folder)
    groups = {
        "question": (1, map(flat, asked)), "meeting": (0, meetings(folder)), "assistant": (1, assistant(folder)),
        "task": (1, map(flat, phrases.make(phrases.TASK, phrases.LEADS, phrases.TAILS, 34000))),
        "chat": (0, map(flat, phrases.make(phrases.CHAT, phrases.CHAT_LEADS, phrases.CHAT_TAILS, 34000))),
    }
    lines = [(line, wanted, WORTH[name]) for name, (wanted, group) in groups.items() for line in group if line]
    model = LogisticRegression(alpha=0.25, max_iter=300).fit(table([line for line, _, _ in lines]), [wanted for _, wanted, _ in lines], sample_weight=[worth for _, _, worth in lines])
    weights, bias = model.coef_[0].astype(np.float16), float(model.intercept_[0])
    taught = Intent(weights.astype(np.float32), bias)
    for name, group in (("Questions kept", held), ("Phone talk stopped", phone_calls(folder))):
        scores = np.array([taught.score(line) for line in group])
        print(name, *(f"{cut}: {(scores > cut).mean() if 'kept' in name else (scores <= cut).mean():.1%}" for cut in (-4, -2.5, -1.5)))
    np.savez_compressed(WEIGHTS, weights=weights, bias=bias)
    print("Learned from", len(lines), "lines")


if __name__ == "__main__":
    main()
