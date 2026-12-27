import asyncio
import json
import types

import brain
import desk
import kit
import pc
import pytest
import safe
import store

MAIL, CARD, PHONE = "sam.lee@example.com", "4111 1111 1111 1111", "555-010-1234"


@pytest.fixture
def mind(tmp_path):
    hands = types.SimpleNamespace(
        journal=[], mem=None, kit=kit.Kit.__new__(kit.Kit),
        shield=types.SimpleNamespace(question=lambda text: "", heard=lambda text: None),
    )
    made = brain.Brain(hands, lambda *_: None, lambda question, options: made.asked.append((question, options)) or MAIL, tmp_path)
    made.asked = []
    made.set_careful(True)
    return made


def test_private_details_and_pictures_stay_out_of_what_claude_is_told(mind):
    told = mind.covered([{"type": "text", "text": f"To: {MAIL}, card {CARD}, call {PHONE}"}, {"type": "image", "data": "x", "mimeType": "image/jpeg"}, {"type": "image", "data": "y", "mimeType": "image/jpeg"}])
    sent = json.dumps(told)
    assert not any(secret in sent for secret in (MAIL, CARD, PHONE)) and [part["type"] for part in told] == ["text", "text"]
    assert mind.mask.show(told[0]["text"]) == f"To: {MAIL}, card {CARD}, call {PHONE}"


def test_every_tool_answer_is_covered(mind):
    seen = []

    async def carry(args):
        seen.append(args)
        return {"content": [{"type": "text", "text": f"typed {MAIL}"}]}

    mind.carry = carry
    assert MAIL not in str(asyncio.run(mind.do({"steps": ["type x"]}))) and seen


def test_a_question_shows_the_real_thing_and_the_answer_is_covered(mind):
    mark = mind.mask.hide(MAIL)
    told = asyncio.run(mind.ask_user({"question": f"Send to {mark}?", "options": [mark]}))
    assert mind.asked == [(f"Send to {MAIL}?", [MAIL])] and MAIL not in str(told) and mark in str(told)
    mind.ask = lambda *_: None
    assert "did not answer" in str(asyncio.run(mind.ask_user({"question": "Which?"})))


def test_nothing_is_changed_when_careful_mode_is_off(mind):
    mind.set_careful(False)
    content = [{"type": "text", "text": MAIL}, {"type": "image", "data": "x", "mimeType": "image/jpeg"}]
    assert mind.covered(content) is content


def test_every_way_of_reaching_claude_is_covered():
    source = (store.Path(brain.__file__)).read_text(encoding="utf-8")
    assert source.count(".query(") == 2 and "client.query(self.mask.hide(text))" in source and 'content[0]["text"] = self.mask.hide(content[0]["text"])' in source


def test_careful_mode_asks_even_when_the_request_was_plain():
    asked = []
    hands = types.SimpleNamespace(sure=True, agreed=set(), kit=types.SimpleNamespace(careful=True), check=lambda: None, commit=lambda what: None, confirm=lambda what, detail: asked.append(what) or True)
    pc.PC.approve(hands, "Send it?")
    hands.kit.careful = False
    pc.PC.approve(hands, "Send that?")
    assert asked == ["Send it?"]


def test_the_log_keeps_what_was_done_without_private_details(mind):
    mind.pc.journal = [types.SimpleNamespace(what=f"Typed {MAIL}"), types.SimpleNamespace(what="Pressed Send")]
    mind.write_down(f"email {MAIL}", "done")
    mind.keep_log = False
    mind.write_down("something else", "done")
    lines = safe.read_log()
    assert len(lines) == 1 and "Pressed Send" in lines[0]["did"] and MAIL not in json.dumps(lines) and safe.untouched(lines)


def test_a_changed_or_missing_line_shows():
    for number in range(3):
        safe.log(f"step {number}", "done", "a request")
    lines = safe.read_log()
    assert safe.untouched(lines) and not safe.untouched([lines[0], lines[2]]) and not safe.untouched([lines[0], {**lines[1], "did": "other"}, lines[2]])


def test_the_copy_of_the_log_can_be_read(monkeypatch, tmp_path):
    monkeypatch.setattr(safe, "known", lambda name: tmp_path)
    monkeypatch.setattr(safe, "roots", lambda: [tmp_path.resolve()])
    safe.log("Opened Paint", "done", "open paint")
    assert "Asked: open paint" in safe.copy_log().read_text(encoding="utf-8")


def test_ticking_a_todo_finishes_it():
    store.write_json(store.TODO, {"items": [{"text": "Call the bank", "at": 1}, {"text": "Buy paper", "at": 2}]})
    desk.finish_todo("Call the bank")
    assert [item["text"] for item in desk.todos() if not item.get("done")] == ["Buy paper"]


def test_every_mail_choice_is_one_the_drafts_know():
    assert store.CHOICES["mail"] == tuple(desk.MAILS)
