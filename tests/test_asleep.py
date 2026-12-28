import threading
import time

import pytest

import store


class Ear:
    silence, other, tone = -1.0, "", None

    def __init__(self):
        self.opened, self.said = 0, None

    def keep_listening(self, off, said):
        self.opened, self.said = self.opened + 1, said
        off.wait(5)


@pytest.fixture
def agent(monkeypatch):
    import app
    made = app.Agent(dict(store.DEFAULTS))
    made.voice, made.began, made.halted = Ear(), [], []
    monkeypatch.setattr(made, "begin", lambda text, *_, **__: made.began.append(text))
    monkeypatch.setattr(made, "halt", lambda *_: made.halted.append(True))
    yield made
    made.off.set()
    made.ear_off.set()


def until(true):
    end = time.monotonic() + 2
    while not true() and time.monotonic() < end:
        time.sleep(0.01)
    return true()


def test_minimizing_closes_the_microphone_without_stopping_the_work(agent):
    agent.talk()
    assert until(lambda: agent.hearing)
    agent.put_down(True)
    assert until(lambda: not agent.hearing and not agent.listening.is_set()) and not agent.halted


def test_nothing_opens_the_microphone_while_minimized(agent):
    agent.put_down(True)
    agent.talk()
    agent.open_mic(agent.hear)
    agent.on_speech("Open Notepad.")
    assert not agent.listening.is_set() and not agent.voice.opened and not agent.began


def test_opening_alone_does_not_listen_and_the_button_does(agent):
    agent.put_down(True)
    agent.put_down(False)
    assert not agent.listening.is_set() and not agent.voice.opened
    agent.talk()
    assert until(lambda: agent.hearing)


def test_a_question_while_minimized_leaves_the_microphone_closed(agent):
    agent.put_down(True)
    threading.Timer(0.1, agent.answer, ["Yes"]).start()
    assert agent.confirm("Press Send") is True and not agent.voice.opened


def test_minimizing_during_a_question_closes_its_microphone(agent):
    asking = threading.Thread(target=agent.confirm, args=("Press Send",), daemon=True)
    asking.start()
    assert until(lambda: agent.voice.opened)
    agent.put_down(True)
    assert until(lambda: not agent.listening.is_set()) and agent.question.is_set()
    agent.answer("No")
    asking.join(2)
    assert not asking.is_alive()


def test_a_call_keeps_its_notes_but_takes_no_requests(agent, monkeypatch):
    noted = []
    agent.call = type("Call", (), {"kind": "call", "add": lambda self, who, text: noted.append((who, text))})()
    monkeypatch.setattr(agent, "is_echo", lambda _: False)
    agent.open_mic(agent.hear)
    assert until(lambda: agent.hearing)
    agent.put_down(True)
    agent.on_speech("Zephyr, open Notepad.")
    assert agent.hearing and noted == [("Me", "Zephyr, open Notepad.")] and not agent.began and agent.mic_for_call


def test_the_bar_says_when_it_is_put_away_and_opened(monkeypatch):
    from PySide6.QtWidgets import QApplication
    import bar as bars
    QApplication.instance() or QApplication([])
    monkeypatch.setattr(bars, "save_settings", lambda *_: None)
    monkeypatch.setattr(bars, "lively", lambda: False)
    bar, told = bars.Bar(dict(store.DEFAULTS)), []
    monkeypatch.setattr(bar, "show", lambda: None)
    bar.put_down.connect(told.append)
    bar.close_button.click()
    bar.show_alarm("Call Sam")
    assert told == [True] and not bar.away
    bar.reopen()
    bar.reopen()
    assert told == [True, False]
    bar.close()


def test_the_power_button_sits_after_the_x_and_quits(monkeypatch):
    from PySide6.QtWidgets import QApplication
    import bar as bars
    QApplication.instance() or QApplication([])
    monkeypatch.setattr(bars, "save_settings", lambda *_: None)
    bar, told = bars.Bar(dict(store.DEFAULTS)), []
    bar.power.connect(lambda: told.append("quit"))
    bar.put_down.connect(told.append)
    row = bar.controls.layout()
    assert row.indexOf(bar.power_button) == row.indexOf(bar.close_button) + 1 == row.count() - 1
    bar.power_button.click()
    assert told == ["quit"]
    bar.set_compact(True)
    assert bar.power_button.isHidden()
    bar.close()


def test_after_minimizing_even_a_question_waits_for_the_listen_button(agent):
    agent.put_down(True)
    agent.put_down(False)
    threading.Timer(0.1, agent.answer, ["Yes"]).start()
    assert agent.confirm("Press Send") is True and not agent.voice.opened
    agent.talk()
    assert until(lambda: agent.hearing)
    agent.off.set()
    assert until(lambda: not agent.listening.is_set())
    asking = threading.Thread(target=agent.confirm, args=("Press Send",), daemon=True)
    opened = agent.voice.opened
    asking.start()
    assert until(lambda: agent.voice.opened > opened)
    agent.answer("No")
    asking.join(2)


def test_only_a_reminder_offers_ten_more_minutes(agent, monkeypatch):
    from datetime import datetime
    import alerts
    shown = []
    monkeypatch.setattr(agent, "show", lambda kind, data=None: shown.append((kind, data)))
    monkeypatch.setattr(agent, "busy", lambda: False)
    agent.fire("tell", "The build is done")
    agent.fire("do", "open Notepad")
    assert shown == [("news", "The build is done"), ("news", "Doing it now: open Notepad")] and agent.began == ["open Notepad"]
    shown.clear()
    monkeypatch.setattr("app.comtypes.CoInitializeEx", lambda *_: None)
    due = [[{"kind": "tell", "text": "Call Sam", "late": False, "at": datetime.now()}]]
    monkeypatch.setattr(agent.alerts, "due", lambda: due.pop() if due else (_ for _ in ()).throw(SystemExit))
    with pytest.raises(SystemExit):
        agent.keep_time()
    assert shown == [("alarm", "Call Sam")]


def test_loading_speech_never_locks_the_screen():
    import os
    import voice
    assert voice.transcribe_cpp and os.environ["GGML_VK_DISABLE_HOST_VISIBLE_VIDMEM"] == "1"


def test_quitting_ends_zephyr_even_when_something_is_stuck():
    import subprocess
    import sys
    import time
    from pathlib import Path
    code = """
import asyncio, sys, threading, time
from concurrent.futures import Future, ThreadPoolExecutor
sys.path.insert(0, 'zephyr')
import app
agent = app.Agent.__new__(app.Agent)
agent.loop, agent.task = asyncio.new_event_loop(), Future()
threading.Thread(target=agent.loop.run_forever, daemon=True).start()
agent.busy, agent.halt = lambda: True, lambda: None
class Stuck:
    async def close(self):
        await asyncio.sleep(60)
agent.brain = Stuck()
ThreadPoolExecutor(1).submit(time.sleep, 60)
print('leaving', flush=True)
agent.leave(3)
time.sleep(60)
"""
    began = time.monotonic()
    done = subprocess.run([sys.executable, "-c", code], cwd=Path(__file__).parent.parent, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30)
    assert "leaving" in done.stdout and done.returncode == 0, done.stderr
    assert time.monotonic() - began < 15
