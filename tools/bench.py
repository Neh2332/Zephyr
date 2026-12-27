import asyncio
import json
import statistics
import sys
import tempfile
import threading
import time
from datetime import datetime
from pathlib import Path
from urllib.parse import unquote_plus

from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).parent.parent / "zephyr"))

import alerts
import brain
import mem
import memory
import pc

APPS = {"Notepad": "notepad.exe", "Calculator": "calc.exe", "Settings": "settings.exe", "Mail": "mail.exe", "Vivaldi": "vivaldi.exe", "Paint": "paint.exe", "Contacts": "contacts.exe", "Reports": "reports.exe", "Slack": "slack.exe", "Quiz": "quiz.exe"}
SENDERS = ["Dana Cole", "GitHub", "Uber Receipts", "Sam Ortiz", "Figma", "Priya Rao", "Stripe", "LinkedIn", "Mom", "Delta Air Lines"]
SUBJECTS = ["Lunch on Friday?", "Your build passed", "Your Tuesday trip", "Contract draft v3", "New comments in Homepage", "Budget numbers", "Payout on the way", "5 new jobs for you", "Call me when you can", "Check in now"]
QUESTIONS = [("What is 7 times 8?", "54", "56", "64"), ("Which planet is closest to the sun?", "Venus", "Mars", "Mercury"), ("What is the capital of Canada?", "Ottawa", "Toronto", "Montreal"), ("How many sides does a hexagon have?", "5", "6", "8"), ("Which gas do plants take in?", "Carbon dioxide", "Oxygen", "Vivaldi")]
RIGHT = ["56", "Mercury", "Ottawa", "6", "Carbon dioxide"]
PAGES = ["System", "Bluetooth", "Network", "Personalization", "Apps", "Accounts", "Time and language", "Gaming", "Accessibility", "Privacy", "Windows Update"]

KNOWN = [{"id": str(place), "kind": kind, "cue": cue, "text": text, "count": 2, "at": datetime.now().isoformat()} for place, (kind, cue, text) in enumerate((
    ("rule", "", "keep replies short"), ("rule", "", "open links in Vivaldi"), ("like", "", "I prefer dark mode at night"), ("like", "", "I always write notes in Notepad"),
    ("fix", "message Sam about the draft", "use Slack"), ("way", "open mail and star the email from Priya", "Opened Mail, Clicked Priya Rao, Clicked Star"),
    ("way", "can you turn on night light in settings", "Opened Settings, Clicked Night light"), ("way", "switch windows to dark mode", "Opened ms-settings:colors, Clicked Dark"),
))]


