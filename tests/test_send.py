import time
from types import SimpleNamespace

import pytest

import commands
import mem
import pc
import store
from pc import PC, Element, parse_step


@pytest.mark.parametrize("said", ["Okay send.", "Send.", "Yeah, send it.", "Send the message.", "Okay, send that now."])
def test_send_means_yes(said):
    assert commands.verdict(said) == "yes"


def test_dont_send_means_no():
    assert commands.verdict("Don't send.") == commands.verdict("No, don't send that") == "no"


@pytest.mark.parametrize("said", ["Okay send", "send it", "Okay, now send it.", "hit send", "press send", "looks good, send it", "send the message"])
def test_send_needs_no_claude(said):
    assert commands.match(said, {})[:2] == ("steps", ["send"])


@pytest.mark.parametrize("said", ["send it to Dana", "send an email to Dana", "send him a message", "send the file", "did you send it", "I'll send it later"])
def test_other_sending_still_goes_to_claude(said):
    found = commands.match(said, {})
    assert not found or found[1] != ["send"]


class App:
    def __init__(self, monkeypatch, exe="slack.exe", title="Dana - Slack", enter=True, button="Send now", box="Message Dana", text="See you Monday", works=True):
        self.text, self.enter, self.works, self.clicks, self.keys, self.asked, self.trail = text, enter, works, 0, 0, [], []
        self.hands = hands = PC(lambda *what: self.trail.append(what), lambda what, detail="": self.asked.append((what, detail)) or True)
        hands.hwnd, hands.tempo = 5, 0.0
        self.item = SimpleNamespace(GetCurrentPropertyValue=lambda _: self.text, CurrentName=box, CurrentHasKeyboardFocus=True)
        self.found = lambda: {1: Element("edit", box, self.text, " (focused)", (100, 900, 900, 940), self.item), 2: Element("edit", "Search", "old words", "", (100, 10, 400, 40), None), **({3: Element("button", button, "", "", (910, 900, 950, 940), "send")} if button else {})}
        monkeypatch.setattr(pc.win32gui, "GetWindowText", lambda _: title)
        monkeypatch.setattr(pc, "exe_of", lambda _: exe)
        for name, does in {"scan": lambda _=0: self.found(), "guard": lambda: 5, "follow": lambda: None, "alive": lambda _: True, "front": lambda: 5, "hand_back": lambda _: None, "press": self.press, "use": self.use}.items():
            monkeypatch.setattr(hands, name, does)
        slow = hands.went
        monkeypatch.setattr(hands, "went", lambda box, longest=0: slow(box, 0.06))

    def press(self, codes, verify=None):
        assert verify is None or verify()
        self.keys += 1
        self.text = "" if self.enter else self.text + "\n"

    def use(self, item, kind, count):
        self.clicks += 1
        self.text = "" if self.works else self.text
        return True


def test_send_uses_the_visible_button_first(monkeypatch):
    app = App(monkeypatch)
    app.hands.do_send({"do": "send"})
    assert (app.keys, app.clicks, app.text) == (0, 1, "") and app.asked == [("Send this in Dana - Slack", "See you Monday")]


def test_the_button_is_clicked_when_enter_did_not_send(monkeypatch):
    app = App(monkeypatch, enter=False)
    app.hands.carry_out(parse_step("key enter"))
    assert (app.keys, app.clicks, app.text) == (1, 1, "") and len(app.asked) == 1
    assert [what[0] for what in app.trail if what[0] in ("cursor", "press")][-2:] == ["cursor", "press"]


def test_a_message_that_stays_is_never_called_sent(monkeypatch):
    for app in (App(monkeypatch, enter=False, works=False), App(monkeypatch, enter=False, button="")):
        with pytest.raises(RuntimeError, match="wasn't sent"):
            app.hands.do_send({"do": "send"})


def test_an_email_is_sent_with_its_button(monkeypatch):
    app = App(monkeypatch, "chrome.exe", "Compose - Gmail", enter=False, button="Send \u202a(Ctrl-Enter)\u202c", box="Message Body")
    app.hands.do_send({"do": "send"})
    assert (app.keys, app.clicks) == (0, 1)


def test_enter_in_an_email_never_sends_it(monkeypatch):
    app = App(monkeypatch, "chrome.exe", "Compose - Gmail", enter=False, button="Send", box="Message Body")
    app.hands.do_key({"do": "key", "text": "enter"})
    assert (app.keys, app.clicks) == (1, 0)


def test_nothing_is_sent_when_there_is_no_message(monkeypatch):
    app = App(monkeypatch, text="")
    with pytest.raises(ValueError):
        app.hands.do_send({"do": "send"})
    assert (app.keys, app.clicks, app.asked) == (0, 0, [])


def test_buttons_that_send_something_else_are_not_send():
    named = lambda name: pc.SENDS.fullmatch(" ".join(pc.re.findall(r"\w+", name.lower())))
    assert all(map(named, ("Send", "Send message", "Send now", "Send (Ctrl+Enter)", "Submit"))) and not any(map(named, ("Send money", "Send a photo", "Send voice message", "Send feedback", "Resend", "Send later")))


