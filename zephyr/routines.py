import re
import threading
import time
from ctypes import wintypes
from difflib import SequenceMatcher

import comtypes
import uiautomation as auto
import win32api
import win32gui
import win32process

import files
import kit
import papers
import shield
import store
from kit import group, says, tool
from memory import SECRET

LONGEST, MOST, ROWS, WAITS = 600, 80, 200, 5.0
EMPTY = re.compile(r"\b(?:something|this|that|it|you|me|how|what|why|where|a thing|them|him|her)\b", re.I)
EDITS = {50004: "edit", 50003: "combobox"}
group("routines", r"\broutines?\b|\b(?:every|each) (?:row|line|customer|person|name)\b|\b(?:teach|show(?:ing|ed)?) you\b|\bwatch me\b", "tool routines (lists what the user taught); tool run | NAME | Field = value; Field = value; tool runrows | NAME | SPREADSHEET (once per row).")


def saved():
    return store.read_json(store.ROUTINES)


def matching(name):
    known, wanted = saved(), " ".join(files.words_of(name))
    if not wanted:
        return None
    return next((one for one in known if " ".join(files.words_of(one)) == wanted), None) or papers.closest(name, known)


def private(name, value=""):
    return bool(SECRET.search(f"{name} {value}") or shield.SECRET_ASKED.search(name) or shield.SECRET_VALUE.search(value))


class Seen:
    def __init__(self, exe, title, site, kind, name, value="", secret=False, rect=(0, 0, 0, 0)):
        self.exe, self.title, self.site, self.kind, self.name, self.value, self.secret, self.rect = exe, title, site, kind, name, value, secret, rect

    @property
    def key(self):
        return self.exe, self.site, self.kind, self.name, self.rect[:2] if not self.name else ()


class Lesson:
    def __init__(self, name):
        self.name, self.steps, self.field, self.before, self.skipped, self.where = name, [], None, "", 0, None

    def moved(self, seen):
        if self.where != (seen.exe, seen.site):
            self.where = seen.exe, seen.site
            self.steps.append({"do": "app", "exe": seen.exe, "site": seen.site})

    def settle(self, now=None):
        old, self.field = self.field, None
        if old and now is not None and now != self.before:
            if private(old.name, now) or old.secret:
                self.skipped += 1
            else:
                self.moved(old)
                again = next((step for step in self.steps if step["do"] == "fill" and step["name"] == old.name and self.steps[-1] is step), None)
                if again:
                    again["value"] = now
                else:
                    self.steps.append({"do": "fill", "name": old.name, "value": now})

    def focused(self, seen):
        if seen.secret:
            self.skipped += 1
            self.field = None
            return
        self.field, self.before = seen, seen.value

    def clicked(self, seen):
        if seen.secret or not seen.name or len(self.steps) >= MOST:
            return
        self.moved(seen)
        if seen.kind != "edit":
            self.steps.append({"do": "click", "kind": seen.kind, "name": seen.name[:120]})

    def finish(self):
        names, blanks = {}, []
        for step in self.steps:
            if step["do"] == "fill":
                name = step["name"] or "Field"
                names[name] = names.get(name, 0) + 1
                step["blank"] = name if names[name] == 1 else f"{name} {names[name]}"
                blanks.append(step["blank"])
        return {"steps": self.steps, "blanks": blanks} if any(step["do"] != "app" for step in self.steps) else None


