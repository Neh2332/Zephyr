import asyncio
import concurrent.futures
import ctypes
import logging
import os
import sys
import tempfile
import threading
import time
import wave
import winsound
from collections import deque
from concurrent.futures import wait
from ctypes import wintypes
from datetime import datetime, timedelta
from pathlib import Path
from types import SimpleNamespace

import numpy as np
import win32event
from PySide6.QtCore import QLockFile, QPoint, QObject, Qt, QTimer, Signal
from PySide6.QtGui import QFont
from PySide6.QtWidgets import QApplication, QMenu, QSystemTrayIcon

import comtypes

import alerts
import calls
import commands
import eyes
import history
import intent
import mastermind
import mem
import memory
import safe
import store
import tone
import tongues
import updates
import voice
from brain import Brain, plan_used
from flow import Flow, Preview
from pc import PC, along, auto, names_in
from bar import Bar
from motion import lively
from settings_window import SettingsWindow
from ui import THEMES, Callout, Overlay, Pointer, icon, load_fonts, menu_style, pointer_icon, soften, stay_in_front

VERSION = "1.0.0"
ESC = 0x1B
WELCOME = {"1": "Updated", "failed": "The update didn't work, so the version before is back"}
CALLS = {"settings": "ZephyrSettings", "quit": "ZephyrQuit"}
STARTED = "ZephyrStarted"
MIC_TROUBLE = "The microphone didn't work. Pick another one in settings, or check Windows Settings, Privacy, Microphone"
ONCE, SPACE, WM_HOTKEY = 0x4000, 0x20, 0x0312
SPEEDS = {"Deliberate": 2.0, "Balanced": 1.0, "Fast": 0.35}


class Signals(QObject):
    show = Signal(str, object)
    ask = Signal(str, list, str)


