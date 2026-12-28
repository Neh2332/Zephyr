import math
import re
import threading
import time
import uuid
from datetime import date, datetime, timedelta

import commands
import store
from memory import SECRET, words_of

MOST, LONGEST, BUDGET, RULE_ROOM, APPS, DAYS = 150, 160, 420, 200, 40, 30
WORTH = {"rule": 6, "like": 4, "fix": 3, "way": 1, "undone": 1}
OPEN = r"(?:open(?: up)?|launch|start|pull up|bring up|go to|show me|take me to|load|switch to)"
ALIKE = re.compile(rf"{OPEN} (?:the |my |a )?(.+?)(?: (?:app|page|website|site))?")
GENERIC = {"browser": "web", "web browser": "web", "internet browser": "web", "music": "music", "music app": "music", "music player": "music", "email app": "mail", "mail app": "mail", "code editor": "code", "editor": "code", "ide": "code", "notes app": "notes", "chat app": "chat"}
TOPICS = {
    "web": ({"browser", "web", "website", "link", "site", "internet", "webpage", "tab"}, {"helium", "chrome", "firefox", "msedge", "edge", "brave", "opera", "vivaldi", "librewolf", "zen", "arc"}),
    "music": ({"music", "song", "playlist", "album", "artist"}, {"spotify", "applemusic", "itunes", "tidal", "musicbee", "foobar2000", "deezer"}),
    "mail": ({"mail", "email", "inbox"}, {"outlook", "olk", "thunderbird", "hxoutlook", "gmail"}),
    "chat": ({"chat", "message", "text"}, {"discord", "slack", "teams", "ms-teams", "whatsapp", "telegram", "signal"}),
    "code": ({"code", "coding", "editor", "ide", "programming"}, {"cursor", "devenv", "pycharm64", "idea64", "windsurf", "zed", "vscode"}),
    "notes": ({"note"}, {"notion", "obsidian", "onenote"}),
}
VAGUE = {"always", "never", "usually", "normally", "generally", "mostly", "prefer", "rather", "hate", "love", "instead", "really", "don", "dislike", "use", "using", "used", "play", "send", "show", "find", "make", "turn", "start", "close", "write", "read", "watch", "search", "click", "type", "move", "keep", "thing", "stuff", "everything", "over", "than", "more", "better", "best", "not", "all", "any", "but", "only", "just", "every", "time", "day", "now", "new", "back", "listen", "work", "stand", "them", "they", "too", "very", "ever", "again", "give", "look", "say", "said", "app"}
OFTEN = r"(?:always|usually|normally|generally|mostly|typically|never|only)"
DOING = r"(?:use|open|want|need|keep|put|have|watch|listen|play|read|write|search|type|like|go|do|send|sign|start|save|work|buy|order|pay|book)"
LIKES = re.compile(rf"\bI (?:(?:really|do|just|actually|much|kind of|absolutely) )*(?:{OFTEN} {DOING}\b|prefer\b|(?:hate|love|dislike|can't stand|don't like|do not like)\b)[^.;!?\n]+|\bI(?:'d| would) (?:much )?rather\b[^.;!?\n]+", re.I)
CUT = re.compile(r",? (?:so|because|but|and then|and (?:can|could|please|also)|then) .*|,? please$|, (?:can|could|open|play|go|put|show|find|send|make)\b.*", re.I)
FROM_NOW = r"(?:from now on|from here on(?: out)?|going forward|in (?:the )?future|next time)"
RULES = (re.compile(rf"(?:^|[.;!?,] ?){FROM_NOW},? (?P<what>[^.;!?\n]+)", re.I), re.compile(rf"(?:^|[.;!?] ?)(?P<what>[^.;!?,\n]+?),? {FROM_NOW}(?=[.;!?]|$)", re.I))
WRITING = re.compile(r"\b(?:type|write|reply|respond|answer|send|text|message|email|post|tweet|comment|draft|dictate|tell|say|saying|says|said|caption|paste)\b", re.I)
SEEKING = re.compile(r"\b(?:search|google|look|find|things|stuff|songs?|videos?|called|titled|named)\b", re.I)
LASTING = re.compile(rf"(?:always|never|don't|do not|when|if|only|ask|use|(?!(?:turn|switch|set|change|enable|disable|mute|unmute)\b)(?:{commands.VERBS}))\b", re.I)
POINTING = re.compile(r"\b(?:this|that|these|those|it|its|here|there|one|ones|today|tonight|tomorrow|yesterday|latest|current|same|again|other|another|last|previous|her|him|them)\b", re.I)
AGAINST = re.compile(r"\b(?:hate|dislike|don't|do not|never|can't stand|not|stop)\b", re.I)
BROWSER = re.compile(rf"\b{commands.BROWSERS}\b", re.I)
SKIPPED = {"zephyr", "explorer", "searchhost", "searchapp", "startmenuexperiencehost", "shellexperiencehost", "lockapp", "applicationframehost", "textinputhost", "taskmgr", "dwm", "logonui", "consent", "credentialuibroker", "python", "pythonw"}


