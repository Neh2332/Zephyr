import hashlib
import os
import queue
import re
import threading
import time
import urllib.request
from concurrent.futures import ThreadPoolExecutor, wait
from contextlib import contextmanager
from difflib import SequenceMatcher

import numpy as np
import sounddevice as sd
import transcribe_cpp

from store import DATA, SILENCE
from tone import measure

os.environ.setdefault("GGML_VK_DISABLE_HOST_VISIBLE_VIDMEM", "1")

MODELS = DATA / "models"
SPEECH, DETECTOR, SHARP, TURN = "parakeet-unified-en-0.6b-Q8_0.gguf", "silero-vad-v6.2-F32.gguf", "cohere-transcribe-2.0-Q5_K_M.gguf", "smart-turn-v3.2-F32.gguf"
SOURCES = {
    SPEECH: ("https://huggingface.co/handy-computer/parakeet-unified-en-0.6b-gguf/resolve/main/" + SPEECH, 731357568, "4b50b6dd862bf6e346929aaf4f5eaacec003bfa3f56462d6c874b41ef2f38795"),
    DETECTOR: ("https://huggingface.co/handy-computer/silero-vad-v6.2-gguf/resolve/main/" + DETECTOR, 1241056, "0d871a800c420fdd5d1b17a3aea4296d1c39608f0ff4a9295eb76457eb1c88e6"),
    SHARP: ("https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/main/" + SHARP, 1660023168, "dc4636fdfaee6f073eedc9f596277571b0d8ae978d5cb350aea1b68f9b1d6c72"),
    TURN: ("https://huggingface.co/handy-computer/smart-turn-v3.2-gguf/resolve/main/" + TURN, 32075328, "7c3d8410ed81d11380e47eb8bde21b8277573f36827f09ed841b62cce9e4135d"),
}
TOO_SLOW, GRACE = 1.2, 0.45
SOONER, LATER = 0.6, 1.8
HANGING = re.compile(r"\b(?:and|then|to|the|a|an|my|your|of|at|with|from|into|or|but|because|if|when|called|named|saying|says|it's|i|can|could|also|um|uh)\W*$", re.I)
AWAKE_TONE, AWAKE_LEVEL = 20, 0.001
RATE, NO_SPEECH, LONGEST, HEAD_START, LEAD_IN = 16000, 6, 60, 0.2, 20
SURE = 4
PARTLY, PARTLY_UNTIL, HURRIED = 0.4, 20, 0.35
FILLER = re.compile(r"(?:^|(?<=\s))(?:u+m+|u+h+|u+h+m+|e+r+m*|h+m+)[,.]*(?:\s+|$)", re.I)


def tidy(text):
    shorter = re.sub(r"\s+", " ", FILLER.sub("", text)).strip(" ,")
    return shorter[:1].upper() + shorter[1:] if shorter else ""


def words(text):
    return re.findall(r"[a-z0-9']+", text.lower())


def settle_on(sharp, quick, names):
    if not sharp or not quick:
        return ("", "") if sharp and len(words(sharp)) < 4 else (sharp or quick, "")
    ours, theirs = sharp.split(), quick.split()
    known = {" ".join(words(name)) for name in names}
    merged, differ = [], False
    flat = [[" ".join(words(w)) for w in side] for side in (ours, theirs)]
    for kind, a, b, c, d in SequenceMatcher(None, *flat, autojunk=False).get_opcodes():
        said = " ".join(flat[1][c:d]).strip()
        named = kind == "replace" and any(re.search(rf"\b{re.escape(name)}\b", said) for name in known if name)
        merged += theirs[c:d] if named else ours[a:b]
        differ |= kind != "equal" and not named and "".join(flat[0][a:b]) != "".join(flat[1][c:d])
    return " ".join(merged), quick if differ else ""


def missing_models(wanted=SOURCES):
    return [name for name, (_, size, _) in SOURCES.items() if name in wanted and not ((MODELS / name).exists() and (MODELS / name).stat().st_size == size)]


def fetch_models(progress, wanted=SOURCES):
    MODELS.mkdir(parents=True, exist_ok=True)
    names = missing_models(wanted)
    total, done = sum(SOURCES[name][1] for name in names), 0
    for name in names:
        url, _, expected = SOURCES[name]
        part, digest = MODELS / f"{name}.part", hashlib.sha256()
        with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"}), timeout=30) as source, part.open("wb") as target:
            while block := source.read(1 << 20):
                target.write(block)
                digest.update(block)
                done += len(block)
                progress(done / total)
        if digest.hexdigest() != expected:
            part.unlink()
            raise OSError("The speech download was damaged. Check your internet and start Zephyr again")
        part.replace(MODELS / name)


def wasapi():
    return next((a for a in sd.query_hostapis() if "WASAPI" in a["name"]), None)


def microphones(refresh=False):
    if refresh:
        sd._terminate()
        sd._initialize()
    api = wasapi()
    found = {}
    for index in api["devices"] if api else ():
        device = sd.query_devices(index)
        if device["max_input_channels"]:
            found.setdefault(device["name"], index)
    return found


