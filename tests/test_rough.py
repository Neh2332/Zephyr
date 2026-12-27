import os
import subprocess

import numpy as np
import pytest
from PIL import Image
from test_files import Hands, hands, home

import desk
import files
import media
import papers
import routines
import workshop


def make_word(path, *lines, header=""):
    import docx
    document = docx.Document()
    for line in lines:
        part = document.add_paragraph()
        for text, bold in line:
            part.add_run(text).bold = bold
    if header:
        document.sections[0].header.paragraphs[0].text = header
    document.save(path)
    return path


def words(path):
    import docx
    return [part.text for part in docx.Document(path).paragraphs]


def test_files_that_would_share_a_name_all_survive(home, hands):
    for name in ("a", "b", "c"):
        (home / "Downloads" / f"{name}.txt").write_text(name)
        os.utime(home / "Downloads" / f"{name}.txt", (1_700_000_000, 1_700_000_000))
    done = files.move(files.rename(sorted((home / "Downloads").iterdir()), "{date}"))
    assert sorted(after.read_text() for _, after in done) == ["a", "b", "c"]
    files.put_back(done)
    assert sorted(path.name for path in (home / "Downloads").iterdir()) == ["a.txt", "b.txt", "c.txt"]


def test_moving_two_files_with_one_name_keeps_both(home):
    for place in ("Downloads", "Documents"):
        (home / place / "notes.txt").write_text(place)
    pairs = [(home / place / "notes.txt", home / "Desktop" / "notes.txt") for place in ("Downloads", "Documents")]
    assert sorted(after.read_text() for _, after in files.move(pairs)) == ["Documents", "Downloads"]


@pytest.mark.parametrize("coding", ["utf-8", "utf-8-sig", "cp1252", "utf-16"])
def test_accents_survive_however_a_file_was_saved(home, coding):
    path = home / "Documents" / "people.csv"
    path.write_bytes("Name,City\nZoé,Montréal\nLéa,Québec\n".encode(coding))
    assert papers.table_of(path)[1] == ["Zoé", "Montréal"]
    text = home / "Documents" / "note.txt"
    text.write_bytes("Café à Montréal".encode(coding))
    assert papers.text_of(text) == "Café à Montréal"


def test_cells_with_line_breaks_and_quotes_stay_whole(home):
    path = home / "Documents" / "a.csv"
    path.write_bytes(b'Name,Note\r\nSam,"line one\r\nline two"\r\nKim,"said ""hi"", left"\r\n')
    rows = papers.table_of(path)
    assert len(rows) == 3 and rows[1][1].split() == ["line", "one", "line", "two"] and "\n" in rows[1][1] and rows[2][1] == 'said "hi", left'


@pytest.mark.parametrize("value", ["12,50", "416 555 1234", "+1 416 555 1234", "- item", "1,2,3", "007", "-", "@home", "=cmd|' /C calc'!A0", "bad\x0bcell"])
def test_a_value_that_is_not_plainly_a_number_is_kept_as_written(home, value):
    import openpyxl
    target = home / "Documents" / "out.xlsx"
    papers.write_table([["Head"], [value]], target)
    cell = openpyxl.load_workbook(target).active["A2"]
    assert cell.value == value.replace("\x0b", "") and cell.data_type == "s"


def test_replacing_words_never_replaces_twice_and_keeps_the_look(home):
    import docx
    path = make_word(home / "Documents" / "a.docx", [("Acme owes Ac", False), ("me", True), (" money", False)], [("Acme", True), (" pays", False)], header="Acme")
    target = home / "Documents" / "b.docx"
    assert papers.word_change(path, {"Acme": "Acme Inc"}, target) == 4
    assert words(target) == ["Acme Inc owes Acme Inc money", "Acme Inc pays"]
    made = docx.Document(target)
    assert made.sections[0].header.paragraphs[0].text == "Acme Inc"
    assert made.paragraphs[1].runs[0].bold and not made.paragraphs[1].runs[1].bold


def test_a_merged_cell_is_changed_once(home):
    import docx
    document = docx.Document()
    table = document.add_table(1, 3)
    table.cell(0, 0).merge(table.cell(0, 2)).text = "Acme"
    path, target = home / "Documents" / "a.docx", home / "Documents" / "b.docx"
    document.save(path)
    assert papers.word_change(path, {"Acme": "Acme Inc"}, target) == 1
    assert docx.Document(target).tables[0].cell(0, 0).text == "Acme Inc"