class Agent:
    def __init__(self, settings):
        self.signals = Signals()
        self.show, self.job = self.signals.show.emit, None
        self.history = history.History(lambda: self.show("past", None))
        self.ear = intent.Ear(lambda: self.show("past", None))
        self.pc = PC(self.tell, self.confirm)
        self.brain = Brain(self.pc, self.tell, self.ask, past=self.history)
        self.loop = self.brain.loop = asyncio.new_event_loop()
        self.voice, self.task, self.last_esc, self.about = None, None, 0.0, ""
        self.newer, self.updating = False, threading.Lock()
        self.listening, self.off, self.hearing = threading.Event(), threading.Event(), False
        self.asleep, self.shut, self.ear_off, self.app_names = False, False, threading.Event(), []
        self.waiting, self.lining_up, self.last_reply = deque(maxlen=5), threading.RLock(), ""
        self.question, self.answered, self.reply, self.deciding = threading.Event(), threading.Event(), "", False
        self.speech_start = None
        self.reading = ""
        self.observer = concurrent.futures.ThreadPoolExecutor(1, initializer=comtypes.CoInitialize)
        self.preview = None
        self.asking, self.testing, self.asked_at = threading.Lock(), False, 0.0
        self.bar_window, self.options, self.overheard = 0, [], False
        self.alerts, self.memory = alerts.Alerts(lambda: self.show("kept", None)), memory.Memory(lambda: self.show("kept", None))
        self.taste, self.partner = memory.Memory(lambda: self.show("kept", None), "TASTE"), None
        self.briefing, self.mem = set(), mem.Mem(lambda: self.show("kept", None))
        self.pc.alerts, self.pc.memory, self.pc.mem, self.pc.watch = self.alerts, self.memory, self.mem, self.add_watch
        self.pc.unwatch = self.stop_watch
        self.watches, self.call, self.desktop, self.call_off, self.called_at, self.mic_for_call = [], None, None, threading.Event(), 0.0, False
        self.brain.on_call = lambda: self.call.recent() if self.call else ""
        self.sharpening, self.flow = threading.Lock(), None
        self.pc.kit.hear = lambda sound: self.voice.timed(sound) if self.voice else []
        self.apply(settings)

    def apply(self, settings):
        self.settings = settings
        self.pc.tempo = SPEEDS[settings["speed"]]
        self.brain.set_instructions(settings["instructions"])
        self.brain.always_shot = settings["screenshots"] == "Always"
        self.brain.way = settings["claude"]
        self.brain.use_instant, self.mem.on = settings["instant"], settings["learn"]
        self.ear.on, self.brain.keep_log = settings["only_mine"], settings["log"]
        self.pc.kit.mail, self.pc.kit.careful = settings["mail"], settings["careful"]
        self.pc.direct_sends = settings["direct_sends"]
        if settings["careful"] or not settings["live_context"]:
            self.drop_preview()
        if settings["careful"] or not settings["learn"]:
            self.pc.last_contact = None
        self.brain.set_careful(settings["careful"])
        tongues.now = settings["language"]
        if self.voice:
            if self.voice.microphone != settings["microphone"]:
                self.voice.changed.set()
            self.voice.microphone, self.voice.tidy = settings["microphone"], settings["tidy_speech"]
            self.voice.silence, self.voice.language = store.SILENCE[settings["silence"]], tongues.NAMES[settings["language"]]
            self.voice.names = [*store.own_words(settings), *self.app_names]
            if bool(self.voice.sharp) != self.hears_closely() and not self.sharpening.locked():
                threading.Thread(target=self.sharpen, daemon=True).start()

    def hears_closely(self):
        return self.settings["hearing"] == "Best" or self.settings["language"] != "English"

    def sharpen(self):
        with self.sharpening:
            try:
                wanted = self.hears_closely()
                if wanted and voice.missing_models((voice.SHARP,)):
                    voice.fetch_models(lambda share: self.show("fetching", share), (voice.SHARP,))
                    self.show("fetching", 1.0)
                if wanted and not self.voice.sharpen(True):
                    self.show("notice", "Your graphics card is busy, so I'm using light understanding for now")
                elif not wanted:
                    self.voice.sharpen(False)
            except Exception:
                logging.exception("The better speech model did not load")

    def watch_updates(self):
        time.sleep(updates.FIRST_CHECK)
        while True:
            self.check_updates(quietly=True)
            time.sleep(updates.BETWEEN)

    def check_updates(self, quietly=False):
        if not self.updating.acquire(blocking=False):
            return
        try:
            if not quietly:
                self.show("update", "Checking")
            known, self.newer = self.newer, updates.waiting()
            self.show("update", "")
            if self.newer and not known and quietly:
                self.show("notice", "A new version of Zephyr is ready. Say \"update yourself\", or press Update in settings")
        except Exception as error:
            logging.exception("Checking for updates failed")
            if not quietly:
                self.show("update", f"Couldn't check. {error}")
        finally:
            self.updating.release()

    def update(self):
        threading.Thread(target=self.get_update if self.newer else self.check_updates, daemon=True).start()

    def get_update(self, asked=False):
        if not updates.installed():
            self.show("notice", "Only the installed app can update itself")
            return
        if asked:
            self.check_updates()
            if not self.newer:
                self.show("notice", "You already have the newest version")
                return
        if self.call:
            self.show("notice", "I'll wait until you're done here. Try again after it")
            return
        if not self.updating.acquire(blocking=False):
            return
        try:
            self.show("update", "Updating")
            self.show("notice", "Updating. Zephyr restarts by itself when it's done")
            updates.install()
        except Exception as error:
            logging.exception("The update failed")
            self.show("update", f"Didn't update. {error}")
            self.show("notice", f"The update didn't work, so nothing changed. {error}")
        finally:
            self.updating.release()

    def start(self):
        if updates.installed():
            threading.Thread(target=self.watch_updates, daemon=True).start()
        for work in (self.loop.run_forever, self.watch_keys, self.prepare, self.keep_time, self.lock_files):
            threading.Thread(target=work, daemon=True).start()

    def lock_files(self):
        try:
            safe.trim_log()
        except OSError:
            logging.exception("The activity log couldn't be trimmed")
        for folder in [store.DATA, *([updates.CODE.parent] if updates.installed() else [])]:
            if folder.exists() and not store.lock_folder(folder):
                logging.warning("%s couldn't be locked to this account", folder.name)

    def prepare(self):
        connecting = asyncio.run_coroutine_threadsafe(self.brain.connect(), self.loop)
        apps = threading.Thread(target=self.pc.load_apps, daemon=True)
        apps.start()
        threading.Thread(target=eyes.read, args=(eyes.Image.new("RGB", (64, 64)),), daemon=True).start()
        try:
            first = (voice.SPEECH, voice.DETECTOR, voice.TURN)
            if voice.missing_models(first):
                self.show("starting", "Downloading speech")
                voice.fetch_models(lambda share: self.show("starting", f"Downloading speech, {share:.0%}"), first)
            self.voice = voice.Voice(lambda level: self.show("level", level))
            self.voice.talking = self.on_talking
            self.voice.partly = self.on_partly
            self.voice.urgent = self.urgent
            self.voice.simple = lambda text: self.settings["instant"] and self.settings["language"] == "English" and not (self.busy() or self.call or self.question.is_set()) and commands.simple(commands.fix_names(text, self.pc.apps), self.pc.apps)
            self.apply(self.settings)
            apps.join(20)
            self.app_names = [name for name in commands.names_to_hear(self.pc.apps) if not name.startswith("Open ")]
            self.voice.names = [*store.own_words(self.settings), *self.app_names]
        except Exception as error:
            logging.exception("Speech did not start")
            self.show("notice", f"Talking isn't available, but you can type. {error}")
        try:
            connecting.result(60)
        except Exception as error:
            logging.exception("Claude did not connect")
            self.show("account", (str(error) or "Couldn't reach Claude. Check your internet", False))
            self.show("signin", None)
            return
        apps.join(20)
        self.show("ready", None)

    def add_watch(self, watch):
        self.watches = [w for w in self.watches if (w.hwnd, w.kind, w.target) != (watch.hwnd, watch.kind, watch.target)][-9:] + [watch]
        self.show("kept", None)

    def stop_watch(self, watch):
        self.watches = [w for w in self.watches if w is not watch]
        self.show("kept", None)

    def keep_time(self):
        comtypes.CoInitializeEx(comtypes.COINIT_MULTITHREADED)
        client, looked_at, watched_at = None, 0.0, time.monotonic()
        while True:
            try:
                for alert in self.alerts.due():
                    late = f"{alert['text']} (was {alerts.spell(alert['at'])})" if alert["late"] else alert["text"]
                    self.fire(alert["kind"], alert["text"] if alert["kind"] == "do" else late, "alarm")
                if self.watches and time.monotonic() - looked_at > 1.5:
                    client = client or auto.uiautomation._AutomationClient()
                    seen = {}
                    for watch in self.watches[:]:
                        if watch.hwnd not in seen:
                            seen[watch.hwnd] = names_in(watch.hwnd, client=client)
                        words = watch.check(seen[watch.hwnd], time.monotonic())
                        if words:
                            self.stop_watch(watch)
                            self.fire(watch.action if words == watch.text else "tell", words)
                    looked_at = time.monotonic()
                if time.monotonic() - watched_at > 10:
                    spent, watched_at = min(20, time.monotonic() - watched_at), time.monotonic()
                    if self.mem.on and not self.busy() and (seen := self.pc.in_front()):
                        self.mem.saw(*seen, spent / 60)
            except Exception:
                logging.exception("A reminder or alert failed")
                time.sleep(5)
            time.sleep(0.25)

    def fire(self, kind, text, card="news"):
        if kind == "tell":
            self.show(card, text)
            return
        self.show("news", f"Doing it now: {text}")
        with self.lining_up:
            if self.busy():
                self.waiting.append(text)
            else:
                self.begin(text)

    def toggle_call(self):
        self.set_call(not self.call)

    def toggle_mind(self):
        self.set_call(not self.minding(), "mastermind")

    def minding(self):
        return bool(self.call) and self.call.kind == "mastermind"

    def set_call(self, on, kind="call"):
        if on and self.call:
            running = "Masterminding" if self.minding() else "Call mode"
            self.show("notice", f"{running} is already on" if self.call.kind == kind else f"{running} is on. End it first")
        elif not on and self.call and self.call.kind != kind:
            self.show("notice", "Call mode isn't on" if kind == "call" else "Masterminding isn't on")
        elif on and not self.voice:
            self.show("notice", "Speech is still getting ready. Try again in a moment")
        elif on:
            self.mic_for_call, self.called_at = not self.hearing, 0.0
            if kind == "mastermind":
                session = mastermind.Session()
                self.partner = mastermind.Partner(session, self.brain, self.taste, self.show, self.run_for_partner)
                self.partner.task = asyncio.run_coroutine_threadsafe(self.partner.attend(), self.loop)
                self.call = session
            else:
                self.call = calls.Call()
            self.call_off.clear()
            threading.Thread(target=self.follow_call, args=(self.call,), daemon=True).start()
            if not self.hearing:
                self.open_mic(self.hear)
            self.show("call", self.call)
        elif self.call:
            self.end_call()

    def follow_call(self, call):
        comtypes.CoInitializeEx(comtypes.COINIT_MULTITHREADED)
        failed = 0
        while not self.call_off.is_set() and failed < 4:
            desktop, moved = None, threading.Event()
            try:
                desktop = self.desktop = calls.Desktop().open()
                using = calls.speaker()

                def watch():
                    comtypes.CoInitializeEx(comtypes.COINIT_MULTITHREADED)
                    while not moved.wait(1):
                        if self.call_off.is_set() or not desktop.stream.is_active() or calls.speaker() != using:
                            moved.set()

                threading.Thread(target=watch, daemon=True).start()
                self.voice.follow(desktop, moved, lambda text: call.add("Them", text), lambda level: self.show("them", level))
                failed = 0
            except Exception:
                logging.exception("Desktop audio failed")
                failed += 1
                self.call_off.wait(1)
            finally:
                moved.set()
                if desktop:
                    try:
                        desktop.close()
                    except Exception:
                        pass
        if failed:
            self.show("notice", "I can't hear your desktop audio, so the notes will only have your side")

    def end_call(self):
        call, self.call = self.call, None
        self.call_off.set()
        self.desktop = None
        self.show("call", None)
        if self.mic_for_call and self.hearing:
            self.off.set()
        if call.kind == "mastermind":
            partner, self.partner = self.partner, None
            asyncio.run_coroutine_threadsafe(self.wrap_up(call, partner), self.loop)
        else:
            asyncio.run_coroutine_threadsafe(self.write_notes(call), self.loop)

    def brief(self, path=None):
        path = Path(path) if path else self.call.path if self.minding() else next(iter(mastermind.recent(1)), None)
        if not path:
            self.show("notice", "There's no masterminding session yet")
        elif path not in self.briefing:
            self.briefing.add(path)
            asyncio.run_coroutine_threadsafe(self.get_brief(path), self.loop)

    async def get_brief(self, path):
        try:
            text = mastermind.brief_of(path)
            if not text:
                self.show("brief", (path, "Writing", ""))
                text = await mastermind.write_brief(path, self.brain, self.taste)
            self.show("brief", (path, "Copied", text))
        except Exception as error:
            logging.exception("The brief failed")
            self.show("brief", (path, f"That didn't work. {str(error) or 'Claude took too long'}", ""))
        finally:
            self.briefing.discard(path)

    def run_for_partner(self, text):
        with self.lining_up:
            if self.busy():
                self.waiting.append(text)
                self.show("notice", "I'll do that next")
            else:
                self.begin(text, voiced=True)

    async def wrap_up(self, session, partner):
        about = "Masterminding"
        partner.over = True
        partner.wake.set()
        await asyncio.sleep(1)
        try:
            await asyncio.wait_for(asyncio.wrap_future(partner.task), 65)
        except Exception:
            logging.exception("The masterminding session did not end cleanly")
        if len(session.transcript()) < 40:
            await partner.close()
            session.discard()
            self.show("notes", ("Nothing was said, so there are no notes", "", about))
            return
        self.show("notes", ("Writing down where you landed", "", about))
        words = "Here's where you landed"
        try:
            await partner.finish()
            count = {kind: sum(item["kind"] == kind for item in session.board) for kind in mastermind.HEADS}
            words = f"{count['decided']} decided, {count['open']} still open"
        except Exception as error:
            logging.exception("The masterminding notes failed")
            session.save()
            words = f"I saved what was said, but couldn't finish the notes. {error}"
        self.brain.untold.append("finished a masterminding session, which the user reads on the Masterminding page")
        self.show("notes", (words, str(session.path), about))
    async def write_notes(self, call):
        await asyncio.sleep(1)
        transcript = call.transcript()
        if len(transcript) < 40:
            call.discard()
            self.show("notes", ("Call mode is off. Nothing was said, so there are no notes", ""))
            return
        self.show("notes", ("Writing the call notes", ""))
        try:
            notes = await self.brain.summarize(transcript)
        except Exception as error:
            logging.exception("The call notes failed")
            call.finish("The summary could not be written.")
            self.show("notes", (f"I saved the transcript, but couldn't write the summary. {error}", str(call.path)))
            return
        call.finish(notes)
        self.brain.untold.append("took notes on a call, which the user reads on the Calls page")
        self.show("notes", ("Your call notes are ready", str(call.path)))

    def is_echo(self, text):
        desktop = self.desktop
        if not desktop:
            return False
        start, end = self.voice.span
        sound = desktop.between(start - 0.8, end + 0.8)
        return sound is not None and calls.same_words(text, self.voice.words_in(sound))

    def meant_for_me(self, text):
        if not self.call:
            return text
        call = self.call
        if self.is_echo(text):
            return ""
        if self.minding() and commands.ends_session(commands.called(text) or text):
            self.set_call(False, "mastermind")
            return ""
        asked, waited = commands.called(text), time.monotonic() - self.called_at < 8
        if self.minding() and asked is None and (ending := commands.TO_ZEPHYR.fullmatch(text)):
            asked = ending["words"]
        self.called_at = 0.0
        if asked is None and not waited:
            call.add("Me", text)
            return ""
        if asked == "":
            self.called_at = time.monotonic()
            self.show("notice", "Go ahead")
        meant = text if asked is None else asked
        return "" if meant and self.minding() and self.to_partner(meant) else meant

    def to_partner(self, text):
        partner = self.partner
        if not partner or self.question.is_set() or commands.stopping(text) is not None or commands.plain(text) in commands.LISTEN_OFF or self.settings["instant"] and commands.match(text, self.pc.apps):
            return False
        self.call.add("Me", text)
        partner.ask(text)
        return True

    def use_key(self, key):
        threading.Thread(target=self.take_key, args=(key.strip(),), daemon=True).start()

    def take_key(self, key):
        self.show("account", ("Checking your key" if key else "No key saved. Zephyr needs one to think.", False))
        try:
            store.save_key(key)
            asyncio.run_coroutine_threadsafe(self.reconnect() if key else self.brain.close(), self.loop).result(60)
            if not key:
                return
        except Exception as error:
            self.show("account", (f"That didn't work. {error}", False))
            return
        self.show("ready", None)

    async def reconnect(self):
        await self.brain.close()
        await self.brain.connect()

    def watch_keys(self):
        user32, registered = ctypes.windll.user32, ""
        message, was = wintypes.MSG(), {}
        calls = {kind: win32event.CreateEvent(None, False, False, name) for kind, name in CALLS.items()}
        while True:
            wanted, talk = self.settings["shortcut"], store.TALK_KEYS[self.settings["talk_key"]]
            if registered != wanted:
                user32.UnregisterHotKey(None, 1)
                registered = wanted
                if not user32.RegisterHotKey(None, 1, ONCE | store.SHORTCUTS[registered], SPACE):
                    self.show("notice", f"Another app is using {registered}. Pick a different one in settings")
            while user32.PeekMessageW(ctypes.byref(message), None, 0, 0, 1):
                if message.message == WM_HOTKEY:
                    self.show("summon", None)
            for kind, call in calls.items():
                if win32event.WaitForSingleObject(call, 0) == win32event.WAIT_OBJECT_0:
                    self.show(kind, None)
            if self.busy():
                self.pc.notice_user()
            for key in (talk, ESC):
                now = bool(user32.GetAsyncKeyState(key) & 0x8000)
                if now and not was.get(key, True):
                    self.talk() if key == talk else self.escape()
                was[key] = now
            time.sleep(0.012)

    def escape(self):
        now = time.monotonic()
        if now - self.pc.own_esc < 0.3 or ctypes.windll.user32.GetForegroundWindow() == self.bar_window:
            return
        if now - self.last_esc < 1:
            self.halt()
        self.last_esc = now

    def busy(self):
        return self.task is not None and not self.task.done()

    def put_down(self, on):
        self.asleep = on
        if not on:
            return
        self.shut = True
        self.ear_off.set()
        if self.call:
            self.mic_for_call = True
        elif not self.testing:
            self.off.set()
        self.drop_flow()

    def talk(self):
        if self.testing or self.asleep:
            return
        self.shut = False
        if self.hearing:
            self.stop_listening()
        elif not self.voice:
            self.show("notice", "Speech is still getting ready. You can type for now")
        else:
            self.open_mic(self.hear)

    def stop_listening(self):
        self.off.set()
        self.drop_preview()
        self.drop_flow()
        self.halt()

    def test(self):
        if self.voice and not self.listening.is_set() and not self.busy():
            self.testing = True
            self.open_mic(self.try_mic)

    def open_mic(self, work):
        if self.listening.is_set():
            return
        self.listening.set()
        self.off.clear()
        if self.asleep and not (self.call or self.testing):
            self.listening.clear()
            return
        threading.Thread(target=work, daemon=True).start()

    def try_mic(self):
        self.show("test", (True, "Listening"))
        try:
            text = self.voice.listen(self.off)
            words = f"Heard: {text}" if text else "Nothing heard"
        except Exception:
            logging.exception("The microphone failed")
            words = MIC_TROUBLE
        self.testing = False
        self.listening.clear()
        self.show("test", (False, words))

    def hear(self):
        self.hearing = True
        self.show("hearing", (True, ""))
        trouble, failed_at = "", []
        while not self.off.is_set():
            try:
                self.voice.keep_listening(self.off, self.on_speech)
            except Exception:
                logging.exception("The microphone failed")
                failed_at = [t for t in failed_at if time.monotonic() - t < 30] + [time.monotonic()]
                if len(failed_at) > 2:
                    trouble = MIC_TROUBLE
                    break
                self.off.wait(0.5)
                if not self.off.is_set():
                    voice.microphones(refresh=True)
        self.hearing = False
        self.listening.clear()
        self.show("hearing", (False, trouble))

    def drop_preview(self):
        if self.preview:
            self.preview.stopped.set()
            self.preview = None

    def on_talking(self, on):
        self.show("talking", on)
        if not on and self.preview:
            self.preview.stopped.set()
        if on and not self.testing and not self.asleep:
            self.drop_preview()
            self.speech_start = self.pc.speech_context()
            if self.settings["live_context"] and not self.settings["careful"] and not self.off.is_set() and not self.call and not self.busy() and not self.question.is_set():
                self.preview = Preview(self.pc)
                self.observer.submit(self.preview.observe)
        if on and not self.testing and not self.call:
            self.drop_flow()
            if not self.busy():
                asyncio.run_coroutine_threadsafe(self.brain.get_ready(), self.loop)

    def urgent(self, text):
        if self.busy():
            return not self.call and commands.stopping(text) is not None
        return bool(self.preview and self.can_start() and commands.quick_button(text) and not commands.reading_aloud(text, self.reading))

    def can_start(self):
        return self.settings["instant"] and self.settings["flow"] and self.hearing and not (
            self.off.is_set() or self.testing or self.asleep or self.call or self.question.is_set() or
            self.settings["careful"] or self.busy() or self.waiting or self.last_reply.endswith("?"))

    def click_early(self, preview, target, start):
        def claim():
            with self.lining_up:
                if self.preview is not preview or preview.stopped.is_set() or not self.can_start() or commands.quick_button(preview.words, partial=True) != target:
                    return False
                preview.clicked = target
                return True

        try:
            if self.pc.quick_click(target, start, claim):
                self.ear.used()
                note = history.Note(f"Clicking {target}", start[1], "click")
                note.kind = "safe"
                self.history.record(f"Click {target}", [note], f"Clicked {target}", "done")
        except Exception:
            logging.exception("Early click failed")
            if preview.clicked:
                self.show("notice", f"Couldn't verify the click on {target}")

    def on_partly(self, text):
        if not self.can_start():
            return
        with self.lining_up:
            if commands.reading_aloud(text, self.reading):
                text = ""
            if self.preview:
                preview = self.preview
                preview.words = "" if commands.stopping(text) is not None or commands.changed_mind(text) else commands.fix_names(text, self.pc.apps)
                if not preview.attempted and not preview.stopped.is_set() and (target := commands.quick_button(preview.words, partial=True)) and self.wanted(text):
                    preview.attempted = True
                    self.brain.hands.submit(self.click_early, preview, target, self.speech_start)
                return
            if not text or commands.stopping(text) is not None or commands.changed_mind(text):
                return
            if not self.flow:
                self.flow, self.job = Flow(self.pc, self.brain.hands), None
            self.flow.hear(commands.fix_names(text, self.pc.apps))

    def drop_flow(self):
        flow, self.flow = self.flow, None
        if flow and flow.done:
            flow.drop()
            self.show("say", "")

    def on_speech(self, text):
        other = self.voice.other if self.voice and not self.call else ""
        if self.asleep:
            if self.call and not self.is_echo(text):
                self.call.add("Me", text)
            return
        text = self.meant_for_me(text)
        if not text:
            return
        with self.lining_up:
            if self.preview and self.preview.clicked:
                clicked = self.preview.clicked
                self.drop_preview()
                parts = commands.clauses(text)
                if len(parts) < 2 or commands.quick_button(parts[0]) != clicked or commands.changed_mind(text):
                    return
                text, other = " and then ".join(parts[1:]), ""
            if not self.question.is_set() and commands.reading_aloud(text, self.reading):
                self.drop_preview()
                self.drop_flow()
                return
        text, other = commands.fix_names(text, self.pc.apps), commands.fix_names(other, self.pc.apps)
        said = commands.plain(text)
        flow = self.flow
        if flow and flow.done and not self.busy() and not self.question.is_set() and flow.agrees(text):
            self.flow = None
            with self.lining_up:
                self.begin(text, True, other, flow=flow)
            return
        self.drop_flow()
        if said in commands.LISTEN_OFF:
            self.stop_listening()
        elif self.busy() and (rest := commands.stopping(text)) is not None and (said in commands.STOP or not (self.question.is_set() and commands.verdict(text))):
            with self.lining_up:
                self.halt()
                if commands.plain(rest) and commands.plain(rest) not in commands.NOISE:
                    self.waiting.append(rest)
        elif self.busy() and self.job and not (self.question.is_set() and (commands.verdict(text) or not self.deciding)) and commands.correcting(text):
            self.redirect(text, True)
        elif self.question.is_set():
            self.on_answer(text)
        elif said and (said not in commands.NOISE or self.last_reply.endswith("?")):
            meant, foreign = "request" if self.last_reply.endswith("?") else commands.meant(text), self.settings["language"] != "English"
            if not foreign and (meant == "talk" or not self.wanted(text)):
                return
            with self.lining_up:
                if self.busy():
                    self.waiting.append(text)
                    if meant == "request" and not (self.job and self.job.quiet):
                        self.show("notice", "I'll do that next")
                else:
                    self.begin(text, True, other, direct=True)

    def wanted(self, text):
        if self.last_reply.endswith("?") and time.monotonic() - self.ear.used_at < 60 or commands.called(text) is not None or self.settings["instant"] and commands.match(text, self.pc.apps):
            return True
        if self.ear.for_me(text):
            return True
        self.note_tone(self.voice and self.voice.tone, False)
        return False

    def note_tone(self, measured, for_me):
        def write():
            try:
                tone.note(measured.result(5), for_me)
            except Exception:
                logging.exception("The tone of voice couldn't be noted")

        if measured and self.settings["only_mine"]:
            threading.Thread(target=write, daemon=True).start()

    def was_mine(self, line):
        self.ear.mine(line)
        self.submit(line["text"])

    def on_answer(self, text):
        too_soon = time.monotonic() - self.asked_at < self.voice.silence + 0.3 if self.voice else False
        if not self.question.is_set() or too_soon:
            return
        direct = commands.called(text)
        if self.deciding:
            self.settle_it(text)
        elif direct:
            self.answer(direct)
        elif self.options:
            chosen = commands.picks(text, self.options) or commands.verdict(text)
            if chosen:
                self.answer(chosen)
            elif commands.plain(text) not in commands.NOISE and commands.replies(text, self.about):
                self.answer(f"{text} (their own words instead of a choice, so go by them. If it wasn't meant for you, ask again)")
        elif commands.plain(text) not in commands.NOISE or commands.verdict(text):
            self.answer(f"{text} (heard by the microphone. If it doesn't answer your question, it wasn't meant for you, so ask again)")

    def settle_it(self, text, typed=False):
        if commands.verdict(text):
            self.answer(text)
        elif commands.plain(text) in commands.NOISE or not self.job or not (typed or commands.meant(text) == "request" or commands.correcting(text) or commands.replies(text, self.about) and len(commands.long_words(text) & commands.long_words(self.about)) > 1):
            return
        elif commands.LATER.match(text):
            self.waiting.append(text)
            self.show("notice", "I'll do that next")
        else:
            self.redirect(text, not typed)

    def write_answer(self, text):
        if self.deciding and self.question.is_set() and text not in self.options:
            self.settle_it(text, typed=True)
        else:
            self.answer(text)

    def hear_reply(self, text):
        text = self.meant_for_me(text)
        if text:
            self.on_answer(text)

    def hear_answer(self):
        self.show("ear", True)
        try:
            self.voice.keep_listening(self.ear_off, self.hear_reply)
        except Exception:
            logging.exception("The microphone failed")
            self.show("notice", "Your microphone couldn't be opened, so type or click your answer")
        self.listening.clear()
        self.show("ear", False)

    def submit(self, text):
        if self.minding():
            if commands.ends_session(text):
                self.set_call(False, "mastermind")
                return
            if self.to_partner(commands.called(text) or text):
                return
        with self.lining_up:
            self.drop_flow()
            if self.busy() and self.job and commands.correcting(text):
                self.redirect(text)
                return
            if self.busy():
                self.halt()
            self.begin(text, direct=True)

    def redirect(self, text, voiced=False):
        with self.lining_up:
            earlier, queued = self.job, list(self.waiting)
            earlier.replaced, earlier.pending = True, self.about if self.deciding and self.question.is_set() else ""
            self.halt("Changing course")
            self.waiting.extend(queued)
            self.begin(text, earlier=earlier, voiced=voiced)

    def undo(self, chosen):
        with self.lining_up:
            item = self.history.find(chosen)
            if self.busy():
                self.show("notice", "Zephyr is busy. Try that again when it's done")
            elif item:
                self.begin(f"Undo: {item['request']}", undo=chosen)

    def tell(self, kind, data):
        job = self.job
        if job and job.quiet and kind in ("act", "shapes"):
            self.wake(job)
        self.show(kind, data)

    def wake(self, job):
        if job.quiet:
            job.quiet = False
            self.show("heard", "" if job.voiced else job.text)

    def begin(self, text, spoken=False, other="", earlier=None, undo="", voiced=False, flow=None, direct=False):
        quiet = spoken and not flow and not self.last_reply.endswith("?") and commands.meant(text) == "maybe"
        self.job = SimpleNamespace(text=text, quiet=quiet, voiced=spoken or voiced, replaced=False, pending="", earlier=earlier, undo=undo, flow=flow, entry="", tone=self.voice.tone if spoken and self.voice else None, notes=[], story=[*(earlier.story if earlier else []), text])
        self.job.direct = direct and not quiet
        self.job.speech_start = self.speech_start if direct and spoken else None
        preview = self.preview
        if preview and self.job.direct and spoken and not self.settings["careful"]:
            self.job.changes, self.job.plan = preview.finish(text)
            if not self.settings["flow"]:
                self.job.plan = None
        self.drop_preview()
        self.speech_start = None
        if not quiet:
            self.show("heard", "" if self.job.voiced else text)
        self.task = asyncio.run_coroutine_threadsafe(self.work(text, self.task, spoken, other, self.job), self.loop)
        self.task.add_done_callback(self.next_up)

    def next_up(self, _):
        with self.lining_up:
            if self.waiting and not self.busy():
                self.begin(self.waiting.popleft(), True)

    async def work(self, text, previous, spoken, other="", job=None):
        if previous and not previous.done():
            await asyncio.wait([asyncio.wrap_future(previous)], timeout=10)
        if not job.quiet:
            self.show("act", "Changing course" if job.earlier else "Reading the screen")
            away = threading.Event()
            self.show("aside", away)
            await asyncio.to_thread(away.wait, 0.5)
        try:
            result = await self.brain.run(text, other, job)
        except Exception as error:
            logging.exception("A task failed")
            await self.brain.close()
            result = "Stopped." if self.pc.stop.is_set() else f"That didn't work: {error}"
        job.notes = [*(job.earlier.notes if job.earlier else []), *self.pc.journal]
        if job.replaced:
            return
        self.note_tone(job.tone, commands.plain(result) != "ignore")
        if commands.plain(result) != "ignore":
            self.ear.used()
        if (spoken or job.earlier) and commands.plain(result) == "ignore":
            if job.quiet:
                return
            result = ""
        self.wake(job)
        self.last_reply = result
        self.show("say", result)

    def halt(self, words="Stopping"):
        self.waiting.clear()
        self.drop_flow()
        if self.busy():
            self.pc.stop.set()
            self.answer("")
            asyncio.run_coroutine_threadsafe(self.make_sure(self.task), self.loop)
            self.show("act", words)

    def leave(self, longest=4):
        end = threading.Timer(longest, os._exit, (0,))
        end.daemon = True
        end.start()
        try:
            task = self.task if self.busy() else None
            self.halt()
            if task:
                wait([task], 2)
            asyncio.run_coroutine_threadsafe(self.brain.close(), self.loop).result(longest)
        except Exception:
            logging.exception("Claude did not close in time")
        end.cancel()

    async def make_sure(self, task):
        if task.done():
            return
        try:
            await asyncio.wait_for(self.brain.halt(), 3)
        except Exception:
            logging.exception("Claude did not stop when asked")
        await asyncio.wait([asyncio.wrap_future(task)], timeout=3)
        if not task.done():
            await self.brain.close()

    def ask(self, question, options, detail=""):
        with self.asking:
            self.reply, self.options, self.about = "", options, f"{question} {detail}".strip()
            self.answered.clear()
            self.question.set()
            self.asked_at = time.monotonic()
            if self.job:
                self.wake(self.job)
            self.signals.ask.emit(question, options, detail)
            ear = None
            self.ear_off.clear()
            if self.deciding and self.voice and not self.asleep and not self.shut and not self.listening.is_set():
                self.listening.set()
                ear = threading.Thread(target=self.hear_answer, daemon=True)
                ear.start()
            self.answered.wait(120)
            self.question.clear()
            self.answered.set()
            self.ear_off.set()
            if ear:
                ear.join(2)
            self.show("resume", None)
            return "" if self.pc.stop.is_set() else self.reply

    def confirm(self, what, detail=""):
        self.deciding = True
        try:
            return commands.verdict(self.ask(f"{what}?", ["Yes", "No"], detail)) == "yes"
        finally:
            self.deciding = False

    def answer(self, text):
        self.reply = text
        self.answered.set()
        self.ear_off.set()