def headset(microphone):
    api = wasapi()
    if not api:
        return None
    name = microphone or (sd.query_devices(api["default_input_device"])["name"] if api["default_input_device"] >= 0 else "")
    maker = re.search(r"\((.+)\)", name)
    outputs = [index for index in api["devices"] if sd.query_devices(index)["max_output_channels"]]
    return next((index for index in outputs if maker and maker[0] in sd.query_devices(index)["name"]), api["default_output_device"] if api["default_output_device"] >= 0 else None)


@contextmanager
def kept_awake(microphone):
    stream = None
    try:
        index = headset(microphone)
        device = sd.query_devices(index)
        rate, played = device["default_samplerate"], 0

        def hum(out, frames, *_):
            nonlocal played
            out[:] = (AWAKE_LEVEL * np.sin(2 * np.pi * AWAKE_TONE * (played + np.arange(frames)) / rate))[:, None]
            played = (played + frames) % int(rate)

        stream = sd.OutputStream(device=index, samplerate=rate, channels=min(2, device["max_output_channels"]), dtype="float32", latency="high", callback=hum)
        stream.start()
    except Exception:
        stream = None
    try:
        yield stream
    finally:
        if stream:
            stream.close()


class Voice:
    language, sharp, partly = "en", None, None
    urgent = simple = staticmethod(lambda _: False)

    talking = staticmethod(lambda _: None)
    partly, behind = None, 0

    def __init__(self, level=lambda _: None):
        self.level = level
        self.microphone, self.silence, self.tidy, self.names, self.language = "", SILENCE["Normal"], True, [], "en"
        self.changed, self.span = threading.Event(), (0.0, 0.0)
        transcribe_cpp.set_log_callback(lambda *_: None)
        self.speech_model = transcribe_cpp.Model(str(MODELS / SPEECH))
        self.words = self.speech_model.session()
        self.quiet_model = transcribe_cpp.Model(str(MODELS / DETECTOR))
        self.detector = self.quiet_model.vad_session()
        self.writer = ThreadPoolExecutor(1)
        self.sharp, self.sharp_model, self.turn, self.turn_model = None, None, None, None
        self.thinker, self.judge, self.other = ThreadPoolExecutor(1), ThreadPoolExecutor(1), ""
        self.tone = None
        self.writer.submit(self.transcribe, np.zeros(RATE * 3, np.float32)).result()
        if not missing_models((TURN,)):
            self.turn_model = transcribe_cpp.Model(str(MODELS / TURN))
            self.turn = self.turn_model.turn_session()

    def sharpen(self, on):
        if on and not self.sharp and not missing_models((SHARP,)):
            model = transcribe_cpp.Model(str(MODELS / SHARP))
            session, silence = model.session(), np.zeros(RATE * 3, np.float32)
            session.run(silence, language=self.language)
            began = time.monotonic()
            session.run(silence, language=self.language)
            if time.monotonic() - began < TOO_SLOW or self.language != "en":
                self.sharp_model, self.sharp = model, session
        elif not on and self.sharp:
            self.sharp = self.sharp_model = None
        return bool(self.sharp)

    @property
    def foreign(self):
        return self.language != "en" and bool(self.sharp)

    def transcribe(self, audio, names=True):
        return self.words.run(audio, vocabulary=(self.names or None) if names else None).text.strip()

    def read_closely(self, audio):
        session = self.sharp
        if not session:
            return ""
        try:
            return session.run(audio, language=self.language).text.strip()
        except transcribe_cpp.TranscribeError:
            return ""

    def read_if_needed(self, quick, audio):
        text = quick.result()
        return "" if self.urgent(text) or self.simple(text) else self.read_closely(audio)

    def finished_talking(self, audio):
        try:
            return self.turn.run(audio[-RATE * 8:]).ended if self.turn else None
        except transcribe_cpp.TranscribeError:
            return None

    def start_reading(self, audio):
        if self.foreign:
            return self.thinker.submit(self.read_closely, audio), None, self.judge.submit(self.finished_talking, audio) if self.turn else None
        quick = self.writer.submit(self.transcribe, audio)
        return (
            quick,
            self.thinker.submit(self.read_if_needed, quick, audio) if self.sharp else None,
            self.judge.submit(self.finished_talking, audio) if self.turn else None,
        )

    def read_partly(self, audio):
        began = time.monotonic()
        text = self.transcribe(audio)
        self.behind = self.behind + 1 if time.monotonic() - began > HURRIED else 0
        if text and self.partly:
            self.partly(self.clean(text))

    def enough(self, reading, quiet, longest):
        quick, sharp, turn = reading or (None, None, None)
        if quick and quick.done() and self.urgent(quick.result()):
            return True
        if not turn or not turn.done() or not quick.done():
            return quiet >= longest
        if turn.result() is None:
            return quiet >= longest
        if turn.result() and self.simple(quick.result()):
            return True
        if not turn.result() or HANGING.search(quick.result()):
            return quiet >= longest * LATER
        return quiet >= longest * SOONER and (not sharp or sharp.done()) or quiet >= longest

    def settle(self, reading):
        quick, sharp, _ = reading
        if self.urgent(quick.result()) or self.simple(quick.result()):
            self.other = ""
            return quick.result()
        if sharp:
            wait([sharp], GRACE)
        closely = sharp.result() if sharp and sharp.done() else ""
        if closely and self.urgent(closely):
            self.other = ""
            return closely
        text, self.other = settle_on(closely, quick.result(), self.names) if closely else (quick.result(), "")
        return text

    def words_in(self, audio, closely=False):
        found = self.thinker.submit(self.read_closely, audio).result() if (closely or self.foreign) and self.sharp else ""
        return found or "" if self.foreign else found or self.writer.submit(self.transcribe, audio, False).result()

    def timed(self, audio):
        def read(session, **ways):
            return [(word.text, word.t0_ms / 1000, word.t1_ms / 1000) for word in session.run(audio, timestamps="word", **ways).words]
        try:
            if session := self.sharp:
                return self.thinker.submit(read, session, language=self.language).result()
        except transcribe_cpp.TranscribeError:
            pass
        return self.writer.submit(read, self.words).result()

    def follow(self, desktop, off, said, level):
        detector, never = self.quiet_model.vad_session(), threading.Event()
        while not off.is_set():
            text = self.until_quiet(desktop.next_chunk, off, True, detector, never, level, 0.6, 25, mine=False)
            if text and not off.is_set():
                said(tidy(text))

    def open(self, heard):
        settings = {"samplerate": RATE, "channels": 1, "dtype": "float32", "blocksize": 512, "callback": lambda data, *_: heard.put(data[:, 0].copy())}
        if self.microphone:
            index = microphones().get(self.microphone)
            index = microphones(refresh=True).get(self.microphone) if index is None else index
            if index is not None:
                return sd.InputStream(device=index, extra_settings=sd.WasapiSettings(auto_convert=True), **settings)
        try:
            return sd.InputStream(**settings)
        except sd.PortAudioError:
            microphones(refresh=True)
            return sd.InputStream(**settings)

    def listen(self, cancelled):
        heard = queue.Queue()
        with self.open(heard):
            return self.clean(self.until_quiet(lambda: heard.get(timeout=3), cancelled))

    def clean(self, text):
        return tidy(text) if self.tidy else text

    def keep_listening(self, off, said):
        while not off.is_set():
            self.changed.clear()
            heard = queue.Queue()
            with self.open(heard), kept_awake(self.microphone):
                while not off.is_set() and not self.changed.is_set():
                    text = self.clean(self.until_quiet(lambda: heard.get(timeout=3), off, forever=True))
                    if text and not off.is_set():
                        said(text)

    def until_quiet(self, next_chunk, cancelled, *settings, mine=True, **more):
        try:
            return self.take_in(next_chunk, cancelled, *settings, mine=mine, **more)
        finally:
            if mine:
                self.talking(False)

    def take_in(self, next_chunk, cancelled, forever=False, detector=None, changed=None, level=None, silence=None, longest=LONGEST, mine=True):
        detector, changed, level = detector or self.detector, changed or self.changed, level or self.level
        detector.stream_reset()
        chunks, spoke, quiet, total, early, voiced = [], False, 0.0, 0.0, None, 0
        part, parted = None, 0.0
        while not cancelled.is_set() and total < longest and not (forever and changed.is_set()):
            chunk = next_chunk()
            chunks.append(chunk)
            level(float(np.sqrt(np.mean(chunk ** 2))))
            total += len(chunk) / RATE
            for chance in detector.stream_feed(chunk).probs:
                if chance >= 0.5:
                    spoke, quiet, early, voiced = True, 0.0, None, voiced + 1
                    if mine and voiced == SURE:
                        self.behind = 0
                        self.talking(True)
                elif chance < 0.35:
                    quiet += 512 / RATE
            if mine and spoke and quiet >= HEAD_START and not early:
                early = self.start_reading(np.concatenate(chunks))
            interval = 0.24 if total < 1.8 else PARTLY
            if mine and self.partly and not self.foreign and self.behind < 2 and voiced >= SURE and quiet < 0.1 and parted + interval <= total < PARTLY_UNTIL and (not part or part.done()):
                part, parted = self.writer.submit(self.read_partly, np.concatenate(chunks)), total
            if spoke and (self.enough(early, quiet, self.silence) if mine else quiet >= silence):
                break
            if forever and not spoke:
                chunks, total, quiet = chunks[-LEAD_IN:], 0.0, 0.0
            elif not spoke and total >= NO_SPEECH:
                return ""
        if not spoke or cancelled.is_set():
            return ""
        if mine:
            self.span = time.monotonic() - total, time.monotonic() - quiet
            self.tone = self.judge.submit(measure, np.concatenate(chunks))
            return self.settle(early or self.start_reading(np.concatenate(chunks)))
        return self.words_in(np.concatenate(chunks), True)