def test_a_locked_file_does_not_stop_the_search_for_copies(home, monkeypatch):
    for name in ("a", "b", "c"):
        (home / "Downloads" / f"{name}.bin").write_bytes(b"same")
    real = type(home).open
    monkeypatch.setattr(type(home), "open", lambda self, *a, **k: (_ for _ in ()).throw(PermissionError("locked")) if self.name == "a.bin" else real(self, *a, **k))
    assert [[path.name for path in group] for group in files.same_files(home / "Downloads")] == [["b.bin", "c.bin"]]


def test_silly_page_numbers_are_refused_at_once():
    with pytest.raises(ValueError):
        papers.which_pages("1-99999999999", 5)


def test_charts_come_along_and_shapes_that_cannot_are_mentioned(home, hands):
    import zipfile

    import openpyxl
    from openpyxl.chart import BarChart, Reference
    book = openpyxl.Workbook()
    book.active.append([1, 2])
    chart = BarChart()
    chart.add_data(Reference(book.active, min_col=1, max_col=2, min_row=1))
    book.active.add_chart(chart, "D2")
    path = home / "Documents" / "sales.xlsx"
    book.save(path)
    assert "shapes" not in str(hands.claude("change B1 to 5 in the sales spreadsheet", "tool edit | sales.xlsx | B1 = 5"))
    assert len(openpyxl.load_workbook(home / "Documents" / "sales edited.xlsx").active._charts) == 1
    with zipfile.ZipFile(path, "a") as bundle:
        bundle.writestr("xl/drawings/drawing9.xml", "<xdr:wsDr><xdr:sp macro=''></xdr:sp></xdr:wsDr>")
    assert "shapes" in str(hands.claude("change B1 to 5 in the sales spreadsheet", "tool edit | sales.xlsx | B1 = 5"))


@pytest.mark.parametrize("mode", ["CMYK", "P", "LA", "I;16", "1", "RGBA"])
@pytest.mark.parametrize("ending", [".png", ".jpg", ".webp", ".gif", ".bmp", ".tif", ".pdf"])
def test_every_kind_of_picture_converts(home, mode, ending):
    source = home / "Pictures" / "a.tif"
    (Image.fromarray(np.full((20, 30), 30000, np.uint16)) if mode == "I;16" else Image.new("RGB", (30, 20), (120, 120, 120)).convert(mode)).save(source)
    target = files.picture(source, home / "Pictures" / f"b{ending}")
    if ending != ".pdf":
        with Image.open(target) as made:
            assert made.size == (30, 20) and (mode == "1" or 70 < made.convert("RGB").getpixel((5, 5))[0] < 190)


def shoot(path, size, *extra):
    subprocess.run([media.program(), "-v", "error", "-f", "lavfi", "-i", f"testsrc=s={size}:r=15:d=3", "-f", "lavfi", "-i", "sine=d=3", *extra, "-y", str(path)], check=True, stdin=subprocess.DEVNULL)
    return path


def test_odd_sized_recordings_can_be_cut_and_captioned(home):
    path = shoot(home / "Videos" / "odd.mkv", "321x241", "-c:v", "ffv1")
    assert media.choose(path, [(0, 1), (2, 3)], home / "Videos" / "cut.mp4").width == 320
    assert media.burn(path, [media.Word("Hello", 0, 1)], home / "Videos" / "said.mp4").height == 240


def test_a_recording_that_does_not_know_its_length_is_measured(home):
    path = home / "Videos" / "live.webm"
    made = subprocess.run([media.program(), "-v", "error", "-f", "lavfi", "-i", "testsrc=s=320x240:r=15:d=3", "-f", "lavfi", "-i", "sine=d=3", "-c:v", "libvpx", "-c:a", "libopus", "-f", "webm", "-live", "1", "pipe:1"], capture_output=True, stdin=subprocess.DEVNULL)
    path.write_bytes(made.stdout)
    assert 2.7 < media.facts(path).seconds < 3.4


@pytest.mark.parametrize("said, wanted", [("60", 60), ("1 hour", 60), ("1.5 hours", 90), ("2h", 120), ("1 hour 30 minutes", 90), ("45 min", 45), ("", 60), ("an hour", 60), ("half an hour", 30)])
def test_how_long_a_meeting_is(said, wanted):
    assert desk.minutes_in(said) == wanted


def test_done_things_leave_the_list_before_open_ones(hands):
    desk.keep_todos(hands.pc.kit, [{"text": "Open one", "at": 0}] + [{"text": f"Done {n}", "at": 0, "done": True} for n in range(desk.MOST_TODOS)])
    assert desk.todos()[0]["text"] == "Open one" and len(desk.todos()) == desk.MOST_TODOS


def test_a_blank_inside_another_blanks_name_is_not_confused():
    assert routines.values_in("last name Smith and name Sam", ["Name", "Last name"]) == {"Last name": "Smith", "Name": "Sam"}


