import pytest

import brain
import commands
import pc
import switches
from pc import PC, Element, parse_step
from switches import Session


@pytest.mark.parametrize("said,step", [("Play the YouTube video.", "play video"), ("pause", "pause"), ("resume the music", "play music"), ("Make the video full screen", "full screen"), ("full screen it", "full screen"), ("exit full screen", "exit full screen"), ("unmute", "unmute"), ("show the desktop", "show desktop"), ("stop the video", "pause video")])
def test_everyday_words_ask_for_a_state_and_not_a_key(said, step):
    assert commands.match(said, {})[1] == [step] and parse_step(step)["do"] == "switch"


@pytest.mark.parametrize("said", ["play sequence memory", "play lofi beats on YouTube", "open full screen settings", "pause the download", "it's not full screen", "stop"])
def test_other_requests_are_not_taken_for_a_switch(said):
    found = commands.match(said, {})
    assert not found or found[0] != "steps"


def test_no_spoken_shortcut_presses_a_key_that_flips():
    flips = {"playpause", "volumemute", "f11", "win+d"}
    assert not flips & {combo.partition("*")[0] for combo in commands.KEYS.values()}


class Player:
    def __init__(self, monkeypatch, playing=False, full=False, button=True, session=True, lag=0, stubborn=0, title="Cats - YouTube"):
        self.playing, self.full, self.button, self.has, self.lag, self.stubborn = playing, full, button, session, lag, stubborn
        self.presses, self.keys, self.late = 0, [], []
        self.hands = hands = PC(lambda *_: None, lambda *_: True)
        hands.hwnd, hands.tempo = 5, 0.0
        self.items = {"play": Live(lambda: "Pause (k)" if self.playing else "Play (k)"), "full": Live(lambda: "Exit full screen (f)" if self.full else "Full screen (f)")}
        monkeypatch.setattr(pc.win32gui, "GetWindowText", lambda _: title)
        monkeypatch.setattr(pc, "exe_of", lambda _: "chrome.exe")
        monkeypatch.setattr(pc, "is_page", lambda _: False)
        monkeypatch.setattr(switches, "sessions", lambda: [Session(0, "chrome.exe", "Cats", self.playing, True)] if self.has else [])
        monkeypatch.setattr(switches, "steer", self.steer)
        monkeypatch.setattr(switches, "covers", lambda _: self.full)
        for name, does in {"scan": lambda _=0: self.found(), "guard": lambda: 5, "here": lambda: 5, "follow": lambda: None, "alive": lambda _: True, "front": lambda: 5, "hand_back": lambda _: None, "press": self.key, "use": self.use, "window_at": lambda _: (5, 5), "place": lambda *_: None, "text_box": lambda: None}.items():
            monkeypatch.setattr(hands, name, does)
        slow = hands.holds
        monkeypatch.setattr(hands, "holds", lambda read, on, longest: slow(read, on, 0.1))
        self.look()

    def found(self):
        return {1: Element("button", self.items["play"].CurrentName, "", "", (10, 10, 40, 40), self.items["play"]), 2: Element("button", self.items["full"].CurrentName, "", "", (50, 10, 80, 40), self.items["full"])} if self.button else {}

    def look(self):
        self.hands.elements, self.hands.pressed = self.found(), set()

    def steer(self, chosen, on):
        self.playing = on
        return True

    def flip(self, what):
        self.presses += 1
        if self.stubborn:
            self.stubborn -= 1
        elif what == "play":
            self.playing = not self.playing
        else:
            self.full = not self.full

    def use(self, item, kind, count):
        self.flip(next(name for name, one in self.items.items() if one is item))
        return True

    def key(self, codes):
        self.keys.append(codes)
        if codes in ([122], [70]) or codes == [27] and self.full:
            self.flip("full")
        elif codes in ([75], [32], [179]):
            self.flip("play")

    def do(self, *steps):
        for step in steps:
            self.hands.carry_out(parse_step(step))


class Live:
    def __init__(self, name):
        self.name = name

    @property
    def CurrentName(self):
        return self.name()

    def GetCurrentPropertyValue(self, _):
        return None