class Teacher:
    def __init__(self, pc, name):
        self.pc, self.lesson, self.over, self.lock = pc, Lesson(name), threading.Event(), threading.Lock()
        self.thread = threading.Thread(target=self.watch, daemon=True)
        self.thread.start()

    def look(self, item):
        import pc as hands
        kind = None
        for _ in range(4):
            kind = hands.KINDS.get(item.CurrentControlType)
            if kind and kind not in hands.FLAT or not item:
                break
            item = self.client.ControlViewWalker.GetParentElement(item)
        if not item or not kind:
            return None, None
        hwnd = win32gui.GetAncestor(win32gui.WindowFromPoint(win32api.GetCursorPos()), 2)
        front = win32gui.GetForegroundWindow()
        hwnd = front if win32process.GetWindowThreadProcessId(front)[1] == item.CurrentProcessId else hwnd
        exe = hands.exe_of(hwnd)
        if exe in hands.VAULTS or win32process.GetWindowThreadProcessId(hwnd)[1] == win32process.GetCurrentProcessId():
            return None, None
        box, place = item.CurrentBoundingRectangle, self.pc.place(hwnd, True)
        secret = bool(item.CurrentIsPassword) or private(item.CurrentName or "")
        value = "" if secret or item.CurrentControlType not in EDITS else self.value(item)
        return Seen(exe, place.title, place.site, kind, " ".join((item.CurrentName or "").split()), value, secret, (box.left, box.top, box.right, box.bottom)), item

    def value(self, item):
        return " ".join(str(item.GetCurrentPropertyValue(30045) or "").split())[:500]

    def settle(self):
        if self.lesson.field:
            try:
                now = self.value(self.item)
            except Exception:
                now = self.latest
            self.lesson.settle(now)

    def watch(self):
        comtypes.CoInitializeEx(comtypes.COINIT_MULTITHREADED)
        self.client, self.item, self.latest = auto.uiautomation._AutomationClient().IUIAutomation, None, ""
        down, looked, until = False, 0.0, time.monotonic() + LONGEST
        while not self.over.wait(0.008) and time.monotonic() < until:
            pressed = bool(win32api.GetAsyncKeyState(1) & 0x8000)
            try:
                if pressed and not down:
                    with self.lock:
                        self.settle()
                        seen, item = self.look(self.client.ElementFromPoint(wintypes.POINT(*win32api.GetCursorPos())))
                        if seen:
                            self.lesson.clicked(seen)
                            looked = 0.0
                elif time.monotonic() - looked > 0.25:
                    looked = time.monotonic()
                    with self.lock:
                        self.follow()
            except Exception:
                pass
            down = pressed

    def follow(self):
        item = self.client.GetFocusedElement()
        if self.item and self.lesson.field and self.client.CompareElements(item, self.item):
            self.latest = self.value(self.item)
            return
        self.settle()
        if item.CurrentControlType in EDITS:
            seen, found = self.look(item)
            if seen:
                self.item, self.latest = found, seen.value
                self.lesson.focused(seen)

    def finish(self):
        self.over.set()
        self.thread.join(2)
        with self.lock:
            now, self.latest = self.latest, ""
            self.lesson.settle(now)
        return self.lesson


def find(pc, step, longest=WAITS):
    until = time.monotonic() + longest
    while True:
        pc.check()
        found, best, score = pc.scan(), None, 0.0
        for key, element in found.items():
            if step["do"] == "fill" and element.kind not in ("edit", "combobox") or step["do"] == "click" and element.kind != step["kind"]:
                continue
            like = 1.0 if element.name == step["name"] else SequenceMatcher(None, element.name.lower(), step["name"].lower()).ratio()
            if like > score:
                best, score = key, like
        if best is not None and score >= 0.86:
            number = pc.number(best)
            pc.elements[number] = found[best]
            return number
        if time.monotonic() > until:
            raise RuntimeError(f"I can't find {step['name'] or 'the field'}. The page may have changed since you showed me")
        pc.pause(0.25)


def go_to(pc, step):
    import pc as hands
    same = [hwnd for hwnd in hands.windows() if hands.exe_of(hwnd) == step["exe"]]
    for hwnd in same:
        if not step["site"] or pc.place(hwnd, True).site == step["site"]:
            pc.hwnd = hwnd
            if pc.front() != hwnd:
                pc.glide_to(hwnd)
                pc.raise_window(hwnd)
            pc.pause(0.2)
            return
    if step["site"]:
        pc.perform({"do": "open", "text": f"https://{step['site']}"})
        return
    stem = step["exe"].removesuffix(".exe")
    pc.perform({"do": "open", "text": hands.KNOWN_AS.get(stem, stem)})


def play(pc, routine, values):
    for step in routine["steps"]:
        pc.check()
        if step["do"] == "app":
            go_to(pc, step)
        elif step["do"] == "fill":
            text = str(values.get(step["blank"], step["value"]))
            pc.perform({"do": "fill", "id": find(pc, step), "text": text})
        else:
            pc.perform({"do": "click", "id": find(pc, step), "button": "left", "count": 1})
        pc.pause(0.1)