@pytest.mark.parametrize("command", [r"Remove-Item -Recurse C:\Users\sam\Documents", r"rm -r 'C:\Users\sam\Desktop\'", r"Remove-Item C:\Users\sam\OneDrive -Recurse", "git clean -fdx", "robocopy a b /MIR", "[IO.Directory]::Delete('C:/x', $true)", r"Get-ChildItem ~ -Recurse | Remove-Item", "Clear-RecycleBin -Force"])
def test_wide_deletes_are_refused_however_they_are_written(command):
    assert workshop.refused_command(command)


@pytest.mark.parametrize("command", [r"Remove-Item C:\Users\sam\Documents\old.txt", "git status", "git reset HEAD~1", "robocopy a b", "Get-ChildItem | Sort-Object Length"])
def test_narrow_commands_still_run(command):
    assert not workshop.refused_command(command)


JUNK = {"empty": b"", "noise": bytes(range(256)) * 12, "cut": b"%PDF-1.7\n1 0 obj\n<<", "zip": b"PK\x03\x04" + b"\0" * 60}
NEEDS = {"convert": "webp", "pages": "1", "fillpdf": "a = b", "edit": "A1 = 2", "cut": "silences", "keep": "0:00-0:01", "resize": "50%", "crop": "square"}


@pytest.mark.parametrize("name", ["text", "convert", "crop", "resize", "cutout", "pages", "fields", "fillpdf", "edit", "table", "totals", "unzip", "cut", "keep", "sound", "vertical", "captions", "footage"])
def test_damaged_files_get_a_plain_answer_and_leave_nothing_behind(home, hands, name):
    for ending in ("mp4", "png", "pdf", "docx", "xlsx", "zip", "txt"):
        for tag, held in JUNK.items():
            path = home / "Downloads" / f"{tag}.{ending}"
            path.write_bytes(held)
            before = set(home.rglob("*"))
            said = str(hands.claude(f"{name} {path.name} pdf video picture spreadsheet document crop image zip", f"tool {name} | {path.name}" + (f" | {NEEDS[name]}" if name in NEEDS else "")))
            assert not any(odd in said for odd in ("Users", "\\\\", "Error", "0x", "Traceback")), said
            if "Failed" in said:
                assert set(home.rglob("*")) == before
            for extra in set(home.rglob("*")) - before:
                extra.unlink()


def test_one_bad_picture_does_not_stop_the_rest_and_all_of_it_can_be_undone(home, hands):
    for name in ("a", "c"):
        Image.new("RGB", (40, 40)).save(home / "Pictures" / f"{name}.png")
    (home / "Pictures" / "b.png").write_bytes(b"not a picture")
    said = hands.say("convert all pictures in my pictures folder to jpg")
    assert "skip b.png" in said and len(list((home / "Pictures").glob("*.jpg"))) == 2
    hands.pc.note.back()
    assert not list((home / "Pictures").glob("*.jpg"))


def test_a_file_open_elsewhere_is_said_plainly(home, hands, monkeypatch):
    path = home / "Documents" / "a.txt"
    path.write_text("hi")
    monkeypatch.setattr(files, "plain_text", lambda _: open(home))
    assert "open in another program" in str(hands.claude("read a.txt", "tool text | a.txt"))


@pytest.mark.parametrize("said, group", [("read a.txt", "papers"), ("what does budget.xlsx say", "papers"), ("shorten holiday.mp4", "media"), ("make logo.png smaller", "pictures")])
def test_naming_a_file_is_asking_for_it(said, group):
    import kit
    assert group in [one.name for one in kit.wanted(said)]


def test_a_new_install_can_tell_which_speech_models_to_fetch(monkeypatch, tmp_path):
    import voice
    monkeypatch.setattr(voice, "MODELS", tmp_path)
    first = (voice.SPEECH, voice.DETECTOR, voice.TURN)
    assert voice.missing_models(first) == list(first) and voice.missing_models((voice.SHARP,)) == [voice.SHARP]
    (tmp_path / voice.TURN).write_bytes(b"half")
    assert voice.missing_models((voice.TURN,)) == [voice.TURN]


@pytest.mark.parametrize("answers,looks", [([False, False, True], 3), ([True], 1)])
def test_typing_waits_until_the_box_has_the_focus(monkeypatch, answers, looks):
    import pc
    made, left = pc.PC(lambda *_: None, lambda *_: True), list(answers)
    monkeypatch.setattr(made, "front", lambda: made.hwnd)
    box = type("Box", (), {"CurrentHasKeyboardFocus": property(lambda _: left.pop(0))})()
    made.await_focus(box)
    assert len(answers) - len(left) == looks
