import re

import commands
import files
import kit
import papers
import safe
from kit import A_FILE, group, recycle, says, tool

THIS = r"(?:this|it|that|these|them|those|the selected (?:files?|ones?))"
PLACE = r"(?:my |the )?(?:downloads?|desktop|documents?|pictures?|videos?|music)(?: folder)?"
TYPE = r"(?:png|jpe?g|webp|gif|bmp|tiff?|pdf|csv|xlsx|excel|spreadsheet)"

group("files", rf"\b(?:files?|folders?|downloads|zip|unzip|duplicates?|recycle)\b|\b(?:find|search|rename|sort|organi[sz]e|convert|move|copy|delete|open|where)\b[^.]*\b(?:{kit.KINDS}|documents?|docs?|invoices?|receipts?)\b", "tool find | WORDS; tool text | FILE (reads it); tool search | WORDS INSIDE FILES; tool open | FILE; tool rename | FILES | NEW NAME (may use {n} {name} {date}); tool sort | FOLDER | type or date; tool convert | FILES | png; tool copy | FILES | FOLDER; tool move | FILES | FOLDER; tool zip | FILES | NAME; tool delete | FILES (asks first).")
group("papers", rf"\b(?:{files.CALLED['pdf']}|{files.CALLED['word']}|{files.CALLED['spreadsheet']}|{files.CALLED['slides']}|documents?|docs?|contracts?|leases?|invoices?|receipts?|statements?|scans?|scanned|handwrit\w+|csv|totals?|reports?|resume)\b", "tool text | FILE (reads it, scans too); tool merge | FILES | NAME; tool pages | FILE | 2-4; tool compare | FILE | FILE; tool fields | FILE; tool fillpdf | FILE | Name = Sam; Date = 4 May; tool table | FILES | NAME.xlsx; tool totals | FILE; tool edit | FILE | B4 = 5; add row = a, b (in Word: old words = new words); tool make | NAME.docx, .xlsx or .pptx | CONTENT (# heading, - bullet, blank line between slides, rows as a, b lines).")


def names(paths, most=3):
    listed = ", ".join(path.name for path in paths[:most])
    return f"{listed} and {len(paths) - most} more" if len(paths) > most else listed


def count(number, what):
    return f"{number} {what}{'' if number == 1 else 's'}"


@tool("find", "files")
def find(k, text):
    found = files.find(text, selected=k.selected)
    k.offered |= set(found)
    k.pc.note.kind, k.read = "safe", True
    return "Found " + "; ".join(files.spell(path) for path in found[:5]) if found else f"I can't find {text[:60]}"


@tool("search", "files")
def search(k, text):
    k.pc.note.kind = "safe"
    found, looked, total = files.search_inside(text, papers.quick_text, files.kind_said(text), tick=k.tick)
    k.offered |= {path for path, _ in found}
    short = "" if looked == total else f" I looked through the {looked} newest of {total}."
    return k.reveal(f"{count(len(found), 'file')} with {text[:40]}", "\n".join(f"{path.name} ({path.parent.name}): {words}" for path, words in found)) + short if found else f"No file mentions {text[:60]}.{short}"


@tool("open", "files")
def open_file(k, text):
    import os
    try:
        path = files.folder(text) if re.fullmatch(PLACE, text.strip(), re.I) or re.search(r"\bfolder$", text, re.I) else k.one(text)
    except ValueError as error:
        raise ValueError(str(error)) from error
    if path.suffix.lower() in safe.PROGRAMS or path.suffix.lower() in {".docm", ".xlsm", ".pptm", ".xlsb", ".xll", ".chm"}:
        raise PermissionError("I don't open programs or files with macros. Open it yourself if you trust it")
    os.startfile(path)
    k.pc.note.kind = "safe"
    k.offered.add(path)
    return f"Opened {path.name}"


def moved(k, pairs):
    done = files.move(pairs)
    k.keep([after for _, after in done], lambda: files.put_back(done))
    return done


@tool("rename", "files")
def rename(k, what, how):
    pairs = files.rename(k.files(what, many=True), how)
    if not pairs:
        return "They already have that name"
    done = moved(k, pairs)
    return f"Renamed {done[0][0].name} to {done[0][1].name}" if len(done) == 1 else f"Renamed {count(len(done), 'file')}, such as {done[0][1].name}"


@tool("sort", "files")
def sort(k, place, how="type"):
    home = files.folder(place)
    pairs = files.sort_folder(home, how.lower())
    if not pairs:
        return f"{home.name} is already tidy"
    done = moved(k, pairs)
    return f"Sorted {count(len(done), 'file')} in {home.name} into {count(len({after.parent for _, after in done}), 'folder')}. Say undo that to put them back"


