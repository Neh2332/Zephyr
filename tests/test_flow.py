import asyncio
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from types import SimpleNamespace

import numpy as np
import pytest

import brain
import commands
import history
import shield
import store
from flow import Flow, Preview
from voice import Voice

APPS = {"Notepad": "n", "Calculator": "c", "Paint": "p", "Word": "w"}


class Desk:
    def __init__(self):
        self.apps, self.stop, self.journal = APPS, threading.Event(), []
        self.hwnd, self.ran, self.closed, self.raised, self.windows = 1, [], [], [], {1}
        self.shield, self.sures, self.wait, self.broken = shield.Shield(), [], 0, set()

    def begin(self, again=False, gently=False):
        self.journal = []

    def place(self, hwnd):
        return shield.Place("", "Start", "start.exe")

    def quick(self, steps, sure=False):
        self.sures.append(sure)
        for step in steps:
            time.sleep(self.wait)
            if step in self.broken:
                return "It did not open"
            note = history.Note(f"Opening {step[5:]}", 2, "open")
            note.sure(lambda step=step: self.closed.append(step))
            self.journal.append(note)
            self.ran.append(step)
        return ""

    def alive(self, hwnd):
        return True

    def front(self):
        return 2

    def raise_window(self, hwnd):
        self.raised.append(hwnd)


@pytest.fixture
def flow():
    return Flow(Desk(), ThreadPoolExecutor(1))


def hear(flow, *partials):
    for text in partials:
        flow.hear(text)
    flow.hands.submit(lambda: None).result()


@pytest.mark.parametrize("text, parts", [
    ("Open Notepad and then write a list", ["Open Notepad", "write a list"]),
    ("Open Notepad, then open Calculator and scroll down.", ["Open Notepad", "open Calculator", "scroll down."]),
    ("Open Bed Bath and Beyond", ["Open Bed Bath and Beyond"]),
    ("Write eggs, milk and bread", ["Write eggs, milk and bread"]),
    ("Open Notepad. Okay, now type hello", ["Open Notepad", "Okay, now type hello"]),
    ("Open Notepad and", ["Open Notepad and"]),
    ("Open Notepad and then", ["Open Notepad and then"]),
    ("Open Calculator and then work out 5 times 3", ["Open Calculator", "work out 5 times 3"]),
])
def test_a_request_splits_where_a_new_order_starts(text, parts):
    assert commands.clauses(text) == parts


@pytest.mark.parametrize("text, steps", [
    ("open Notepad", ["open Notepad"]), ("turn it up", ["key volumeup"] * 5), ("scroll down", ["scroll 6"]),
    ("google cats", None), ("close this window", None), ("save this", None), ("press enter", None), ("what time is it", None), ("delete my files", None), ("send it", None), ("open the thing", None),
])
def test_only_small_undoable_things_start_early(text, steps):
    assert commands.early(text, APPS) == steps


@pytest.mark.parametrize("text, steps", [
    ("open notepad and open calculator", ["open Notepad", "open Calculator"]),
    ("open notepad and snap left", ["open Notepad", "key win+left"]),
    ("open notepad and google cats", ["open Notepad", "open https://google.com/search?q=cats"]),
    ("google how to open and close a jar", None), ("open notepad and close this window", None), ("open notepad and save it", None), ("open notepad and type hello", None),
])
def test_a_chain_of_simple_things_needs_no_claude(text, steps):
    found = commands.chain(commands.clauses(text), APPS)
    assert (found and found[1]) == steps


def test_the_first_part_runs_while_the_rest_is_said(flow):
    hear(flow, "Open Note", "Open Notepad", "Open Notepad and then", "Open Notepad and then write")
    assert flow.pc.ran == []
    hear(flow, "Open Notepad and then write a short")
    assert flow.pc.ran == ["open Notepad"] and flow.pc.sures == [True]
    hear(flow, "Open Notepad and then write a short list of groceries")
    assert flow.pc.ran == ["open Notepad"]
    assert flow.agrees("Open Notepad and then write a short list of groceries.")
    assert [step.steps for step in flow.worked()] == [["open Notepad"]]


def test_nothing_after_a_harder_part_starts_early(flow):
    said = "Write hello and then open Calculator and scroll down"
    hear(flow, said, said, said)
    assert flow.pc.ran == [] and not flow.done


def test_nothing_risky_starts_early(flow):
    for said in ("Send it and then open Calculator", "Close this window and open Paint", "Delete that and open Paint", "I told him to open Notepad and click save"):
        hear(flow, said, said, said)
    assert flow.pc.ran == []


@pytest.mark.parametrize("final", ["Open Notepad and then, no wait, open Paint instead", "Open Notepad and write a list, never mind", "Open Word and then write a list", "Oh, he opened Notepad"])
def test_a_change_of_mind_is_not_carried_on(flow, final):
    said = "Open Notepad and write"
    hear(flow, said, said)
    assert flow.pc.ran == ["open Notepad"] and not flow.agrees(final)
    flow.drop().result()
    assert flow.pc.closed == ["open Notepad"] and flow.pc.raised == [1]


