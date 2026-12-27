import re
import time
from datetime import datetime, timedelta
from urllib.parse import parse_qsl, quote, urlencode, urlsplit, urlunsplit

import alerts
import calls
import files
import papers
import routines
import safe
import shield
import store
from kit import group, says, tool
from tools import count, names

TODO = r"to[- ]?do(?:s| list)?"
WRITES = re.compile(r"\b(?:write|draft|reply|respond|answer|e-?mail|message|text|post)\b", re.I)
TRACKING = re.compile(r"^(?:utm_\w+|fbclid|gclid|igshid|mc_\w+|ref|ref_src|si|session\w*|token|auth|key|sig\w*)$", re.I)
HELLOS = ("hey", "hi", "hello", "dear", "good morning", "good afternoon", "yo")
GOODBYES = ("thanks", "thank you", "best", "best regards", "kind regards", "regards", "cheers", "sincerely", "talk soon", "warmly")
MAILS = {
    "Gmail": ("mail.google.com", "https://mail.google.com/mail/?view=cm&fs=1&", ("to", "su", "body")),
    "Outlook": ("outlook.live.com", "https://outlook.live.com/mail/0/deeplink/compose?", ("to", "subject", "body")),
    "Outlook for work": ("outlook.office.com", "https://outlook.office.com/mail/deeplink/compose?", ("to", "subject", "body")),
}
LONGEST_LINK, MOST_TODOS, FACTS, COPIES = 7000, 300, 200, 20
TITLES = re.compile(r"\b(?:to[- ]?dos?|action items?|next steps?|follow[- ]?ups?|tasks?)\b", re.I)

group("mail", r"\b(?:new|draft|write|send|compose|make)\b[^.]*\be-?mail\b|\be-?mail (?!is|was|says|from)\w+|\b(?:calendar|appointment|meeting|event|schedule)\b", "tool draft | TO | SUBJECT | BODY opens a new email filled in, unsent. tool event | TITLE | DAY AND TIME | MINUTES | PLACE opens it in the calendar, unsaved.")
group("todo", rf"\b{TODO}\b|\baction items?\b", "tool todo | THING; THING. tool todos. tool tododone | THING. tool calltodo adds them from the latest call.")
group("style", r"\b(?:writing style|how i write|the way i (?:write|sound)|sound like me|my (?:own )?(?:style|voice|tone))\b", "tool style | FILE learns how they write.")
group("research", r"\b(?:research|look into|compare (?:the )?(?:best|top|prices?|reviews?)|sources?|cite|citations?|find out (?:about|more)|report on|table)\b", "tool source | FACT keeps a fact with the open page's address. tool report | TITLE | SUMMARY saves them all as a Word file. tool grab saves the page's table as a spreadsheet.")
group("form", r"\bforms?\b|\bfill (?:it |this |that )?(?:in|out)\b", "tool form | SPREADSHEET | ROW fills the open form from a row and never submits it.")
group("print", r"\bprint(?:er|ing|s|ed)?\b|\bscan(?:ner|ning)?\b|\b(?:bar ?codes?|qr)\b", "tool print | FILE | COPIES. tool scan | NAME (from the scanner). tool readcode | FILE or screen. tool makecode | TEXT.")


def go(k, address):
    held, k.pc.sure = k.pc.sure, True
    try:
        k.pc.do_open({"do": "open", "text": address})
    finally:
        k.pc.sure = held


def weigh(k, text, site):
    if not k.pc.sure:
        k.pc.refuse(k.pc.shield.typing(text, shield.Place(site, "", "chrome.exe"), "message", True))


