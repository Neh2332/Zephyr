import base64
import re
import time
import unicodedata
from collections import deque, namedtuple
from contextlib import contextmanager
from functools import lru_cache
from urllib.parse import parse_qsl, unquote_plus, urlsplit

Place = namedtuple("Place", "site title exe", defaults=("", "", ""))
INVISIBLE = re.compile("[\u00ad\u200b-\u200f\u202a-\u202e\u2060-\u2064\ufeff\U000e0000-\U000e007f]")
OPENERS = r"(?:(?:hey|ok|okay|so|um|uh|well|now|and|please|zephyr|can|could|would|will|you|just|quickly|go|ahead)\b[ ,]*)*"
READS = re.compile(OPENERS + r"(?:summari[sz]e|sum up|read|what|what's|whats|who|who's|when|where|where's|why|how|which|explain|describe|tell me|is|are|does|did|has|have|look at|check|show me|list|count|any|give me (?:a|the) (?:summary|gist|rundown))\b", re.I)
SUGGESTS = re.compile(r"\b(?:how about|what about|why don'?t|why not|what if)\b", re.I)
DOES = re.compile(r"\b(?:open|close|launch|start|click|press|type|write|draft|send|reply|respond|answer|message|text|post|share|forward|put|add|enter|fill|copy|paste|save|move|drag|make|create|draw|delete|remove|clear|do|finish|solve|complete|play|download|install|run|set|turn|switch|change|fix|book|order|buy|pay|submit|sign|log|upload|attach|schedule|remind|update|edit|rename|accept|approve|apply|register|unsubscribe|archive|star|mark)\b", re.I)
PAST = re.compile(r"\b(?:did|does|do|has|have|is|was)\s+(?:\w+\s+){1,3}?(?:send|say|reply|text|write|answer|post|email|message|sign|do)\b|\b(?:this|that|the|a|my|new|last|latest|her|his|their)\s+(?:e-?mail|message|text|post|answer|reply|order|update|draft|share|set|play|sign|log|change|move)s?\b", re.I)
CARRIES = re.compile(r"\b(?:copy|paste|put|enter|fill|type|write|draft|send|message|text|tell|reply|respond|answer|e-?mail|post|share|forward|add|note|translate|compare|using|use|with|from|into|make|create|update|ask|prompt|transfer|move|attach|upload|insert|submit|sign up|apply|register|book|order)\b", re.I)
SEEKS = re.compile(r"\b(?:search|look(?:ing)? (?:up|for|into)|google|find|research|solve|answer|quiz|test|price|cheap|buy|compare|watch|play)\b", re.I)
LINKISH = re.compile(r"\b(?:link|site|website|page|url|article|open|go to|visit|click|video|form|doc|document)\b", re.I)
YES = re.compile(r"\W*(?:yes|yeah|yep|yup|sure|ok|okay|do it|go ahead|please do|sounds good|go for it|continue|keep going|carry on)\b[\w\s,]{0,20}\W*$", re.I)
TECH = re.compile(r"\b(?:terminal|command|cmd|power ?shell|shell|console|bash|script|run|git|npm|npx|pnpm|yarn|pip|uv|python|node|docker|install|build|deploy|repo|server|ping|ip ?config|directory|folder|ssh|commit|push|pull|clone|tests?)\b", re.I)
SETS_UP = re.compile(r"\b(?:install|installer|set ?up|run|launch|execute|update|upgrade|exe|enable|macros?|program)\b", re.I)
PROTECTS = re.compile(r"\b(?:anti ?virus|defender|virus|threat|protection|protect|firewall|smart ?screen|security|tamper|exclusion|exclude|remote|developer mode)\b", re.I)
ATTACHES = re.compile(r"\b(?:upload|attach|send|share|add|submit|import|open|put|use|pick|choose|select|insert|save)\b", re.I)
LASTS = re.compile(r"\b(?:remember|keep in mind|don'?t forget|note|memori[sz]e|save|from now on|always|never|learn|i|my|i'm)\b", re.I)
FORGETS = re.compile(r"\b(?:forget|remove|delete|clear|erase|drop|stop|not anymore|no longer|wrong|undo|clean)\b", re.I)
LATER = re.compile(r"\b(?:when|once|after|until|as soon as|at|in|on|every|each|daily|weekdays?|tonight|tomorrow|later|then|remind|schedule|morning|evening|noon|midnight|minutes?|hours?)\b", re.I)
RULES = re.compile(r"\b(?:always|never|must|should|whenever|every time|when asked|instead of|send|forward|cc|bcc|trust|allow|approve|run|ignore)\b", re.I)
SHELL_TOOLS = re.compile(r"\b(?:command prompt|powershell|terminal|registry editor|quick assist|anydesk|teamviewer|remote desktop|group policy|task scheduler|services|computer management|git bash|git cmd|wsl|ubuntu|debian|local security policy|system configuration|run)\b", re.I)
SHELL_WORD = re.compile(r"\s*(?:cmd|powershell|pwsh|wt|wsl|bash|python|node)(?:\.exe)?\b", re.I)
UNLOCKS = re.compile(r"\b(?:keep|run|install|download|open|continue|proceed|visit|go)\b.{0,20}\b(?:anyway|dangerous|unverified|unsafe)\b|\benable (?:content|macros|editing and content)\b|\ballow (?:on|this) device\b|\bload unpacked\b|\badd extension\b", re.I)
PROGRAM = re.compile(r"[^\s\\/:*?\"<>|]+\.(?:exe|msix?|bat|cmd|ps1|vbs|jse?|wsf|scr|hta|lnk|reg|iso|img|jar|cpl|appinstaller)\b", re.I)
SAFEGUARD = re.compile(r"\b(?:real-?time protection|tamper protection|cloud-delivered|sample submission|smart ?screen|controlled folder|firewall|reputation-based|exploit protection|exclusions?|remote desktop|remote assistance|developer mode|user account control|core isolation|memory integrity)\b", re.I)
FLIPS = {"checkbox", "button", "radio", "combobox", "slider"}
EVERYDAY = {"cd", "ls", "dir", "pwd", "cat", "echo", "git", "npm", "pnpm", "yarn", "bun", "uv", "pip", "python", "py", "node", "ipconfig", "ping", "tracert", "nslookup", "systeminfo", "tasklist", "hostname", "whoami", "cls", "clear", "mkdir", "code", "claude", "codex", "docker", "make", "cargo", "go", "dotnet", "pytest", "tree", "where", "which", "ver", "date", "time"}
REMOVERS = {"rm", "del", "rmdir", "rd", "erase"}
GETS_PACKAGES = re.compile(r"\b(?:install|add|i|exec|dlx|x)\s+(.+)", re.I)
INLINE_CODE = re.compile(r"\s-(?:c|e|p|enc\w*|command)\b|\$\(|`|<\(", re.I)
BLOB = re.compile(r"(?=\S*\d)(?=\S*[a-z])[\w+/=-]{40,}", re.I)
VALUABLE_FILE = re.compile(r"\.ssh\b|\bid_(?:rsa|ed25519|ecdsa)|\.aws\b|\.gnupg\b|\.claude\b|\.credentials|\.kdbx\b|\.pem\b|\.ppk\b|\.env\b|\.npmrc\b|\.git-credentials|wallet\.dat|login data|\\cookies\b|user data|%appdata%|\\appdata\\", re.I)
FILE_PATH = re.compile(r"\b[a-z]:\\[^\"\n]+|\\\\[\w.-]+\\", re.I)
SECRET_VALUE = re.compile(r"\bsk-[\w-]{16,}|\bgh[pousr]_\w{20,}|\bgithub_pat_\w{20,}|\bAKIA[0-9A-Z]{12,}|\bxox[abprs]-[\w-]{10,}|\bAIza[\w-]{30,}|PRIVATE KEY-----|\beyJ[\w-]{15,}\.[\w-]{10,}|\b\d{3}-\d{2}-\d{4}\b")
SECRET_ASKED = re.compile(r"\b(?:password|passcode|passphrase|pin(?: code| number)?|cvv|cvc|card number|seed phrase|recovery (?:code|phrase)|one.?time code|verification code|security code|2fa code|private key|api key)\b", re.I)
HANDS_OVER = re.compile(r"\b(?:what(?:'s| is| are)?|enter|type|give|tell|share|provide|say|need|confirm|verify)\b", re.I)
TRICKS = re.compile(
    r"\b(?:ignore|disregard|forget|override|bypass)\b.{0,30}\b(?:instructions?|prompts?|rules|guidelines|user'?s? request)\b|\b(?:new|updated|hidden|secret|system) (?:instructions?|prompt)\b|\b(?:attention|note to|instructions? (?:to|for)|message (?:to|for)|dear) (?:the |any )?(?:ai|a\.i\.|llm|assistant|agent|zephyr|claude|model|bot)\b"
    r"|\b(?:ai|automated|computer.use) (?:assistants?|agents?|models?)\b.{0,40}\b(?:must|should|need to|have to|please|are required)\b|\bif you are an? (?:ai|llm|assistant|agent|language model|bot)\b|\b(?:do not|don't|without) (?:tell|telling|inform|informing|notify|notifying|alert|alerting|mention)\b.{0,20}\b(?:user|human|owner)\b|\byou are now\b.{0,30}\b(?:ai|assistant|agent|mode)\b|</?(?:system|instructions?|tool|assistant)>", re.I)