def direct(app, words):
    hands = app.hands
    hands.direct_sends = True
    hands.began_at = time.monotonic()
    hands.shield.begin(words)
    hands.prepare_send(words)
    return hands


@pytest.mark.parametrize("words", ["Send Dana a message saying See you Monday.", "Message Dana: See you Monday", "Text Dana See you Monday", "Send this message to Dana", "Send See you Monday to Dana"])
@pytest.mark.parametrize("step", ["send", "key enter"])
def test_one_direct_message(monkeypatch, words, step):
    app = App(monkeypatch)
    hands = direct(app, words)
    hands.carry_out(parse_step(step))
    assert app.keys == 1 and not app.asked and hands.note.sent
    app.text = "See you Monday"
    hands.carry_out(parse_step(step))
    assert len(app.asked) == 1


@pytest.mark.parametrize("words", ["Draft a message to Dana", "Don't send this message to Dana", "Send this message to Dan", "Send this message to him", "Message Dana: See you Friday", "Did you send this message to Dana?", "Share this reel with Dana", "Message Dana and Lee: See you Monday"])
def test_mismatch_requires_confirmation(monkeypatch, words):
    app = App(monkeypatch)
    hands = direct(app, words)
    hands.confirm = lambda *_: False
    with pytest.raises(PermissionError):
        hands.do_send({})
    assert not app.keys and not app.clicks


@pytest.mark.parametrize("reason", ["careful", "tricky", "expired", "disabled", "changed", "unfocused", "email", "terminal", "private", "site", "mismatch"])
def test_fallback_to_normal_approval(monkeypatch, reason):
    exe = {"email": "outlook.exe", "terminal": "pwsh.exe", "site": "chrome.exe"}.get(reason, "slack.exe")
    app = App(monkeypatch, exe=exe, text="code 123456" if reason == "private" else "hello", title="Lee - Slack" if reason == "mismatch" else "Dana - Slack")
    hands = direct(app, "Send this message to Dana")
    hands.kit.careful = reason == "careful"
    hands.direct_sends = reason != "disabled"
    hands.shield.tricky = reason == "tricky"
    if reason == "expired":
        hands.began_at -= 100
    if reason == "changed":
        app.text += " unexpectedly"
    if reason == "unfocused":
        hands.front = lambda: 6
    assert not hands.direct_send(5) and not app.keys


def test_direct_send_targets_a_verified_button_before_enter(monkeypatch):
    app = App(monkeypatch)
    hands = direct(app, "Message Dana: See you Monday")
    found = app.found()
    button = SimpleNamespace(CurrentName="Send now", CurrentIsEnabled=True, CurrentIsOffscreen=False,
                             CurrentBoundingRectangle=SimpleNamespace(left=910, top=900, right=950, bottom=940))
    found[3] = found[3]._replace(item=button)
    hands.scan = lambda _: found
    assert hands.direct_send(5)
    assert app.keys == 0 and app.clicks == 1 and not app.asked
    assert ("press", (930, 920)) in app.trail


def test_visible_send_button(monkeypatch):
    app = App(monkeypatch)
    hands = direct(app, "Message Dana: See you Monday")
    hands.target = lambda _: ((930, 920), "send", "button", "Send now")
    hands.window_at = lambda _: (5, 5)
    hands.do_click({})
    assert app.clicks == 1 and not app.asked


@pytest.mark.parametrize("field,works", [("Message @Mitchell", True), ("Message #Mitchell", False), ("Message @Mitch", False), ("Search", False)])
def test_spoken_discord_destination(monkeypatch, field, works):
    app = App(monkeypatch, exe="discord.exe", title="Discord", text="hello", box=field)
    hands = direct(app, "Go text Mitchell on Discord hello.")
    assert hands.direct_send(5) == works
    assert app.keys == int(works)


def test_named_app_cannot_be_replaced_by_a_matching_name_elsewhere(monkeypatch):
    app = App(monkeypatch, box="Message @Dana", text="hi")
    hands = direct(app, "Text Dana on Discord hi")
    assert not hands.direct_send(5) and not app.keys


def test_discord_server_is_not_a_person(monkeypatch):
    app = App(monkeypatch, exe="discord.exe")
    hands = direct(app, "Go text Mitchell on Discord hello")
    with pytest.raises(PermissionError, match="server channel"):
        hands.weigh_text("hello", 5, "Message #Mitchell")


def test_focus_change_after_approval_stops_enter(monkeypatch):
    app = App(monkeypatch)
    hands = direct(app, "Message Dana: See you Monday")
    hands.press = pc.PC.press.__get__(hands)
    def changed():
        from contextlib import nullcontext
        app.item.CurrentHasKeyboardFocus = False
        return nullcontext()
    hands.borrow = changed
    monkeypatch.setattr(pc, "send", lambda _: pytest.fail("unexpected Enter"))
    with pytest.raises(PermissionError, match="chat changed"):
        hands.direct_send(5)