class Interface:
    def __init__(self, app, agent, settings):
        self.agent, self.settings, self.dismissals, self.step = agent, settings, [], None
        area = app.primaryScreen().geometry()
        self.pointer = Pointer((area.center().x(), area.bottom() - 60))
        self.overlays = [Overlay(screen, self.pointer) for screen in app.screens()]
        self.bar = bar = Bar(settings)
        self.window = window = SettingsWindow(settings, VERSION, lambda: voice.microphones(refresh=not agent.listening.is_set()), agent)
        bar.asked.connect(agent.submit)
        bar.answered.connect(agent.write_answer)
        bar.mic.connect(self.listen)
        bar.put_down.connect(agent.put_down)
        bar.power.connect(app.quit)
        bar.stop.connect(lambda: agent.halt())
        bar.opened.connect(window.open)
        bar.call.connect(agent.toggle_call)
        bar.mind.connect(agent.toggle_mind)
        bar.snoozed.connect(lambda text: self.snooze(600, text))
        bar.noted.connect(window.open_notes)
        bar.briefed.connect(agent.brief)
        window.briefed.connect(agent.brief)
        window.called.connect(agent.toggle_call)
        window.minded.connect(agent.toggle_mind)
        window.undone.connect(agent.undo)
        self.last_alarm, self.hauling = "", None
        window.changed.connect(self.change)
        window.startup.connect(self.set_startup)
        window.tested.connect(agent.test)
        window.stopped.connect(agent.off.set)
        window.cleared.connect(lambda: self.draw([]))
        window.signed.connect(agent.use_key)
        window.show_plan(store.read_json(store.PLAN))
        agent.signals.show.connect(self.on_show)
        agent.signals.ask.connect(bar.ask)
        self.rest = QTimer(singleShot=True, interval=1500, timeout=self.put_pointer_away)
        self.in_front = QTimer(interval=700, timeout=lambda: [stay_in_front(int(window.winId())) for window in (self.window, self.bar) if window.isVisible()])
        self.in_front.start()
        self.timer = QTimer(interval=200, timerType=Qt.PreciseTimer, timeout=self.tick)
        self.timer.start()
        self.build_tray(app)
        self.apply()
        for item in (*self.overlays, bar, self.tray):
            item.show()
        agent.bar_window = int(bar.winId())

    def build_tray(self, app):
        self.tray = QSystemTrayIcon(pointer_icon(), app)
        self.tray.setToolTip("Zephyr is not listening")
        self.menu = menu = soften(QMenu())
        self.status = menu.addAction("Starting")
        self.status.setEnabled(False)
        menu.addSeparator()
        self.talk_action = menu.addAction("Turn listening on", self.listen)
        self.call_action = menu.addAction("Start call mode", self.agent.toggle_call)
        self.mind_action = menu.addAction("Start masterminding", self.agent.toggle_mind)
        self.type_action = menu.addAction("Type a task", self.bar.summon)
        self.hide_action = menu.addAction("Hide Zephyr", lambda: self.bar.reopen() if self.bar.away else self.bar.tuck())
        self.stop_action = menu.addAction("Stop", lambda: self.agent.halt())
        menu.addSeparator()
        self.settings_action = menu.addAction("Settings", self.window.open)
        self.usage_action = menu.addAction("Usage", lambda: self.window.open("Usage"))
        self.place_action = menu.addAction("Move the box back to the top", lambda: self.bar.put(None))
        self.update_action = menu.addAction("Update Zephyr", self.agent.update)
        self.start_action = menu.addAction("Start with Windows", lambda: self.set_startup(not store.starts_with_windows()))
        menu.addSeparator()
        self.quit_action = menu.addAction("Quit Zephyr", app.quit)
        menu.aboutToShow.connect(self.refresh_menu)
        self.tray.setContextMenu(menu)
        self.tray.activated.connect(self.on_tray)
        self.bar.perch = self.tray.geometry

    def listen(self):
        self.bar.reopen()
        self.agent.talk()

    def on_tray(self, reason):
        if reason == QSystemTrayIcon.Trigger:
            self.bar.reopen() if self.bar.away else self.window.open()

    def refresh_menu(self):
        self.status.setText(self.bar.status_line())
        self.talk_action.setText(f"Turn listening {'off' if self.agent.hearing else 'on'}\t{self.settings['talk_key']}")
        self.type_action.setText(f"Type a task\t{self.settings['shortcut']}")
        self.hide_action.setText("Show Zephyr" if self.bar.away else "Hide Zephyr")
        minding = self.agent.minding()
        self.call_action.setText("End call mode" if self.agent.call and not minding else "Start call mode")
        self.call_action.setEnabled(not minding)
        self.mind_action.setText("End masterminding" if minding else "Start masterminding")
        self.mind_action.setEnabled(minding or not self.agent.call)
        self.stop_action.setEnabled(self.agent.busy())
        self.place_action.setVisible(bool(self.settings["place"]))
        self.update_action.setVisible(self.agent.newer)
        self.start_action.setVisible(bool(store.launch_command()))
        c = THEMES[self.settings["theme"]]
        self.start_action.setIcon(icon("check" if store.starts_with_windows() else "power", c["strong" if store.starts_with_windows() else "second"]))

    def set_startup(self, on):
        store.start_with_windows(on)
        self.window.start_switch.setChecked(store.starts_with_windows())

    def change(self, key, value):
        if self.settings[key] == value:
            return
        self.settings[key] = value
        store.save_settings(self.settings)
        self.apply()
        self.window.reflect(key, value)

    def apply(self):
        self.agent.apply(self.settings)
        self.bar.restyle()
        c = THEMES[self.settings["theme"]]
        self.menu.setStyleSheet(menu_style(c))
        for action, name in ((self.talk_action, "mic"), (self.call_action, "call"), (self.mind_action, "mind"), (self.type_action, "keyboard"), (self.hide_action, "down"), (self.stop_action, "stop"), (self.settings_action, "settings"), (self.usage_action, "usage"), (self.place_action, "home"), (self.update_action, "down"), (self.quit_action, "close")):
            action.setIcon(icon(name, c["second"]))

    def snooze(self, seconds, text=""):
        text = text or self.last_alarm
        if text:
            self.agent.alerts.add({"kind": "tell", "text": text, "at": datetime.now() + timedelta(seconds=seconds), "days": [], "sort": "reminder"})
            self.bar.alarms = [t for t in self.bar.alarms if t != text]
            self.bar.next_alarm()

    def chime(self):
        if not self.settings["chime"]:
            return
        if not store.CHIME.exists():
            write_chime(store.CHIME)
        winsound.PlaySound(str(store.CHIME), winsound.SND_FILENAME | winsound.SND_ASYNC | winsound.SND_NODEFAULT)

    def draw(self, shapes):
        for button in self.dismissals:
            button.close()
        self.dismissals = []
        for overlay in self.overlays:
            overlay.draw(shapes)
            for shape in shapes:
                card = Callout(shape.get("text", ""), THEMES[self.settings["theme"]], lambda _=False, chosen=shape: self.draw([s for s in shapes if s is not chosen]))
                spot = overlay.place(shape, card.size())
                if spot is None:
                    card.deleteLater()
                    continue
                card.show_at(spot)
                self.dismissals.append(card)

    def notice_usage(self, info):
        self.window.show_plan(info)
        store.write_json(store.PLAN, info)
        used = plan_used(info)
        step = int(used * 10)
        if step and step != self.step:
            windows = info.get("unifiedWindows") or {}
            week = (windows.get("seven_day") or {}).get("utilization") == used
            self.bar.notice(f"{round(used * 100)}% of your {'weekly' if week else '5 hour'} Claude limit is used, across everything you use Claude for")
        self.step = step

    def grip(self):
        spot = self.bar.pos() + QPoint(self.bar.width() // 2, 44)
        screen = QApplication.screenAt(spot) or QApplication.primaryScreen()
        origin, scale = screen.geometry().topLeft(), screen.devicePixelRatio()
        return origin.x() + (spot.x() - origin.x()) * scale, origin.y() + (spot.y() - origin.y()) * scale

    def carry_bar(self, change):
        bar = self.bar
        if not bar.isVisible() or bar.dragging or not lively():
            change()
            return True
        self.rest.stop()
        bar.carried = True
        try:
            change()
        except ValueError:
            bar.carried = False
            raise
        if (bar.rest_at - bar.pos()).manhattanLength() < 12:
            self.hauling, bar.carried = None, False
            bar.settle()
            return False
        self.pointer.travel(self.grip(), 0.35, False)
        self.hauling = bar.pos(), time.monotonic() + 0.38
        self.tick()
        return True

    def haul(self):
        if not self.hauling:
            return False
        bar, (start, began) = self.bar, self.hauling
        part = (time.monotonic() - began) / 0.5
        if part < 0 and not bar.dragging:
            return True
        if part < 1 and not bar.dragging:
            bar.move(*(round(value) for value in along((start.x(), start.y()), (bar.rest_at.x(), bar.rest_at.y()), part)))
            if not self.pointer.moving:
                self.pointer.spot = self.grip()
            return True
        self.hauling, bar.carried = None, False
        bar.settle()
        self.rest.start()
        return False

    def tick(self):
        busy = self.pointer.tick() | self.haul()
        fading = [overlay for overlay in self.overlays if overlay.tick()]
        self.timer.setInterval(6 if busy else 16 if fading else 200)
        for card in self.dismissals if fading and fading[0].strength() < 1 else ():
            card.soften(fading[0].strength())
        if self.dismissals and not any(overlay.shapes for overlay in self.overlays):
            self.draw([])

    def put_pointer_away(self):
        if self.pointer.moving:
            self.rest.start()
            return
        self.pointer.active = self.pointer.moving = False
        self.agent.pc.pointer = None
        self.tick()

    def fade(self, amount, finished=None):
        for window in (*self.overlays, *self.dismissals, self.bar, self.window):
            window.setWindowOpacity(amount)
        for window in (self.bar, self.window, self.menu, self.window.mic_menu, *self.dismissals):
            window.glass.show(amount > 0)
        if finished:
            finished.set()

    def on_show(self, kind, data):
        bar = self.bar
        if kind == "level":
            self.window.wave.feed(data) if self.agent.testing else bar.hear(data)
        elif kind == "talking":
            if data:
                self.agent.reading = bar.message.text() + "\n" + bar.detail.toPlainText() if bar.reply.isVisible() and not bar.questioning else ""
            bar.set_talking(data and not self.agent.testing)
        elif kind == "them":
            bar.theirs.feed(data)
        elif kind == "kept":
            if self.window.isVisible():
                self.window.show_kept()
        elif kind == "update":
            self.window.show_update(data)
        elif kind == "getupdate":
            threading.Thread(target=self.agent.get_update, args=(True,), daemon=True).start()
        elif kind == "past":
            if self.window.isVisible():
                self.window.refresh_history()
        elif kind == "history":
            self.window.open("History")
        elif kind == "putback":
            self.carry_bar(lambda: bar.put(data))
        elif kind == "news":
            self.chime()
            bar.notice(data)
        elif kind == "alarm":
            self.last_alarm = data
            self.chime()
            bar.show_alarm(data)
        elif kind == "snooze":
            self.snooze(data)
        elif kind == "callmode":
            self.agent.set_call(data)
        elif kind == "mindmode":
            self.agent.set_call(data, "mastermind")
        elif kind == "call":
            bar.set_call(data)
            self.window.show_calls()
        elif kind == "mind":
            bar.join_in(data[0])
        elif kind == "getbrief":
            self.agent.brief()
        elif kind == "brief":
            path, state, text = data
            if text:
                QApplication.clipboard().setText(text)
            bar.notice({"Writing": "Writing your brief. It takes a few seconds", "Copied": "Your brief is copied. Paste it into your AI"}.get(state, state))
            self.window.show_brief(path, state)
        elif kind == "board":
            if self.window.isVisible():
                self.window.show_calls()
        elif kind == "notes":
            bar.show_notes(*data)
            self.window.show_calls()
        elif kind == "readnotes":
            self.window.open_notes(kind=data)
        elif kind == "fetching":
            bar.notice(f"Getting the better speech model, {data:.0%}" if data < 1 else "The better speech model is ready")
        elif kind == "cursor":
            self.rest.start()
            self.pointer.travel(*data)
            self.tick()
        elif kind == "press":
            self.rest.start()
            self.pointer.press()
            self.tick()
        elif kind in ("hide", "unhide"):
            self.fade(0 if kind == "hide" else 1, data)
        elif kind == "shapes":
            self.draw(data)
        elif kind == "usage":
            self.notice_usage(data)
        elif kind == "notice":
            bar.notice(data)
        elif kind == "blocked":
            bar.notice(f"Blocked: {data}")
        elif kind == "theme":
            self.change("theme", data)
        elif kind == "clear":
            self.draw([])
        elif kind == "settings":
            self.window.open()
        elif kind == "quit":
            QApplication.quit()
        elif kind == "aside":
            if self.window.isActiveWindow():
                self.window.close()
            data.set()
        elif kind == "test":
            self.window.show_test(*data)
        elif kind == "spent":
            store.add_usage(data)
            if self.window.isVisible():
                self.window.show_stats()
        elif kind == "account":
            self.window.show_account(*data)
        elif kind == "starting":
            bar.set_state("starting", data)
        elif kind == "signin":
            bar.set_state("ready")
            bar.say(self.window.account.text())
            self.window.open("Account")
        elif kind == "summon":
            bar.summon()
        elif kind == "place":
            try:
                data[1].said = "" if self.carry_bar(lambda: bar.put_on(data[0])) else "I'm already there"
            except ValueError as error:
                data[1].trouble = str(error)
            finally:
                data[1].done.set()
        elif kind == "ear":
            bar.set_hearing(data or self.agent.hearing)
        elif kind == "hearing":
            on, trouble = data
            bar.set_hearing(on)
            self.tray.setToolTip("Zephyr is listening" if on else "Zephyr is not listening")
            if trouble:
                bar.notice(trouble)
            if not self.agent.busy() and not bar.tucked:
                bar.say(f"Listening. Tap {self.settings['talk_key']} to turn it off" if on else "Not listening", heard="")
        elif kind == "heard":
            bar.say("", heard=data)
        elif kind == "act":
            if not bar.questioning:
                bar.set_state("working", data)
        elif kind == "resume":
            bar.end_question()
            bar.set_state("working", "Working")
            bar.say("")
        elif kind == "ready":
            bar.set_state("ready")
            bar.say(f"{WELCOME.get(os.environ.pop('ZEPHYR_UPDATED', ''), 'Ready')}. Tap {self.settings['talk_key']} to turn listening on")
        elif kind == "say":
            bar.end_question()
            bar.set_state("ready")
            bar.say(data)
            if not data:
                bar.fold()
            self.rest.start()
            for overlay in self.overlays:
                overlay.finish(max(4, bar.read_by - time.monotonic()))


def write_chime(path):
    rate = 44100
    at = np.arange(int(rate * 1.6)) / rate
    sound = sum(np.where(at >= start, np.exp(-(at - start) * 4.2) * np.sin(2 * np.pi * pitch * (at - start)) * np.minimum(1, np.abs(at - start) * 250), 0) * loud for start, pitch, loud in ((0, 659.26, 0.5), (0, 1318.5, 0.12), (0.17, 987.77, 0.5), (0.17, 1975.5, 0.1)))
    with wave.open(str(path), "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(rate)
        out.writeframes((sound / np.abs(sound).max() * 0.35 * 32767).astype("<i2").tobytes())


def signal(name):
    try:
        win32event.SetEvent(win32event.OpenEvent(win32event.EVENT_MODIFY_STATE, False, name))
    except win32event.error:
        pass


def main():
    if "--quit" in sys.argv:
        return signal(CALLS["quit"])
    app = QApplication(sys.argv)
    app.setQuitOnLastWindowClosed(False)
    load_fonts()
    app.setFont(QFont("Inter"))
    ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID("Zephyr")
    lock = QLockFile(str(Path(tempfile.gettempdir()) / "zephyr.lock"))
    if not lock.tryLock(100):
        return signal(CALLS["settings"])
    store.DATA.mkdir(parents=True, exist_ok=True)
    logging.basicConfig(filename=store.DATA / "zephyr.log", filemode="w", level=logging.WARNING, format="%(asctime)s %(message)s", encoding="utf-8")
    settings = store.load_settings()
    agent = Agent(settings)
    interface = Interface(app, agent, settings)
    agent.start()
    QTimer.singleShot(0, lambda: signal(STARTED))
    app.exec()
    agent.off.set()
    agent.drop_preview()
    agent.observer.shutdown(wait=False, cancel_futures=True)
    interface.tray.hide()
    for window in app.topLevelWidgets():
        window.hide()
    app.processEvents()
    agent.leave()
    lock.unlock()
    os._exit(0)


if __name__ == "__main__":
    main()