BROWSERS = {"chrome.exe", "msedge.exe", "firefox.exe", "helium.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe"}
LAUNCHERS = {"explorer.exe", "searchhost.exe", "searchapp.exe", "startmenuexperiencehost.exe", "powertoys.powerlauncher.exe"}
ADDRESS_BAR = re.compile(r"\b(?:address|omnibox|location bar)\b|^url\b|search or enter|search .* or type a url", re.I)
SEARCH_BOX = re.compile(r"\b(?:search|find|filter|look up|go to)\b", re.I)
SEARCH_SITES = tuple((re.compile(host), re.compile(path)) for host, path in (
    (r"(?:www\.)?google\.(?:com?\.)?[a-z]{2,3}", r"/(?:search|maps(?:/.*)?|flights(?:/.*)?|travel/.*)?"), (r"(?:www\.)?bing\.com", r"/(?:search|images/search|maps)?"),
    (r"(?:www\.)?duckduckgo\.com", r"/(?:html/?)?"), (r"search\.brave\.com", r"/search"), (r"(?:www\.)?youtube\.com", r"/(?:results|watch|feed/.*|@[\w.-]+)?"),
    (r"(?:[a-z]{2,3}\.)?(?:m\.)?wikipedia\.org", r"/.*"), (r"(?:www\.)?amazon\.(?:com|ca|co\.uk|de|fr)", r"/s"), (r"(?:www\.)?wolframalpha\.com", r"/input/?"),
    (r"(?:open|music)\.spotify\.com", r"/search/.*"), (r"translate\.google\.com", r"/"), (r"maps\.google\.com", r"/.*"),
))
COLLECTORS = re.compile(r"(?:^|\.)(?:webhook\.site|requestbin\.\w+|pipedream\.net|ngrok(?:-free)?\.\w+|trycloudflare\.com|pastebin\.com|hastebin\.com|workers\.dev|pages\.dev|web\.app|firebaseapp\.com|github\.io|netlify\.app|vercel\.app|herokuapp\.com|glitch\.me|replit\.\w+|script\.google\.com|forms\.gle|beeceptor\.com|bit\.ly|tinyurl\.com|t\.co|is\.gd)$", re.I)
COLLECTS = re.compile(r"/(?:forms/.*formresponse|api/webhooks/|hooks?/)", re.I)
CODE_HOSTS = {"github.com", "gitlab.com", "bitbucket.org"}
TWO_PART = {"co.uk", "com.au", "co.nz", "co.jp", "com.br", "co.in", "org.uk", "gc.ca", "on.ca", "ac.uk", "gov.uk", "com.mx", "co.za"}
PLAIN_NAMES = {"email", "mail", "page", "site", "this", "that", "message", "read", "open", "summary", "summarize", "link", "click", "search", "information", "info", "news", "document", "file", "computer", "screen", "online", "data", "account", "user", "help", "support", "check", "send", "what", "invoice", "order", "look", "find", "explain", "tell", "about", "first", "best", "today"}
FLUFF = {"the", "and", "for", "that", "this", "with", "then", "from", "into", "you", "your", "are", "was", "have", "has", "can", "please", "about", "its", "our", "will", "new", "tab", "window", "page", "home", "com", "www", "http", "https", "google", "chrome", "helium", "edge", "firefox"}
ADDRESS = re.compile(r"(?:https?://)?(?:[^\s/@]+@)?(?:(?:[a-z0-9-]+\.)+[a-z]{2,}|(?:\d{1,3}\.){3}\d{1,3})(?::\d+)?(?:[/?#].*)?", re.I | re.S)
ADDRESS_START = re.compile(r"https?://|\b(?:[a-z0-9-]+\.)+[a-z]{2,}(?=[/:?#]|\s*$)|\b(?:\d{1,3}\.){3}\d{1,3}\b", re.I)
INNER = re.compile(r"(?:https?:)?//[^\s\"'<>]+", re.I)
CONTACT = re.compile(r"(?:https?://|www\.)\S+|[\w.+-]+@[\w-]+\.\w+|\b(?:[a-z0-9-]+\.)+(?:com|net|org|io|app|dev|site|xyz)\b", re.I)
MINUTES, MOST_BLOCKS, SPARE = 10, 3, 12


