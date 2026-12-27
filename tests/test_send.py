from types import SimpleNamespace

import pytest

import commands
import pc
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
        self.item = SimpleNamespace(GetCurrentPropertyValue=lambda _: self.text)
        self.found = lambda: {1: Element("edit", box, self.text, " (focused)", (100, 900, 900, 940), self.item), 2: Element("edit", "Search", "old words", "", (100, 10, 400, 40), None), **({3: Element("button", button, "", "", (910, 900, 950, 940), "send")} if button else {})}
        monkeypatch.setattr(pc.win32gui, "GetWindowText", lambda _: title)
        monkeypatch.setattr(pc, "exe_of", lambda _: exe)
        for name, does in {"scan": lambda _=0: self.found(), "guard": lambda: 5, "follow": lambda: None, "alive": lambda _: True, "front": lambda: 5, "hand_back": lambda _: None, "press": self.press, "use": self.use}.items():
            monkeypatch.setattr(hands, name, does)
        slow = hands.went
        monkeypatch.setattr(hands, "went", lambda box, longest=0: slow(box, 0.06))

    def press(self, codes):
        self.keys += 1
        self.text = "" if self.enter else self.text + "\n"

    def use(self, item, kind, count):
        self.clicks += 1
        self.text = "" if self.works else self.text
        return True


def test_enter_sends_and_the_button_is_left_alone(monkeypatch):
    app = App(monkeypatch)
    app.hands.do_send({"do": "send"})
    assert (app.keys, app.clicks, app.text) == (1, 0, "") and app.asked == [("Send this in Dana - Slack", "See you Monday")]


@pytest.mark.parametrize("step", ["send", "key enter"])
def test_the_button_is_clicked_when_enter_did_not_send(monkeypatch, step):
    app = App(monkeypatch, enter=False)
    app.hands.carry_out(parse_step(step))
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
