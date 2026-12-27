import difflib
import re
from datetime import date, datetime
from pathlib import Path

import files
import safe

MONEY = re.compile(r"^\(?-?[$€£¥]?\s*-?\(?(?:\d{1,3}(?:,\d{2,3})*,\d{3}|\d{1,3}(?: \d{3})+|\d+)(?:\.\d+)?\)?\s*%?-?$")
TOTALS = re.compile(r"\b(?:sub ?-?total|grand total|total|sum|amount due|balance due|balance)\b", re.I)
RISKY = re.compile(r"[=\t\r]|[-+@].*[(|!]", re.S)
UNKEPT = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f]")
FORMULA = re.compile(r"=(?:SUM|AVERAGE|MIN|MAX|COUNT|COUNTA|ROUND|IF|SUMIF|COUNTIF|AVERAGEIF|VLOOKUP|XLOOKUP|INDEX|MATCH|IFERROR|TODAY|YEAR|MONTH|DAY|ABS|LEN|LEFT|RIGHT|MID|TRIM|UPPER|LOWER|CONCAT|TEXT|AND|OR|NOT|SUMPRODUCT|MEDIAN|STDEV|RANK|LARGE|SMALL|[A-Z]{1,3}\d+|[-+*/(),.:;<>=&%$ \d]|\"[^\"]*\")+", re.I)


def amount(cell):
    if isinstance(cell, bool) or cell is None:
        return None
    if isinstance(cell, (int, float)):
        return float(cell)
    text = str(cell).strip()
    if not MONEY.match(text):
        return None
    value = float(re.sub(r"[^\d.]", "", text) or 0)
    return -value if re.search(r"^\(.*\)$|-", text) else value


def pdf(path):
    from pypdf import PdfReader
    reader = PdfReader(str(path))
    if reader.is_encrypted and not reader.decrypt(""):
        raise ValueError(f"{path.name} is locked with a password")
    return reader


def pages(path, scale=2.0, most=40):
    import pypdfium2
    document = pypdfium2.PdfDocument(str(path))
    try:
        for number in range(min(len(document), most)):
            yield document[number].render(scale=scale).to_pil().convert("RGB")
    finally:
        document.close()