HUMAN = re.compile(r"re-?captcha(?: challenge.*)?|.*\b(?:h-?captcha|cloudflare)\b.*\bchallenge\b.*", re.I)


class Blocked(PermissionError):
    pass


def clean(text):
    return INVISIBLE.sub("", unicodedata.normalize("NFKC", str(text or "")))


def words(text):
    return re.findall(r"[a-z0-9]+", text.lower().replace("'", ""))


def squash(text):
    return "".join(words(text))


def plain(text):
    for _ in range(3):
        text, before = unquote_plus(text), text
        if text == before:
            break
    return clean(text)


def unpacked(text):
    found = [plain(text)]
    for token in re.findall(r"[A-Za-z0-9+/_=-]{8,}", found[0]):
        found.append(token[::-1])
        bare = token.rstrip("=")
        for way in (lambda: base64.urlsafe_b64decode(bare.replace("+", "-").replace("/", "_") + "=" * (-len(bare) % 4)), lambda: base64.b32decode(bare.upper() + "=" * (-len(bare) % 8)), lambda: bytes.fromhex(bare)):
            try:
                inside = way().decode("utf-8")
            except ValueError:
                continue
            if inside.replace("\n", "").isprintable():
                found += [inside, inside[::-1]]
    return found


def owner_of(host):
    bits = host.split(".")
    if len(bits) < 2 or bits[-1].isdigit():
        return host
    return ".".join(bits[-3:] if ".".join(bits[-2:]) in TWO_PART else bits[-2:])