@tool("move", "files")
def move(k, what, place):
    home = files.folder(place)
    done = moved(k, [(path, safe.fresh(home / path.name) if path.suffix.lower() not in safe.PROGRAMS else home / path.name) for path in k.files(what, many=True) if path.parent != home])
    return f"Moved {names([after for _, after in done])} to {home.name}" if done else f"Already in {home.name}"


@tool("copy", "files")
def copy(k, what, place):
    import shutil
    home, made = files.folder(place), []
    for path in k.files(what, many=True):
        k.tick()
        target = safe.fresh(home / path.name)
        shutil.copy2(path, target)
        made.append(target)
    k.keep(made)
    return f"Copied {names(made)} to {home.name}"


@tool("convert", "files")
def convert(k, what, kind):
    kind = kind.lower().strip(" .")
    if kind in ("excel", "spreadsheet", "xlsx", "csv"):
        return table(k, what, "csv" if kind == "csv" else "")
    ending, made = f".{kind.replace('jpeg', 'jpg')}", []
    if ending not in files.PICTURE_KINDS:
        raise ValueError(f"I can't make {kind} files")
    for path in k.files(what, many=True):
        k.tick()
        if files.kind_of(path) == "pdf" and ending != ".pdf":
            for place, page in enumerate(papers.pages(path), 1):
                target = safe.beside(path, f"page {place}", ending)
                page.save(target, files.PICTURE_KINDS[ending])
                made.append(target)
        elif files.kind_of(path) == "picture":
            if path.suffix.lower() != ending:
                made.append(files.picture(path, safe.beside(path, "", ending)))
        else:
            raise ValueError(f"I can't turn {path.name} into {kind}")
    if not made:
        return f"Already {kind}"
    k.keep(made)
    return f"Made {names(made)}"


@tool("zip", "files")
def pack(k, what, name=""):
    chosen = k.files(what, many=True)
    made = files.pack(chosen, safe.fresh(chosen[0].parent / f"{safe.named(name.removesuffix('.zip')) if name else chosen[0].stem}.zip"))
    k.keep([made])
    return f"Made {made.name} with {count(len(chosen), 'file')}"


@tool("unzip", "files")
def unpack(k, what):
    path = k.one(what, "zip")
    made = files.unpack(path, tick=k.tick)
    k.keep(made)
    return f"Unpacked {count(len(made), 'file')} into {path.stem}"


@tool("same", "files")
def same(k, place="downloads"):
    k.pc.note.kind = "safe"
    found = files.same_files(files.folder(place), k.tick)
    k.offered |= {path for paths in found for path in paths}
    spare = [path for paths in found for path in paths[1:]]
    k.made, k.made_at = (spare, __import__("time").monotonic()) if spare else (k.made, k.made_at)
    return f"{count(len(spare), 'extra copy').replace('copys', 'copies')}: {names(spare, 6)}. Say delete them to move them to the Recycle Bin" if spare else "There are no duplicates"


@tool("delete", "files", r"\b(?:delete|remove|erase|get rid|clear|bin|trash|throw)\b")
def delete(k, what):
    chosen = k.files(what, many=True)
    k.ask(f"Move {count(len(chosen), 'file')} to the Recycle Bin", names(chosen, 12))
    recycle(chosen)
    k.final()
    k.made = []
    return f"Moved {names(chosen)} to the Recycle Bin"


@tool("text", "papers")
def text(k, what):
    path = k.one(what)
    k.pc.note.kind = "safe"
    return k.reveal(path.name, papers.text_of(path))


@tool("merge", "papers")
def merge(k, what, name=""):
    chosen = k.files(what, many=True)
    if len(chosen) < 2:
        raise ValueError("Say which files to join")
    if odd := next((path for path in chosen if files.kind_of(path) not in ("pdf", "picture")), None):
        raise ValueError(f"I can join PDFs and pictures, not {odd.name}")
    target = safe.fresh(chosen[0].parent / f"{safe.named(name.removesuffix('.pdf')) if name else 'Joined'}.pdf")
    pages = papers.merge(chosen, target)
    k.keep([target])
    return f"Made {target.name} with {count(pages, 'page')}"


@tool("pages", "papers")
def pages(k, what, which):
    path = k.one(what, "pdf")
    target = safe.beside(path, f"pages {re.sub(r'[^0-9, -]', '', which.replace('to', '-')).strip()}")
    made = papers.take_pages(path, which, target)
    k.keep([target])
    return f"Made {target.name} with {count(made, 'page')}"