def read_lines(image):
    import eyes
    size = max(image.size)
    if size > 2500:
        image = image.resize((image.width * 2500 // size, image.height * 2500 // size))
    try:
        return eyes.reader.submit(eyes.recognize, image).result(20)
    except Exception as error:
        raise ValueError("The words in that picture couldn't be read") from error


def rows_of(image):
    words = [(text, box) for line in read_lines(image) for text, box in line]
    if not words:
        return []
    tall = sorted(box[3] - box[1] for _, box in words)[len(words) // 2]
    lines = []
    for text, box in sorted(words, key=lambda word: (word[1][1] + word[1][3]) / 2):
        middle = (box[1] + box[3]) / 2
        if lines and abs(middle - lines[-1][0]) < tall * 0.6:
            lines[-1][1].append((text, box))
        else:
            lines.append([middle, [(text, box)]])
    found = []
    for _, line in lines:
        cells = []
        for text, box in sorted(line, key=lambda word: word[1][0]):
            if cells and box[0] - cells[-1][2] < tall * 1.1:
                cells[-1] = [f"{cells[-1][0]} {text}", cells[-1][1], box[2]]
            else:
                cells.append([text, box[0], box[2]])
        found.append(cells)
    return found


def in_columns(lines):
    edges = []
    for left, right in sorted((cell[1], cell[2]) for line in lines if len(line) > 1 for cell in line):
        if edges and left < edges[-1][1]:
            edges[-1][1] = max(edges[-1][1], right)
        else:
            edges.append([left, right])
    if len(edges) < 2:
        return [[cell[0] for cell in line] for line in lines]
    table = []
    for line in lines:
        row = [""] * len(edges)
        for text, left, right in line:
            place = min(range(len(edges)), key=lambda at: abs((edges[at][0] + edges[at][1]) / 2 - (left + right) / 2) if not edges[at][0] <= (left + right) / 2 <= edges[at][1] else -1)
            row[place] = f"{row[place]} {text}".strip()
        table.append(row)
    return table


def scanned(path):
    from PIL import Image
    if files.kind_of(path) == "pdf":
        return [rows_of(image) for image in pages(path)]
    with Image.open(path) as image:
        return [rows_of(image.convert("RGB"))]


def text_of(path, longest=400_000):
    kind = files.kind_of(path)
    if path.stat().st_size > safe.BIGGEST:
        raise ValueError(f"{path.name} is too large to read")
    if kind == "pdf":
        found = "\n".join(page.extract_text() or "" for page in pdf(path).pages)
        if len(found.strip()) < 20:
            found = "\n".join("  ".join(cell[0] for cell in line) for page in scanned(path) for line in page)
    elif kind == "picture":
        found = "\n".join("  ".join(cell[0] for cell in line) for page in scanned(path) for line in page)
    elif kind == "word":
        import docx
        document = docx.Document(str(path))
        found = "\n".join([part.text for part in document.paragraphs] + ["\t".join(cell.text for cell in row.cells) for table in document.tables for row in table.rows])
    elif kind == "slides":
        import pptx
        found = "\n".join(shape.text_frame.text for slide in pptx.Presentation(str(path)).slides for shape in slide.shapes if shape.has_text_frame)
    elif kind == "spreadsheet":
        found = "\n".join("\t".join("" if cell is None else str(cell) for cell in row) for row in table_of(path))
    elif kind == "text":
        found = files.plain_text(path).replace("\r\n", "\n")
    else:
        raise ValueError(f"I can't read {path.suffix or 'that kind of'} files")
    return found[:longest]


def quick_text(path):
    if files.kind_of(path) == "pdf":
        return "\n".join(page.extract_text() or "" for page in pdf(path).pages[:30])
    return text_of(path)


def merge(paths, target):
    from pypdf import PdfWriter
    writer = PdfWriter()
    for path in paths:
        if files.kind_of(path) == "picture":
            page = safe.beside(path, "page", ".pdf")
            try:
                writer.append(str(files.picture(path, page)))
            finally:
                page.unlink(missing_ok=True)
        else:
            writer.append(pdf(path))
    count = len(writer.pages)
    with target.open("wb") as out:
        writer.write(out)
    if len(pdf(target).pages) != count:
        raise RuntimeError("The joined PDF is missing pages")
    return count


def which_pages(text, count):
    chosen = []
    for first, last in re.findall(r"(\d+)(?:\s*(?:-|to)\s*(\d+))?", text):
        start, end = int(first), int(last or first)
        if not (1 <= start <= count and 1 <= end <= count):
            raise ValueError(f"It has {count} pages")
        chosen += range(start, end + 1) if start <= end else range(start, end - 1, -1)
    if not chosen:
        raise ValueError(f"It has {count} pages")
    return chosen


def take_pages(path, text, target):
    from pypdf import PdfWriter
    reader, writer = pdf(path), PdfWriter()
    chosen = which_pages(text, len(reader.pages))
    for number in chosen:
        writer.add_page(reader.pages[number - 1])
    with target.open("wb") as out:
        writer.write(out)
    return len(chosen)


def fields(path):
    return {name: field.get("/V") or "" for name, field in (pdf(path).get_fields() or {}).items() if field.get("/FT") in ("/Tx", "/Btn", "/Ch")}


def fill(path, values, target):
    from pypdf import PdfWriter
    known = fields(path)
    if not known:
        raise ValueError("That PDF has no boxes to fill in")
    chosen, missed = {}, []
    for name, value in values.items():
        match = closest(name, known)
        if match:
            chosen[match] = value
        else:
            missed.append(name)
    signing = [name for name in chosen if re.search(r"\bsign(?:ature|ed)?\b|initials", name, re.I)]
    for name in signing:
        del chosen[name]
    writer = PdfWriter(clone_from=pdf(path))
    for page in writer.pages:
        writer.update_page_form_field_values(page, chosen, auto_regenerate=False)
    with target.open("wb") as out:
        writer.write(out)
    after = fields(target)
    kept = [name for name, value in chosen.items() if str(after.get(name, "")).lstrip("/") == str(value).lstrip("/")]
    return kept, missed + [name for name in chosen if name not in kept], signing


def closest(name, known):
    wanted = files.words_of(name)
    scores = {other: difflib.SequenceMatcher(None, " ".join(wanted), " ".join(files.words_of(other))).ratio() + (0.5 if set(wanted) <= set(files.words_of(other)) and wanted else 0) for other in known}
    best = max(scores, key=scores.get, default=None)
    return best if best is not None and scores[best] >= 0.72 else None


def pairs_in(text):
    found = {}
    for part in re.split(r"\s*;\s*|\n", text):
        name, mark, value = part.partition("=")
        if mark and name.strip():
            found[name.strip()] = value.strip()
    if not found:
        raise ValueError("Write it like: Name = Sam; Date = 4 May")
    return found


def differences(one, other):
    split = lambda text: [part.strip() for part in re.split(r"\n+|(?<=[.!?;])\s+", text) if part.strip()]
    before, after, found = split(one), split(other), []
    for kind, a, b, c, d in difflib.SequenceMatcher(None, before, after, autojunk=False).get_opcodes():
        if kind != "equal":
            found.append((" ".join(before[a:b]), " ".join(after[c:d])))
    return found


def table_of(path, sheet=None):
    if files.kind_of(path) in ("pdf", "picture"):
        return [row for page in scanned(path) for row in in_columns(page)]
    if path.suffix.lower() == ".csv":
        return files.read_rows(path)
    if files.kind_of(path) == "word":
        import docx
        return [[cell.text for cell in row.cells] for table in docx.Document(str(path)).tables for row in table.rows]
    if files.kind_of(path) != "spreadsheet":
        raise ValueError(f"I can't read a table from {path.name}")
    import openpyxl
    book = openpyxl.load_workbook(str(path), data_only=True, read_only=True)
    try:
        page = book[sheet] if sheet else book.worksheets[0]
        return [list(row) for row in page.iter_rows(values_only=True) if any(cell not in (None, "") for cell in row)]
    finally:
        book.close()


def cell_for(value, formulas=False):
    if not isinstance(value, str):
        return value
    text = value.strip()
    number = amount(text)
    if number is not None and not text.endswith("%") and not re.match(r"0\d|.*\d \d", text) and len(re.sub(r"\D", "", text)) < 13:
        return int(number) if number.is_integer() and "." not in text else number
    if formulas and text.startswith("=") and FORMULA.fullmatch(text):
        return text
    return UNKEPT.sub("", value)


def for_csv(value):
    value = cell_for(value.isoformat() if isinstance(value, (date, datetime)) else value)
    return f"'{value}" if isinstance(value, str) and RISKY.match(value.lstrip(" ")) else value


def put(cell, value, formulas=False):
    value = cell_for(value, formulas)
    try:
        cell.value = value
    except AttributeError as error:
        raise ValueError(f"{cell.coordinate} is inside a merged cell. Use its first cell") from error
    if isinstance(value, str) and not (formulas and FORMULA.fullmatch(value)):
        cell.data_type = "s"
        cell.quotePrefix = bool(RISKY.match(value))


def write_table(rows, target, formulas=False):
    if target.suffix.lower() == ".csv":
        import csv
        with target.open("w", newline="", encoding="utf-8-sig") as out:
            csv.writer(out).writerows([[for_csv(cell) for cell in row] for row in rows])
        return len(rows)
    import openpyxl
    from openpyxl.styles import Font
    from openpyxl.utils import get_column_letter
    book = openpyxl.Workbook()
    page = book.active
    for down, row in enumerate(rows, 1):
        for across, cell in enumerate(row, 1):
            put(page.cell(down, across), cell, formulas)
    if rows and all(amount(cell) is None for cell in rows[0] if cell not in (None, "")):
        for cell in page[1]:
            cell.font = Font(bold=True)
        page.freeze_panes = "A2"
    for place in range(1, page.max_column + 1):
        page.column_dimensions[get_column_letter(place)].width = min(50, 2 + max((len(str(row[place - 1])) for row in rows if len(row) >= place and row[place - 1] is not None), default=8))
    book.save(target)
    return len(rows)


def sheet_change(path, changes, target):
    import openpyxl
    if path.suffix.lower() != ".xlsx":
        raise ValueError("I can change .xlsx files")
    book = openpyxl.load_workbook(str(path))
    page, done = book.active, []
    for place, value in changes.items():
        if place.lower() == "add row":
            down = page.max_row + any(cell.value is not None for cell in page[page.max_row])
            for across, cell in enumerate(value.split(","), 1):
                put(page.cell(down, across), cell.strip(), True)
        elif re.fullmatch(r"[a-z]{1,3}\d{1,7}", place, re.I):
            put(page[place.upper()], value, True)
        elif "!" in place and (named := place.split("!", 1))[0] in book.sheetnames:
            put(book[named[0]][named[1].upper()], value, True)
        else:
            raise ValueError(f"{place} isn't a cell, such as B4")
        done.append(place)
    book.save(target)
    return done


def left_behind(path):
    import zipfile
    with zipfile.ZipFile(path) as book:
        return any(re.match(r"xl/(?:ctrlProps|slicers|activeX)/", name) or re.match(r"xl/drawings/[^/]+\.xml$", name) and re.search(rb"<xdr:(?:sp|cxnSp|grpSp)[ >]", book.read(name)) for name in book.namelist())


def check_totals(rows):
    if not rows:
        raise ValueError("There are no numbers there")
    wide, problems, checked = max(map(len, rows)), [], 0
    grid = [[*row, *[None] * (wide - len(row))] for row in rows]
    for column in range(wide):
        running, since = 0.0, 0
        section, sections = 0.0, []
        for place, row in enumerate(grid):
            value, label = amount(row[column]), next((str(cell) for cell in row if isinstance(cell, str) and TOTALS.search(cell)), "")
            if value is None:
                continue
            if label:
                sub = bool(re.search(r"sub", label, re.I))
                expected = [round(section, 2)] if sub or not sections else [round(running, 2), round(sum(sections) + section, 2)]
                if since:
                    checked += 1
                    if all(abs(value - one) > 0.011 for one in expected):
                        problems.append(f"{label.strip()[:40]} (row {place + 1}) says {value:,.2f} but adds up to {expected[0]:,.2f}")
                if sub:
                    sections.append(value)
                    section = 0.0
                elif not sections:
                    section = 0.0
                    running, since = value, 0
            else:
                running, section, since = running + value, section + value, since + 1
    heads = [str(cell or "").lower() for cell in grid[0]]
    at = lambda *names: next((place for place, head in enumerate(heads) if any(name in head for name in names)), None)
    count, each, whole = at("qty", "quantity", "hours", "units"), at("price", "rate", "unit cost", "each"), at("amount", "line total", "total")
    if None not in (count, each, whole) and len({count, each, whole}) == 3:
        for place, row in enumerate(grid[1:], 2):
            a, b, c = amount(row[count]), amount(row[each]), amount(row[whole])
            if None not in (a, b, c):
                checked += 1
                if abs(a * b - c) > 0.011:
                    problems.append(f"Row {place}: {a:g} x {b:,.2f} is {a * b:,.2f}, not {c:,.2f}")
    seen = {}
    for place, row in enumerate(grid[1:], 2):
        key = tuple(str(cell).strip().lower() for cell in row if cell not in (None, ""))
        if len(key) > 2 and any(amount(cell) is not None for cell in row):
            if key in seen:
                problems.append(f"Row {place} is the same as row {seen[key]}")
            seen.setdefault(key, place)
    return problems, checked


def reword(part, changes, done):
    spans, text = [], ""
    for run in [run for one in part.iter_inner_content() for run in getattr(one, "runs", [one])]:
        spans.append((run, len(text), len(text) + len(run.text)))
        text += run.text
    olds = "|".join(re.escape(old) for old in sorted(changes, key=len, reverse=True))
    for found in reversed(list(re.finditer(olds, text)) if olds else []):
        new, done[found[0]] = changes[found[0]], done.get(found[0], 0) + 1
        for run, start, end in spans:
            if start < found.end() and end > found.start():
                run.text = run.text[:max(0, found.start() - start)] + new + run.text[found.end() - start:]
                new = ""


def word_change(path, changes, target):
    import docx
    from docx.oxml.ns import qn
    from docx.text.paragraph import Paragraph
    document, done = docx.Document(str(path)), {}
    edges = [edge for section in document.sections for edge in (section.header, section.footer, section.first_page_header, section.first_page_footer, section.even_page_header, section.even_page_footer) if not edge.is_linked_to_previous]
    swaps = {old: new for old, new in changes.items() if old.lower() != "add"}
    for home in (document, *edges):
        for item in list((home.element.body if home is document else home._element).iter(qn("w:p"))):
            reword(Paragraph(item, home), swaps, done)
    for old, new in changes.items():
        if old not in swaps:
            document.add_paragraph(new)
            done[old] = 1
    if missed := [old for old in changes if old not in done]:
        raise ValueError(f"\"{missed[0][:60]}\" isn't in {path.name}")
    document.save(target)
    return sum(done.values())


def write_word(text, target):
    import docx
    document = docx.Document()
    for line in text.replace("\\n", "\n").split("\n"):
        line = line.strip()
        if not line:
            continue
        head = re.match(r"(#{1,4})\s+(.*)", line)
        if head:
            document.add_heading(head[2], len(head[1]))
        elif re.match(r"[-*]\s+", line):
            document.add_paragraph(re.sub(r"^[-*]\s+", "", line), style="List Bullet")
        elif re.match(r"\d+[.)]\s+", line):
            document.add_paragraph(re.sub(r"^\d+[.)]\s+", "", line), style="List Number")
        else:
            document.add_paragraph(line)
    document.save(target)


def write_slides(text, target):
    import pptx
    show = pptx.Presentation()
    parts = [part.strip() for part in re.split(r"\n\s*\n|\s*\n?#\s+", text.replace("\\n", "\n")) if part.strip()]
    for place, part in enumerate(parts):
        title, *lines = [line.strip(" -*") for line in part.split("\n") if line.strip()]
        slide = show.slides.add_slide(show.slide_layouts[0 if not place and len(lines) < 2 else 1])
        slide.shapes.title.text = title
        slide.placeholders[1].text = "\n".join(lines)
    show.save(target)
    return len(parts)