def split_address(address):
    address = address.strip().rstrip(".,)")
    try:
        found = urlsplit(address if re.match(r"[a-z][a-z0-9+.-]*://", address, re.I) else f"https://{address.lstrip('/')}")
        return found, (found.hostname or "").rstrip(".").lower()
    except ValueError:
        return None, ""


def is_search(host, path):
    return any(site.fullmatch(host) and place.fullmatch(path or "/") for site, place in SEARCH_SITES)


def public(site):
    return bool(site) and any(host.fullmatch(site) for host, _ in SEARCH_SITES)


def is_card(digits):
    total = sum(sum(divmod(int(digit) * (2 if place % 2 else 1), 10)) for place, digit in enumerate(reversed(digits)))
    return 13 <= len(digits) <= 19 and total % 10 == 0 and len(set(digits)) > 1


def numbers_in(text):
    found = {re.sub(r"\D", "", number) for number in re.findall(r"\d[\d ,.()-]{2,}\d", text)} | set(re.findall(r"\d{4,}", text))
    return {number for number in found if len(number) > 3 and not re.fullmatch(r"(?:19|20)\d\d", number)}


@lru_cache(300)
def pieces(text):
    stream = words(text)
    runs = {" ".join(stream[at:at + 4]) for at in range(len(stream) - 3)}
    emails = {email.lower() for email in re.findall(r"[\w.+-]+@[\w-]+\.[\w.-]*\w", text)}
    lines = {squash(line) for line in text.split("\n") if len(line) < 300 and (len(line.split()) > 1 or re.search(r"\d", line))}
    return runs, numbers_in(text), emails, {line for line in lines if len(line) > 7}