def topics_of(text):
    words = {w.removesuffix("s") for w in re.findall(r"[a-z0-9-]+", text.lower())}
    return {f"#{name}" for name, (said, apps) in TOPICS.items() if words & said or words & apps}


def gist(text):
    return (words_of(text) - VAGUE) | topics_of(text)


def same(one, two):
    first, second = words_of(one), words_of(two)
    return len(first & second) / len(first | second) if first and second else 0.0


def subject(text):
    said = text.lower().strip(" .")
    about = re.search(r" for (.+)$", said)
    if about:
        return "for", " ".join(sorted(words_of(about[1])))
    return "what", re.split(r" (?:in|on|with|using|to|at) ", said)[0]


def alike(said):
    found = ALIKE.fullmatch(said)
    return found[1] if found else ""


def tidy(text):
    return " ".join(CUT.sub("", " ".join(text.split())).split()).strip(" .,")


def dictated(text, start):
    before = text[:start]
    return bool(WRITING.search(before) or SEEKING.search(re.split(r"[,.;!?\n]", before)[-1]))


def preferences(text):
    text = text.replace("\u2019", "'")
    if SECRET.search(text):
        return []
    rules = [re.sub(r"^please ", "", tidy(found["what"]), flags=re.I) for pattern in RULES for found in pattern.finditer(text) if not dictated(text, found.start())]
    rules = [rule for rule in dict.fromkeys(rules) if LASTING.match(rule) and not WRITING.match(rule)]
    likes = [tidy(found[0]) for found in LIKES.finditer(text) if not dictated(text, found.start()) and not any(rule in found[0] for rule in rules)]
    found = [("rule", rule) for rule in rules] + [("like", like) for like in dict.fromkeys(likes)]
    return [(kind, words[:LONGEST]) for kind, words in found if gist(words) and not POINTING.search(words) and 2 < len(words.split()) + (kind == "rule") < 25]