@tool("compare", "papers")
def compare(k, one, other=""):
    chosen = [k.one(one), k.one(other)] if other else k.files(one, many=True)
    if len(chosen) != 2 or chosen[0] == chosen[1]:
        raise ValueError("Say which two files to compare")
    k.pc.note.kind = "safe"
    found = papers.differences(*(papers.text_of(path) for path in chosen))
    if not found:
        return f"{names(chosen)} say the same thing"
    listed = "\n".join(f"- was: {before[:400] or '(nothing)'}\n  now: {after[:400] or '(removed)'}" for before, after in found[:30])
    return k.reveal(f"{chosen[1].name} against {chosen[0].name}", f"{count(len(found), 'difference')}\n{listed}")


@tool("fields", "papers")
def fields(k, what):
    path = k.one(what, "pdf")
    k.pc.note.kind = "safe"
    found = papers.fields(path)
    return k.reveal(f"The boxes in {path.name}", "\n".join(f"{name} = {value}" for name, value in found.items())) if found else f"{path.name} has no boxes to fill in"


@tool("fillpdf", "papers")
def fillpdf(k, what, values):
    path = k.one(what, "pdf")
    target = safe.beside(path, "filled")
    kept, missed, signing = papers.fill(path, papers.pairs_in(values), target)
    k.keep([target])
    left = f". No box matched {', '.join(missed)}" if missed else ""
    return f"Filled {count(len(kept), 'box').replace('boxs', 'boxes')} in {target.name}{left}{'. Signing is left for you' if signing else ''}"


@tool("table", "papers")
def table(k, what, name=""):
    chosen, rows = k.files(what, many=True), []
    for path in chosen:
        k.tick()
        rows += papers.table_of(path)
    if not rows:
        raise ValueError("I can't find a table there")
    ending = ".csv" if name.lower().endswith("csv") else ".xlsx"
    stem = re.sub(r"\.?(?:csv|xlsx)$", "", name, flags=re.I).strip()
    target = safe.fresh(chosen[0].parent / f"{safe.named(stem) if stem else chosen[0].stem}{ending}")
    papers.write_table(rows, target)
    k.keep([target])
    scanned = any(files.kind_of(path) in ("pdf", "picture") for path in chosen)
    return f"Made {target.name} with {count(len(rows), 'row')}{'. Check it, since it was read from a picture' if scanned else ''}"


@tool("totals", "papers")
def totals(k, what=""):
    path = k.one(what)
    k.pc.note.kind = "safe"
    problems, checked = papers.check_totals(papers.table_of(path))
    if problems:
        return k.reveal(f"{count(len(problems), 'problem')} in {path.name}", "\n".join(problems[:20]))
    return f"The {count(checked, 'total')} in {path.name} add{'s' if checked == 1 else ''} up" if checked else f"I couldn't find a total to check in {path.name}"


@tool("edit", "papers")
def edit(k, what, changes):
    path = k.one(what)
    target, pairs = safe.beside(path, "edited"), papers.pairs_in(changes)
    if files.kind_of(path) == "word":
        done = papers.word_change(path, pairs, target)
    elif files.kind_of(path) == "spreadsheet":
        done = len(papers.sheet_change(path, pairs, target))
    else:
        raise ValueError(f"I can edit Word and Excel files, not {path.name}")
    k.keep([target])
    return f"Made {count(done, 'change')} in {target.name}. {path.name} is as it was"


@tool("make", "papers")
def make(k, name, content):
    stem, dot, ending = name.rpartition(".")
    ending = f".{ending.lower()}" if dot else ".docx"
    target = safe.fresh(safe.known("documents") / f"{safe.named(stem or name)}{ending}")
    content = content.replace("\\n", "\n")
    if ending == ".docx":
        papers.write_word(content, target)
    elif ending == ".pptx":
        papers.write_slides(content, target)
    elif ending in (".xlsx", ".csv"):
        import csv
        papers.write_table(list(csv.reader(re.split(r"\n|\s*;\s*", content.strip()), skipinitialspace=True)), target, True)
    elif ending in (".txt", ".md"):
        target.write_text(content, encoding="utf-8")
    else:
        raise ValueError(f"I can't make {ending} files")
    k.keep([target])
    return f"Made {target.name} in Documents"


def sure_kind(text):
    return bool(files.kind_said(text) or re.search(r"\b(?:files?|documents?|docs?|contract|lease|invoice|resume)\b", text, re.I))