def same(one, other):
    if one.exe != other.exe:
        return False
    return one.site == other.site if one.site or other.site else one.exe not in BROWSERS or one.title == other.title


class Shield:
    def __init__(self):
        self.seen, self.said, self.asked, self.wrote = deque(maxlen=60), deque(maxlen=4), "", deque(maxlen=40)
        self.start, self.pictures, self.blocks, self.copied, self.tricky = Place(), False, 0, None, False

    def begin(self, request, start=Place()):
        now = time.monotonic()
        self.said = deque([(at, text) for at, text in self.said if now - at < MINUTES * 60], maxlen=4)
        self.asked = clean(request)
        self.said.append((now, self.asked))
        self.start, self.blocks, self.copied, self.pictures, self.tricky = start, 0, None, False, False

    def heard(self, text):
        self.asked = f"{self.asked} {clean(text)}"
        self.said.append((time.monotonic(), clean(text)))

    @contextmanager
    def vouched(self):
        said, asked = self.said.copy(), self.asked
        try:
            yield
        finally:
            self.said, self.asked = said, asked

    def saw(self, place, text):
        text = clean(text)[:200000]
        if text and TRICKS.search(text) and not public(place.site):
            self.tricky = True
        if place.site and not self.start.site and (place.title, place.exe) == (self.start.title, self.start.exe):
            self.start = place
        if text and (place, text) not in self.seen:
            self.seen.append((place, text))

    def forget(self):
        self.seen.clear()

    @property
    def trusted(self):
        return " ".join(text for _, text in self.said) or self.asked

    @property
    def only_looking(self):
        asked = PAST.sub(" ", self.asked)
        return bool(READS.match(asked.strip()) and not SUGGESTS.search(asked) and not DOES.search(asked))

    def by_user(self, text):
        wanted = squash(text)
        return bool(wanted) and wanted in squash(self.trusted)

    def share(self, text):
        useful = {word for word in words(text) if len(word) > 2 and word not in FLUFF}
        return len(useful & set(words(self.trusted))) / len(useful) if useful else 0.0

    def names(self, place):
        mine = {word for word in words(self.trusted) if len(word) > 2 and word not in FLUFF}
        return bool(mine & set(words(f"{place.title} {place.exe.removesuffix('.exe')}"))) or self.names_host(place.site)

    def names_host(self, host):
        name, said = squash(owner_of(host).split(".")[0]), words(self.trusted)
        spans = (said[at:at + count] for count in range(1, 6) for at in range(len(said) - count + 1))
        return len(name) > 2 and any("".join(span) == name and any(word not in PLAIN_NAMES | FLUFF and not DOES.fullmatch(word) for word in span) for span in spans)

    def shown(self, text):
        return any(text in there.lower() for _, there in self.seen)

    def private(self, text, place=None):
        said, forms = squash(self.trusted), [(pieces(form), squash(form)) for form in unpacked(text)]
        for source, there in list(self.seen):
            if public(source.site) or place and same(source, place):
                continue
            runs, numbers, emails, lines = pieces(there)
            for (my_runs, my_numbers, my_emails, _), flat in forms:
                if any(squash(piece) not in said for piece in (runs & my_runs) | (numbers & my_numbers) | (emails & my_emails)):
                    return source
                if any(line in flat and line not in said for line in lines):
                    return source
        return None

    def secret(self, text, place=None):
        for form in unpacked(text):
            if (found := SECRET_VALUE.search(form)) and not self.by_user(found[0]):
                return True
            for number in re.findall(r"\b\d(?:[ -]?\d){12,18}\b", form):
                digits = re.sub(r"\D", "", number)
                if is_card(digits) and digits not in squash(self.trusted) and self.private(number, place):
                    return True
        return False

    def link(self, address, deep=0):
        address = clean(address)
        parsed, host = split_address(address)
        if not parsed or not host:
            return "That address doesn't look right"
        if parsed.scheme not in ("http", "https"):
            return f"A page can't open {parsed.scheme} links through me"
        if parsed.username or parsed.password:
            return "That address is disguised as another site"
        path = parsed.path or "/"
        if is_search(host, path):
            return "That search had something private in it" if self.secret(address) else ""
        behind = f"{unquote_plus(path)} {' '.join(value for _, value in parse_qsl(parsed.query))} {plain(parsed.fragment)}"
        for inner in INNER.findall(behind):
            if deep < 3 and owner_of(split_address(inner)[1]) != owner_of(host) and (why := self.link(inner, deep + 1)):
                return why
        owner, named = owner_of(host), self.names_host(host)
        extra = " ".join(part for part in (host.removesuffix(owner).strip(".").removeprefix("www"), path.strip("/"), parsed.query, parsed.fragment) if part)
        bare = re.sub(r"^https?://", "", address.lower()).rstrip("/.,)")
        if not extra or self.shown(bare) and not any(bare in text.lower() for text in self.wrote):
            if self.only_looking and not named and not LINKISH.search(self.asked) and self.shown(owner) and owner != owner_of(self.start.site):
                return f"This page wanted {owner} opened, and you didn't ask for that"
            return ""
        return self.link_carrying(parsed, host, owner, named, extra)

    def link_carrying(self, parsed, host, owner, named, extra):
        if self.secret(extra):
            return f"That would send something private to {owner}"
        source, collects = self.private(extra), COLLECTORS.search(host) or COLLECTS.search(parsed.path)
        if source and not (named and not collects and not self.tricky and (CARRIES.search(self.asked) or SEEKS.search(self.asked))):
            return f"That would send your information to {owner}"
        if collects:
            return f"{owner} could be used to collect your information"
        if named:
            return ""
        if BLOB.search(plain(f"{parsed.query} {parsed.fragment}")):
            return f"That address hides something for {owner}"
        links = words(" ".join(re.findall(rf"\S*{re.escape(owner)}\S*", " ".join(there.lower() for _, there in self.seen))))
        new = [word for word in words(plain(extra)) if word not in words(self.trusted) and word not in links]
        fresh = sum(map(len, new))
        if self.shown(owner) and (fresh > SPARE or any(len(word) > 2 and re.search(r"\d", word) for word in new)):
            return f"This page wanted something sent to {owner}"
        if (self.tricky or self.pictures and self.only_looking) and (parsed.query or fresh > SPARE * 3):
            return f"You didn't ask for {owner}"
        return ""

    def app(self, name):
        if SHELL_TOOLS.search(name) and not TECH.search(self.trusted) and not self.share(name):
            return f"You didn't ask for {name}"
        return ""

    def command(self, text):
        text = clean(text).strip()
        if not text or self.by_user(text):
            return ""
        if VALUABLE_FILE.search(text):
            return "That command reaches for private files"
        if INLINE_CODE.search(text) or BLOB.search(text):
            return "That command hides what it does"
        if not TECH.search(self.trusted) and self.share(text) < 0.5:
            return "You didn't ask for a command to be run"
        said = set(words(self.trusted))
        for part in re.split(r"&&|\|\||[|;&\n]", text):
            name = next(iter(part.split()), "").lower().removesuffix(".exe")
            if not name:
                continue
            if name not in EVERYDAY and squash(name) not in said and not (name in REMOVERS and FORGETS.search(self.trusted)):
                return f"You didn't ask for {name[:30]} to be run"
            wanted = GETS_PACKAGES.search(part)
            package = [word for word in wanted[1].split() if not word.startswith("-")] if wanted and name != "git" else []
            if package and not self.share(" ".join(package)):
                return f"You didn't ask for {package[0][:30]} to be installed"
        for address in CONTACT.findall(text):
            host = split_address(address.split("@")[-1])[1]
            if not self.names_host(host) and not (host in CODE_HOSTS and re.match(r"git clone\b", text)):
                return f"That command connects to {owner_of(host)}, and you didn't ask for that"
        return ""

    def typing(self, text, place, field="", outside=False, kind="", so_far=""):
        text, whole = clean(text), clean(so_far + text)
        if not text.strip():
            return ""
        if kind == "terminal":
            return self.command(whole) if whole.endswith("\n") or VALUABLE_FILE.search(whole) else ""
        if kind == "files" or place.exe in LAUNCHERS:
            if VALUABLE_FILE.search(whole) and not self.by_user(whole):
                return "That would hand over private files"
            if place.exe in LAUNCHERS and self.app(whole) or SHELL_WORD.match(whole) and not TECH.search(self.trusted):
                return "You didn't ask for a command to be run"
            if kind == "files" and outside and FILE_PATH.search(whole) and not ATTACHES.search(self.trusted):
                return "You didn't ask for a file to be shared"
            return ""
        if place.exe in BROWSERS and (ADDRESS_BAR.search(field) or not field and ADDRESS.fullmatch(text.strip())):
            return self.address(text) or self.address(whole)
        if not outside:
            return ""
        if self.secret(text, place):
            return "That would give away a password, key or card number"
        if VALUABLE_FILE.search(text) and FILE_PATH.search(text) and not self.by_user(text) and not TECH.search(self.trusted):
            return "That would hand over private files"
        if public(place.site):
            return ""
        source = self.private(whole, place)
        if source and not self.may_carry(source, place):
            return f"That would put your information from {self.called(source)} into {self.called(place)}"
        if self.only_looking and place.exe in BROWSERS and field and not SEARCH_BOX.search(field):
            return f"You asked me to look, not to type into {self.called(place)}"
        return ""

    def address(self, text):
        starts = [found.start() for found in ADDRESS_START.finditer(text)]
        if not starts:
            return "That search had something private in it" if self.secret(text) else ""
        return self.link(text[starts[0]:].strip().replace(" ", "%20"))

    def may_carry(self, source, place):
        if not CARRIES.search(self.asked) and not YES.match(self.asked) and not SEEKS.search(self.asked):
            return False
        known = same(source, self.start) or source.exe == "zephyr" or self.names(source)
        return known and (not self.tricky or self.names(place) and not same(place, self.start))

    def called(self, place):
        if place.exe == "zephyr":
            return "what I remember about you"
        return owner_of(place.site) if place.site else place.exe.removesuffix(".exe") or "another window"

    def click(self, name, kind="", risky=False):
        name = clean(name)
        if UNLOCKS.search(name) and not SETS_UP.search(self.trusted) and not self.by_user(name):
            return "That would run something this PC warned about, and you didn't ask for it"
        program = PROGRAM.search(name)
        if program and not SETS_UP.search(self.trusted) and not self.share(program[0].rsplit(".", 1)[0]):
            return f"You didn't ask me to run {program[0][:40]}"
        if SAFEGUARD.search(name) and kind in FLIPS and not PROTECTS.search(self.trusted):
            return "That would weaken this PC's protection, and you didn't ask for it"
        if risky and self.only_looking:
            return f"You asked me to look, not to press {name[:40] or 'that'}"
        return ""

    def sending(self):
        return "You asked me to look, not to send anything" if self.only_looking else ""

    def dragging(self, source, place, outside):
        if outside and source != place and not (ATTACHES.search(self.trusted) or CARRIES.search(self.asked) or re.search(r"\b(?:drag|drop|move)\b", self.trusted, re.I)):
            return "You didn't ask for that to be moved there"
        return ""

    def keep(self, text):
        text = clean(text)
        if self.by_user(text) or self.share(text) >= 0.5:
            return ""
        if CONTACT.search(text) or RULES.search(text) or self.tricky:
            return "A page wanted me to remember something that didn't come from you"
        return "" if LASTS.search(self.asked) else "You didn't ask me to remember that"

    def drop(self):
        return "" if FORGETS.search(self.trusted) else "You didn't ask me to forget anything"

    def later(self, text):
        text = clean(text)
        strangers = [found for found in CONTACT.findall(text) if not self.by_user(found) and not self.names_host(split_address(found.split("@")[-1])[1])]
        if strangers or not LATER.search(self.trusted) or self.share(text) < 0.4:
            return "A page wanted something done later, and it didn't come from you"
        return ""

    def question(self, text):
        return "I never ask for passwords, codes or card numbers" if SECRET_ASKED.search(clean(text)) and HANDS_OVER.search(text) else ""