@tool("draft", "mail")
def draft(k, to, subject="", body=""):
    to, body = " ".join(to.split()).strip(" ,;"), body.replace("\\n", "\n").strip()
    site, start, keys = MAILS.get(k.mail, MAILS["Gmail"])
    known = re.findall(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+", to)
    if k.pc.shield.tricky and any(not k.pc.shield.by_user(one) for one in known):
        k.pc.refuse("A page wanted an email written to someone you didn't name")
    weigh(k, f"{subject}\n{body}", site)
    address = start + urlencode({name: value for name, value in zip(keys, (", ".join(known), subject, body)) if value}, quote_via=quote)
    if len(address) > LONGEST_LINK:
        raise ValueError("That email is too long to open filled in. Open an empty one and type it")
    go(k, address)
    k.pc.shield.wrote.append(body)
    missing = "" if known or not to else f". Add {to}'s address, I don't have it"
    return f"The email is ready to check and send{missing}"


def moment(text, now=None):
    now = now or datetime.now()
    exact = re.search(r"(\d{4})-(\d\d)-(\d\d)(?:[ T](\d{1,2}):(\d\d))?", text)
    if exact:
        return datetime(*(int(part) for part in exact.groups() if part)), exact[4] is None
    found = alerts.find_time(text.lower(), now)
    if not found:
        raise ValueError(f"I don't know when {text[:40]} is. Write it like 2026-05-04 15:00")
    return found[0].replace(second=0, microsecond=0), False


def event_link(way, title, start, whole_day, minutes, place):
    end = start + (timedelta(days=1) if whole_day else timedelta(minutes=minutes))
    if way == "Gmail":
        shape = "%Y%m%d" if whole_day else "%Y%m%dT%H%M%S"
        return "https://calendar.google.com/calendar/render?" + urlencode({"action": "TEMPLATE", "text": title, "dates": f"{start:{shape}}/{end:{shape}}", **({"location": place} if place else {})}, quote_via=quote)
    site = MAILS[way][0]
    return f"https://{site}/calendar/0/deeplink/compose?" + urlencode({"subject": title, "startdt": f"{start:%Y-%m-%dT%H:%M:%S}", "enddt": f"{end:%Y-%m-%dT%H:%M:%S}", "allday": str(whole_day).lower(), **({"location": place} if place else {})}, quote_via=quote)


def minutes_in(text):
    text = re.sub(r"\bhalf (?:an )?hour\b", "30 minutes", re.sub(r"(?<!half )\ban hour\b", "1 hour", text.lower()))
    hours, minutes = re.search(r"(\d+(?:\.\d+)?)\s*h", text), re.search(r"(\d+)\s*(?:m|$)", text)
    return min(1440, round((float(hours[1]) * 60 if hours else 0) + (int(minutes[1]) if minutes else 0))) or 60


@tool("event", "mail")
def event(k, title, when, minutes="", place=""):
    start, whole_day = moment(when)
    way = k.mail if k.mail in MAILS else "Gmail"
    weigh(k, f"{title}\n{place}", MAILS[way][0])
    go(k, event_link(way, title, start, whole_day, minutes_in(minutes), place))
    return f"{title} on {start:%A} {start.day} {start:%B}{'' if whole_day else f' at {start:%H:%M}'} is ready to check and save"


def todos():
    return store.read_json(store.TODO).get("items", [])


def keep_todos(k, items):
    before = todos()
    spare = max(0, len(items) - MOST_TODOS)
    old = [at for at, item in enumerate(items) if item.get("done")][:spare]
    store.write_json(store.TODO, {"items": [item for at, item in enumerate(items) if at not in old][-MOST_TODOS:]})
    k.pc.note.sure(lambda: store.write_json(store.TODO, {"items": before}), loose=True)


def add_todos(k, things):
    items = todos()
    have = {shield.squash(item["text"]) for item in items if not item.get("done")}
    fresh = [thing for thing in dict.fromkeys(" ".join(thing.split()).strip(" .,;")[:300] for thing in things) if thing and shield.squash(thing) not in have]
    if fresh:
        keep_todos(k, items + [{"text": thing[:1].upper() + thing[1:], "at": time.time()} for thing in fresh])
    return fresh


def finish_todo(text):
    store.write_json(store.TODO, {"items": [{**item, "done": True} if item["text"] == text else item for item in todos()]})


@tool("todo", "todo")
def todo(k, text):
    fresh = add_todos(k, text.split(";"))
    return f"Added to your to-do list: {'; '.join(thing[:1].upper() + thing[1:] for thing in fresh)}" if fresh else "That's already on your list"


@tool("todos", "todo")
def list_todos(k):
    k.pc.note.kind, k.read = "safe", True
    left = [item["text"] for item in todos() if not item.get("done")]
    return "\n".join(f"- {text}" for text in left[:20]) + (f"\nand {len(left) - 20} more" if len(left) > 20 else "") if left else "Your to-do list is empty"


@tool("tododone", "todo")
def todo_done(k, text):
    items = todos()
    left = {item["text"]: at for at, item in enumerate(items) if not item.get("done")}
    wanted = set(files.words_of(text)) - files.SMALL
    chosen = list(left) if re.fullmatch(r"(?:all|everything|all of (?:it|them))", text.strip(), re.I) else [one for one in left if wanted and wanted <= set(files.words_of(one))]
    chosen = chosen or [one for one in [papers.closest(text, left)] if one]
    if not chosen:
        raise ValueError(f"{text[:60]} isn't on your to-do list")
    if len(chosen) > 1 and len(chosen) < len(left):
        raise ValueError(f"{len(chosen)} things match that: {'; '.join(chosen[:4])}. Say which")
    keep_todos(k, [{**item, "done": True} if item["text"] in chosen else item for item in items])
    return f"Crossed off {chosen[0]}" if len(chosen) == 1 else f"Crossed off {count(len(chosen), 'thing')}"


@tool("calltodo", "todo")
def call_todo(k):
    latest = next(iter(calls.recent_calls(1)), None)
    if not latest:
        return "There are no call notes yet"
    _, parts, _ = calls.read_notes(latest)
    things = [text for head, lines in parts if TITLES.search(head) for _, text in lines]
    mine = [re.sub(r"^(?:\**me\**|i|you)\s*[:\-]\s*", "", text, flags=re.I).replace("**", "") for text in things if not re.match(r"\W*(?:them|they)\b", text, re.I)]
    fresh = add_todos(k, mine)
    when = calls.spell_start(latest)
    return f"Added {count(len(fresh), 'thing')} from your call {when[0].lower() + when[1:]}" if fresh else "Nothing new to do came out of your last call"


def style_of(text):
    text = shield.clean(text).strip()
    lines = [line.strip() for line in text.split("\n") if line.strip()]
    said = re.findall(r"[^.!?\n]+[.!?]*", text)
    total = len(text.split())
    if total < 60:
        raise ValueError("I need at least 60 words you wrote to learn from")
    long = round(total / max(1, len(said)))
    low = [line.lower().rstrip(",.!") for line in lines]
    hello = max(HELLOS, key=lambda one: sum(bool(re.match(rf"{one}\b", line)) and len(line.split()) < 6 for line in low))
    goodbye = max(GOODBYES, key=lambda one: low.count(one))
    parts = [f"{'short' if long < 11 else 'long' if long > 20 else 'medium'} sentences", "contractions" if len(re.findall(r"\w['\u2019](?:s|t|re|ll|ve|d|m)\b", text)) * 60 > total else "no contractions"]
    if any(re.match(rf"{hello}\b", line) and len(line.split()) < 6 for line in low):
        parts.append(f"opens \"{hello.capitalize()}\"")
    if goodbye in low:
        parts.append(f"ends \"{goodbye.capitalize()}\"")
    letters = [line for line in lines if line[0].isalpha()]
    if letters and sum(line[0].islower() for line in letters) > len(letters) * 0.6:
        parts.append("lowercase")
    parts.append("exclamation marks" if text.count("!") * 40 > total else "no exclamation marks")
    if re.search(r"[\U0001F300-\U0001FAFF]", text):
        parts.append("some emoji")
    return f"Write as they do: {', '.join(parts)}."


@tool("style", "style")
def style(k, what="copied"):
    if re.search(r"\b(?:copied|clipboard)\b", what, re.I):
        text = k.pc.clipboard()
    else:
        text = "\n".join(papers.text_of(path) for path in k.files(what, many=True)[:20])
    line, before = style_of(text), store.read_json(store.STYLE)
    store.write_json(store.STYLE, {"line": line})
    k.pc.note.sure(lambda: store.write_json(store.STYLE, before), loose=True)
    return f"Learned how you write. {line.replace('Write as they do', 'You use')} I kept only that line, not your text"


@tool("forgetstyle", "style", r"\b(?:forget|delete|remove|stop|reset)\b")
def forget_style(k):
    before = store.read_json(store.STYLE)
    store.STYLE.unlink(missing_ok=True)
    k.pc.note.sure(lambda: store.write_json(store.STYLE, before), loose=True)
    return "Forgot how you write"


def own_style(request):
    return store.read_json(store.STYLE).get("line", "") if WRITES.search(request) else ""


def plain_address(address):
    found = urlsplit(address if "://" in address else f"https://{address}")
    kept = [(name, value) for name, value in parse_qsl(found.query) if not TRACKING.match(name) and len(value) < 80 and not shield.SECRET_VALUE.search(value)]
    return urlunsplit((found.scheme, found.netloc.rpartition("@")[2], found.path, urlencode(kept), ""))


def page_now(k):
    found = k.pc.scan().values()
    address = next((one.value for one in found if one.kind == "document" and re.match(r"https?://", one.value)), "")
    if not address:
        raise ValueError("Open the page the fact comes from first")
    title = k.pc.place(k.pc.hwnd).title
    return re.sub(r"\s+[-\u2013\u2014]\s+[^-\u2013\u2014]*$", "", title) or title, plain_address(address)


@tool("source", "research")
def source(k, fact):
    fact = " ".join(shield.clean(fact).split())
    title, address = page_now(k)
    there = " ".join(k.pc.words_on_page())
    flat = re.sub(r"(?<=\d),(?=\d)", "", there)
    lost = [number for number in re.findall(r"\d+(?:\.\d+)?", re.sub(r"(?<=\d),(?=\d)", "", fact)) if not re.search(rf"(?<![\d.]){re.escape(number)}(?!\d|\.\d)", flat)]
    if there and lost:
        raise ValueError(f"This page doesn't say {', '.join(lost[:3])}. Write only what it says")
    if len(k.facts) >= FACTS:
        raise ValueError("That's as many facts as one report holds. Save it first")
    if (fact, title, address) not in k.facts:
        k.facts.append((fact, title, address))
    k.pc.note.kind = "safe"
    return f"Kept, {count(len(k.facts), 'fact')} so far"


@tool("report", "research")
def report(k, title, summary=""):
    if not k.facts:
        raise ValueError("Keep some facts with tool source first")
    title = safe.named(title or "Research")
    pages = list(dict.fromkeys((name, address) for _, name, address in k.facts))
    lines = [f"# {title}", *summary.replace("\\n", "\n").split("\n"), "## What I found"]
    lines += [f"- {fact} [{pages.index((name, address)) + 1}]" for fact, name, address in k.facts]
    lines += ["## Sources", *(f"{at}. {name}: {address} (read {datetime.now():%d %B %Y})" for at, (name, address) in enumerate(pages, 1))]
    target = safe.fresh(safe.known("documents") / f"{title}.docx")
    papers.write_word("\n".join(lines), target)
    held, k.facts = k.facts, []

    def back():
        k.facts = held
        target.unlink(missing_ok=True)
    k.keep([target], back)
    return f"Saved {target.name} in Documents with {count(len(pages), 'source')}"


def table_shown(k):
    cells = k.pc.grid()
    if cells:
        wide, tall = max(at for _, at, _ in cells) + 1, max(at for at, _, _ in cells) + 1
        rows = [[""] * wide for _ in range(tall)]
        for row, column, text in cells:
            rows[row][column] = rows[row][column] or text
        rows = [row for row in rows if any(row)]
        if len(rows) > 1 and wide > 1:
            return rows
    words = sorted((one for one in k.pc.scan().values() if one.name and one.kind in ("text", "link", "word", "item")), key=lambda one: (one.rect[1] + one.rect[3], one.rect[0]))
    lines = []
    for one in words:
        middle = (one.rect[1] + one.rect[3]) / 2
        if lines and abs(lines[-1][0] - middle) < (one.rect[3] - one.rect[1]) / 2:
            lines[-1][1].append((one.name, one.rect[0], one.rect[2]))
        else:
            lines.append((middle, [(one.name, one.rect[0], one.rect[2])]))
    rows = papers.in_columns([sorted(cells, key=lambda cell: cell[1]) for _, cells in lines if len(cells) > 1])
    if len(rows) < 2:
        raise ValueError("I can't see a table on this page")
    return rows


@tool("grab", "research", r"\btables?\b|\bspreadsheet\b|\bexcel\b|\bcsv\b")
def grab(k, name=""):
    rows = table_shown(k)
    title = safe.named(name or page_title(k) or "Table")
    target = safe.fresh(safe.known("documents") / f"{title}.xlsx")
    papers.write_table(rows, target)
    k.keep([target])
    return f"Saved {count(len(rows), 'row')} to {target.name} in Documents"


def page_title(k):
    return re.sub(r"\s+[-\u2013\u2014]\s+[^-\u2013\u2014]*$", "", k.pc.place(k.pc.hwnd).title)[:60]


def pick_row(rows, which, name):
    which = which.strip()
    number = re.fullmatch(r"(?:row |line |number )?(\d+)", which, re.I)
    if not which and len(rows) == 1:
        return rows[0]
    if which.lower() in ("first", "the first", "") or which.lower() in ("last", "the last"):
        if not which:
            raise ValueError(f"{name} has {len(rows)} rows. Say which one")
        return rows[-1 if "last" in which.lower() else 0]
    exact = [row for row in rows if any(shield.squash(routines.worded(cell)) == shield.squash(which) for cell in row if cell is not None)]
    if len(exact) == 1:
        return exact[0]
    if number and 1 <= int(number[1]) <= len(rows):
        return rows[int(number[1]) - 1]
    near = exact or [row for row in rows if shield.squash(which) in shield.squash(" ".join(routines.worded(cell) for cell in row if cell is not None))]
    if len(near) != 1:
        raise ValueError(f"{'No row' if not near else f'{len(near)} rows'} in {name} match{'es' if not near else ''} {which[:40]}")
    return near[0]


def read_back(pc):
    pc.elements = {pc.number(key): one for key, one in pc.scan().items()}
    return pc.elements


def landed(value, shown):
    value, shown = shield.squash(value), shield.squash(shown)
    return bool(shown) and (value in shown or shown in value)


@tool("form", "form")
def form(k, what, which=""):
    path = k.one(what, files.kind_said(what) or "spreadsheet")
    rows = [row for row in papers.table_of(path) if any(str(cell or "").strip() for cell in row)]
    if len(rows) < 2:
        raise ValueError(f"{path.name} needs a first line of names and at least one row")
    row = pick_row(rows[1:], which, path.name)
    given = {str(head).strip(): routines.worded(cell) for head, cell in zip(rows[0], row) if str(head or "").strip() and cell is not None and str(cell).strip()}
    boxes = {number: one for number, one in read_back(k.pc).items() if one.kind in ("edit", "combobox") and one.name and not shield.ADDRESS_BAR.search(one.name) and not shield.SEARCH_BOX.search(one.name)}
    if not boxes:
        raise ValueError("I can't see a form to fill in here")
    done, missed, private, used = [], [], [], set()
    for head, value in given.items():
        name = papers.closest(head, {one.name for number, one in boxes.items() if number not in used})
        if not name:
            missed.append(head)
            continue
        if routines.private(f"{head} {name}", value):
            private.append(head)
            continue
        number = next(number for number, one in boxes.items() if one.name == name and number not in used)
        used.add(number)
        k.pc.check()
        k.pc.perform({"do": "fill", "id": number, "text": value})
        done.append((head, number, value))
    if not done:
        raise ValueError(f"None of the columns ({', '.join(given)}) match the boxes ({', '.join(one.name[:30] for one in list(boxes.values())[:8])})")
    now = read_back(k.pc)
    if again := [(number, value) for _, number, value in done if number in now and now[number].kind == "edit" and not now[number].value]:
        for number, value in again:
            k.pc.check()
            k.pc.perform({"do": "fill", "id": number, "text": value})
        now = read_back(k.pc)
    wrong = [head for head, number, value in done if number not in now or not landed(value, now[number].value)]
    empty = [one.name[:30] for number, one in boxes.items() if number not in used and not one.value]
    k.read = True
    notes = [f"Filled {count(len(done) - len(wrong), 'box').replace('boxs', 'boxes')} from {path.name}. Nothing was submitted"]
    notes += [f"No box for {', '.join(missed[:5])}"] if missed else []
    notes += [f"Left {', '.join(private)} for you"] if private else []
    notes += [f"Check {', '.join(wrong)}"] if wrong else []
    notes += [f"Still empty: {', '.join(empty[:5])}"] if empty else []
    return ". ".join(notes)


def put_on_paper(images, printer, title):
    import win32con
    import win32ui
    from PIL import ImageWin
    page = win32ui.CreateDC()
    page.CreatePrinterDC(printer)
    try:
        wide, tall = page.GetDeviceCaps(win32con.HORZRES), page.GetDeviceCaps(win32con.VERTRES)
        page.StartDoc(title[:60])
        try:
            for image in images:
                turned = image.rotate(90, expand=True) if (image.width > image.height) != (wide > tall) else image
                share = min(wide / turned.width, tall / turned.height)
                size = int(turned.width * share), int(turned.height * share)
                left, top = (wide - size[0]) // 2, (tall - size[1]) // 2
                page.StartPage()
                ImageWin.Dib(turned.convert("RGB")).draw(page.GetHandleOutput(), (left, top, left + size[0], top + size[1]))
                page.EndPage()
            page.EndDoc()
        except BaseException:
            page.AbortDoc()
            raise
    finally:
        page.DeleteDC()


@tool("print", "print", r"\bprint")
def print_file(k, what, copies="1"):
    import os

    import win32print
    paths, number = k.files(what, many=True), max(1, min(COPIES, int(found[0]) if (found := re.search(r"\d+", copies)) else 1))
    odd = next((path for path in paths if files.kind_of(path) not in ("pdf", "picture", "word", "spreadsheet", "slides", "text")), None)
    odd = odd or next((path for path in paths if path.suffix.lower() in (".html", ".xml")), None)
    if odd:
        raise ValueError(f"I can't print {odd.name}")
    try:
        printer = win32print.GetDefaultPrinter()
    except Exception as error:
        raise ValueError("This PC has no printer set up") from error
    k.ask(f"Print {names(paths)}", f"{count(number, 'copy').replace('copys', 'copies')} on {printer}")
    k.final()
    for path in paths:
        k.tick()
        k.doing(f"Printing {path.name}")
        if files.kind_of(path) == "pdf":
            put_on_paper((page for _ in range(number) for page in papers.pages(path, 200 / 72, 200)), printer, path.name)
        elif files.kind_of(path) == "picture":
            from PIL import Image, ImageOps
            with Image.open(path) as image:
                put_on_paper([ImageOps.exif_transpose(image).convert("RGB")] * number, printer, path.name)
        else:
            for _ in range(number):
                os.startfile(path, "print")
    return f"Sent {names(paths)} to {printer}"


def scanner():
    from win32com.client import Dispatch
    found = [info for info in Dispatch("WIA.DeviceManager").DeviceInfos if info.Type == 1]
    if not found:
        raise ValueError("I can't find a scanner. Check that it's on and connected")
    return found[0].Connect()


@tool("scan", "print", r"\bscan")
def scan_page(k, name=""):
    import tempfile
    from pathlib import Path

    from PIL import Image
    machine = scanner()
    target = safe.fresh(safe.known("documents") / f"{safe.named(name or f'Scan {datetime.now():%Y-%m-%d %H.%M}')}.pdf")
    k.doing("Scanning")
    page = machine.Items(1)
    for wanted in ("6147", "6148"):
        for part in page.Properties:
            if str(part.PropertyID) == wanted:
                part.Value = 300
    with tempfile.TemporaryDirectory() as folder:
        held = Path(folder) / "page.bmp"
        page.Transfer("{B96B3CAB-0728-11D3-9D7B-0000F81EF32E}").SaveFile(str(held))
        with Image.open(held) as image:
            image.convert("RGB").save(target, resolution=300)
    k.keep([target])
    return f"Scanned to {target.name} in Documents"


@tool("readcode", "print")
def read_code(k, what="screen"):
    import zxingcpp
    from PIL import Image
    k.pc.note.kind = "safe"
    if re.search(r"\b(?:screen|page|window|here|this)\b", what, re.I) and not k.selected():
        images = [k.pc.portrait(k.pc.here())]
    else:
        path = k.one(what)
        images = papers.pages(path) if files.kind_of(path) == "pdf" else [Image.open(path)]
    found = [code.text for image in images if image for code in zxingcpp.read_barcodes(image.convert("RGB")) if code.text]
    if not found:
        return "I can't find a barcode or QR code there"
    return k.reveal(count(len(found), "code"), "\n".join(dict.fromkeys(found)), 2000)


@tool("makecode", "print")
def make_code(k, text):
    import numpy as np
    import zxingcpp
    from PIL import Image
    if len(text) > 1500:
        raise ValueError("That's too much for a QR code")
    made = zxingcpp.create_barcode(text, zxingcpp.BarcodeFormat.QRCode)
    image = Image.fromarray(np.array(zxingcpp.write_barcode_to_image(made, scale=12)))
    target = safe.fresh(safe.known("pictures") / f"{safe.named('QR ' + re.sub(r'https?://', '', text), 40)}.png")
    image.save(target)
    k.keep([target])
    return f"Saved {target.name} in Pictures"


says(rf"(?:add|put) (?P<t>[^|]+?) (?:to|on|onto) (?:my |the )?{TODO}", lambda m: "calltodo" if re.search(r"\b(?:call|meeting)\b", m["t"], re.I) and TITLES.search(m["t"]) else f"todo | {m['t']}")
says(rf"(?:turn|make) (?:the |my )?(?:{TODO}|action items|tasks|notes) (?:from|of) (?:my |the )?(?:last |latest )?(?:call|meeting)(?: notes)? into (?:my |a )?{TODO}", lambda m: "calltodo")
says(rf"(?:what'?s|what is|show me|read(?: me)?|open)(?: left)?(?: on| in)? (?:my |the )?{TODO}", lambda m: "todos")
says(rf"what do i (?:have|need) (?:left )?to do(?: today)?", lambda m: "todos")
says(rf"(?:cross|tick|check) (?:off )?(?P<t>[^|]+?)(?: off)?(?: (?:my|the) {TODO})?", lambda m: f"tododone | {m['t']}" if todo_named(m["t"]) else None)
says(rf"mark (?P<t>[^|]+?) (?:as )?(?:done|finished|complete)(?: on (?:my|the) {TODO})?", lambda m: f"tododone | {m['t']}" if todo_named(m["t"]) else None)
says(r"(?:learn|copy) (?:my writing style|how i write)(?: from (?P<f>[^|]+))?", lambda m: f"style | {m['f'] or 'copied'}")
says(r"(?:forget|reset) (?:my writing style|how i write)", lambda m: "forgetstyle")
says(r"(?:save|grab|copy|get|export) (?:this|that|the) table(?: (?:on|from) (?:this|the) (?:page|site|screen))?(?: (?:to|as|into) (?:a |an )?(?:spreadsheet|excel(?: file)?))?", lambda m: "grab")
says(r"fill (?:in |out )?(?:this|the) form (?:in |out )?(?:from|with|using) (?:row (?P<n>\d+) (?:of|in|from) )?(?P<f>FILE)", lambda m: f"form | {m['f']} | {m['n'] or ''}")
says(r"print (?P<f>FILE|(?:this|the selected) files?)(?: (?P<n>\d+) times)?", lambda m: f"print | {m['f']} | {m['n'] or 1}")
says(r"(?:scan|use the scanner)(?: (?:a|this|the))?(?: (?:page|document|paper))?(?: (?:on|from|with) the (?:scanner|printer))", lambda m: "scan")
says(r"(?:read|scan|what does|check) (?:the|this|that) (?:qr|bar ?)(?: ?code)?(?: (?:on (?:my |the )?screen|say|here))?", lambda m: "readcode | screen")
says(r"(?:make|create) (?:me )?a qr(?: code)? (?:for|of|to|with|that says) (?P<t>[^|]+)", lambda m: f"makecode | {m['t']}")


def todo_named(text):
    left = {item["text"] for item in todos() if not item.get("done")}
    wanted = set(files.words_of(text)) - files.SMALL
    return bool(left) and (any(wanted and wanted <= set(files.words_of(one)) for one in left) or bool(papers.closest(text, left)))
