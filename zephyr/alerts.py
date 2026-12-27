import re
import threading
import uuid
from datetime import datetime, timedelta

import store

DAYS = ("monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday")
ONES = {word: number for number, word in enumerate("zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen".split())}
TENS = {"twenty": 20, "thirty": 30, "forty": 40, "fifty": 50}
NUMBER = rf"(?:\d+|(?:{'|'.join(TENS)})(?:[ -](?:{'|'.join(ONES)}))?|{'|'.join(sorted(ONES, key=len, reverse=True))}|an?|half an?)"
UNITS = {"second": 1, "sec": 1, "minute": 60, "min": 60, "hour": 3600, "day": 86400, "week": 604800}
UNIT = r"(?:seconds?|secs?|minutes?|mins?|hours?|days?|weeks?)"
LENGTH = rf"{NUMBER}[ -]{UNIT}(?: and a half)?(?:(?: and|,)? {NUMBER} {UNIT})?"
CLOCK = rf"(?:noon|midnight|(?:\d{{1,2}}(?::\d{{2}})?|{NUMBER}(?: {NUMBER})?)(?: ?(?:a\.?m\.?|p\.?m\.?)(?!\w)| o'?clock)?)"
SURE = r"(?:noon|midnight|\d{1,2}:\d{2}(?: ?(?:a\.?m\.?|p\.?m\.?)(?!\w))?|\d{1,2} ?(?:a\.?m\.?|p\.?m\.?)(?!\w))"
AFTER = re.compile(rf"\bin (?P<length>{LENGTH})(?= |$)", re.I)
AT = re.compile(rf"\bat (?P<clock>{CLOCK})(?= |$)|\b(?:by |for )?(?P<sure>{SURE})(?= |$)", re.I)
EVERY = re.compile(rf"\bevery (?P<every>day|morning|afternoon|evening|night|weekday|weekend|(?:{'|'.join(DAYS)})(?:(?:,| and|, and) (?:{'|'.join(DAYS)}))*)\b", re.I)
DAY = re.compile(rf"\b(?P<day>today|tonight|this morning|this afternoon|this evening|tomorrow(?: (?:morning|afternoon|evening|night))?|(?:on |next |this )?(?:{'|'.join(DAYS)}))\b", re.I)
PARTS = {"morning": 9, "afternoon": 14, "evening": 18, "night": 20, "tonight": 20}
START = re.compile(r"^(?:(?:hey|ok|okay)[ ,]+)?(?:zephyr[ ,]+)?(?:(?:please|can you|could you|would you)[ ,]+)*", re.I)
TIMER = re.compile(rf"(?:set|start|make|give me|put)(?: me)?(?: an?| another)? timer (?:for|of) (?P<a>{LENGTH})(?: (?:for|to|called|named) (?P<name>.+))?|(?:set|start|make|give me|put)(?: me)?(?: an?| another)? (?P<b>{LENGTH}) timer(?: (?:for|to|called|named) (?P<name_b>.+))?|(?P<c>{LENGTH}) timer", re.I)
ALARM = re.compile(r"(?:set|make)(?: me)?(?: an?| another)? alarm (?P<rest>.+)|wake me(?: up)? (?P<wake>.+)", re.I)
REMIND = re.compile(r"remind me\b(?P<rest>.+)|(?:set|make|add|create)(?: me)?(?: an?| another)? reminder\b(?P<set>.+)", re.I)
UNSURE = re.compile(r"\b(when|whenever|after|before|until|once|if|unless|every other|january|february|march|april|may \d|june|july|august|september|october|november|december)\b", re.I)
WRITTEN = re.compile(r"(?:\+(?P<plus>\d+)(?P<unit>[smhd])|(?:(?P<date>\d{4}-\d\d-\d\d)[ T]|(?P<repeat>daily|weekdays|weekends|(?:mon|tue|wed|thu|fri|sat|sun)(?:,(?:mon|tue|wed|thu|fri|sat|sun))*) )?(?P<hour>\d{1,2}):(?P<minute>\d\d))\s+(?P<kind>tell|do)\s+(?P<text>.+)", re.I | re.S)
LATE = 90