@pytest.mark.parametrize("steps", [["click 2", "key f"], ["click 2", "key f11"], ["full screen", "key f"], ["click 2", "click 2"], ["full screen", "full screen"], ["key f11", "full screen"], ["click 2", "full screen", "key f"]])
def test_full_screen_stays_on_however_often_it_is_asked_for(monkeypatch, steps):
    player = Player(monkeypatch)
    monkeypatch.setattr(player.hands, "pause", lambda _: None)
    player.do(*steps)
    assert player.full and player.presses == 1


@pytest.mark.parametrize("playing", [True, False])
@pytest.mark.parametrize("session,button", [(True, True), (True, False), (False, True)])
@pytest.mark.parametrize("step,wanted", [("play", True), ("pause", False)])
def test_play_and_pause_end_as_asked_from_either_state(monkeypatch, playing, session, button, step, wanted):
    player = Player(monkeypatch, playing, session=session, button=button)
    player.do(step, step)
    assert player.playing == wanted and player.presses <= 1


def test_a_video_that_started_by_itself_is_not_paused_by_a_late_click(monkeypatch):
    player = Player(monkeypatch)
    player.playing = True
    player.do("click 1")
    assert player.playing and player.presses == 0


def test_a_press_that_did_nothing_is_made_good(monkeypatch):
    player = Player(monkeypatch, stubborn=1)
    player.do("click 1")
    assert player.playing
    whole = Player(monkeypatch, stubborn=1)
    whole.do("full screen")
    assert whole.full and whole.presses == 2


def test_nothing_is_claimed_when_it_does_not_play(monkeypatch):
    player = Player(monkeypatch, stubborn=9)
    monkeypatch.setattr(switches, "steer", lambda *_: False)
    for step in ("click 1", "play"):
        with pytest.raises(RuntimeError):
            player.do(step)


def test_leaving_full_screen_works_after_entering_it(monkeypatch):
    player = Player(monkeypatch)
    player.do("full screen", "exit full screen")
    assert not player.full


def test_undo_puts_a_switch_back(monkeypatch):
    player = Player(monkeypatch)
    player.do("play")
    player.hands.note.back()
    assert not player.playing


@pytest.mark.parametrize("say,request_,claimed", [
    ("The video is playing.", "play the youtube video", ("playing", True)), ("Playing it now", "put on that song", ("playing", True)), ("Video is full screen now.", "continue full screen", ("full", True)),
    ("Left full screen", "get out of full screen", ("full", False)), ("Paused the video", "pause the video", ("playing", False)), ("Playing sequence memory", "play sequence memory", None),
    ("Opened the video", "open the video", None), ("It isn't playing", "play the video", None), ("Opened full screen settings", "open display settings", None)])
def test_only_claims_about_a_state_are_checked(say, request_, claimed):
    assert switches.claim(say, request_) == claimed


def test_a_claim_is_made_true_before_it_is_said(monkeypatch):
    player = Player(monkeypatch)
    assert player.hands.make_good("The video is playing", "play the video") == "" and player.playing
    monkeypatch.setattr(switches, "steer", lambda *_: False)
    broken = Player(monkeypatch, stubborn=9)
    monkeypatch.setattr(switches, "steer", lambda *_: False)
    assert "won't start" in broken.hands.make_good("The video is playing", "play the video")


@pytest.mark.parametrize("before,now,turned", [("Play (k)", "Pause (k)", True), ("Mute", "Unmute", True), ("Unmute", "Mute", True), ("Follow", "Following", True), ("Show more", "Hide more", True), ("Stop 3s", "Stop 2s", False), ("Save", "Save as", False), ("Next", "Finish", False)])
def test_a_button_that_flipped_since_it_was_read_is_noticed(before, now, turned):
    assert switches.turned_over(before, now) == turned


def test_the_session_of_the_window_in_front_is_chosen():
    found = [Session(0, "spotify.exe", "Song", False, True), Session(1, "chrome.exe", "Cats", False, False)]
    pick = lambda about="": switches.pick(found, True, "chrome.exe", "Cats - YouTube", about, {"chrome.exe"}).app
    assert pick() == "chrome.exe" and pick("music") == "spotify.exe"


def test_the_instructions_name_the_switches():
    assert "exit full screen" in brain.PROMPT and len(brain.PROMPT) <= 5520