def values_in(text, blanks):
    text = text.strip()
    if not text or not blanks:
        return {}
    if "=" in text:
        found = {}
        for name, value in papers.pairs_in(text).items():
            blank = papers.closest(name, blanks)
            if not blank:
                raise ValueError(f"That routine has no blank called {name}. It has {', '.join(blanks)}")
            found[blank] = value
        return found
    left, marks = text.lower(), []
    for blank in sorted(blanks, key=len, reverse=True):
        if found := re.search(rf"\b{re.escape(blank.lower())}\b(?: (?:is|as|of)\b)?", left):
            marks.append((found.start(), found.end(), blank))
            left = left[:found.start()] + "\0" * len(found[0]) + left[found.end():]
    marks.sort()
    if marks:
        ends = [start for start, _, _ in marks[1:]] + [len(text)]
        return {blank: re.sub(r"[\s,]*(?:and)?[\s,]*$", "", text[end:stop]).strip(" ,:") for (_, end, blank), stop in zip(marks, ends)}
    parts = [part.strip() for part in re.split(r"\s*,\s*(?:and )?", text)] if len(blanks) > 1 else [text]
    if len(parts) > len(blanks):
        raise ValueError(f"That's more than its blanks: {', '.join(blanks)}")
    return dict(zip(blanks, parts))


def worded(cell):
    if isinstance(cell, float) and cell.is_integer():
        return str(int(cell))
    return f"{cell:%Y-%m-%d}" if hasattr(cell, "strftime") else str(cell).strip()


def known(name):
    found = matching(name)
    if not found:
        have = saved()
        raise ValueError(f"I don't know a routine called {name}. " + (f"I know {', '.join(have)}" if have else "Say \"teach you how to\" and a name to show me one"))
    return found, saved()[found]


def final_clicks(routine):
    import pc as hands
    return list(dict.fromkeys(step["name"] for step in routine["steps"] if step["do"] == "click" and hands.risk_of_click(step["name"], "", step["kind"])))


def as_the_user(k, work, sure):
    held = k.pc.sure
    with k.pc.shield.vouched():
        try:
            k.pc.sure = sure
            return work()
        finally:
            k.pc.sure = held


@tool("teach", "routines")
def teach(k, name):
    if k.teacher:
        raise ValueError(f"I'm already watching {k.teacher.lesson.name}. Say \"done showing you\" first")
    k.teacher = Teacher(k.pc, name.strip()[:60])
    k.pc.note.kind = "safe"
    return f"Watching how you {name.strip()[:60]}. Click buttons rather than pressing Enter. I skip passwords. Say \"done showing you\" at the end"


@tool("taught", "routines")
def taught(k):
    if not k.teacher:
        raise ValueError("I wasn't watching anything")
    lesson, k.teacher = k.teacher.finish(), None
    routine = lesson.finish()
    if not routine:
        return "I didn't see any steps I could repeat, so I saved nothing"
    before = saved()
    store.write_json(store.ROUTINES, {**before, lesson.name: routine})
    k.pc.note.sure(lambda: store.write_json(store.ROUTINES, before), loose=True)
    steps = sum(step["do"] != "app" for step in routine["steps"])
    blanks = f" You can change {', '.join(routine['blanks'])} each time" if routine["blanks"] else ""
    left = " I left out something private" if lesson.skipped else ""
    return f"Learned {lesson.name}, {steps} step{'s' if steps != 1 else ''}.{blanks}.{left}".replace("..", ".")


@tool("routines", "routines")
def routines(k):
    k.pc.note.kind = "safe"
    found = saved()
    return "\n".join(f"{name}" + (f" (blanks: {', '.join(one['blanks'])})" if one["blanks"] else "") for name, one in found.items()) or "I don't know any routines yet. Say \"teach you how to\" and a name to show me one"


@tool("forgetroutine", "routines", r"\b(?:forget|delete|remove)\b")
def forget(k, name):
    before = saved()
    found, _ = known(name)
    store.write_json(store.ROUTINES, {one: routine for one, routine in before.items() if one != found})
    k.pc.note.sure(lambda: store.write_json(store.ROUTINES, before), loose=True)
    return f"Forgot the {found} routine"


@tool("run", "routines")
def run(k, name, values=""):
    found, routine = known(name)
    given = values_in(values, routine["blanks"])
    if not k.pc.sure and (odd := next((value for value in given.values() if value and not k.pc.shield.by_user(value)), "")):
        k.ask(f"Run {found}", f"With {odd}")
    as_the_user(k, lambda: play_as_told(k, routine, given), False)
    return f"Did {found}"


def play_as_told(k, routine, given):
    k.pc.shield.heard(" ".join(["fill enter type submit", *(str(value) for value in given.values()), *(step["value"] for step in routine["steps"] if step["do"] == "fill")]))
    play(k.pc, routine, given)


