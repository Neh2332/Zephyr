import logging
import threading
import time
from types import SimpleNamespace

import commands
import history


class Preview:
    def __init__(self, pc):
        self.pc = pc
        self.stopped = threading.Event()
        self.attempted, self.clicked = False, ""
        self.changes, self.words, self.plan = (), "", None

    def observe(self):
        deadline = time.monotonic() + 60
        previous = ""
        while not self.stopped.is_set() and time.monotonic() < deadline:
            try:
                state = self.pc.observe()
                if not state:
                    self.changes = ()
                elif not self.changes or state != self.changes[-1]:
                    self.changes = (*self.changes[-2:], state)
                words = self.words
                if words and words != previous and not self.stopped.is_set():
                    previous = words
                    self.plan = self.pc.predict(words)
            except Exception:
                self.plan = None
                logging.debug("Screen preview unavailable", exc_info=True)
            self.stopped.wait(0.35)

    def finish(self, text):
        self.stopped.set()
        plan = self.plan
        if plan and (plan.words != text.casefold().strip(" .") or time.monotonic() - plan.at > 5):
            plan = None
        return self.changes, plan


class Flow:
    def __init__(self, pc, hands, words=""):
        self.pc, self.hands, self.words = pc, hands, words
        self.heard, self.done, self.notes = [], [], []
        self.begun, self.dropped, self.place, self.front = False, False, None, 0

    def hear(self, text):
        clauses = commands.clauses(text)[:-1]
        before, self.heard, self.words = self.heard, [commands.plain(clause) for clause in clauses], text
        for place, said in enumerate(self.heard):
            if place < len(self.done):
                if self.done[place].said != said:
                    return
                continue
            steps = commands.early(said, self.pc.apps)
            if not steps or before[place:place + 1] != [said]:
                return
            step = SimpleNamespace(said=said, steps=steps, worked=False)
            self.done.append(step)
            step.turn = self.hands.submit(self.act, step, text)

    def act(self, step, words):
        if self.dropped or any(not earlier.worked for earlier in self.done[:self.done.index(step)]):
            return
        if not self.begun:
            self.begun = True
            self.pc.stop.clear()
            self.pc.begin(False, True)
            self.place, self.front = self.pc.place(self.pc.hwnd), self.pc.hwnd
            self.pc.shield.begin(words, self.place)
        try:
            step.worked = not self.pc.quick(step.steps, True)
        except Exception:
            step.worked = False
        self.notes = list(self.pc.journal)

    def agrees(self, text):
        if commands.stopping(text) is not None or commands.changed_mind(text):
            return False
        clauses = [commands.plain(clause) for clause in commands.clauses(text)]
        return len(clauses) >= len(self.done) and all(said == step.said or commands.early(said, self.pc.apps) == step.steps for said, step in zip(clauses, self.done))

    def worked(self):
        count = next((place for place, step in enumerate(self.done) if not step.worked), len(self.done))
        return self.done[:count]

    def drop(self):
        self.dropped = True
        if any(not step.turn.done() for step in self.done):
            self.pc.stop.set()
        return self.hands.submit(self.take_back)

    def take_back(self):
        self.pc.stop.clear()
        if not self.begun:
            return
        try:
            history.take_back(self.notes)
            if self.front and self.pc.alive(self.front) and self.pc.front() != self.front:
                self.pc.raise_window(self.front)
        except Exception:
            logging.exception("What was started early couldn't be taken back")
