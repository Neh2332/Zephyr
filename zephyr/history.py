import threading
import uuid
from contextlib import contextmanager
from datetime import datetime, timedelta

import commands
import store
from memory import SECRET

MOST, DAYS, STEPS = 200, 30, 40
HARMLESS = {"focus", "scroll", "wait", "draw", "chase", "react", "recall", "repeat", "order", "echo", "solve", "open", "move"}
FINAL = {"typealong"}
IN_WINDOW = {"type", "fill", "drag", "picture", "trace", "maze"}
PRIVATE = "Something that looked private"
PAST = {"Opening": "Opened", "Switching": "Switched", "Moving": "Moved", "Typing": "Typed", "Pressing": "Pressed", "Clicking": "Clicked", "Filling": "Filled", "Scrolling": "Scrolled", "Dragging": "Dragged", "Drawing": "Drew a picture", "Hitting": "Hit", "Watching": "Watched", "Waiting": "Waited", "Pointing": "Pointed", "Setting": "Set", "Keeping": "Kept", "Remembering": "Remembered", "Forgetting": "Forgot", "Cancelling": "Cancelled", "Changing": "Changed", "Sending": "Sent", "Finding": "Found", "Working": "Worked", "Playing": "Played", "Pausing": "Paused", "Making": "Made", "Leaving": "Left", "Muting": "Muted", "Unmuting": "Unmuted", "Showing": "Showed", "Using": "Used"}


class StillOpen(Exception):
    pass


class Note:
    def __init__(self, what, hwnd=0, do=""):
        first, _, rest = what.partition(" ")
        self.what, self.hwnd = f"{PAST.get(first, first)} {rest}".strip(), hwnd
        self.kind = "safe" if do in HARMLESS else "final" if do in FINAL else "unsure"
        self.inside, self.back, self.loose, self.fresh, self.sent = do in IN_WINDOW, None, False, False, False

    def sure(self, back, loose=False):
        if self.kind != "final":
            self.kind, self.back, self.loose = "sure", back, loose


@contextmanager
def kept(note, owner, field):
    before = list(getattr(owner, field))
    yield
    after = list(getattr(owner, field))
    fresh, gone = [x for x in after if x not in before], [x for x in before if x not in after]
    if fresh or gone:
        note.sure(lambda: owner.swap(fresh, gone), loose=True)
    else:
        note.kind = "safe"


def take_back(notes):
    for place, note in enumerate(notes):
        for typed in notes[:place] if note.sent else ():
            if typed.inside and typed.hwnd == note.hwnd:
                typed.kind = "safe"
    fresh = {note.hwnd for note in notes if note.fresh}
    covered = lambda note: note.inside and note.hwnd in fresh
    unsure = [note for note in notes if note.kind == "unsure" and not covered(note)]
    asking = []
    for note in reversed(notes):
        if note.kind != "sure" or unsure and not note.loose:
            continue
        try:
            note.back()
            note.kind = "undone"
        except StillOpen as error:
            asking.append(str(error))
            note.kind = "undone"
        except Exception as error:
            if type(error).__name__ == "Stopped":
                raise
            if not covered(note):
                unsure.append(note)
    left = [note for note in notes if note in unsure or unsure and note.kind == "sure" and not covered(note)]
    return left, [note for note in notes if note.kind == "final"], asking


def squeezed(lines):
    short = []
    for line in lines:
        if not short or short[-1] != line:
            short.append(line)
    return short[:STEPS]


class History:
    def __init__(self, changed=lambda: None, saved=True):
        self.changed, self.saved, self.lock, self.live = changed, saved, threading.RLock(), {}
        self.items = [item for item in (store.read_json(store.HISTORY).get("items") or [] if saved else []) if isinstance(item, dict) and {"id", "at", "request", "steps"} <= set(item)]

    def save(self):
        oldest = (datetime.now() - timedelta(days=DAYS)).isoformat()
        self.items = [item for item in self.items if item["at"] > oldest][-MOST:]
        self.live = {key: notes for key, notes in list(self.live.items())[-20:]}
        if self.saved:
            store.write_json(store.HISTORY, {"items": self.items})
        self.changed()

    def record(self, request, notes, reply, state, joined=""):
        if not notes:
            return joined
        clean = lambda text: PRIVATE if SECRET.search(text) else text
        with self.lock:
            earlier = self.find(joined)
            if earlier:
                self.items.remove(earlier)
                notes, request = [*self.live.pop(joined, []), *notes], f"{earlier['request']} {request}"
            item = {
                "id": uuid.uuid4().hex[:8], "at": datetime.now().isoformat(timespec="seconds"), "request": clean(request[:300]), "steps": squeezed(clean(note.what) for note in notes),
                "reply": clean(reply[:300]), "state": state, "changed": not commands.undoing(request) and any(note.kind != "safe" for note in notes),
            }
            self.items.append(item)
            self.live[item["id"]] = notes
            self.save()
        return item["id"]

    def find(self, chosen):
        return next((item for item in self.items if item["id"] == chosen), None) if chosen else None

    def latest(self, within=0):
        with self.lock:
            item = next((item for item in reversed(self.items) if item.get("changed") and item["state"] != "undone"), None)
        if item and within and datetime.now() - datetime.fromisoformat(item["at"]) > timedelta(seconds=within):
            return None
        return item

    def can_undo(self, item):
        if not item.get("changed") or item["state"] == "undone":
            return False
        notes = self.live.get(item["id"])
        return any(note.kind == "sure" for note in notes) and not any(note.kind == "unsure" for note in notes) if notes and item != self.latest() else item == self.latest()

    def undone(self, item):
        with self.lock:
            item["state"] = "undone"
            self.live.pop(item["id"], None)
            self.save()

    def clear(self):
        with self.lock:
            self.items, self.live = [], {}
            self.save()

    def told(self):
        item = self.items[-1] if self.items else None
        if not item:
            return "I haven't done anything yet"
        steps = item["steps"][-6:]
        return f"You asked: {item['request']}\n{'. '.join(steps)}" + (". It has been undone" if item["state"] == "undone" else "")