@tool("runrows", "routines")
def run_rows(k, name, which):
    found, routine = known(name)
    path = k.one(which, files.kind_said(which) or "spreadsheet")
    rows = [row for row in papers.table_of(path) if any(str(cell or "").strip() for cell in row)]
    if len(rows) < 2:
        raise ValueError(f"{path.name} needs a first line of names and at least one row")
    heads, rows = [str(cell or "").strip() for cell in rows[0]], rows[1:]
    if len(rows) > ROWS:
        raise ValueError(f"{path.name} has {len(rows)} rows. I do up to {ROWS} at once")
    fits = {blank: heads.index(head) for blank in routine["blanks"] if (head := papers.closest(blank, [head for head in heads if head]))}
    if not fits:
        raise ValueError(f"None of the columns ({', '.join(heads)}) match its blanks ({', '.join(routine['blanks']) or 'it has none'})")
    ends, left = final_clicks(routine), [blank for blank in routine["blanks"] if blank not in fits]
    k.ask(f"Run {found} for {len(rows)} rows of {path.name}", " ".join([f"It presses {', '.join(ends)} each time." if ends else "", f"The same {', '.join(left)} is used every time." if left else ""]).strip())
    done = progress(f"{found} for {path.name}", len(rows))
    for place, row in enumerate(rows):
        if place < done:
            continue
        given = {blank: "" if at >= len(row) or row[at] is None else worded(row[at]) for blank, at in fits.items()}
        k.doing(f"{found}, row {place + 1} of {len(rows)}")
        try:
            as_the_user(k, lambda: play_as_told(k, routine, given), True)
        except Exception as error:
            k.final()
            if type(error).__name__ == "Stopped":
                raise
            raise RuntimeError(f"Stopped at row {place + 1} of {len(rows)}: {error}. Say it again to carry on from there") from error
        progress(f"{found} for {path.name}", len(rows), place + 1)
    k.final()
    return f"Did {found} for {len(rows) - done} rows of {path.name}"


def progress(name, of, done=None):
    kept = store.read_json(store.PROGRESS)
    if done is None:
        return kept[name]["done"] if name in kept and kept[name]["of"] == of and time.time() - kept[name]["at"] < 86400 else 0
    if done >= of:
        kept.pop(name, None)
    else:
        kept[name] = {"done": done, "of": of, "at": time.time()}
    store.write_json(store.PROGRESS, kept)
    return done


def called(name):
    name = re.sub(r"^(?:the|a|my|how to|how i) ", "", (name or "").strip(), flags=re.I)
    return name if name and not EMPTY.fullmatch(name.split()[0]) and len(name.split()) <= 8 else ""


def if_known(name, step):
    return step if matching(name) else None


says(r"(?:let me |i'?ll |i want to |i'm going to )?(?:teach|show) you (?:how to|how i|a routine called|the routine for) (?P<n>[^|]+)|(?:watch|learn) (?:me|how i) (?P<m>[^|]+?)(?: and learn(?: it)?)?", lambda m: f"teach | {name}" if (name := called(m["n"] or m["m"])) else None)
says(r"(?:i'?m )?(?:done|finished) (?:showing|teaching) you|(?:stop|finish|save) (?:watching(?: me)?|learning|(?:this|that|the) routine)|that'?s (?:it|how)(?:,)? (?:save it|you do it|save the routine)", lambda m: "taught")
says(r"(?:what|which|list|show me)(?: are)?(?: all)?(?: my| the)? routines?(?: do you (?:have|know))?", lambda m: "routines")
says(r"(?:forget|delete|remove) (?:the |my )?(?P<n>.+?) routine", lambda m: if_known(m["n"], f"forgetroutine | {m['n']}"))
says(r"(?:run|do|use|start) (?:the |my )?(?P<n>.+?)(?: routine)? (?:for|on|with) (?:every|each|all)(?: the)? (?:rows?|lines?|customers?|person|people|names?) (?:in|of|from|on) (?P<f>[^|]+)", lambda m: if_known(m["n"], f"runrows | {m['n']} | {m['f']}"))
says(r"(?:run|do|use|start) (?:the |my )?(?P<n>.+?)(?: routine)?(?: (?:with|for|using) (?P<v>[^|]+))?", lambda m: if_known(m["n"], f"run | {matching(m['n'])} | {m['v'] or ''}"))