def number(words):
    words = words.lower().replace("-", " ").split()
    if words[0].isdigit():
        return int(words[0])
    if words[0] == "half":
        return 0.5
    if words[0] in ("a", "an"):
        return 1
    return sum(TENS.get(word, ONES.get(word, 0)) for word in words)


def seconds(length):
    total = 0
    for amount, unit in re.findall(rf"({NUMBER})[ -]({UNIT})", length, re.I):
        total += number(amount) * UNITS[unit.lower().removesuffix("s")]
        last = UNITS[unit.lower().removesuffix("s")]
    return total + (last / 2 if "and a half" in length.lower() else 0)


def clock(words):
    words = words.lower().replace(".", "").replace("o'clock", "").replace("oclock", "").strip()
    if words in ("noon", "midnight"):
        return (12, 0, True) if words == "noon" else (0, 0, True)
    half = re.search(r"(am|pm)$", words)
    words = re.sub(r" ?(am|pm)$", "", words)
    if ":" in words:
        hour, minute = map(int, words.split(":"))
    else:
        pieces = words.split()
        hour, minute = number(pieces[0]), number(" ".join(pieces[1:])) if len(pieces) > 1 else 0
    if hour > 23 or minute > 59 or hour != int(hour) or half and not 1 <= hour <= 12:
        return None
    if half:
        hour = hour % 12 + (12 if half[1] == "pm" else 0)
    return int(hour), int(minute), bool(half) or hour > 12 or hour == 0


def which_days(words):
    words = words.lower()
    if words in ("weekday", "weekdays"):
        return [0, 1, 2, 3, 4]
    if words in ("weekend", "weekends"):
        return [5, 6]
    return [n for n, day in enumerate(DAYS) if re.search(rf"\b{day}\b|\b{day[:3]}\b", words)] or list(range(7))


def next_time(now, hour, minute, days):
    spot = now.replace(hour=hour, minute=minute, second=0, microsecond=0)
    while spot <= now or spot.weekday() not in days:
        spot += timedelta(days=1)
    return spot


def find_time(text, now, waking=False):
    after = AFTER.search(text)
    if after:
        return now + timedelta(seconds=seconds(after["length"])), [], text[:after.start()] + text[after.end():]
    every, spot = EVERY.search(text), AT.search(text)
    left = text
    for found in sorted((f for f in (every, spot) if f), key=lambda f: -f.start()):
        left = left[:found.start()] + left[found.end():]
    day = None if every else DAY.search(left)
    if day:
        left = left[:day.start()] + left[day.end():]
    if not (every or spot or day):
        return None
    named = (every["every"] if every else day["day"] if day else "").lower()
    part = next((hour for word, hour in PARTS.items() if word in named), None)
    if spot:
        told = clock(spot["clock"] or spot["sure"])
        if not told:
            return None
        hour, minute, sure = told
        if waking and not sure and part is None:
            pass
        elif not sure and hour < 12 and (hour < 7 if part is None else part >= 12):
            hour += 12
        elif not sure and part is None and not named and now.replace(hour=hour, minute=minute, second=0) <= now and hour < 12 and now.replace(hour=hour + 12, minute=minute, second=0) > now:
            hour += 12
    elif part is not None or every or day and named not in ("today",):
        hour, minute = part or 9, 0
    else:
        return None
    if every:
        days = which_days(named) if named not in PARTS else list(range(7))
        return next_time(now, hour, minute, days), days, left
    if "tomorrow" in named:
        return now.replace(hour=hour, minute=minute, second=0, microsecond=0) + timedelta(days=1), [], left
    weekday = [n for n, name in enumerate(DAYS) if name in named]
    found = next_time(now, hour, minute, weekday or range(7))
    if named and not weekday and found.date() != now.date():
        return None
    return found, [], left