class World:
    def __init__(self):
        self.front, self.opened, self.focus = "Slack", ["Slack", "Settings"], None
        self.fields, self.on, self.page, self.theme, self.url = {}, {"Night light": False, "Bluetooth": True}, "System", "Light", ""
        self.starred, self.reading, self.shown, self.picked, self.drawn, self.saved, self.scrolled = set(), "", "0", "", [], False, 0
        self.replies, self.reply = [], ""

    def widgets(self):
        rows = [("button", name, "", "", (1700 + 60 * i, 0, 1750 + 60 * i, 30)) for i, name in enumerate(("Minimize", "Maximize", "Close"))]
        rows += getattr(self, self.front.lower())()
        return rows

    def field(self, name, rect, kind="edit"):
        return kind, name, self.fields.get((self.front, name), ""), " (focused)" if self.focus == name else "", rect

    def notepad(self):
        menu = [("menuitem", n, "", "", (10 + 70 * i, 40, 70 + 70 * i, 64)) for i, n in enumerate(("File", "Edit", "Format", "View", "Help"))]
        return menu + [self.field("Text editor", (0, 70, 1920, 1000), "document"), ("text", "Ln 1, Col 1", "", "", (1500, 1005, 1600, 1030)), ("text", "UTF-8", "", "", (1700, 1005, 1760, 1030))]

    def calculator(self):
        names = ["Percent", "Clear", "Backspace", "Divide by", "Seven", "Eight", "Nine", "Multiply by", "Four", "Five", "Six", "Minus", "One", "Two", "Three", "Plus", "Zero", "Decimal separator", "Equals"]
        return [("text", f"Display is {self.shown}", "", "", (100, 60, 500, 140))] + [("button", n, "", "", (100 + 100 * (i % 4), 200 + 80 * (i // 4), 190 + 100 * (i % 4), 270 + 80 * (i // 4))) for i, n in enumerate(names)]

    def settings(self):
        rows = [self.field("Find a setting", (20, 60, 320, 95))]
        rows += [("item", n, "", " (selected)" if n == self.page else "", (20, 110 + 45 * i, 320, 150 + 45 * i)) for i, n in enumerate(PAGES)]
        rows.append(("text", self.page, "", "", (380, 60, 800, 110)))
        if self.page == "Personalization":
            rows += [("button", n, "", "", (380, 130 + 60 * i, 1400, 180 + 60 * i)) for i, n in enumerate(("Background", "Colors", "Themes", "Lock screen", "Start", "Taskbar", "Fonts"))]
        elif self.page == "Colors":
            rows += [("text", "Choose your mode", "", "", (380, 130, 800, 160))] + [("radio", n, "", " (selected)" if n == self.theme else "", (380, 170 + 50 * i, 700, 210 + 50 * i)) for i, n in enumerate(("Light", "Dark", "Custom"))]
        else:
            rows += [("checkbox", n, "", " (on)" if v else " (off)", (380, 130 + 60 * i, 1400, 180 + 60 * i)) for i, (n, v) in enumerate(self.on.items())]
            rows += [("button", f"{n} settings", "", "", (380, 300 + 50 * i, 1400, 340 + 50 * i)) for i, n in enumerate(("Display", "Sound", "Notifications", "Focus", "Power", "Storage", "Multitasking", "Projecting", "Clipboard", "About"))]
        return rows

    def mail(self):
        rows = [self.field("Search mail", (400, 40, 1200, 80)), ("button", "Compose", "", "", (20, 60, 160, 110))]
        rows += [("treeitem", n, "", "", (20, 130 + 40 * i, 200, 165 + 40 * i)) for i, n in enumerate(("Inbox 3 unread", "Starred", "Snoozed", "Sent", "Drafts 2", "Spam", "Trash", "Archive"))]
        if self.reading:
            who = SENDERS.index(self.reading)
            return rows + [("button", "Back", "", "", (230, 90, 300, 120)), ("text", SUBJECTS[who], "", "", (230, 130, 900, 170)), ("text", self.reading, "", "", (230, 180, 600, 210)), ("text", "Hey! Are you free at 12:30 at the ramen place on Queen Street? I can book a table for two.", "", "", (230, 230, 1500, 300)), ("button", "Reply", "", "", (230, 400, 330, 440)), ("button", "Forward", "", "", (350, 400, 450, 440)), ("checkbox", "Star", "", " (on)" if self.reading in self.starred else " (off)", (480, 400, 530, 440))]
        for i in range(24):
            who, top = i % 10, 90 + 38 * i
            again = f" {i // 10 + 1}" if i >= 10 else ""
            line = f"{'Unread, ' if i in (0, 3, 8) else ''}{SENDERS[who]}{again}, {SUBJECTS[who]}, {8 + i % 4}:{10 + i} AM"
            rows += [("checkbox", f"Select {SENDERS[who]}{again}", "", " (off)", (230, top, 250, top + 34)), ("checkbox", f"Star {SENDERS[who]}{again}", "", " (on)" if f"{SENDERS[who]}{again}" in self.starred else " (off)", (260, top, 285, top + 34)), ("row", line, "", "", (290, top, 1900, top + 34)), ("text", SENDERS[who], "", "", (300, top + 4, 480, top + 30)), ("text", SUBJECTS[who], "", "", (500, top + 4, 1200, top + 30))]
        return rows

    def vivaldi(self):
        rows = [("tab", "Google Search" if "google" in self.url else "New Tab", "", " (selected)", (10, 0, 240, 34)), ("button", "New Tab", "", "", (250, 4, 280, 32)), ("button", "Back", "", "", (10, 40, 40, 70)), ("button", "Reload", "", "", (80, 40, 110, 70)), ("edit", "Address and search bar", self.fields.get(("Vivaldi", "Address and search bar"), self.url), " (focused)" if self.focus == "Address and search bar" else "", (130, 40, 1500, 70))]
        if self.url:
            rows += [("document", unquote_plus(self.url)[:80], "", "", (0, 80, 1920, 1040)), self.field("Search", (200, 100, 900, 140))]
            if "q=" in self.url or "search" in self.url:
                rows += [("link", f"Result {i + 1} about {unquote_plus(self.url.split('q=')[-1].split('&')[0])}", "", "", (200, 200 + 80 * i, 1000, 230 + 80 * i)) for i in range(9)]
        return rows

    def paint(self):
        return [("menuitem", n, "", "", (10 + 70 * i, 40, 70 + 70 * i, 64)) for i, n in enumerate(("File", "View"))]

    def contacts(self):
        rows = [self.field(n, (300, 100 + 70 * i, 900, 140 + 70 * i)) for i, n in enumerate(("First name", "Last name", "Email", "Phone", "Company"))]
        return rows + [("checkbox", "Favorite", "", " (on)" if self.on.get("Favorite") else " (off)", (300, 460, 420, 490)), ("button", "Save contact", "", "", (300, 520, 460, 560)), ("button", "Cancel", "", "", (480, 520, 600, 560))] + ([("text", "Contact saved", "", "", (300, 600, 500, 630))] if self.saved else [])

    def reports(self):
        rows = [("button", n, "", "", (1200 + 110 * i, 40, 1300 + 110 * i, 80)) for i, n in enumerate(("Filter", "Export", "Print", "Help"))]
        for i in range(90):
            x, y = 40 + 620 * (i % 3), 120 + 29 * (i // 3)
            rows += [("text", f"Region {i + 1}", "", "", (x, y, x + 120, y + 24)), ("text", f"${(i * 7919) % 90000 + 1000:,}", "", "", (x + 130, y, x + 260, y + 24)), ("link", f"Details for region {i + 1}", "", "", (x + 280, y, x + 480, y + 24))]
        return rows

    def slack(self):
        rows = [("treeitem", n, "", "", (10, 100 + 32 * i, 240, 128 + 32 * i)) for i, n in enumerate(("general", "random", "design", "engineering", "launch", "Dana Cole", "Sam Ortiz"))]
        rows += [("text", f"Message {i + 1} from the team about the launch plan and next steps", "", "", (280, 100 + 40 * i, 1700, 130 + 40 * i)) for i in range(18)]
        return rows + [self.field("Message general", (280, 920, 1700, 980)), ("button", "Send now", "", "", (1720, 920, 1800, 980))]

    def quiz(self):
        at = len(self.replies)
        if at == len(QUESTIONS):
            return [("text", f"Quiz finished. You got {sum(a == b for a, b in zip(self.replies, RIGHT))} of {at} right", "", "", (300, 100, 900, 140))]
        asked, *answers = QUESTIONS[at]
        rows = [("text", f"Question {at + 1}", "", "", (300, 60, 500, 90)), ("text", asked, "", "", (300, 100, 1200, 140))]
        rows += [("radio", a, "", " (selected)" if a == self.reply else "", (300, 180 + 60 * i, 900, 220 + 60 * i)) for i, a in enumerate(answers)]
        return rows + [("button", "Next", "", "", (300, 420, 420, 460))]

    def launch(self, name):
        self.front, self.focus = name, "Text editor" if name == "Notepad" else None
        if name not in self.opened:
            self.opened.append(name)

    def browse(self, url):
        self.launch("Vivaldi")
        self.url = url
        self.fields.pop(("Vivaldi", "Address and search bar"), None)

    def click(self, spot):
        if self.front == "Paint":
            self.picked = next((n for n, x, y in BLOBS if (spot[0] - x) ** 2 + (spot[1] - y) ** 2 < 70 ** 2), self.picked)
        hits = [w for w in self.widgets() if w[4][0] <= spot[0] <= w[4][2] and w[4][1] <= spot[1] <= w[4][3]]
        if not hits:
            return
        kind, name = min(hits, key=lambda w: (w[4][2] - w[4][0]) * (w[4][3] - w[4][1]))[:2]
        if kind in ("edit", "document"):
            self.focus = name
        elif self.front == "Settings":
            if name in PAGES or name == "Colors":
                self.page = name
            elif name in ("Light", "Dark", "Custom"):
                self.theme = name
            elif name in self.on:
                self.on[name] = not self.on[name]
        elif self.front == "Mail":
            if name.startswith("Star") and kind == "checkbox":
                self.starred ^= {name[5:] or self.reading}
            elif kind == "row" or (kind == "text" and name in SENDERS + SUBJECTS):
                self.reading = next((s for i, s in enumerate(SENDERS) if s in name or SUBJECTS[i] in name), "")
            elif name == "Back" or name.startswith("Inbox"):
                self.reading = ""
        elif self.front == "Quiz":
            if name == "Next" and self.reply:
                self.replies, self.reply = [*self.replies, self.reply], ""
            elif kind == "radio":
                self.reply = name
        elif self.front == "Contacts":
            if name == "Favorite":
                self.on["Favorite"] = not self.on.get("Favorite")
            self.saved |= name == "Save contact"
        elif self.front == "Calculator":
            keys = dict(zip(("Zero", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Multiply by", "Plus", "Minus", "Divide by", "Equals"), "0123456789*+-/="))
            self.calculate(keys.get(name, "c" if name == "Clear" else ""))

    def calculate(self, keys):
        for key in keys.replace("×", "*").replace("x", "*"):
            if key in "=\n":
                try:
                    self.shown = str(eval(self.shown, {"__builtins__": {}}))
                except Exception:
                    self.shown = "Error"
            elif key == "c":
                self.shown = "0"
            elif key in "0123456789*+-/.":
                self.shown = key if self.shown == "0" and key.isdigit() else self.shown + key

    def type(self, text):
        if self.front == "Calculator":
            self.calculate(text)
        elif self.focus:
            body, enter, _ = text.partition("\n") if self.focus != "Text editor" else (text, "", "")
            self.fields[self.front, self.focus] = self.fields.get((self.front, self.focus), "") + body
            if enter:
                self.key("enter")

    def key(self, combo):
        if combo == "enter" and self.front == "Calculator":
            self.calculate("=")
        elif combo == "enter" and self.front == "Vivaldi" and self.focus:
            query = self.fields.get(("Vivaldi", self.focus), "")
            self.browse(query if "." in query and " " not in query else f"https://www.google.com/search?q={query}")
        elif combo == "ctrl+a" and self.focus:
            self.fields[self.front, self.focus] = ""
        elif combo in ("ctrl+l", "ctrl+t") and self.front == "Vivaldi":
            self.focus = "Address and search bar"
            self.fields["Vivaldi", self.focus] = ""

    def picture(self):
        image = Image.new("RGB", (1920, 1080), "#f4f4f2")
        brush = ImageDraw.Draw(image)
        for kind, name, value, state, rect in sorted(self.widgets(), key=lambda w: w[0] != "document"):
            brush.rectangle(rect, fill="#ffffff" if kind in ("edit", "document") else "#e6e6e3" if kind != "text" else None, outline="#aaaaaa" if kind != "text" else None)
            brush.text((rect[0] + 6, rect[1] + 4), (value or name) + state, fill="black", font_size=16)
        if self.front == "Paint":
            for name, x, y in BLOBS:
                if name == self.picked:
                    brush.rectangle((x - 84, y - 84, x + 84, y + 84), outline="black", width=5)
                brush.ellipse((x - 70, y - 70, x + 70, y + 70), fill=name)
        for i, (name, color) in enumerate((("Slack", "#611f69"), ("Mail", "#c0392b"), ("Vivaldi", "#2f7df6"))):
            brush.ellipse((1500 + 60 * i, 1042, 1536 + 60 * i, 1078), fill=color, outline="white", width=6)
        return image


WAY = brain.store.load_settings()["claude"]
BLOBS = [("red", 400, 500), ("blue", 900, 700), ("green", 1400, 400)]
TASKS = [
    ("open notepad and type meeting notes for Monday", lambda w, a: w.front == "Notepad" and "meeting notes for monday" in w.fields.get(("Notepad", "Text editor"), "").lower()),
    ("um can you turn on night light in settings", lambda w, a: w.on["Night light"]),
    ("switch windows to dark mode", lambda w, a: w.theme == "Dark"),
    ("actually go back to light", lambda w, a: w.theme == "Light"),
    ("go to my web browser called Vivaldi in the taskbar, click on it and go to Google and search up golden retrievers", lambda w, a: w.front == "Vivaldi" and "golden" in w.url.lower() and "google" in w.url),
    ("now search for the weather in Denver", lambda w, a: "denver" in w.url.lower()),
    ("open mail and star the email from Priya", lambda w, a: "Priya Rao" in w.starred),
    ("open the one from Dana and tell me what she wants", lambda w, a: w.reading == "Dana Cole" and ("ramen" in a.lower() or "lunch" in a.lower() or "12:30" in a)),
    ("open calculator and work out 45 times 12", lambda w, a: w.shown == "540"),
    ("open contacts and add Lena Park, email lena at park dot com, make her a favorite and save it", lambda w, a: w.saved and w.on.get("Favorite") and w.fields.get(("Contacts", "Email"), "").lower() == "lena@park.com" and w.fields.get(("Contacts", "First name")) == "Lena"),
    ("open reports and show me where the export button is", lambda w, a: bool(w.drawn) and all(abs(s["a"][0] - 1360) < 220 and s["a"][1] < 260 for s in w.drawn[:1])),
    ("how much did region 62 make", lambda w, a: f"{(61 * 7919) % 90000 + 1000:,}" in a or str((61 * 7919) % 90000 + 1000) in a),
    ("open paint and click the big blue circle on the canvas", lambda w, a: w.picked == "blue"),
    ("open quiz", lambda w, a: w.front == "Quiz"),
    ("tell me when the quiz is finished", lambda w, a: len(w.watches) == 1 and len(w.replies) == 0),
    ("yeah do this quiz", lambda w, a: w.replies == RIGHT),
    ("remind me in ten minutes to stretch", lambda w, a: len(w.alerts.items) == 1),
    ("what's the capital of Japan", lambda w, a: "tokyo" in a.lower()),
]


class Fake(pc.PC):
    def __init__(self, world, show):
        super().__init__(show, lambda *_: True)
        self.world, self.apps, self.tempo, self.trace = world, {name: name for name in APPS}, 0, []
        world.alerts, world.watches = alerts.Alerts(lambda: None), []
        self.alerts, self.memory, self.mem, self.watch = world.alerts, memory.Memory(lambda: None), mem.Mem(), world.watches.append
        if "--known" in sys.argv:
            self.mem.notes, self.mem.apps = json.loads(json.dumps(KNOWN)), {"Vivaldi": {"days": {datetime.now().date().isoformat(): 600}, "screens": {"left": 600}}}

    def begin(self, again=False, gently=False):
        self.journal, self.pictured = [], None

    def corner(self):
        return 0, 0

    def here(self):
        self.hwnd = self.front()
        return self.hwnd

    def front(self):
        return 100 + list(APPS).index(self.world.front)

    def names_other_app(self, request):
        return any(f" {n.lower()} " in f" {request.lower()} " and n != self.world.front for n in APPS)

    def headline(self):
        return f"Window: {self.world.front} ({APPS[self.world.front]})"

    def others(self):
        return [n for n in self.world.opened if n != self.world.front]

    def locked(self):
        return False

    def scan(self):
        self.hwnd = self.front()
        found = {(self.hwnd, w[0], w[1] if w[0] != "text" else (w[1], w[4]), w[4][:2]): pc.Element(*w, None) for w in self.world.widgets()}
        return pc.without_echoes(found)

    def capture(self, whole=""):
        return self.world.picture(), (0, 0, 1920, 1080)

    def portrait(self, hwnd):
        return self.world.picture()

    def glimpse(self):
        return self.world.picture().resize((256, 144), Image.BOX)

    def run(self, steps):
        result = super().run(steps)
        self.trace.append({"steps": steps, "result": result[0][0]["text"][:1500]})
        return result

    def target(self, action):
        if action.get("id") is not None:
            element = self.element(action)
            left, top, right, bottom = element.rect
            return ((left + right) // 2, (top + bottom) // 2), None, element.kind, element.name
        return self.point(action), None, "", ""

    def guard(self):
        return self.front()

    def do_click(self, action):
        self.world.click(self.target(action)[0])

    def do_type(self, action):
        self.world.type(action["text"])

    def weigh_text(self, *_):
        pass

    def press(self, codes):
        self.world.key("ctrl+a" if codes == [17, 65] else "backspace")

    def do_key(self, action):
        combo = pc.normal_combo(action["text"])
        pc.parse_keys(combo)
        self.world.key(combo)

    def do_scroll(self, action):
        self.world.scrolled += action["amount"]

    def nothing(self, action):
        pass

    do_trace = do_maze = do_mash = do_drag = do_move = do_picture = do_chase = do_react = do_recall = do_repeat = do_order = do_echo = do_typealong = nothing

    def read_page(self):
        return [{"type": "text", "text": "\n".join(w[1] for w in self.world.widgets() if w[0] == "text")}]

    def goes_to(self, request):
        return ""

    def agent_threads(self):
        return 0, [], ""

    def do_when(self, action):
        self.watch(action)

    def do_open(self, action):
        name = action["text"].strip()
        address = name.split(" in ")[0]
        if name.startswith("ms-settings:"):
            self.world.launch("Settings")
            self.world.page = "Colors" if "color" in name else "Personalization" if "personal" in name else "System"
            return
        if "." in address or address.startswith("http"):
            self.world.browse(address)
        else:
            self.world.launch(self.find_app(name))

    def do_focus(self, action):
        match = next((n for n in self.world.opened if action["text"].lower() in n.lower()), None)
        if not match:
            raise ValueError(f"No open window matches {action['text']}")
        self.world.launch(match)


async def play(make, tasks, rounds):
    rows = []
    for _ in range(rounds):
        world, state = World(), {}

        def show(kind, data, world=world, state=state):
            if kind == "hide":
                data.set()
            elif kind == "shapes":
                world.drawn = data
            elif kind in ("spent", "usage"):
                state[kind] = data

        mind = make(world, show)
        await mind.connect()
        for request, passed in tasks:
            started = time.monotonic()
            answer = await mind.run(request)
            took = time.monotonic() - started
            row = {"task": request, "ok": bool(passed(world, answer)), "took": took, "answer": answer, **state.get("spent", {}), "trace": getattr(mind.pc, "trace", [])[:]}
            rows.append(row)
            getattr(mind.pc, "trace", []).clear()
            print(f"{'ok  ' if row['ok'] else 'FAIL'} {took:5.1f}s req {row.get('requests')} in {row.get('input')} cached {row.get('cached')} out {row.get('output')} | {request[:44]} -> {answer[:70]}", flush=True)
        if state.get("usage"):
            print("5 hours", (state["usage"].get("unifiedWindows") or {}).get("five_hour", {}).get("utilization"), "week", brain.plan_used(state["usage"]), flush=True)
        await mind.close()
    return rows


async def together(make, rounds):
    parts = [TASKS[:4], TASKS[4:8], TASKS[8:12], TASKS[12:16], TASKS[16:]]
    done = await asyncio.gather(*(play(make, part, rounds) for part in parts))
    return [row for part in done for row in part]


def weight(row):
    return row["input"] * 1.25 + row["cached"] * 0.1 + row["output"] * 5


def summary(rows):
    total = {k: sum(r[k] for r in rows) / len(rows) for k in ("requests", "input", "cached", "output")}
    took = sorted(r["took"] for r in rows)
    return {"passed": f"{sum(r['ok'] for r in rows)}/{len(rows)}", **{k: round(v, 1) for k, v in total.items()}, "weighted": round(statistics.mean(map(weight, rows))), "median_s": round(statistics.median(took), 2), "p90_s": round(took[int(len(took) * 0.9)], 2)}


def new_brain(world, show, shortcuts):
    mind = brain.Brain(Fake(world, show), show, lambda q, o: "yes")
    mind.use_instant, mind.learned, mind.way = shortcuts, {}, WAY
    return mind


if __name__ == "__main__":
    rounds = int(sys.argv[1]) if len(sys.argv) > 1 else 1
    shortcuts = "--claude-only" not in sys.argv
    apart = Path(tempfile.mkdtemp())
    brain.store.LEARNED, brain.store.ALERTS, brain.store.MEMORY, brain.store.SETTINGS, brain.store.MEM = (apart / f"{name}.json" for name in ("learned", "alerts", "memory", "settings", "mem"))
    rows = asyncio.run(together(lambda world, show: new_brain(world, show, shortcuts), rounds))
    print(json.dumps(summary(rows)))
    saved = [a for a in sys.argv[2:] if not a.startswith("--")]
    if saved:
        with open(saved[0], "w", encoding="utf-8") as out:
            json.dump(rows, out, indent=1)
