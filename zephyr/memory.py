import re
import threading

import store

MOST, LONGEST = 200, 200
START = re.compile(r"^(?:(?:hey|ok|okay)[ ,]+)?(?:zephyr[ ,]+)?(?:(?:please|can you|could you)[ ,]+)*", re.I)
KEEP = re.compile(r"(?:remember|keep in mind|don'?t forget|note)(?: that)? (?P<fact>(?:my|i|i'm|i've|we|our|the|when i say)\b.+)", re.I)
FACT = re.compile(r"\b(?:is|are|was|am|i'm|i've|'s|like|likes|love|hate|prefer|use|uses|live|lives|work|works|want|have|has|means?|goes|starts|called|named|drive|play|go)\b|'s\b", re.I)
STORY = re.compile(r"\b(?:time|when) (?:we|i|he|she|they)\b|\bwhen (?:we|he|she|they)\b", re.I)
DROP = re.compile(r"forget (?:that |about |what i said about )?(?P<words>(?:my|the|that i|i)\b.+)", re.I)
SECRET = re.compile(r"\b(?:password|passcode|pass code|pin|cvv|cvc|social security|sin number|ssn|credit card|debit card|card number|secret key|api key|recovery code|seed phrase)\b|\b(?:\d[ -]?){12,19}\b", re.I)
COMMON = {"the", "and", "for", "that", "this", "with", "what", "whats", "where", "when", "who", "how", "you", "your", "are", "was", "have", "has", "can", "open", "please", "tell", "about", "like", "from", "into", "zephyr", "remember", "want", "need", "get", "put", "its", "our", "does", "did", "should", "would", "will", "name", "called"}


def words_of(text):
    return {re.sub(r"(?:ies)$", "y", w).removesuffix("s") for w in re.findall(r"[a-z0-9]+", text.lower().replace("'s", "")) if len(w) > 2} - COMMON


def spoken(text):
    said = START.sub("", " ".join(text.split())).strip()
    if said.endswith("?"):
        return None
    said = said.rstrip(".!")
    kept = KEEP.fullmatch(said)
    if kept and FACT.search(kept["fact"]) and not STORY.search(kept["fact"]):
        return "keep", kept["fact"]
    dropped = DROP.fullmatch(said)
    return ("drop", dropped["words"]) if dropped else None


class Memory:
    def __init__(self, changed=lambda: None, place="MEMORY"):
        self.changed, self.lock, self.place = changed, threading.RLock(), place
        self.facts = [str(f)[:LONGEST] for f in store.read_json(getattr(store, place)).get("facts") or []][-MOST:]

    def save(self):
        store.write_json(getattr(store, self.place), {"facts": self.facts})
        self.changed()

    def keep(self, fact):
        fact = " ".join(fact.split()).strip(" .")[:LONGEST]
        if SECRET.search(fact):
            raise ValueError("I don't keep passwords, codes or card numbers")
        if not fact:
            raise ValueError("There was nothing to remember")
        fact = fact[:1].upper() + fact[1:]
        subject = re.match(r"(my .+?) (?:is|are)\b", fact, re.I)
        with self.lock:
            self.facts = [f for f in self.facts if f.lower() != fact.lower() and not (subject and re.match(rf"{re.escape(subject[1])} (?:is|are)\b", f, re.I))]
            self.facts = [*self.facts, fact][-MOST:]
            self.save()

    def drop(self, words):
        wanted = words_of(words)
        with self.lock:
            scores = [len(wanted & words_of(fact)) for fact in self.facts]
            best = max(scores, default=0)
            if not best or best < len(wanted) * 0.6 or scores.count(best) > 1:
                return ""
            gone = self.facts.pop(scores.index(best))
            self.save()
        return gone

    def remove(self, fact):
        with self.lock:
            if fact in self.facts:
                self.facts.remove(fact)
                self.save()

    def swap(self, out, back):
        with self.lock:
            self.facts = ([fact for fact in self.facts if fact not in out] + back)[-MOST:]
            self.save()

    def matching(self, request, most=5):
        wanted = words_of(request)
        with self.lock:
            scored = [(len(wanted & words_of(fact)), place, fact) for place, fact in enumerate(self.facts)]
        return [fact for score, _, fact in sorted(scored, reverse=True)[:most] if score]

    def listed(self):
        with self.lock:
            if not self.facts:
                return "I haven't been asked to remember anything yet"
            return "\n".join(self.facts[-8:] + ([f"And {len(self.facts) - 8} more in settings"] if len(self.facts) > 8 else []))