def spoken(text, now=None):
    now = now or datetime.now()
    said = START.sub("", " ".join(text.split())).strip().rstrip(".!?")
    said = re.sub(r",? (?:please|thanks|thank you)$", "", said, flags=re.I)
    timer = TIMER.fullmatch(said)
    if timer:
        length = timer["a"] or timer["b"] or timer["c"]
        name = timer["name"] or timer["name_b"]
        return {"at": now + timedelta(seconds=seconds(length)), "days": [], "kind": "tell", "text": f"Timer done: {name}" if name else f"Your {re.sub(r"(?<=[a-z])s$", "", length)} timer is done", "sort": "timer"}
    alarm = ALARM.fullmatch(said)
    remind = REMIND.fullmatch(said)
    if not alarm and not remind or UNSURE.search(said):
        return None
    rest = f" {(alarm['rest'] or alarm['wake']) if alarm else (remind['rest'] or remind['set'])} "
    rest = re.sub(r"^ for ", " at ", rest) if alarm or remind["set"] else rest
    found = find_time(re.sub(r"\bat (?=(?:half an?|an?|every|tomorrow)\b)", "", rest).strip(), now, bool(alarm))
    if not found:
        return None
    at, days, left = found
    what = re.sub(r"^(?:(?:to|that|about|for|saying|called)\b[ ,]*)+", "", " ".join(left.split()).strip(" ,"), flags=re.I).strip(" ,")
    what = re.sub(r"[ ,]+(?:to|at|on|for|and)$", "", what, flags=re.I)
    if remind and not what or re.search(r"\b(?:is|are|starts?|begins?)$", what) or re.search(rf"\b(?:in|at|every) {NUMBER}\b", what, re.I):
        return None
    what = re.sub(r"\bmy\b", "your", re.sub(r"\bI'm\b", "you're", what))
    return {"at": at, "days": days, "kind": "tell", "text": (what[:1].upper() + what[1:]) if what else "Your alarm", "sort": "alarm" if alarm else "reminder"}


def written(text, now=None):
    now = now or datetime.now()
    found = WRITTEN.fullmatch(text.strip())
    if not found:
        raise ValueError("Write it like: at 17:30 tell Call mom")
    days = []
    if found["plus"]:
        at = now + timedelta(seconds=int(found["plus"]) * {"s": 1, "m": 60, "h": 3600, "d": 86400}[found["unit"].lower()])
    else:
        hour, minute = int(found["hour"]), int(found["minute"])
        if found["date"]:
            at = datetime.fromisoformat(found["date"]).replace(hour=hour, minute=minute)
            if at <= now:
                raise ValueError(f"{at:%A %d %B %H:%M} has already passed. It is {now:%A %d %B %H:%M}")
        else:
            days = [] if not found["repeat"] else list(range(7)) if found["repeat"].lower() == "daily" else which_days(found["repeat"])
            at = next_time(now, hour, minute, days or range(7))
    return {"at": at, "days": days, "kind": found["kind"].lower(), "text": found["text"].strip()[:500], "sort": "reminder"}


def spell(at, now=None):
    now = now or datetime.now()
    time_of_day = at.strftime("%I:%M %p").lstrip("0")
    apart = (at.date() - now.date()).days
    if apart == 0:
        return f"at {time_of_day}"
    return f"tomorrow at {time_of_day}" if apart == 1 else f"{at:%A} at {time_of_day}" if 0 < apart < 7 else f"{at:%B} {at.day} at {time_of_day}"


def spell_days(days):
    if len(days) == 7:
        return "every day"
    if days == [0, 1, 2, 3, 4]:
        return "every weekday"
    return "every weekend" if days == [5, 6] else "every " + " and ".join(DAYS[d].title() for d in days)


def left_over(at, now=None):
    left = max(0, round((at - (now or datetime.now())).total_seconds()))
    if left < 90:
        return f"{left} seconds"
    if left < 5400:
        return f"{round(left / 60)} minutes"
    return f"{left // 3600} hours and {left % 3600 // 60} minutes"