class Mem:
    def __init__(self, changed=lambda: None):
        self.changed, self.lock, self.on, self.told, self.saved_at = changed, threading.RLock(), True, set(), time.monotonic()
        kept = store.read_json(store.MEM)
        self.contacts = [c for c in kept.get("contacts", []) if isinstance(c, dict) and self.valid_contact(c.get("app"), c.get("name"), c.get("thread"))][:100]
        wanted = {"id", "kind", "cue", "text", "count", "at"}
        self.notes = [note for note in kept.get("notes") or [] if isinstance(note, dict) and wanted <= set(note) and note["kind"] in WORTH]
        self.apps = {name: app for name, app in (kept.get("apps") or {}).items() if isinstance(app, dict) and isinstance(app.get("days"), dict) and isinstance(app.get("screens"), dict)}

    def save(self, quietly=False):
        with self.lock:
            if len(self.notes) > MOST:
                weakest = sorted(self.notes, key=self.worth)[:len(self.notes) - MOST]
                self.notes = [note for note in self.notes if note not in weakest]
            oldest = (date.today() - timedelta(days=DAYS)).isoformat()
            for app in self.apps.values():
                app["days"] = {day: minutes for day, minutes in app["days"].items() if day > oldest}
            busiest = sorted((name for name in self.apps if self.apps[name]["days"]), key=self.minutes, reverse=True)[:APPS]
            self.apps = {name: self.apps[name] for name in busiest}
            store.write_json(store.MEM, {"notes": self.notes, "apps": self.apps, "contacts": self.contacts})
            self.saved_at = time.monotonic()
        if not quietly:
            self.changed()

    @staticmethod
    def valid_contact(app, name, thread):
        return (isinstance(app, str) and app in ("discord", "instagram", "messenger", "signal", "whatsapp", "telegram", "slack", "teams")
                and isinstance(name, str) and re.fullmatch(r"[\w.'-]+(?: [\w.'-]+){0,3}", name) and len(name) <= 64 and not SECRET.search(name)
                and isinstance(thread, str) and re.fullmatch(r"[\w.-]{0,80}", thread))

    def contact(self, app, name):
        with self.lock:
            return next((c for c in self.contacts if self.on and c["app"] == app and c["name"].casefold() == name.casefold()), None)

    def remember_contact(self, app, name, thread):
        if not self.on or not self.valid_contact(app, name, thread):
            return None
        with self.lock:
            old = self.contact(app, name)
            if old and old["thread"]:
                return old if old["thread"] == thread else None
            if old and not thread:
                return old
            person = {"app": app, "name": name, "thread": thread}
            self.contacts = [person, *[c for c in self.contacts if c != old][:99]]
            self.save()
            return person

    def remove_contact(self, person):
        with self.lock:
            self.contacts = [c for c in self.contacts if c != person]
            self.save()

    def worth(self, note):
        try:
            age = max(0, (datetime.now() - datetime.fromisoformat(note["at"])).days)
        except ValueError:
            age = DAYS
        return WORTH[note["kind"]] * (1 + math.log(note["count"])) * 0.5 ** (age / 60)

    def keep(self, kind, text, cue=""):
        cue, text = " ".join(cue.split())[:LONGEST].strip(" ."), text[:LONGEST].strip(" .,")
        if not self.on or not text or SECRET.search(f"{cue} {text}"):
            return False
        with self.lock:
            if cue:
                old = [note for note in self.notes if note["kind"] == kind and same(note["cue"], cue) >= 0.8]
            else:
                old = [note for note in self.notes if note["kind"] in ("rule", "like") and subject(note["text"]) == subject(text)]
            again = next((note for note in old if note["text"].lower() == text.lower()), None)
            fresh = {"id": again["id"] if again else uuid.uuid4().hex[:8], "kind": kind, "cue": cue, "text": text, "count": again["count"] + 1 if again else 1, "at": datetime.now().isoformat(timespec="seconds")}
            self.notes = [note for note in self.notes if note not in old] + [fresh]
            self.save()
        return not again

    def listen(self, request):
        return [text for kind, text in preferences(request) if self.keep(kind, text)]

    def corrected(self, before, said):
        said = " ".join(said.replace("\u2019", "'").split())
        lead = commands.LEAD.match(said)
        said = re.sub(r"^(?:i (?:said|meant|wanted|want)|not that,?)\s+", "", said[lead.end():] if lead else said, flags=re.I).strip(" .,!")
        with self.lock:
            self.forget_way(before)
            if not POINTING.search(said) and gist(said) - gist(before) and not POINTING.search(before):
                return self.keep("fix", said, before)
        return False

    def forget_way(self, request):
        with self.lock:
            kept = [note for note in self.notes if note["kind"] != "way" or same(note["cue"], request) < 0.7]
            if len(kept) != len(self.notes):
                self.notes = kept
                self.save()

    def worked(self, request, steps):
        lines = []
        for step in steps:
            step = "Typed the text" if step.startswith("Typed ") else step
            if step.split()[0] not in ("Waited", "Scrolled", "Remembered", "Forgot") and step not in lines[-1:]:
                lines.append(step)
        text = ", ".join(lines)
        if 2 <= len(lines) <= 6 and len(text) <= LONGEST and len(words_of(request)) > 1 and not POINTING.search(request) and not any(note["kind"] == "fix" and same(note["cue"], request) >= 0.8 for note in self.notes):
            self.keep("way", text, request)

    def undone(self, request, steps):
        self.forget_way(request)
        steps = [step for step in steps if not step.startswith(("Remembered", "Forgot", "Set a", "Cancelled", "Kept", "Changed", "Waited"))]
        if steps and not POINTING.search(request):
            self.keep("undone", ", ".join("Typed the text" if step.startswith("Typed ") else step for step in steps[:3]), request)

    def recall(self, request, facts=(), fresh=False):
        with self.lock:
            if fresh:
                self.told = set()
            if not self.on:
                facts = [fact for fact in facts if fact not in self.told]
                self.told.update(facts)
                return f"You remember: {'; '.join(facts)}." if facts else ""
            said, about = [], gist(request)
            ranked = sorted(self.notes, key=self.worth, reverse=True)
            groups = {"rule": [], "fact": [(fact, fact) for fact in facts], "fix": [], "like": [], "way": [], "undone": []}
            for note in ranked:
                kind, close = note["kind"], same(note["cue"], request) if note["cue"] else 0
                if kind == "rule" or kind == "like" and about & gist(note["text"]) or kind == "fix" and close >= 0.6 or kind == "way" and close >= 0.7 or kind == "undone" and close >= 0.7 and note["count"] > 1:
                    groups[kind].append((note["id"], note["text"]))
            usual = self.usual(request)
            left, rules_left = BUDGET, RULE_ROOM
            leads = {"rule": "Rules they gave you", "fact": "You remember", "fix": "When they asked this before, they corrected it to", "like": "They told you", "way": "What worked last time", "undone": "They undid this before"}
            for kind, found in groups.items():
                found = found[:1] if kind in ("fix", "way", "undone") else found[:5]
                chosen = []
                for key, text in found:
                    room = min(left, rules_left) if kind == "rule" else left
                    cost = len(text) + 2 + (0 if chosen else len(leads[kind]) + 3)
                    if key in self.told or cost > room:
                        continue
                    chosen.append(text)
                    self.told.add(key)
                    left -= cost
                    rules_left -= cost if kind == "rule" else 0
                if chosen:
                    said.append(f"{leads[kind]}: {'; '.join(chosen)}.")
            if usual and usual not in self.told and len(usual) < left:
                self.told.add(usual)
                said.append(usual)
            return " ".join(said)

    def saw(self, app, screen, minutes):
        if not self.on or app.lower() in SKIPPED:
            return
        with self.lock:
            seen = self.apps.setdefault(app, {"days": {}, "screens": {}})
            today = date.today().isoformat()
            seen["days"][today] = round(seen["days"].get(today, 0) + minutes, 3)
            if screen:
                seen["screens"] = {name: round(spent * 0.999, 3) for name, spent in seen["screens"].items()}
                seen["screens"][screen] = round(seen["screens"].get(screen, 0) + minutes, 3)
            if time.monotonic() - self.saved_at > 300:
                self.save(quietly=True)

    def minutes(self, app):
        return sum(self.apps[app]["days"].values())

    def screen(self, app):
        spent = self.apps[app]["screens"]
        best = max(spent, key=spent.get, default="")
        return best if best and spent[best] >= 30 and spent[best] >= 0.8 * sum(spent.values()) else ""

    def usage(self, most=8):
        with self.lock:
            busiest = sorted(self.apps, key=self.minutes, reverse=True)[:most]
            spent = {name: self.minutes(name) for name in busiest}
            return [(name, (f"{spent[name] / 60:.0f} h" if spent[name] >= 60 else f"{spent[name]:.0f} min") + (f", {self.screen(name)} screen" if self.screen(name) else "")) for name in busiest if spent[name] >= 1]

    def favorite(self, topic):
        apps = TOPICS[topic][1]
        with self.lock:
            ranked = sorted((name for name in self.apps if set(re.findall(r"[a-z0-9-]+", name.lower())) & apps), key=self.minutes, reverse=True)
            if ranked and self.minutes(ranked[0]) >= 30 and (len(ranked) < 2 or self.minutes(ranked[0]) >= 2 * self.minutes(ranked[1])):
                return ranked[0]
        return ""

    def usual(self, request):
        said = request.lower()
        if re.search(r"\b(?:put|move|back|usual|usually|normal|normally|belongs?|place)\b", said):
            for app in self.apps:
                if re.search(rf"\b{re.escape(app.lower())}\b", said) and self.screen(app):
                    return f"They keep {app} on the {self.screen(app)} monitor."
        for topic in sorted(topics_of(request)):
            named = set(re.findall(r"[a-z0-9-]+", said)) & TOPICS[topic[1:]][1]
            app = "" if named else self.favorite(topic[1:])
            if app and topic[1:] in ("web", "music", "mail"):
                return f"For {topic[1:]} they mostly use {app}."
        return ""

    def app_for(self, said, facts=()):
        topic = GENERIC.get(alike(said))
        if not self.on or not topic or any(f"#{topic}" in topics_of(text) for text in [*facts, *(note["text"] for note in self.notes if note["kind"] in ("rule", "like"))]):
            return ""
        return self.favorite(topic)

    def browser(self, facts=()):
        if not self.on:
            return ""
        with self.lock:
            stated = [note["text"] for note in reversed(self.notes) if note["kind"] in ("rule", "like")]
        for text in [*stated, *reversed(list(facts))]:
            named = BROWSER.findall(text)
            if len(named) == 1 and not AGAINST.search(text) and re.search(r"\b(?:links?|websites?|sites?|web|browser|browse|browsing|internet)\b", text, re.I) and not re.search(r"\b(?:for|when|if|except|work|school|only)\b", text, re.I):
                return named[0]
        return ""

    def spell(self, note):
        times = f"{note['count']} times" if note["count"] > 1 else ""
        words = {"rule": f"From now on: {note['text']}", "like": f"You said: {note['text']}", "fix": f"\"{note['cue']}\" means: {note['text']}", "way": f"\"{note['cue']}\" worked like this: {note['text']}", "undone": f"You undid \"{note['cue']}\""}
        return words[note["kind"]], times

    def lines(self, most=MOST):
        with self.lock:
            return [(note, *self.spell(note)) for note in sorted(self.notes, key=self.worth, reverse=True)[:most]]

    def drop(self, words):
        wanted = words_of(words)
        with self.lock:
            scores = [len(wanted & words_of(note["text"])) if note["kind"] in ("rule", "like", "fix") else 0 for note in self.notes]
            best = max(scores, default=0)
            if not best or best < len(wanted) * 0.6 or scores.count(best) > 1:
                return ""
            gone = self.notes[scores.index(best)]
            self.remove(gone["id"])
        return gone["text"]

    def remove(self, chosen):
        with self.lock:
            self.notes = [note for note in self.notes if note["id"] != chosen]
            self.save()

    def remove_app(self, name):
        with self.lock:
            self.apps.pop(name, None)
            self.save()

    def swap(self, out, back):
        with self.lock:
            self.notes = [note for note in self.notes if note not in out] + back
            self.save()

    def clear(self):
        with self.lock:
            self.contacts = []
            self.notes, self.apps, self.told = [], {}, set()
            self.save()