def test_dropping_stops_what_has_not_started(flow):
    flow.pc.wait = 0.05
    said = "Open Notepad and open Calculator and write"
    flow.hear(said)
    flow.hear(said)
    flow.dropped = True
    flow.drop().result()
    assert flow.pc.ran in ([], ["open Notepad"]) and flow.pc.closed == flow.pc.ran and not flow.pc.stop.is_set()


def test_a_part_that_failed_is_left_for_claude(flow):
    flow.pc.broken = {"open Notepad"}
    said = "Open Notepad and open Calculator and write"
    hear(flow, said, said)
    assert flow.worked() == [] and flow.pc.ran == []


@pytest.fixture
def mind(flow, monkeypatch, tmp_path):
    monkeypatch.setattr(store, "LEARNED", tmp_path / "learned.json")
    flow.pc.mem = flow.pc.memory = flow.pc.alerts = None
    made = brain.Brain(flow.pc, lambda *_: None, lambda *_: "", tmp_path)
    made.thought = []

    async def think(request, other="", telling="", rest=""):
        made.thought.append((request, rest, made.already))
        return "Thought"

    monkeypatch.setattr(made, "think", think)
    return made


def finish(mind, flow, request, partial):
    hear(flow, partial, partial)
    return asyncio.run(mind.run(request, "", SimpleNamespace(flow=flow, earlier=None, quiet=False, undo="", entry="")))


def test_claude_only_gets_what_is_left(mind, flow):
    assert finish(mind, flow, "Open Notepad and write a poem", "Open Notepad and write") == "Thought"
    request, rest, already = mind.thought[0]
    assert rest == "write a poem" and "open Notepad" in already and flow.pc.ran == ["open Notepad"]
    assert mind.history.items[-1]["steps"] == ["Opened Notepad"] and mind.already == "" and mind.ahead == []


def test_simple_endings_never_reach_claude(mind, flow):
    assert finish(mind, flow, "Open Notepad and then open Calculator", "Open Notepad and then open") == "Opened Notepad, opened Calculator"
    assert flow.pc.ran == ["open Notepad", "open Calculator"] and not mind.thought


def test_what_was_learned_still_runs_after_an_early_start(mind, flow):
    mind.learned = {"open notepad and write my address": {"steps": ["open Notepad", "type 1 Main St"], "say": "Written"}}
    assert finish(mind, flow, "Open Notepad and write my address", "Open Notepad and write") == "Written"
    assert flow.pc.ran == ["open Notepad", "type 1 Main St"] and flow.pc.sures == [True, False] and not mind.thought


def test_an_early_start_is_part_of_what_is_learned(mind):
    mind.finished, mind.calls, mind.ahead = "Written", [["type hello"]], ["open Notepad"]
    mind.learn("open notepad and type hello")
    assert mind.learned["open notepad and type hello"]["steps"] == ["open Notepad", "type hello"]


@pytest.fixture
def agent(monkeypatch):
    import app
    made = app.Agent(dict(store.DEFAULTS))
    made.pc.apps, made.hearing, made.began, made.is_busy, made.shown = APPS, True, [], False, []
    made.brain.hands = ThreadPoolExecutor(1)
    monkeypatch.setattr(made, "busy", lambda: made.is_busy)
    monkeypatch.setattr(made, "begin", lambda text, spoken=False, other="", flow=None, **_: made.began.append((text, bool(flow))))
    monkeypatch.setattr(made, "show", lambda *what: made.shown.append(what))
    desk = Desk()
    monkeypatch.setattr("app.Flow", lambda pc, hands, *_: Flow(desk, hands))
    made.desk = desk
    return made


def settle(agent):
    agent.brain.hands.submit(lambda: None).result()


@pytest.mark.parametrize("words, target", [
    ("Click cancel on the new video playing", "cancel"), ("press the skip intro button", "skip intro"),
    ("Skip ad", "skip ad"), ("Zephyr, click cancel.", "cancel"), ("Hit not now", "not now"),
    ("click skip add", "skip ad"), ("skip the intro", "skip intro"),
    ("click cancel subscription", ""), ("don't click cancel", ""), ("should I click cancel?", ""),
    ("click send", ""), ("cancel", ""), ("click confirm", ""), ("maybe click dismiss", ""),
])
def test_quick_button_requires_a_clear_low_risk_request(words, target):
    assert commands.quick_button(words) == target


@pytest.fixture
def speaking(agent):
    agent.preview = Preview(agent.pc)
    agent.speech_start = time.monotonic(), 1, "Video", (0, 0)
    agent.history = history.History(saved=False)
    agent.clicked = []

    def click(target, start, claim):
        if claim():
            agent.clicked.append(target)
            return True
        return False

    agent.pc.quick_click = click
    return agent


def test_one_partial_click_even_when_the_final_words_add_detail(speaking):
    speaking.on_partly("Click cancel on the new")
    speaking.on_partly("Click cancel on the new video")
    settle(speaking)
    assert speaking.clicked == ["cancel"]
    speaking.on_talking(False)
    speaking.on_speech("Click cancel on the new video playing.")
    assert not speaking.began and len(speaking.history.items) == 1