def confirm(alert):
    if alert["days"]:
        when = f"{spell_days(alert['days'])} at {alert['at'].strftime('%I:%M %p').lstrip('0')}"
    else:
        when = spell(alert["at"])
    if alert.get("sort") == "timer":
        return f"Timer set, {left_over(alert['at'])}"
    return f"Alarm set {when}" if alert.get("sort") == "alarm" else f"I'll {'do that' if alert['kind'] == 'do' else 'remind you'} {when}"


class Alerts:
    def __init__(self, changed=lambda: None):
        self.changed, self.lock = changed, threading.RLock()
        self.items = []
        for item in store.read_json(store.ALERTS).get("items") or []:
            try:
                self.items.append({**item, "at": datetime.fromisoformat(item["at"])})
            except (KeyError, TypeError, ValueError):
                pass

    def save(self):
        store.write_json(store.ALERTS, {"items": [{**item, "at": item["at"].isoformat()} for item in self.items]})
        self.changed()

    def add(self, alert):
        with self.lock:
            self.items.append({"id": uuid.uuid4().hex[:8], **alert})
            self.items.sort(key=lambda item: item["at"])
            self.save()
        return confirm(alert)

    def remove(self, chosen):
        with self.lock:
            gone = [item for item in self.items if chosen(item)]
            if gone:
                self.items = [item for item in self.items if item not in gone]
                self.save()
        return gone

    def swap(self, out, back):
        gone = {item["id"] for item in (*out, *back)}
        with self.lock:
            self.items = sorted([item for item in self.items if item["id"] not in gone] + back, key=lambda item: item["at"])
            self.save()

    def due(self, now=None):
        now = now or datetime.now()
        with self.lock:
            ready = [dict(item) for item in self.items if item["at"] <= now]
            if ready:
                kept = [item for item in self.items if item["at"] > now]
                for item in ready:
                    if item["days"]:
                        kept.append({**item, "at": next_time(now, item["at"].hour, item["at"].minute, item["days"])})
                    item["late"] = (now - item["at"]).total_seconds() > LATE
                self.items = sorted(kept, key=lambda item: item["at"])
                self.save()
        return ready

    def listed(self):
        with self.lock:
            if not self.items:
                return "You have no reminders"
            lines = [f"{item['text']}, {spell_days(item['days']) + ' at ' + item['at'].strftime('%I:%M %p').lstrip('0') if item['days'] else spell(item['at'])}" for item in self.items[:8]]
            return "\n".join(lines + ([f"And {len(self.items) - 8} more in settings"] if len(self.items) > 8 else []))


class Watch:
    def __init__(self, hwnd, kind, target, action, text, title=""):
        self.hwnd, self.kind, self.target, self.action, self.text, self.title = hwnd, kind, target, action, text, title
        self.start, self.hits, self.blank, self.last, self.same_since, self.id = None, 0, 0, None, None, uuid.uuid4().hex[:8]

    def check(self, names, now):
        if names is None:
            return f"{self.title or 'That window'} was closed, so I stopped watching it"
        if not names:
            self.blank += 1
            return f"I can't read {self.title or 'that window'} any more, so I stopped watching it" if self.blank > 20 else ""
        self.blank = 0
        if self.kind == "still":
            if names != self.last:
                self.last, self.same_since = names, now
            return self.text if now - self.same_since >= 20 else ""
        if self.kind == "thread":
            states = [m[1] for name in names if (m := re.match(rf"{re.escape(self.target)}, ([^,]+),", name))]
            finished = "Working" not in states
            words = f"{self.target}: {states[0].lower()}" if states and finished else f"{self.target} is done"
        else:
            wanted = self.target.lower()
            count = sum(wanted == name.lower() if self.kind == "gone" else wanted in name.lower() for name in names)
            if self.start is None:
                self.start = count
                if self.kind == "gone" and not count:
                    return f"{self.target} isn't showing in {self.title or 'that window'} any more"
            finished, words = count == 0 if self.kind == "gone" else count > self.start, self.text
        self.hits = self.hits + 1 if finished else 0
        return words if self.hits >= (1 if self.kind == "shows" else 2) else ""