says(rf"(?:find|where is|where's|locate|look for)(?: my| the| that)? (?P<f>FILE)", lambda m: None if re.search(r"\b(?:duplicates?|online|google|youtube|web|screen|page|website|amazon|and|then)\b", m["f"], re.I) else f"find | {m['f']}")
says(r"(?:search|look)(?: (?:in|through|inside))?(?: all)?(?: of)? my (?:files|documents|pdfs) for (?P<f>.+)|which (?:file|document|pdf|contract|invoice)s? (?:mentions?|says?|contains?|talks? about) (?P<g>.+)", lambda m: f"search | {m['f'] or m['g']}")
says(rf"(?:open|show me)(?: up)? (?P<f>{PLACE})", lambda m: f"open | {m['f']}" if "folder" in m["f"].lower() or re.search(r"downloads|documents", m["f"], re.I) else None)
says(rf"open(?: up)? (?:my |the )?(?P<f>(?:latest|newest|last|most recent) (?:{kit.KINDS}|file|document|download)|[\w' -]{{2,60}} (?:pdf|spreadsheet|word document|powerpoint)|[\w' .-]+\.(?:pdf|docx|xlsx|pptx|csv|txt|png|jpg|mp4|mp3))", lambda m: f"open | {m['f']}")
says(rf"(?:sort|organi[sz]e|clean up|tidy(?: up)?) (?P<f>{PLACE})(?: (?:by|into) (?P<h>types?|kinds?|dates?|months?)(?: folders)?)?", lambda m: f"sort | {m['f']} | {m['h'] or 'type'}")
says(rf"rename (?P<f>FILE|{THIS}) (?:to|as) (?P<h>[^|]+)", lambda m: f"rename | {m['f']} | {m['h']}" if sure_kind(m["f"]) or kit.POINTS.search(m["f"]) and "file" in m[0].lower() else None)
says(rf"(?:convert|turn|change|save|export|make) (?P<f>FILE|{THIS}) (?:in)?(?:to|as)(?: an?)? (?P<h>{TYPE})s?(?: files?)?", lambda m: f"convert | {m['f']} | {m['h']}")
says(rf"zip(?: up)? (?P<f>FILE|{THIS})(?: (?:as|called|named) (?P<h>[^|]+))?", lambda m: f"zip | {m['f']} | {m['h'] or ''}")
says(rf"(?:unzip|extract|unpack) (?P<f>FILE|{THIS})", lambda m: f"unzip | {m['f']}")
says(rf"(?:find|show me|are there|do i have|look for)(?: any| the| all)?(?: my)? duplicates?(?: files| photos| pictures)?(?: in (?P<f>{PLACE}))?", lambda m: f"same | {m['f'] or 'downloads'}")
says(rf"(?:merge|combine|join)(?: together)? (?P<f>FILE|{THIS})(?: together)?(?: into (?:one|a single|a)(?: (?:pdf|file|document))?)?(?: (?:called|named) (?P<h>[^|]+))?", lambda m: f"merge | {m['f']} | {m['h'] or ''}" if re.search(r"\b(?:pdf|scan|photo|picture|image|receipt|file)s?\b", m[0], re.I) else None)
says(rf"(?:take|extract|pull|save|get|split) (?:out )?pages? (?P<h>\d[\d, to-]*|\d+)(?: out)? (?:of|from) (?P<f>FILE|{THIS})", lambda m: f"pages | {m['f']} | {m['h']}")
says(rf"(?:compare|what(?:'s| is| has)? (?:changed|different) between) (?P<f>FILE) (?:and|with|to|against) (?P<h>FILE|{THIS})", lambda m: f"compare | {m['f']} | {m['h']}")
says(rf"(?:check|verify|double check)(?: that)?(?: the| all the)? (?:totals?|math|numbers|sums?)(?: (?:in|on|of|for) (?P<f>FILE|{THIS}))?", lambda m: f"totals | {m['f'] or 'this'}")
says(rf"(?:put|pull|get|turn|read)(?: the)?(?: table| numbers| info| data)?(?: (?:in|from|on))? (?P<f>FILE|{THIS}) in(?:to|side)? (?:a |an )?(?:new )?(?:spreadsheet|excel(?: file| sheet)?)", lambda m: f"table | {m['f']}")
says(rf"delete (?P<f>{THIS}|(?:the |those )?(?:duplicates|extra copies))", lambda m: "delete | those" if re.search("duplicat|copies", m["f"], re.I) else None)