def test_follow_up_after_an_early_click(speaking):
    speaking.on_partly("Click cancel")
    settle(speaking)
    speaking.on_speech("Click cancel and then open Notepad")
    assert speaking.began == [("open Notepad", False)]


def test_a_changed_partial_cancels_pending_click(speaking):
    with speaking.lining_up:
        speaking.on_partly("Click cancel")
        speaking.on_partly("Click cancel subscription")
    settle(speaking)
    assert not speaking.clicked


def test_reading_the_reply_does_not_run_its_instructions(speaking):
    speaking.reading = "Click Cancel to prevent the next video from starting."
    speaking.on_partly("Click cancel")
    settle(speaking)
    speaking.on_speech("Click cancel to prevent the next video from playing.")
    assert not speaking.began and not speaking.clicked
    assert not commands.reading_aloud("Zephyr, click cancel", speaking.reading)


def test_quick_click_miss_passes_to_normal_handling(speaking):
    speaking.pc.quick_click = lambda *_: False
    assert speaking.urgent("click cancel")
    speaking.on_partly("Click cancel")
    settle(speaking)
    speaking.on_speech("Click cancel")
    assert speaking.began == [("Click cancel", False)]


@pytest.mark.parametrize("option", ["instant", "flow", "careful"])
def test_quick_click_obeys_settings(speaking, option):
    speaking.settings[option] = option == "careful"
    speaking.on_partly("Click cancel")
    settle(speaking)
    assert not speaking.clicked and not speaking.urgent("click cancel")


def test_an_early_start_is_carried_on(agent):
    for _ in range(2):
        agent.on_partly("Open Notepad and then write")
    agent.on_speech("Open Notepad and then write a poem.")
    settle(agent)
    assert agent.desk.ran == ["open Notepad"] and agent.began == [("Open Notepad and then write a poem.", True)] and not agent.flow


def test_never_mind_takes_the_early_start_back(agent):
    for _ in range(2):
        agent.on_partly("Open Notepad and then write")
    agent.on_speech("Open Notepad and then write, no wait, open Paint.")
    settle(agent)
    assert agent.desk.closed == ["open Notepad"] and agent.began == [("Open Notepad and then write, no wait, open Paint.", False)]


@pytest.mark.parametrize("change", [{"flow": False}, {"instant": False}])
def test_the_setting_turns_it_off(agent, change):
    agent.settings = {**agent.settings, **change}
    for _ in range(2):
        agent.on_partly("Open Notepad and then write")
    assert not agent.flow


def test_nothing_starts_early_at_the_wrong_moment(agent):
    said = "Open Notepad and then write"
    for wrong in (lambda: setattr(agent, "is_busy", True), agent.question.set, lambda: setattr(agent, "call", object()), agent.off.set, lambda: setattr(agent, "last_reply", "Which one?")):
        wrong()
        agent.on_partly(said)
        agent.on_partly(said)
        assert not agent.flow
        agent.is_busy, agent.call, agent.last_reply = False, None, ""
        agent.question.clear()
        agent.off.clear()


def test_a_sentence_that_never_ended_is_cleared(agent):
    for _ in range(2):
        agent.on_partly("Open Notepad and then write")
    agent.drop_flow()
    settle(agent)
    assert not agent.flow and agent.desk.closed == ["open Notepad"] and agent.shown[-1] == ("say", "")


def listened(parts, slow=0.0, partly=True):
    voice, told = Voice.__new__(Voice), []
    voice.judge, voice.writer = ThreadPoolExecutor(1), ThreadPoolExecutor(1)
    voice.level, voice.silence, voice.changed = lambda _: None, 0.8, threading.Event()
    voice.sharp, voice.turn, voice.names, voice.other, voice.tidy = None, None, [], "", False
    voice.transcribe = lambda audio: (time.sleep(slow), f"{len(audio) // 512}")[1]
    voice.detector = SimpleNamespace(stream_reset=lambda: None, stream_feed=lambda chunk: SimpleNamespace(probs=[float(chunk[0])]))
    if partly:
        voice.partly = told.append
    fed = iter([chance for chance, count in parts for _ in range(count)])

    def feed():
        time.sleep(0.0005)
        return np.full(512, next(fed), np.float32)

    return voice.until_quiet(feed, threading.Event()), told


def test_words_are_passed_on_while_talking():
    text, told = listened([(0.9, 100), (0.0, 60)])
    assert text and len(told) >= 6 and [int(size) for size in told] == sorted(int(size) for size in told)
    assert int(told[-1]) <= 104


def test_nobody_listening_means_no_extra_reading():
    assert listened([(0.9, 100), (0.0, 60)], partly=False)[1] == []


def test_a_slow_pc_stops_reading_early(monkeypatch):
    monkeypatch.setattr("voice.HURRIED", 0.01)
    assert len(listened([(0.9, 200), (0.0, 60)], slow=0.03)[1]) == 2