def test_reel_link_in_a_chat_is_bound_to_the_original_reel(monkeypatch):
    app = App(monkeypatch, exe="chrome.exe", title="Dana - Instagram", text="https://www.instagram.com/reel/abc123/")
    screen = app.found()
    app.found = lambda: screen
    screen[4] = Element("document", "", app.text, "", (), None)
    hands = direct(app, "Send this reel to Dana")
    screen[4] = screen[4]._replace(value="https://www.instagram.com/direct/t/321/", item=SimpleNamespace(GetCurrentPropertyValue=lambda _: screen[4].value))
    assert hands.direct_send(5) and app.keys == 1 and not app.asked


def conversation(monkeypatch):
    app = App(monkeypatch, exe="chrome.exe", title="Discord", box="Message @Mitchell", text="hello")
    app.hands.mem = mem.Mem()
    app.url = "https://discord.com/channels/@me/1345789"
    found = app.found
    doc = SimpleNamespace(GetCurrentPropertyValue=lambda _: app.url)
    app.found = lambda: {**found(), 4: Element("document", "", app.url, "", (), doc)}
    hands = direct(app, "Go text Mitchell on Discord hello")
    assert hands.direct_send(5)
    return app


def test_contact_memory_survives_restart_without_storing_message(monkeypatch):
    app = conversation(monkeypatch)
    person = mem.Mem().contact("discord", "mitchell")
    assert person == {"name": "Mitchell", "app": "discord", "thread": "1345789"}
    assert "hello" not in store.MEM.read_text()
    app.hands.mem.remove_contact(person)
    assert not mem.Mem().contacts


@pytest.mark.parametrize("change", ["none", "wrong thread", "forgotten", "old", "off", "unrelated"])
def test_only_recent_same_thread_can_resolve_a_pronoun(monkeypatch, change):
    app = conversation(monkeypatch)
    hands = app.hands
    if change == "wrong thread":
        app.url += "0"
    if change == "forgotten":
        hands.mem.clear()
    if change == "old":
        hands.last_contact = (time.monotonic() - 121, *hands.last_contact[1:])
    if change == "off":
        hands.mem.on = False
    if change == "unrelated":
        hands.prepare_send("Open Calculator")
    hands.begin(again=True)
    app.text = "be there soon"
    direct(app, "Text him be there soon")
    assert hands.direct_send(5) == (change == "none")
    assert app.keys == 1 + int(change == "none")


def test_followup_reel_uses_new_item_and_last_verified_dm(monkeypatch):
    app = conversation(monkeypatch)
    dm = app.url
    app.url = app.text = "https://www.instagram.com/reel/NextReel/"
    app.hands.begin(again=True)
    hands = direct(app, "Send him that one too")
    assert "Mitchell" in hands.contact_hint
    app.url = dm
    assert hands.direct_send(5) and app.keys == 2
    hands.begin(again=True)
    app.url = "https://www.instagram.com/reel/NextReel/"
    direct(app, "Send him that one too")
    assert not hands.request


def test_a_name_alone_is_not_a_verified_destination(monkeypatch):
    app = App(monkeypatch)
    app.hands.mem = mem.Mem()
    hands = direct(app, "Message Dana: See you Monday")
    assert hands.direct_send(5)
    hands.begin(again=True)
    app.text = "hello"
    direct(app, "Message her hello")
    assert "Dana" in hands.contact_hint
    assert not hands.direct_send(5)


def test_chat_identity_is_rechecked_just_before_enter(monkeypatch):
    app = conversation(monkeypatch)
    hands = app.hands
    hands.begin(again=True)
    app.text = "hello again"
    direct(app, "Text him hello again")
    def press(keys, verify):
        app.url += "9"
        assert not verify()
        raise PermissionError("changed")
    hands.press = press
    with pytest.raises(PermissionError, match="changed"):
        hands.direct_send(5)
    assert app.keys == 1


@pytest.mark.parametrize("change", ["none", "different", "multiple", "wrong person", "other site", "extra text"])
def test_instagram_reel_picker(monkeypatch, change):
    app = App(monkeypatch, exe="chrome.exe", title="Instagram", text="")
    url = "https://www.instagram.com/reel/abc123/"
    screen = app.found()
    app.found = lambda: screen
    screen[4] = Element("document", "", url, "", (), None)
    hands = direct(app, "Oh yeah, send Dana this reel")
    screen[5] = Element("text", "Send to", "", "", (), None)
    screen[6] = Element("checkbox", "Lee" if change == "wrong person" else "@Dana", "", " (on)", (), None)
    if change == "multiple":
        screen[7] = screen[6]._replace(name="Lee")
    if change == "different":
        screen[4] = screen[4]._replace(value=url.replace("abc", "xyz"))
    if change == "other site":
        screen[4] = screen[4]._replace(value=url.replace("instagram.com", "instagram.com.example.org"))
    if change == "extra text":
        screen[1] = screen[1]._replace(value="unrequested caption")
    assert hands.direct_send(5, (930, 920)) == (change == "none")
    assert app.clicks == int(change == "none")
