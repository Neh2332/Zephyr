from concurrent.futures import ThreadPoolExecutor
from datetime import datetime

import alerts
import alongside
import calls
import memory
import threading
import time

import numpy as np
import pytest
import win32con
import win32gui

import commands
import history
import mastermind
import mem
import store
import updates
from brain import billing_problem, on_plan_only, plan_used, reach_claude, which_shot, wrong_payer
from pc import Element, PC, listing, normal_combo, parse_keys, parse_step, risk_of_click, risk_of_keys
from voice import Voice, tidy


@pytest.fixture(autouse=True)
def own_mem(monkeypatch, tmp_path):
    monkeypatch.setattr("store.MEM", tmp_path / "zephyr-mem.json")
    monkeypatch.setattr("store.HEARD", tmp_path / "heard.json")
    monkeypatch.setattr("store.TONE", tmp_path / "tone.json")


def test_api_keys_are_removed():
    env = {"ANTHROPIC_API_KEY": "x", "ANTHROPIC_BASE_URL": "x", "CLAUDE_CODE_USE_BEDROCK": "1", "PATH": "p"}
    on_plan_only(env)
    assert env == {"PATH": "p"}


def test_a_new_install_uses_the_claude_subscription(monkeypatch, tmp_path):
    monkeypatch.setattr(store, "SETTINGS", tmp_path / "none.json")
    assert store.load_settings()["claude"] == "plan"


def test_only_the_chosen_way_can_pay(monkeypatch):
    monkeypatch.setattr(store, "load_key", lambda: "")
    assert "ANTHROPIC_API_KEY" not in reach_claude("plan")
    with pytest.raises(RuntimeError, match="API key"):
        reach_claude("key")
    monkeypatch.setattr(store, "load_key", lambda: "k")
    assert reach_claude("key")["ANTHROPIC_API_KEY"] == "k" and reach_claude("key")["CLAUDE_CONFIG_DIR"] != reach_claude("plan")["CLAUDE_CONFIG_DIR"]
    assert "ANTHROPIC_API_KEY" not in reach_claude("plan")
    assert not wrong_payer("plan", "none") and not wrong_payer("plan", None) and not wrong_payer("key", "ANTHROPIC_API_KEY")
    assert wrong_payer("plan", "ANTHROPIC_API_KEY") and wrong_payer("key", "none") and wrong_payer("key", None)


def test_only_haiku_at_low_effort_ever_answers(monkeypatch, tmp_path):
    import re
    from pathlib import Path
    from brain import Brain, wrong_model
    monkeypatch.setattr(store, "load_key", lambda: "k")
    made = Brain(type("Pc", (), {})(), lambda *_: None, None, tmp_path)
    for options in (made.options(), made.talker("x"), made.talker("x", None)):
        assert (options.model, options.effort, options.fallback_model) == ("claude-haiku-5-5", "low", None)
    code = "".join(path.read_text(encoding="utf-8") for path in Path(store.__file__).parent.glob("*.py"))
    assert re.findall(r"claude-(?:haiku|sonnet|opus|fable)[\w-]*", code) == ["claude-haiku-5-5"] and code.count("ClaudeAgentOptions(") == code.count("**ONLY")
    assert not wrong_model("claude-haiku-5-5") and not wrong_model("claude-haiku-5-5-20261001") and not wrong_model("<synthetic>")
    assert wrong_model("claude-opus-5-6") and wrong_model("claude-haiku-4-5") and wrong_model(None)


def test_the_key_is_kept_by_windows(monkeypatch):
    monkeypatch.setattr(store, "KEY_NAME", "Zephyr test key")
    store.save_key("sk-ant-test")
    assert store.load_key() == "sk-ant-test"
    store.save_key("")
    store.save_key("")
    assert store.load_key() == ""


def test_stops_before_paid_usage():
    assert not billing_problem({"status": "allowed_warning", "utilization": 0.89, "overageStatus": "rejected", "isUsingOverage": False})
    assert billing_problem({"status": "rejected"})
    assert billing_problem({"status": "allowed", "isUsingOverage": True})
    assert billing_problem({"status": "allowed", "overageStatus": "allowed", "unifiedWindows": {"seven_day": {"utilization": 0.98}}})


def test_plan_used_takes_the_fullest_window():
    assert plan_used({"unifiedWindows": {"five_hour": {"utilization": 0.28}, "seven_day": {"utilization": 0.89}}}) == 0.89
    assert plan_used({}) == 0


def test_risky_actions_need_a_yes():
    assert risk_of_click("Send now") and risk_of_click("Don't save") and risk_of_click("Delete file")
    assert not risk_of_click("Settings") and not risk_of_click("")
    assert risk_of_keys("Enter", "discord.exe", "general")
    assert risk_of_keys("shift + delete", "explorer.exe", "Documents")
    assert risk_of_keys("control+enter", "chrome.exe", "x")
    assert not risk_of_keys("enter", "notepad.exe", "Untitled")


def test_keys():
    assert normal_combo("Shift+Ctrl+T") == "ctrl+shift+t"
    assert parse_keys("ctrl+shift+t") == [17, 16, 84]


def test_steps():
    assert parse_step("open Notepad")["text"] == "Notepad"
    assert parse_step("click 12 right")["id"] == 12
    assert parse_step("type 12*7=")["text"] == "12*7="
    assert parse_step("shot screen")["do"] == "shot"
    with pytest.raises(ValueError):
        parse_step("dance 4")


def test_instant_commands_only_match_whole_phrases():
    apps = {"Notepad": "x", "Discord": "y"}
    assert commands.match("Hey Zephyr, open Discord please.", apps) == ("steps", ["open Discord"], "Opened Discord")
    assert commands.match("Undo that.", apps)[1] == ["key ctrl+z"]
    assert commands.match("Scroll down", apps)[1] == ["scroll 6"]
    for request in ("Open Discord and message Sam", "Undo the last three changes", "Copy the title into Notepad", "Open the report"):
        assert commands.match(request, apps) is None


def test_pictures_are_sent_only_when_useful():
    assert which_shot("rename this file", 40) == ""
    assert which_shot("what does this chart show", 40) == "window"
    assert which_shot("click the blue icon in the bottom right", 40) == "screen"
    assert which_shot("click play", 2) == "window"
    assert which_shot("rename this file", 40, always=True) == "window"


def screen(*names):
    return {name: Element("button", name, "", "", (0, i * 20, 50, i * 20 + 18), None) for i, name in enumerate(names)}


def test_only_changes_are_sent_after_the_first_look(monkeypatch):
    pc = PC(lambda *_: None, lambda _: True)
    pc.hwnd = 7
    monkeypatch.setattr(pc, "headline", lambda: "Window: Test")
    monkeypatch.setattr(pc, "others", lambda: [])
    monkeypatch.setattr(pc, "locked", lambda: False)
    names = [f"Button {i}" for i in range(30)]
    monkeypatch.setattr(pc, "scan", lambda: screen(*names))
    first = "\n".join(pc.read_elements())
    assert "Button 0" in first and "Button 29" in first
    assert "No visible change." in pc.read_elements()
    names[3] = "Renamed"
    changed = "\n".join(pc.read_elements())
    assert "Renamed" in changed and "Button 5" not in changed and "Gone: 4" in changed


def test_filler_words():
    assert tidy("Um, open the umbrella folder") == "Open the umbrella folder"
    assert tidy("uh") == ""
    assert tidy("Open it") == "Open it"


def spoken(parts, silence=0.8, forever=False):
    voice = Voice.__new__(Voice)
    voice.judge = ThreadPoolExecutor(1)
    voice.level, voice.silence, voice.changed = lambda _: None, silence, threading.Event()
    voice.sharp, voice.turn, voice.names, voice.other = None, None, [], ""
    chunks = [chance for chance, count in parts for _ in range(count)]
    fed, heard = iter(chunks), []

    class Detector:
        def stream_reset(self):
            pass

        def stream_feed(self, chunk):
            return type("Result", (), {"probs": [float(chunk[0])]})

    class Writer:
        def submit(self, _, audio):
            heard.append(len(audio) // 512)
            return type("Later", (), {"done": lambda self: False, "result": lambda self: "text"})()

    voice.detector, voice.writer, voice.transcribe = Detector(), Writer(), None
    used = []

    def feed():
        used.append(next(fed))
        return np.full(512, used[-1], np.float32)

    return voice.until_quiet(feed, threading.Event(), forever), len(used), heard


def test_listening_ends_after_silence_and_starts_writing_early():
    text, used, heard = spoken([(0.9, 30), (0.0, 100)])
    assert text == "text" and used == 55 and heard == [37]


def test_a_short_pause_does_not_end_listening():
    _, used, heard = spoken([(0.9, 30), (0.0, 15), (0.9, 30), (0.0, 100)])
    assert used == 100 and heard == [37, 82]


def test_silence_returns_nothing():
    assert spoken([(0.0, 400)])[0] == ""


def test_settings_survive_bad_files(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "SETTINGS", tmp_path / "settings.json")
    assert store.load_settings() == store.DEFAULTS
    store.SETTINGS.write_text("{broken")
    assert store.load_settings() == store.DEFAULTS
    store.write_json(store.SETTINGS, {"theme": "Pink", "instant": "yes", "speed": "Fast"})
    settings = store.load_settings()
    assert settings["theme"] == "Dark" and settings["instant"] is True and settings["speed"] == "Fast"


def test_usage_adds_up(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "USAGE", tmp_path / "usage.json")
    store.add_usage({"input": 10, "output": 5})
    store.add_usage({"input": 7, "output": 1})
    assert store.usage_since(0) == {"tasks": 2, "input": 17, "output": 6}


@pytest.mark.parametrize("said, step", [
    ("Go to my web browser called Vivaldi in the taskbar, then click on it and go to Google and search up Google.", "open https://google.com/search?q=google in vivaldi"),
    ("Search up golden retrievers", "open https://google.com/search?q=golden+retrievers"),
    ("search for lofi beats on YouTube in Vivaldi please", "open https://youtube.com/results?search_query=lofi+beats in vivaldi"),
    ("Go to YouTube", "open https://youtube.com"),
    ("Go to example.com.", "open https://example.com"),
    ("open google and search for the weather in Denver", "open https://google.com/search?q=the+weather+in+denver"),
    ("search youtube for how to tie a tie", "open https://youtube.com/results?search_query=how+to+tie+a+tie"),
])
def test_web_requests_need_no_claude(said, step):
    assert commands.match(said, {"Notepad": "x"})[1] == [step]


@pytest.mark.parametrize("said", [
    "Look up that error", "Google this", "search for invoice", "Go to YouTube and play the first video", "search up flights and open the cheapest one",
    "go to the second tab", "open the link", "find the settings on this page", "type hello", "go to my photos and delete the last one", "look up the email from Dana",
])
def test_requests_that_need_understanding_go_to_claude(said):
    assert commands.match(said, {"Notepad": "x"}) is None


def test_repeated_labels_are_grouped():
    pairs = [(i, Element("button", "Snooze" if i % 2 else f"Chat {i}", "", "", (0, 0, 9, 9), None)) for i in range(1, 11)]
    text = "\n".join(listing(pairs, group=True))
    assert text.count("Snooze") == 1 and "1,3,5,7,9 Snooze" in text and "10 Chat 10" in text


def test_every_module_loads():
    import app
    import update
    assert app.main and set(update.CODE) == {path.stem for path in update.SOURCE.glob("*.py")} - {"launch"}


def test_listening_mode_waits_through_long_silence():
    text, used, heard = spoken([(0.0, 3000), (0.9, 30), (0.0, 100)], forever=True)
    assert text == "text" and used == 3055 and heard == [19 + 38]


@pytest.fixture
def agent(monkeypatch):
    import app
    made = app.Agent(dict(store.DEFAULTS))
    made.began, made.is_busy = [], False
    monkeypatch.setattr(made, "busy", lambda: made.is_busy)
    monkeypatch.setattr(made, "begin", lambda text, spoken=False, other="", **_: made.began.append(text))
    monkeypatch.setattr(made, "halt", lambda *_: (made.waiting.clear(), made.began.append("HALT")))
    return made


def test_speech_in_listening_mode(agent):
    agent.on_speech("Open Notepad.")
    agent.on_speech("Okay.")
    assert agent.began == ["Open Notepad."]
    agent.is_busy = True
    agent.on_speech("Then open Paint.")
    assert list(agent.waiting) == ["Then open Paint."]
    agent.is_busy = False
    agent.next_up(None)
    assert agent.began[-1] == "Then open Paint."
    agent.is_busy = True
    agent.on_speech("Stop.")
    assert agent.began[-1] == "HALT" and not agent.off.is_set()
    agent.on_speech("Stop listening.")
    assert agent.off.is_set()


def test_a_short_answer_counts_after_a_question(agent):
    agent.last_reply = "Should I open it?"
    agent.ear.used()
    agent.on_speech("Yes.")
    assert agent.began == ["Yes."]


def test_overheard_talk_never_answers_an_approval(agent):
    agent.is_busy, agent.deciding = True, True
    agent.question.set()
    agent.on_speech("So I told her we could meet on Tuesday.")
    assert not agent.answered.is_set() and not agent.waiting
    agent.on_speech("Yes.")
    assert agent.answered.is_set() and agent.reply == "Yes."


def test_steps_before_a_broken_one_still_run(monkeypatch):
    made, ran = PC(lambda *_: None, lambda _: True), []
    monkeypatch.setattr(made, "glimpse", lambda: None)
    monkeypatch.setattr(made, "do_open", lambda action: ran.append(action["text"]))
    monkeypatch.setattr(made, "look", lambda shot="", find="", note="": note)
    note, worked = made.run(["open Notepad", "click New contact", "type hi"])
    assert ran == ["Notepad"] and not worked and "Did 1 of 3" in note and "click New contact" in note


def test_talk_key_turns_listening_on_and_off(agent):
    class Mic:
        def keep_listening(self, off, said):
            off.wait(5)

    agent.voice = Mic()
    agent.talk()
    for _ in range(200):
        if agent.hearing:
            break
        threading.Event().wait(0.01)
    assert agent.hearing
    agent.talk()
    for _ in range(200):
        if not agent.listening.is_set():
            break
        threading.Event().wait(0.01)
    assert not agent.hearing and not agent.listening.is_set()


def test_the_pointer_glides_and_arrives():
    from pc import along
    path = [along((0, 0), (1000, 400), i / 60, 0.04) for i in range(61)]
    steps = [((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2) ** 0.5 for a, b in zip(path, path[1:])]
    assert path[0] == (0, 0) and path[-1] == (1000, 400)
    assert max(steps) < 45 and steps[0] < 2 and steps[-1] < 2


def test_a_click_waits_for_the_pointer():
    shown = []
    made = PC(lambda kind, data: shown.append((kind, data)), lambda _: True)
    first, far, near = made.travel((100, 100)), made.travel((1700, 100)), made.travel((1700, 130))
    assert 0.1 < near < far <= 0.45 and first > near and made.travel((1700, 130)) == 0
    assert [data[1] for _, data in shown[:3]] == [first, far, near]


def test_a_drag_moves_smoothly_and_lets_go_at_the_end(monkeypatch):
    made, sent = PC(lambda *_: None, lambda _: True), []
    made.pointer = (100, 100)
    monkeypatch.setattr(made, "target", lambda action: ((action["x"], action["y"]), None, "", ""))
    monkeypatch.setattr(made, "window_at", lambda spot: (1, 1))
    monkeypatch.setattr(made, "follow", lambda: None)
    monkeypatch.setattr(made, "post", lambda hwnd, message, held, spot: sent.append((message, spot)))
    made.do_drag({"x": 100, "y": 100, "to_x": 500, "to_y": 300})
    assert sent[1] == (0x201, (100, 100)) and sent[-1] == (0x202, (500, 300)) and len(sent) > 10


@pytest.mark.parametrize("words, meaning", [
    ("Yes.", "yes"), ("Yes, do it.", "yes"), ("Yep, press it.", "yes"), ("Click yes.", "yes"), ("Uh, yes.", "yes"), ("Go ahead.", "yes"),
    ("No.", "no"), ("No, don't.", "no"), ("Click no.", "no"), ("Don't do it.", "no"),
    ("Yeah I sent him the email yesterday.", ""), ("So I told her Tuesday.", ""), ("Nothing much.", ""), ("Yesterday was fun.", ""),
])
def test_spoken_yes_and_no(words, meaning):
    assert commands.verdict(words) == meaning


def test_a_prompt_comes_first_and_opens_the_microphone_when_listening_is_off(agent):
    heard = []

    class Ear:
        silence = 0.0

        def keep_listening(self, off, said):
            assert agent.question.is_set() and not agent.hearing
            said("So I told her we could meet on Tuesday.")
            said("Yes.")
            assert not off.is_set()
            time.sleep(0.35)
            said("Yes, do it.")
            heard.append(off.is_set())

    agent.voice = Ear()
    assert agent.confirm("Click Send") is True
    assert heard == [True] and not agent.listening.is_set() and not agent.question.is_set()


def test_saying_no_refuses(agent):
    agent.voice = type("Ear", (), {"silence": -1.0, "keep_listening": lambda self, off, said: said("No, don't.")})()
    assert agent.confirm("Click Send") is False


def test_a_missing_app_points_to_the_one_the_user_named():
    made = PC(lambda *_: None, lambda _: True)
    made.apps, made.wanted = {"Contacts": "c", "Paint": "p"}, {"contacts", "lena"}
    with pytest.raises(Exception, match="(?i)contacts"):
        made.find_app("People")


APPS = {name: "x" for name in ("T3 Code (Nightly)", "Photos", "Ollama", "Krita", "Inkscape", "LibreWolf Private Browsing", "Audacity", "Claude", "Vivaldi", "Notion", "GitHub Desktop", "Notepad", "Visual Studio Code")}


@pytest.mark.parametrize("heard, meant", [
    ("Open P3 Code.", "Open T3 Code."), ("Open tea three code", "Open T3 Code"), ("Open G3 code and type hi", "Open T3 Code and type hi"), ("Open Alama", "Open Ollama"),
    ("Open crita", "Open Krita"), ("Open Audassity.", "Open Audacity."), ("Open clawed", "Open Claude"), ("Switch to ink scape", "Switch to Inkscape"),
    ("Open Photoshop", "Open Photoshop"), ("Open the report", "Open the report"), ("Open GitHub", "Open GitHub"), ("Write P3 code", "Write P3 code"), ("Close this window", "Close this window"), ("Open a new tab", "Open a new tab"),
])
def test_app_names_are_matched_by_sound(heard, meant):
    assert commands.fix_names(heard, APPS) == meant


def test_an_app_opens_by_its_short_name():
    assert commands.match("Open T3 Code", APPS) == ("steps", ["open T3 Code (Nightly)"], "Opened T3 Code")
    made = PC(lambda *_: None, lambda _: True)
    made.apps = APPS
    assert made.find_app("P3 Code") == "T3 Code (Nightly)"


@pytest.fixture
def shared(monkeypatch):
    made, world = PC(lambda *_: None, lambda _: True), {"front": 10, "raised": []}
    monkeypatch.setattr(made, "front", lambda: world["front"])
    monkeypatch.setattr(made, "alive", lambda hwnd: hwnd in (10, 20, 30))
    monkeypatch.setattr(made, "foreign", lambda hwnd: True)
    monkeypatch.setattr(made, "reach", lambda hwnd: world["raised"].append(hwnd) or world.update(front=hwnd) or True)
    made.world = world
    made.hwnd, made.began_at, made.step_at = 10, time.monotonic(), time.monotonic()
    return made


def test_it_keeps_its_window_when_the_user_moves_on(shared):
    shared.world["front"] = 20
    shared.used_at = time.monotonic() + 0.001
    assert shared.here() == 10


def test_it_follows_new_windows_when_the_user_is_away(shared):
    shared.world["front"] = 20
    assert shared.here() == 20


def test_focus_goes_back_after_a_click_opens_something(shared):
    shared.used_at = shared.began_at + 0.0001
    shared.step_at = shared.began_at + 0.001
    shared.world["front"] = 30
    shared.hand_back(20)
    assert shared.hwnd == 30 and shared.world["raised"] == [20]


def test_typing_borrows_focus_and_returns_it(shared, monkeypatch):
    import pc
    held = []

    class Held:
        __enter__ = lambda self: held.append("on")
        __exit__ = lambda self, *_: held.append("off")

    monkeypatch.setattr(pc, "KeysHeld", Held)
    monkeypatch.setattr(shared, "guard", lambda: 10)
    shared.world["front"] = 20
    with shared.borrow():
        assert shared.world["front"] == 10 and held == ["on"]
    assert shared.world["front"] == 20 and held == ["on", "off"]


def test_it_waits_while_keys_are_down(shared):
    shared.held = True
    threading.Timer(0.15, lambda: setattr(shared, "held", False)).start()
    start = time.monotonic()
    shared.wait_for_gap()
    assert time.monotonic() - start >= 0.14


from monitors import Monitor, label, new_rect, pick

LEFT = Monitor((-1920, 130, 0, 1210), (-1920, 130, 0, 1170), False, "left")
MAIN = Monitor((0, 0, 1920, 1080), (0, 0, 1920, 1040), True, "right")


@pytest.mark.parametrize("name, current, expected", [
    ("main", None, MAIN), ("primary", None, MAIN), ("left", None, LEFT), ("right", None, MAIN), ("non-main", MAIN, LEFT), ("non main", LEFT, LEFT), ("other", MAIN, LEFT), ("other", LEFT, MAIN), ("second", None, LEFT),
])
def test_monitor_names(name, current, expected):
    assert pick(name, current, [LEFT, MAIN]) == expected


def test_a_window_keeps_its_size_and_fits_the_new_monitor():
    assert label(LEFT) == "left, non-main" and label(MAIN) == "right, main"
    assert new_rect((560, 220, 1360, 820), MAIN, LEFT) == (-1360, 350, -560, 950)
    assert new_rect((0, 0, 1920, 1080), MAIN, LEFT) == LEFT.rect
    left, top, right, bottom = new_rect((1500, 900, 2300, 1700), MAIN, LEFT)
    assert LEFT.work[0] <= left and right <= LEFT.work[2] and LEFT.work[1] <= top and bottom <= LEFT.work[3]


@pytest.mark.parametrize("said, step", [
    ("Move Notepad to my left monitor.", "move notepad to left"), ("Drag this window to my non-main monitor", "move this to non-main"), ("Drag Slack from my main monitor to my non-main monitor", "move slack from main to non-main"),
    ("Move all my apps from my non-main monitor to my main monitor", "move all from non-main to main"), ("Put it on the other screen", "move this to other"), ("Move everything to the main monitor", "move all to main"), ("Drag applications from my main monitor to my non-main monitor", "move all from main to non-main"),
])
def test_moving_windows_needs_no_tokens(said, step):
    kind, steps, _ = commands.match(said, {})
    assert kind == "steps" and steps == [step] and parse_step(step)["do"] == "move"


def test_moving_the_box_and_things_that_are_not_windows():
    assert commands.match("Move yourself to my left monitor", {})[:2] == ("place", "left")
    assert commands.match("Put the box back", {})[:2] == ("place", "")
    assert commands.match("Move this to the right", {}) is None and commands.match("Send it to Sam", {}) is None
    assert parse_step("move Visual Studio Code from left to main") == {"do": "move", "text": "Visual Studio Code", "from": "left", "to": "main"}


def test_a_picture_of_a_monitor_is_sent_only_when_it_helps(monkeypatch):
    monkeypatch.setattr("brain.monitors", lambda: [LEFT, MAIN])
    assert which_shot("what's on my left monitor", 40) == "left" and which_shot("look at both my monitors", 40) == "all"
    assert which_shot("open Notepad on my left monitor and write hello", 40) == ""


def test_deleting_in_paint_needs_no_yes():
    from pc import risk_of_click, risk_of_keys
    assert not risk_of_keys("delete", "mspaint.exe", "Untitled - Paint") and risk_of_keys("delete", "explorer.exe", "Documents")
    assert not risk_of_click("Delete", "mspaint.exe") and risk_of_click("Delete", "explorer.exe") and risk_of_click("Don't Save", "mspaint.exe")


def test_a_drawing_becomes_a_picture():
    import pictures
    step = parse_step("picture <svg viewBox='0 0 100 60'><rect width='50' height='60' fill='#ff0000'/></svg>")
    image = pictures.render(step["text"], (1000, 600))
    assert step["do"] == "picture" and image.size == (1000, 600)
    assert image.getpixel((200, 300)) == (255, 0, 0) and image.getpixel((800, 300)) == (255, 255, 255)
    with pytest.raises(ValueError):
        pictures.render("<svg><rect")


def test_targets_are_found_by_color_and_size():
    import reflex
    frame = np.zeros((700, 1200, 4), np.uint8)
    frame[..., :3] = (209, 135, 43)
    ys, xs = np.ogrid[:700, :1200]
    for x, y in ((300, 200), (900, 500)):
        gap = np.hypot(xs - x, ys - y)
        frame[gap < 50, :3], frame[gap < 36, :3], frame[gap < 22, :3] = (255, 255, 255), (232, 195, 149), (255, 255, 255)
    frame[10:20, 10:900, :3] = 255
    color, size = reflex.learn(frame, (300, 200))
    found = sorted(reflex.find(frame, color, size))
    assert len(found) == 2 and all(abs(a - x) < 5 and abs(b - y) < 5 for (a, b), (x, y) in zip(found, ((300, 200), (900, 500))))
    with pytest.raises(ValueError):
        reflex.learn(frame, (600, 350))


def test_steps_are_read_while_they_are_still_being_written():
    from brain import written_steps
    assert written_steps('{"steps": ["open Notepad", "type say \\"hi\\"", "key ct') == ["open Notepad", 'type say "hi"']
    assert written_steps('{"ste') == [] and written_steps('{"steps": "[\\"a\\"]"') == []


def test_a_step_that_already_ran_is_not_repeated():
    from pc import PC
    ran = []
    hands = PC(lambda *_: None, lambda _: True)
    hands.glimpse, hands.front, hands.scan_changes = lambda: None, lambda: 0, lambda: 1
    hands.look = lambda shot="", find="", note="": [{"type": "text", "text": note}]
    hands.do_key = lambda action: ran.append(action["text"]) if action["text"] != "f1" else 1 / 0
    hands.ahead("key a"), hands.ahead("key b")
    assert hands.run(["key a", "key b", "key c"])[1] and ran == ["a", "b", "c"]
    hands.ahead("key a"), hands.ahead("key f1"), hands.ahead("key d")
    content, worked = hands.run(["key a", "key f1", "key d"])
    assert not worked and "Did 1 of 3" in content[0]["text"] and ran == ["a", "b", "c", "a"]


def test_tiles_are_found_even_when_one_is_lit():
    import reflex
    frame = np.zeros((800, 1200, 4), np.uint8)
    frame[..., :3] = (209, 135, 43)
    for row in range(3):
        for column in range(3):
            frame[150 + row * 140:270 + row * 140, 400 + column * 140:520 + column * 140, :3] = (255, 255, 255) if (row, column) == (1, 2) else (180, 100, 30)
    board = reflex.Board(frame)
    left, top, right, bottom = board.area()
    assert len(board.tiles) == 9 and board.lit(frame[top:bottom, left:right]) == {5}
    brighter = np.clip(frame.astype(int) + 40, 0, 255).astype(np.uint8)
    brighter[290:410, 680:800, :3] = (220, 140, 70)
    assert board.lit(brighter[top:bottom, left:right]) == set()
    assert reflex.grid(np.zeros((400, 600, 4), np.uint8)) == []


def test_a_whole_row_of_lit_tiles_still_belongs_to_the_board():
    import numpy as np
    import reflex
    frame = np.zeros((420, 420, 4), np.uint8)
    for i in range(9):
        x, y = i % 3 * 133 + 9, i // 3 * 133 + 9
        frame[y:y + 123, x:x + 123] = 250 if i in (0, 1, 4, 7) else 90
    assert len(reflex.grid(frame)) == 9


def test_touching_pixels_make_one_shape():
    import numpy as np
    import reflex
    drawn = ["#..##...", ".#..#..#", "#...##.#", "........", "###.#.##", "..###..."]
    found = sorted(tuple(side // reflex.STEP for side in box) for box in reflex.patches(np.array([[c == "#" for c in row] for row in drawn])))
    assert found == [(0, 0, 2, 3), (0, 4, 5, 6), (3, 0, 6, 3), (6, 4, 8, 5), (7, 1, 8, 3)]


def test_a_growing_board_is_noticed_and_old_clicks_are_not_a_pattern(monkeypatch):
    import numpy as np
    import pc
    now, state = [0.0], {"n": 3, "on": {0, 4}}

    def grab(part=None):
        frame, size = np.zeros((420, 420, 4), np.uint8), 400 // state["n"]
        for i in range(state["n"] ** 2):
            x, y = i % state["n"] * size + 9, i // state["n"] * size + 9
            frame[y:y + size - 10, x:x + size - 10] = 250 if i in state["on"] else 90
        now[0] += 0.01
        at = now[0]
        state.update({"on": {0, 4}} if at < 0.6 else {"n": 4, "on": set()} if at < 1.2 else {"on": {1, 6, 11}} if at < 2 else {"on": set()})
        return frame if part is None else frame[part[1]:part[3], part[0]:part[2]]
    monkeypatch.setattr(pc.time, "monotonic", lambda: now[0])
    monkeypatch.setattr(pc.time, "sleep", lambda _: None)
    hands = PC(lambda *_: None, lambda *_: True)
    monkeypatch.setattr(hands, "check", lambda: None)
    state["on"] = set()
    board = pc.reflex.Board(grab())
    board.lit(grab(board.area()))
    now[0], state["on"] = 0.0, {0, 4}
    board, order = hands.watch_tiles(grab, board, 4)
    assert len(board.tiles) == 16 and order == [1, 6, 11]


def test_tiles_of_different_colors_are_watched():
    import reflex
    frame = np.full((500, 700, 4), 30, np.uint8)
    spots = [(100, 60, (0, 0, 150)), (280, 60, (0, 150, 0)), (100, 240, (150, 0, 0)), (280, 240, (0, 150, 150))]
    for x, y, color in spots:
        frame[y:y + 150, x:x + 150, :3] = color
    board = reflex.Board(frame)
    left, top, right, bottom = board.area()
    assert len(board.tiles) == 4 and board.lit(frame[top:bottom, left:right]) == set()
    frame[240:390, 100:250, :3] = (255, 90, 90)
    assert board.lit(frame[top:bottom, left:right]) == {2}


@pytest.mark.parametrize("said, rest", [
    ("Stop.", ""), ("Stop it.", ""), ("Okay, stop.", ""), ("No no no, stop!", ""), ("Stop stop stop", ""), ("Can you stop doing that?", ""), ("Stop doing the sequence test.", ""), ("Zephyr, stop the test please.", ""),
    ("I told you to stop.", ""), ("That's enough.", ""), ("You're getting it wrong, stop.", ""), ("Stop and open Notepad.", "open Notepad"), ("No, stop. Click the other one.", "Click the other one"), ("You can stop now", ""), ("Stop playing the game", ""),
    ("Stop the music.", None), ("Stop playing the music", None), ("Stop the timer", None), ("Cancel my reminder", None), ("Find the nearest bus stop", None), ("Don't stop", None), ("Open the stopwatch", None), ("Yes.", None), ("End the call", None), ("Then open Paint.", None),
])
def test_ways_to_say_stop(said, rest):
    assert commands.stopping(said) == rest


def test_stop_works_in_the_middle_of_any_task(agent):
    agent.is_busy = True
    agent.on_speech("Stop doing the sequence test.")
    assert agent.began == ["HALT"] and not agent.waiting
    agent.on_speech("Stop. Open Notepad instead.")
    assert agent.began == ["HALT", "HALT"] and list(agent.waiting) == ["Open Notepad instead"]


def test_nothing_is_clicked_or_pressed_after_stop():
    from pc import PC, Stopped
    hands = PC(lambda *_: None, lambda *_: True)
    hands.post = lambda *_: pytest.fail("clicked")
    hands.stop.set()
    for act in (lambda: hands.post_click(1, (0, 0), "left", 1), lambda: hands.press([65])):
        with pytest.raises(Stopped):
            act()


NOW = datetime(2026, 12, 26, 14, 0)


@pytest.mark.parametrize("said, at", [
    ("Remind me in ten minutes to stretch.", (26, 14, 10)), ("Set a timer for 5 minutes", (26, 14, 5)), ("Remind me tomorrow at 9 am to call Sam", (27, 9, 0)),
])
def test_reminders_are_understood_without_claude(said, at):
    found = alerts.spoken(said, NOW)
    assert found and (found["at"].day, found["at"].hour, found["at"].minute) == at


def test_a_due_reminder_goes_off_once_and_a_repeating_one_stays(monkeypatch, tmp_path):
    monkeypatch.setattr("store.ALERTS", tmp_path / "a.json")
    waiting = alerts.Alerts()
    waiting.add({"at": NOW, "days": [], "kind": "tell", "text": "once"})
    waiting.add({"at": NOW, "days": [0, 1, 2, 3, 4, 5, 6], "kind": "tell", "text": "daily"})
    assert {i["text"] for i in waiting.due(NOW)} == {"once", "daily"} and waiting.due(NOW) == []
    assert [i["text"] for i in alerts.Alerts().items] == ["daily"]


def test_watching_an_agent_until_it_is_done():
    watch = alerts.Watch(1, "thread", "Fix login", "tell", "", "T3 Code")
    assert not watch.check(["Fix login, Working, Zephyr"], 0)
    assert not watch.check(["Fix login, Completed, Zephyr"], 1) and "Fix login" in watch.check(["Fix login, Completed, Zephyr"], 2)


def test_memory_replaces_forgets_and_refuses_secrets(monkeypatch, tmp_path):
    monkeypatch.setattr("store.MEMORY", tmp_path / "m.json")
    kept = memory.Memory()
    kept.keep("my sister's name is Nora"), kept.keep("My sister's name is Norah")
    assert kept.facts == ["My sister's name is Norah"] and kept.matching("text my sister")
    with pytest.raises(ValueError):
        kept.keep("my password is hunter2")
    assert kept.drop("my sister's name") and not kept.facts


@pytest.mark.parametrize("said, meant", [("Yes.", "yes"), ("yeah go ahead", "yes"), ("No, don't.", "no"), ("yeah I know what you mean", ""), ("yes but he said wait", "")])
def test_only_a_clear_yes_counts(said, meant):
    assert commands.verdict(said) == meant


def test_in_a_call_only_my_voice_with_the_name_gives_commands(agent):
    noted = []
    agent.call = type("Call", (), {"kind": "call", "add": lambda self, who, text: noted.append((who, text))})()
    agent.on_speech("Open Notepad.")
    assert agent.began == [] and noted == [("Me", "Open Notepad.")]
    agent.on_speech("Zephyr, open Notepad.")
    assert len(agent.began) == 1 and "otepad" in agent.began[0]
    agent.is_echo = lambda text: True
    agent.on_speech("Zephyr, open Paint.")
    assert len(agent.began) == 1 and len(noted) == 1


def test_two_hearings_become_one():
    from voice import settle_on
    assert settle_on("Open Ballot Row", "Open Audacity", ["Audacity"]) == ("Open Audacity", "")
    assert settle_on("Turn it off now", "Turn it of now", []) == ("Turn it off now", "Turn it of now")
    assert settle_on("Thank you.", "", []) == ("", "") and settle_on("", "Open it", []) == ("Open it", "")


def test_an_unfinished_sentence_gets_more_time():
    voice = Voice.__new__(Voice)
    voice.judge = ThreadPoolExecutor(1)
    said = lambda value: type("Done", (), {"done": lambda self: True, "result": lambda self: value})()
    assert voice.enough((said("Open Notepad."), said("Open Notepad."), said(True)), 0.5, 0.8)
    voice.simple = lambda text: commands.simple(text, {"Notepad": ""})
    assert voice.enough((said("Open Notepad."), None, said(True)), 0.2, 0.8)
    assert not voice.enough((said("Open Notepad."), None, said(False)), 0.5, 0.8)
    assert not voice.enough((said("Type this in"), None, said(True)), 0.3, 0.8)
    assert voice.read_if_needed(said("Open Notepad."), None) == ""
    assert not voice.enough((said("Open Notepad and type"), None, said(False)), 1.0, 0.8)
    assert not voice.enough((said("Open Notepad and"), None, said(True)), 1.0, 0.8)
    assert voice.enough((said("Open Notepad and"), None, said(True)), 1.5, 0.8)


def letters(words, top=0, wide=300):
    found, x, y = [], 0, top
    for word in words:
        if x + len(word) * 14 > wide:
            x, y = 0, y + 40
        found += [alongside.Bit(c, (x + i * 14, y, x + i * 14 + 14, y + 30)) for i, c in enumerate(word)]
        x += len(word) * 14 + 16
    return found


def test_a_whole_typing_test_is_typed_as_it_scrolls():
    goal = ("the cat sat on the mat and the dog sat on the cat " * 6).split()
    menu, typed = [alongside.Bit("time words quote", (0, -300, 200, -270))], []
    left = alongside.start_of(alongside.blocks(menu + letters(goal[:20])), "the cat sat on")
    while left:
        typed += left[:6]
        start = max(0, len(typed) - 9)
        left = alongside.rest_of(alongside.blocks(menu + letters(goal[start:start + 20])), typed)
    assert typed == goal
    assert alongside.rest_of(alongside.blocks([alongside.Bit("wpm 90", (0, 0, 80, 30))]), typed) is None
    assert parse_step("typealong the cat sat") == {"do": "typealong", "text": "the cat sat"}


def test_watching_requests_never_type_or_send():
    from pc import PC
    hands = PC(lambda *_: None, lambda *_: True)
    hands.only_watching, hands.do_type = True, lambda action: pytest.fail("typed")
    with pytest.raises(PermissionError):
        hands.carry_out({"do": "type", "text": "hello"})


def test_the_yes_or_no_shows_what_will_be_sent():
    from pc import PC
    asked = []
    hands = PC(lambda *_: None, lambda what, detail="": asked.append(detail) or False)
    with pytest.raises(PermissionError):
        hands.approve("Press Enter in T3 Code", "Fix the login bug")
    assert asked == ["Fix the login bug"]


def test_a_long_request_is_checked_before_it_ends():
    from brain import ONGOING
    assert ONGOING.search("yeah do this monkeytype test") and ONGOING.search("fill out this form") and not ONGOING.search("open Notepad")


def test_springs_arrive():
    from motion import Spring
    spring = Spring(0)
    spring.goal = 100.0
    for _ in range(120):
        spring.step(0.01)
    assert spring.value == 100 and not spring.moving()


CALL_FILE = """# Call on Friday, December 25 at 3:05 PM

12 minutes

## Summary
Sam will send the **new budget** by Friday.

## To do
- Me: share the draft page
* Them: book the room

## Transcript

[0:00:04] Me: Hi Sam.

[0:00:06] Me: How is it going?

[1:02:09] Them: Good, [thanks].
"""


def test_call_notes_are_read_back(tmp_path, monkeypatch):
    import calls
    monkeypatch.setattr(store, "CALLS", tmp_path)
    path = tmp_path / "Call 2026-12-25 15.05.00.md"
    path.write_text(CALL_FILE, encoding="utf-8")
    (tmp_path / "Other.md").write_text("not a call", encoding="utf-8")
    assert calls.recent_calls() == [path]
    length, parts, said = calls.read_notes(path)
    assert length == "12 minutes"
    assert parts == [("Summary", [(False, "Sam will send the **new budget** by Friday.")]), ("To do", [(True, "Me: share the draft page"), (True, "Them: book the room")])]
    assert said == [["00:04", "Me", "Hi Sam. How is it going?"], ["1:02:09", "Them", "Good, [thanks]."]]
    path.write_text("# Call on Friday\n\n## Transcript\n\n[0:00:04] Me: Hi.\n\n", encoding="utf-8")
    assert calls.read_notes(path) == ("", [], [["00:04", "Me", "Hi."]])


def test_call_notes_stay_out_of_the_bar(agent, monkeypatch, tmp_path):
    import asyncio
    import app
    import calls
    from types import SimpleNamespace
    monkeypatch.setattr(store, "CALLS", tmp_path)
    call, shown = calls.Call(), []
    call.add("Them", "The secret launch is on January 14 and Sam is bringing the cake")

    async def summarize(_):
        return "## Summary\nThe secret launch is on January 14."

    async def no_wait(_):
        pass

    monkeypatch.setattr(app.asyncio, "sleep", no_wait)
    agent.brain = SimpleNamespace(summarize=summarize, untold=[])
    monkeypatch.setattr(agent, "show", lambda kind, data: shown.append((kind, data)))
    asyncio.run(agent.write_notes(call))
    assert shown[-1] == ("notes", ("Your call notes are ready", str(call.path)))
    assert "secret" not in str(shown) + str(agent.brain.untold)
    assert "secret launch" in calls.read_notes(call.path)[1][0][1][0][1]


def test_asking_for_call_notes_opens_them():
    for said in ("Open my meeting notes.", "show me the last call notes", "Read the notes from my last call"):
        assert commands.match(said, {})[0] == "notes"
    assert commands.match("start call notes", {})[0] == "call"
    assert (commands.match("open my notes", {}) or [""])[0] != "notes"


@pytest.mark.parametrize("said, wanted", [
    ("No, the other one.", True), ("Not that one, the blue one", True), ("I meant Firefox", True), ("No, Firefox.", True), ("Actually use Paint instead", True), ("wait, make it red", True), ("wrong window", True), ("No, I want the other document", True),
    ("No problem.", False), ("no I don't think so", False), ("Oh my god", False), ("Wait, what did he say?", False), ("Then open Paint.", False), ("actually, also open Paint", False), ("I told her no", False), ("wait where did I put my keys", False), ("No, he said that yesterday", False),
])
def test_corrections_are_told_apart_from_talk(said, wanted):
    assert commands.correcting(said) == wanted


@pytest.mark.parametrize("said, kind", [
    ("Open Notepad", "request"), ("um so can you turn it up", "request"), ("what's the weather in Denver", "request"), ("Zephyr, I need the weather", "request"),
    ("I need to email Sam", "maybe"), ("it's too loud", "maybe"), ("I said open Notepad", "maybe"), ("I'm hungry so order a pizza", "maybe"), ("I guess open Discord", "maybe"),
    ("hmm where was I", "talk"), ("where did I put my phone", "talk"), ("I'm so tired", "talk"), ("he said he was coming", "talk"), ("okay let me see", "talk"),
])
def test_commands_are_told_apart_from_thinking_out_loud(said, kind):
    assert commands.meant(said) == kind


def test_talking_to_yourself_is_dropped_but_an_answer_is_not(agent):
    agent.on_speech("Man, I'm so tired.")
    assert agent.began == []
    agent.last_reply = "How are you feeling?"
    agent.ear.used()
    agent.on_speech("I'm so tired.")
    assert agent.began == ["I'm so tired."]


def test_a_correction_changes_course_and_keeps_the_queue(agent):
    from types import SimpleNamespace
    agent.is_busy, agent.job = True, SimpleNamespace(text="Open the report", quiet=False, replaced=False)
    agent.on_speech("Then open Paint.")
    agent.on_speech("No, the other one.")
    assert agent.began == ["HALT", "No, the other one."] and agent.job.replaced and list(agent.waiting) == ["Then open Paint."]


def test_unsure_speech_shows_nothing_until_something_happens(monkeypatch):
    import app
    from types import SimpleNamespace
    made, shown = app.Agent(dict(store.DEFAULTS)), []
    made.show = lambda kind, data: shown.append((kind, data))
    made.job = SimpleNamespace(text="It's too loud", quiet=True, voiced=True)
    made.tell("usage", {})
    assert shown == [("usage", {})]
    made.tell("act", "Pressing volumedown")
    assert shown[1:] == [("heard", ""), ("act", "Pressing volumedown")]


def past(monkeypatch, tmp_path):
    monkeypatch.setattr("store.HISTORY", tmp_path / "h.json")
    return history.History()


def noted(what, do="", back=None, hwnd=0, **more):
    note = history.Note(what, hwnd, do)
    if back:
        note.sure(back)
    for key, value in more.items():
        setattr(note, key, value)
    return note


def test_undo_runs_newest_first_and_hands_over_what_it_cannot_do():
    ran = []
    first, second = noted("Opening A", "open", lambda: ran.append("A")), noted("Moving B", "move", lambda: ran.append("B"))
    assert history.take_back([first, second]) == ([], [], []) and ran == ["B", "A"]
    ran.clear()
    kept, unsure = noted("Opening A", "open", lambda: ran.append("A")), noted("Clicking Dark", "click")
    left, final, _ = history.take_back([kept, unsure])
    assert ran == [] and left == [kept, unsure] and not final


def test_typing_in_a_new_window_goes_with_it_and_a_sent_message_stays():
    ran = []
    opened = noted("Opening Notepad", "open", lambda: ran.append("closed"), 5, fresh=True)
    assert history.take_back([opened, noted("Typing hi", "type", hwnd=5)]) == ([], [], []) and ran == ["closed"]
    typed, sent = noted("Typing hi", "type", hwnd=9), noted("Pressing enter", "key", hwnd=9, kind="final", sent=True)
    assert history.take_back([typed, sent]) == ([], [sent], [])


def test_history_is_saved_and_hides_secrets(monkeypatch, tmp_path):
    made = past(monkeypatch, tmp_path)
    assert made.record("hi", [], "Hello", "done") == "" and not made.items
    made.record("Type my password is hunter2", [noted("Typing hunter2 password", "type")], "Done", "done")
    made.record("Open A", [noted("Opening A", "open", lambda: None)], "Opened A", "done")
    again = history.History()
    assert [i["request"] for i in again.items] == [history.PRIVATE, "Open A"] and again.items[1]["steps"] == ["Opened A"]
    assert again.latest(45)["request"] == "Open A" and "hunter2" not in (tmp_path / "h.json").read_text()
    again.undone(again.latest())
    assert again.latest()["request"] == history.PRIVATE


def test_a_corrected_task_is_one_entry(monkeypatch, tmp_path):
    made = past(monkeypatch, tmp_path)
    first = made.record("Open the report", [noted("Opening A", "open")], "Stopped.", "stopped")
    made.record("No, the other one", [noted("Opening B", "open")], "Opened B", "done", first)
    assert len(made.items) == 1 and made.items[0]["steps"] == ["Opened A", "Opened B"] and len(made.live[made.items[0]["id"]]) == 2


def test_undoing_an_instant_request_needs_no_claude(monkeypatch, tmp_path):
    import asyncio
    from brain import Brain
    for name in ("MEMORY", "ALERTS", "SETTINGS"):
        monkeypatch.setattr(f"store.{name}", tmp_path / f"{name}.json")
    hands = PC(lambda *_: None, lambda *_: True)
    hands.begin = lambda again=False, gently=False: hands.journal.clear() if not hands.journal else setattr(hands, "journal", [])
    hands.memory, hands.alerts = memory.Memory(), alerts.Alerts()
    mind = Brain(hands, lambda *_: None, None, tmp_path, past(monkeypatch, tmp_path))
    mind.think = None
    ask = lambda text: asyncio.run(mind.run(text))
    hands.memory.keep("My name is Norah")
    ask("Remember that my name is Nora")
    assert hands.memory.facts == ["My name is Nora"]
    assert "Undone" in ask("Undo what you just did") and hands.memory.facts == ["My name is Norah"]
    ask("Set a timer for 5 minutes")
    assert len(hands.alerts.items) == 1 and "Undone" in ask("Undo that") and not hands.alerts.items


def test_asking_for_an_update():
    for said in ("Update yourself", "update Zephyr.", "Install the latest version of Zephyr"):
        assert commands.match(said, {})[0] == "getupdate", said
    for said in ("Update the spreadsheet", "Update my notes"):
        found = commands.match(said, {})
        assert not found or found[0] != "getupdate"


def test_update_is_offered_only_for_newer_code(monkeypatch, tmp_path):
    import json
    import subprocess
    git = lambda *words, at=None: subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false", *words], cwd=tmp_path / "home", check=True, capture_output=True, text=True).stdout.strip()
    code, stamp = tmp_path / "code", tmp_path / "code/installed.json"
    (tmp_path / "home/zephyr").mkdir(parents=True)
    code.mkdir()

    def push(text):
        (tmp_path / "home/zephyr/app.py").write_bytes(text)
        git("add", ".")
        git("commit", "-qm", "x")
        return git("rev-parse", "HEAD")

    def release(mark):
        git("tag", mark)

    git("init", "-qb", "main")
    first = push(b"one\n")
    for name, value in (("COPY", tmp_path / "copy"), ("CODE", code), ("STAMP", stamp)):
        monkeypatch.setattr(updates, name, value)
    mark = lambda commit, at=0: stamp.write_text(json.dumps({"from": str(tmp_path / "home"), "commit": commit, "at": at}))
    (code / "app.py").write_bytes(b"one\r\n")
    mark(first, 9e9)
    assert not updates.waiting()
    release("v1.9.0")
    second = push(b"two\n")
    assert not updates.waiting()
    release("beta")
    assert not updates.waiting()
    release("v1.10.0")
    assert updates.waiting() and updates.newest() == "v1.10.0"
    (code / "app.py").write_bytes(b"two\n")
    assert not updates.waiting()
    (code / "app.py").write_bytes(b"my own newer work\n")
    mark(second)
    assert not updates.waiting()
    mark("0" * 40, 9e9)
    assert not updates.waiting()
    mark("0" * 40, 0)
    assert updates.waiting()


@pytest.fixture
def session(monkeypatch, tmp_path):
    monkeypatch.setattr(store, "MINDS", tmp_path / "minds")
    monkeypatch.setattr(store, "TASTE", tmp_path / "taste.json")
    return mastermind.Session()


def test_masterminding_phrases():
    for said in ("Let's mastermind", "Start masterminding", "Start a mastermind session", "Turn on master minding mode", "Masterminding mode"):
        assert commands.match(said, {})[:2] == ("mind", True), said
    for said in ("End the mastermind", "Stop masterminding", "The mastermind session is over", "Turn off masterminding"):
        assert commands.match(said, {})[:2] == ("mind", False), said
    assert commands.match("Show me my last mastermind notes", {})[:2] == ("notes", "mastermind")
    assert commands.ends_session("End the session") and commands.match("End the session", {}) is None
    for said in ("I had a session with a mastermind of marketing", "The mastermind behind it was clever", "We should end the menu there"):
        assert not commands.ends_session(said) and (commands.match(said, {}) or [""])[0] != "mind", said


def test_the_board_keeps_choices_and_suggestions_apart(session):
    taste = memory.Memory(place="TASTE")
    told = session.take("topic: Coffee cart\n- **decided:** Three drinks. | long menus feel like an exam\nconsidering: An app | none given\nsuggested: Call it Corner | sounds old\nopen: Where does it park?\ntaste: Prefers plain names | clever ones age badly\nsay: So it's three drinks.\nIs that right?", taste)
    assert told.say == "So it's three drinks.\nIs that right?" and not told.task and len(told.fresh) == 4
    assert [(i["n"], i["kind"]) for i in session.board] == [(1, "decided"), (2, "considering"), (3, "suggested"), (4, "open")] and session.board[1]["why"] == ""
    told = session.take("2: gone\n3: decided\n4: Where does it park on weekdays?\n9: gone\ndecided: three drinks\nT1: Prefers names that sound thirty years old\nquiet", taste)
    assert not told.say and [(i["n"], i["kind"]) for i in session.board] == [(1, "decided"), (3, "decided"), (4, "open")]
    assert taste.facts == ["Prefers names that sound thirty years old"] and session.board[2]["what"].endswith("weekdays?")
    assert session.take("say: Noted.\n3: considering", taste).say == "Noted." and session.item(3)["kind"] == "considering"
    assert session.take("task", taste).task
    assert mastermind.split("Chalkboard | It makes people stop. | The risk is rain") == ("Chalkboard", "It makes people stop. The risk is rain")
    session.take("taste: Their password is hunter2", taste)
    assert len(taste.facts) == 1


def test_masterminding_notes_can_be_read_back(session):
    session.add("Me", "What if there's no menu")
    session.add("Zephyr", "Then how do they order?")
    session.add("Them", "They just ask")
    session.take("topic: Coffee cart\ndecided: No menu | it slows people down\nsummary: A cart with no menu.", memory.Memory(place="TASTE"))
    session.save()
    assert mastermind.recent() == [session.path] and mastermind.topic(session.path) == "Coffee cart"
    _, parts, said = calls.read_notes(session.path)
    assert parts == [("The shared picture", [(False, "A cart with no menu.")]), ("Decided", [(True, "**No menu.** It slows people down.")])]
    assert [who for _, who, _ in said] == ["Me", "Zephyr", "Them"] and session.since(0)[0] == ["Here: What if there's no menu", "Call: They just ask"]
    assert "No menu" in mastermind.earlier() and mastermind.earlier(session.path) == ""


def test_the_partner_listens_first(session):
    partner = mastermind.Partner(session, None, memory.Memory(place="TASTE"), None, None)
    now = session.spoke_at + 100
    assert not partner.due(now)
    session.add("Me", "Just a few words")
    assert not partner.due(session.spoke_at + 100)
    session.add("Them", "Okay so I think that we should really lock that in then")
    assert not partner.due(session.spoke_at + 1) and partner.due(session.spoke_at + 4)
    partner.last = session.spoke_at
    assert not partner.due(session.spoke_at + 4)
    partner.last, partner.trouble = 0.0, "offline"
    assert not partner.due(session.spoke_at + 100)


def test_who_masterminding_words_go_to(agent, session, monkeypatch):
    from types import SimpleNamespace
    asked = []
    agent.call, agent.partner = session, SimpleNamespace(ask=asked.append)
    monkeypatch.setattr(agent, "is_echo", lambda _: False)
    ended = []
    monkeypatch.setattr(agent, "end_call", lambda: ended.append(1))
    agent.on_speech("Open the shop at nine and delete the old menu.")
    assert not agent.began and not asked and "delete the old menu" in session.recent()
    agent.on_speech("Zephyr, what would you call it?")
    agent.on_speech("What do you think, Zephyr?")
    agent.submit("Is that a bad idea?")
    assert asked == ["what would you call it?", "What do you think", "Is that a bad idea?"] and not agent.began
    agent.on_speech("Zephyr, turn the volume up.")
    assert agent.began == ["turn the volume up."]
    agent.question.set()
    agent.on_speech("Yes.")
    assert agent.reply != "yes" and len(asked) == 3
    agent.question.clear()
    agent.on_speech("Zephyr, end the session.")
    assert ended == [1]


def test_a_session_from_start_to_notes(agent, session, monkeypatch):
    import asyncio
    from types import SimpleNamespace
    sent, shown, replies = [], [], ["decided: No menu\nsay: So, no menu.", "task", "summary: A cart with no menu."]

    async def client(_):
        return SimpleNamespace()

    async def talk(_, text):
        sent.append(text)
        return replies.pop(0), 500

    async def drop(_):
        pass

    brain = SimpleNamespace(open_client=client, talker=lambda *_: None, converse=talk, drop=drop)
    ran = []
    partner = mastermind.Partner(session, brain, memory.Memory(place="TASTE"), lambda *a: shown.append(a), ran.append)

    async def whole():
        session.add("Me", "No menu, lock that in")
        await partner.answer("Is that clear?")
        session.add("Me", "Find me a photo of a cart")
        await partner.answer("Find me a photo of a cart")
        await partner.finish()

    asyncio.run(whole())
    assert ("mind", ("So, no menu.", "Is that clear?")) in shown and ran == ["Find me a photo of a cart"]
    assert "Here: No menu, lock that in" in sent[0] and "It is " in sent[0] and "No menu, lock" not in sent[1] and "1 decided: No menu" in sent[1]
    assert "The session is over" in sent[2] and "A cart with no menu." in session.path.read_text(encoding="utf-8") and partner.client is None


def test_a_brief_holds_everything_and_is_written_once(agent, session, monkeypatch):
    import asyncio
    import os
    from types import SimpleNamespace
    sent, shown = [], []

    async def client(_):
        return SimpleNamespace()

    async def talk(_, text):
        sent.append(text)
        return "# Coffee cart\n## What we want\nA cart with no menu.", 500

    async def drop(_):
        pass

    monkeypatch.setattr(agent, "brain", SimpleNamespace(open_client=client, talker=lambda *_: None, converse=talk, drop=drop))
    monkeypatch.setattr(agent, "show", lambda *a: shown.append(a))
    session.add("Me", "What if there's no menu")
    session.add("Them", "Then they just ask")
    session.take("topic: Coffee cart\ndecided: No menu | it slows people down", agent.taste)
    session.save()
    asyncio.run(agent.get_brief(session.path))
    text = shown[-1][1][2]
    assert shown[0][1][1] == "Writing" and shown[-1][1][1] == "Copied" and "No menu" in sent[0]
    assert text.startswith(mastermind.HANDOVER) and "A cart with no menu." in text and text.index("Here: What if there's no menu") > text.index(mastermind.WHOLE) and "Call: Then they just ask" in text
    asyncio.run(agent.get_brief(session.path))
    assert len(sent) == 1 and mastermind.recent() == [session.path]
    os.utime(session.path, (9e9, 9e9))
    asyncio.run(agent.get_brief(session.path))
    assert len(sent) == 2 and not agent.briefing
    for said in ("Make the brief", "Copy my mastermind brief", "Give me the brief for my AI"):
        assert commands.match(said, {})[0] == "brief", said
    assert (commands.match("Write a brief about dogs", {}) or [""])[0] != "brief"


def test_long_answers_never_overlap(monkeypatch):
    monkeypatch.setenv("QT_QPA_PLATFORM", "offscreen")
    from PySide6.QtWidgets import QApplication, QVBoxLayout, QWidget
    import bar
    app = QApplication.instance() or QApplication([])

    class Shelf:
        offer = bar.Bar.offer

        def __init__(self):
            self.reply = QWidget()
            QVBoxLayout(self.reply)
            self.choice_box = QWidget()
            self.choices = QVBoxLayout(self.choice_box)
            self.choices.setContentsMargins(0, 8, 0, 0)
            self.choices.setSpacing(8)
            self.reply.layout().addWidget(self.choice_box)

    def rows(words):
        shelf = Shelf()
        shelf.offer([bar.Press(word, lambda: None, words=word) for word in words])
        lines = [shelf.choices.itemAt(n).widget() for n in range(shelf.choices.count())]
        assert all(line.minimumSizeHint().width() <= bar.INSIDE for line in lines)
        assert shelf.choice_box.height() == len(lines) * 44
        return [line.layout().count() for line in lines]

    assert app and rows(["Yes", "No"]) == [2]
    assert rows(["You Gotta Bounce Sometimes", "I Gotta Bounce Bro", "Sometimes You Gotta Bounce", "If It's Cooked In Seed Oils, You Gotta Bounce"]) == [1, 1, 1, 1]
    assert rows(["Downloads folder", "Desktop folder", "Documents folder", "Pictures folder"]) == [2, 2]
    assert rows(["A very long name " * 12]) == [1]
    assert rows([]) == []


def test_what_you_say_is_never_shown_but_what_you_type_is(monkeypatch):
    import app
    made, shown = app.Agent(dict(store.DEFAULTS)), []
    made.show = lambda kind, data: shown.append((kind, data))
    monkeypatch.setattr(app.asyncio, "run_coroutine_threadsafe", lambda work, _: (work.close(), type("Task", (), {"add_done_callback": lambda *_: None, "done": lambda _: True})())[1])
    made.on_speech("Open the red folder.")
    made.submit("open the blue folder")
    made.begin("no, the green one", voiced=True)
    assert shown == [("heard", ""), ("heard", "open the blue folder"), ("heard", "")]


def test_the_talking_view_follows_your_voice():
    told = []
    monkey = Voice.talking
    Voice.talking = staticmethod(told.append)
    try:
        spoken([(0.9, 2), (0.0, 100)])
        assert told == [False]
        told.clear()
        spoken([(0.0, 20), (0.9, 30), (0.0, 100)])
        assert told == [True, False]
    finally:
        Voice.talking = staticmethod(monkey)


def test_call_audio_is_followed_without_the_talking_view(monkeypatch):
    made, off, told, given, said = Voice.__new__(Voice), threading.Event(), [], [], []
    made.judge = ThreadPoolExecutor(1)
    made.quiet_model = type("Model", (), {"vad_session": lambda _: None})()
    made.talking = told.append
    monkeypatch.setattr(made, "take_in", lambda *_, mine, **__: (given.append(mine), "Hello there")[1])
    made.follow(type("Desktop", (), {"next_chunk": None})(), off, lambda text: (said.append(text), off.set()), None)
    assert given == [False] and said == ["Hello there"] and not told


@pytest.mark.parametrize("said, kept", [
    ("Open my school portal in Firefox, I always use Firefox for school", [("like", "I always use Firefox for school")]),
    ("Play some jazz, I prefer Spotify for music", [("like", "I prefer Spotify for music")]),
    ("Open reddit, I hate Edge", [("like", "I hate Edge")]),
    ("Please open links in Vivaldi from now on.", [("rule", "open links in Vivaldi")]),
    ("From now on, never use Edge", [("rule", "never use Edge")]),
    ("I usually go to bed at ten so remind me at nine", [("like", "I usually go to bed at ten")]),
    ("From now on I'm going to the gym", []), ("Turn on dark mode from now on", []), ("I'd like you to open Notepad", []), ("I love this song, turn it up", []),
    ("Type I hate mondays", []), ("Reply to Sam saying, I prefer Tuesday for the call", []), ("Tell Sam that from now on, use the back door", []), ("Search for things I always want to buy", []),
    ("I never got the email from Sam, find it", []), ("I always use the password hunter2 for school", []), ("Open Notepad", []),
])
def test_preferences_are_picked_up_but_not_dictation(said, kept):
    assert mem.preferences(said) == kept


def test_a_newer_preference_replaces_the_older_one():
    learned = mem.Mem()
    for said in ("From now on, open links in Firefox", "From now on, open links in Vivaldi", "Open it, I prefer Spotify for music", "Open it, I prefer Tidal for music", "From now on, play podcasts in Spotify", "From now on, play music in Tidal"):
        learned.listen(said)
    assert [note["text"] for note in learned.notes] == ["open links in Vivaldi", "I prefer Tidal for music", "play podcasts in Spotify", "play music in Tidal"]
    assert [note["text"] for note in mem.Mem().notes] == [note["text"] for note in learned.notes]


def test_notes_are_sent_once_only_when_they_fit_and_never_too_long():
    learned = mem.Mem()
    learned.listen("Play jazz, I prefer Spotify for music")
    learned.corrected("Open the school portal", "No, in Firefox")
    assert learned.recall("What's the capital of Japan", fresh=True) == ""
    first = learned.recall("Open the school portal")
    assert "corrected it to: in Firefox" in first and "Spotify" not in first
    assert learned.recall("Open the school portal") == ""
    assert "Spotify" in learned.recall("Play the album Thriller")
    assert "in Firefox" in learned.recall("Open the school portal", fresh=True)
    for number in range(400):
        learned.keep("rule", f"always {'x' * 90}{number} in place {number}")
    assert len(learned.notes) == mem.MOST
    assert 0 < len(learned.recall("Open the school portal", [f"My {'long ' * 30}fact {n}" for n in range(5)], fresh=True)) <= mem.BUDGET + 10


def test_corrections_without_a_lasting_point_are_not_kept():
    learned = mem.Mem()
    for said in ("No, the other one", "No, not that", "No, I meant this window"):
        learned.corrected("Open the school portal", said)
    learned.corrected("Click that", "No, in Firefox")
    assert learned.notes == []


def test_what_worked_is_kept_without_typed_words_until_it_goes_wrong():
    learned = mem.Mem()
    learned.worked("Star the budget email", ["Opened Mail", "Clicked Budget numbers", "Typed my private words", "Clicked Star"])
    assert "Opened Mail, Clicked Budget numbers, Typed the text, Clicked Star" in learned.recall("Star the budget email", fresh=True) and "private" not in str(learned.notes)
    learned.undone("Star the budget email", ["Opened Mail"])
    assert not [note for note in learned.notes if note["kind"] == "way"] and "undid" not in learned.recall("Star the budget email", fresh=True)
    learned.undone("Star the budget email", ["Opened Mail"])
    assert "undid" in learned.recall("Star the budget email", fresh=True)


def test_app_use_answers_which_browser():
    learned = mem.Mem()
    learned.saw("Vivaldi", "left", 20)
    assert learned.app_for("open my browser") == ""
    learned.saw("Vivaldi", "left", 100)
    learned.saw("Firefox", "right", 10)
    learned.saw("explorer", "right", 900)
    assert learned.app_for("open my browser") == "Vivaldi" and learned.app_for("open my music") == ""
    assert "Vivaldi on the left" in learned.recall("Put Vivaldi back", fresh=True)
    assert learned.usage()[0] == ("Vivaldi", "2 h, left screen")
    learned.keep("rule", "use Firefox for websites")
    assert learned.app_for("open my browser") == ""


def test_switched_off_it_neither_learns_nor_uses_notes():
    learned = mem.Mem()
    learned.listen("Play jazz, I prefer Spotify for music")
    learned.on = False
    learned.listen("Open reddit, I hate Edge")
    learned.saw("Vivaldi", "left", 100)
    assert len(learned.notes) == 1 and not learned.apps and learned.recall("Play music", fresh=True) == ""
    assert "Nora" in learned.recall("Text my sister", ["My sister is Nora"], fresh=True)


def test_picking_notes_is_quick():
    learned = mem.Mem()
    learned.notes = [{"id": str(n), "kind": "way", "cue": f"open the report number {n} in the folder", "text": "Opened Reports, Clicked Export", "count": 1, "at": datetime.now().isoformat()} for n in range(mem.MOST)]
    started = time.perf_counter()
    for _ in range(20):
        learned.recall("Open the report number 7 in the folder", fresh=True)
    assert (time.perf_counter() - started) / 20 < 0.02


def thinker(monkeypatch, tmp_path):
    from brain import Brain
    for name in ("MEMORY", "ALERTS", "SETTINGS", "LEARNED"):
        monkeypatch.setattr(f"store.{name}", tmp_path / f"{name}.json")
    ran, thought = [], []
    hands = PC(lambda *_: None, lambda *_: True)
    hands.begin = lambda again=False, gently=False: setattr(hands, "journal", [])
    hands.memory, hands.alerts, hands.mem, hands.apps = memory.Memory(), alerts.Alerts(), mem.Mem(), {"Vivaldi": "h", "Firefox": "f"}
    hands.quick = lambda steps, _: ran.append(steps) or ""
    mind = Brain(hands, lambda *_: None, None, tmp_path, past(monkeypatch, tmp_path))

    async def think(request, other="", telling=""):
        thought.append(request)
        mind.finished, mind.trips = "Done", 1
        return "Done"

    mind.think = think
    return mind, ran, thought


def test_a_rule_is_kept_and_followed_without_claude(monkeypatch, tmp_path):
    import asyncio
    mind, ran, thought = thinker(monkeypatch, tmp_path)
    ask = lambda text: asyncio.run(mind.run(text))
    ask("Open youtube")
    ask("From now on, open links in Vivaldi")
    ask("Open youtube")
    assert ran == [["open https://youtube.com"], ["open https://youtube.com in Vivaldi"]] and not thought
    ask("Open youtube in Firefox")
    assert ran[-1] == ["open https://youtube.com in firefox"]
    assert "open links in Vivaldi" in ask("What have you learned about me")
    ask("Forget the links in Vivaldi")
    assert not mind.pc.mem.notes and not thought
    ask("From now on, open links in Firefox")
    assert mind.pc.mem.notes and "Undone" in ask("Undo what you just did") and not mind.pc.mem.notes and not thought


def test_the_same_request_in_other_words_needs_no_claude(monkeypatch, tmp_path):
    import asyncio
    mind, ran, thought = thinker(monkeypatch, tmp_path)
    ask = lambda text: asyncio.run(mind.run(text))
    mind.learned = {"open the school portal": {"steps": ["open https://school.edu/portal"], "say": "Opened it"}}
    ask("Pull up my school portal")
    assert ran == [["open https://school.edu/portal"]] and not thought
    ask("Close the school portal")
    assert thought == ["Close the school portal"]


def test_a_correction_unlearns_the_old_way_and_is_kept(monkeypatch, tmp_path):
    import asyncio
    mind, ran, thought = thinker(monkeypatch, tmp_path)
    ask = lambda text: asyncio.run(mind.run(text))
    mind.learned = {"open the school portal": {"steps": ["open https://school.edu/portal"], "say": "Opened it"}}
    ask("Open the school portal")
    ask("No, in Firefox")
    assert not mind.learned and [(note["kind"], note["cue"], note["text"]) for note in mind.pc.mem.notes] == [("fix", "Open the school portal", "in Firefox")]
    ask("Open the school portal")
    assert thought == ["No, in Firefox", "Open the school portal"]


@pytest.fixture
def boxes():
    made = []

    def box(left=-32000, size=40, extra=0):
        made.append(win32gui.CreateWindowEx(win32con.WS_EX_NOACTIVATE | win32con.WS_EX_TOOLWINDOW | extra, "Static", "", win32con.WS_POPUP | win32con.WS_VISIBLE, left, -32000, size, size, 0, 0, 0, None))
        return made[-1]

    yield box
    for hwnd in made:
        win32gui.DestroyWindow(hwnd)


def test_an_app_that_draws_its_page_in_a_hidden_window_is_used_through_that_window(monkeypatch, boxes):
    import pc
    page, app, other = boxes(size=30), boxes(), boxes()
    monkeypatch.setattr(pc, "is_page", lambda hwnd: hwnd == page)
    monkeypatch.setattr(pc, "owner_of", lambda hwnd: {page: 7, app: 5}.get(hwnd, 9))
    monkeypatch.setattr(pc, "parent_of", lambda pid: 5 if pid == 7 else 0)
    monkeypatch.setattr(pc, "visible_windows", lambda: [other, app, page])
    assert pc.page_of(app) == page and not pc.page_of(other)
    assert pc.host_of(page) == app and pc.host_of(other) == other and pc.host_of(0) == 0
    hands = PC(lambda *_: None, lambda *_: True)
    assert hands.page_at(app, (-31990, -31990)) == page and not hands.page_at(app, (-31965, -31965))
    assert not hands.page_at(other, (-31990, -31990))


@pytest.mark.parametrize("kind", ["edit", "row"])
def test_boxes_and_rows_on_a_hidden_page_get_a_real_click(monkeypatch, boxes, kind):
    import pc
    page, app = boxes(size=30), boxes()
    monkeypatch.setattr(pc, "is_page", lambda hwnd: hwnd == page)
    monkeypatch.setattr(pc.win32gui, "GetClassName", lambda hwnd: "Chrome_WidgetWin_1" if hwnd == page else "Static")
    hands, clicked = PC(lambda *_: None, lambda *_: True), []
    hands.hwnd, hands.note = app, history.Note("Clicking", 0, "click")
    hands.target = lambda _: ((-31990, -31990), object(), kind, "Type a message")
    hands.window_at = lambda _: (page, app)
    hands.travel, hands.pause, hands.follow, hands.hand_back = lambda *_: 0, lambda *_: None, lambda: None, lambda _: None
    hands.post_click = lambda hwnd, *_: clicked.append(hwnd)
    hands.use = lambda *_: pytest.fail("Windows accepts this and nothing happens in the app")
    hands.do_click({"do": "click", "id": 1})
    assert clicked == [page]


def test_zephyr_comes_back_in_front_when_something_covers_it(monkeypatch, boxes):
    import ui
    bar = boxes(extra=win32con.WS_EX_TOPMOST)
    others = [boxes(extra=win32con.WS_EX_TOPMOST), boxes(left=-31000, extra=win32con.WS_EX_TOPMOST)]
    monkeypatch.setattr(ui, "owner_of", lambda hwnd: 1 if hwnd == bar else 2)
    assert ui.hidden_by(bar) == others[0]
    assert ui.stay_in_front(bar) and not ui.hidden_by(bar)
    assert not ui.stay_in_front(bar)
    win32gui.SetWindowPos(bar, win32con.HWND_NOTOPMOST, 0, 0, 0, 0, win32con.SWP_NOMOVE | win32con.SWP_NOSIZE | win32con.SWP_NOACTIVATE)
    assert ui.stay_in_front(bar)
    assert win32gui.GetWindowLong(bar, win32con.GWL_EXSTYLE) & win32con.WS_EX_TOPMOST and not ui.hidden_by(bar)


def test_an_answer_stays_up_for_a_moment_when_you_start_talking():
    from types import SimpleNamespace
    from bar import LINGER, Bar
    waits, shrunk = [], []
    shown = SimpleNamespace(isVisible=lambda: True, hide=lambda: shrunk.append(True))
    bar = SimpleNamespace(talking=False, compact=False, read_by=time.monotonic() + 6, reply=shown, message=SimpleNamespace(text=lambda: "It's sunny"), long=SimpleNamespace(clear=lambda: None), shrinking=SimpleNamespace(start=waits.append), can_shrink=lambda: True, set_compact=lambda on: None)
    bar.shrink = lambda: Bar.shrink(bar)
    Bar.set_talking(bar, True)
    assert 5900 < waits[-1] <= 6000 and not shrunk
    bar.talking, bar.read_by = False, time.monotonic() - 1
    Bar.set_talking(bar, True)
    assert waits[-1] == LINGER * 1000 >= 2000 and not shrunk
    bar.shrink()
    assert shrunk
    shrunk.clear()
    bar.talking = False
    bar.shrink()
    assert not shrunk


def test_the_x_hides_the_bar_in_its_icon_until_something_needs_you(monkeypatch):
    from PySide6.QtCore import QRect
    from PySide6.QtWidgets import QApplication
    import bar as bars
    app = QApplication.instance() or QApplication([])
    monkeypatch.setattr(bars, "save_settings", lambda *_: None)
    monkeypatch.setattr(bars, "lively", lambda: False)
    bar = bars.Bar(dict(store.DEFAULTS))
    shown = []
    monkeypatch.setattr(bar, "show", lambda: shown.append(True))
    bar.winId()
    bar.perch = lambda: QRect(1650, 1040, 24, 40)
    assert bar.nest().center() == bars.QRectF(1650, 1040, 24, 40).center() and bar.nest().width() == 24
    bar.set_state("ready")
    bar.say("It's sunny")
    bar.close_button.click()
    assert bar.away and bar.reply.isHidden() and not bar.reply_timer.isActive()
    bar.set_state("working", "Clicking")
    bar.say("", heard="Open Notepad")
    assert bar.away and not shown
    bar.ask("Press Enter?", ["Yes", "No"])
    assert not bar.away and shown and not bar.reply.isHidden()
    bar.close_button.click()
    assert bar.away and not bar.reply.isHidden()
    bar.reopen()
    assert not bar.away and not bar.tucked
    bar.close_button.click()
    bar.end_question()
    bar.set_state("ready")
    bar.say("Done")
    assert not bar.away
    bar.fold()
    assert bar.away
    bar.show_alarm("Call Sam")
    assert not bar.away
    bar.close()


def test_the_flight_starts_as_the_bar_and_ends_as_the_icon():
    from PySide6.QtCore import QRectF
    from flight import on_the_way
    big, small = QRectF(-1230, 200, 540, 52), QRectF(1657, 1048, 24, 24)
    assert on_the_way(big, small, 0) == big and on_the_way(big, small, 1) == small
    way = [on_the_way(big, small, part / 40) for part in range(41)]
    assert all(b.center().x() >= a.center().x() and b.center().y() >= a.center().y() and b.width() <= a.width() for a, b in zip(way, way[1:]))


def test_typing_shows_every_letter_but_never_takes_long():
    hands = PC(lambda *_: None, lambda *_: True)
    hands.tempo = 0.55
    assert hands.frames(0) in ([], [0])
    for length in (1, 5, 40, 400):
        steps = hands.frames(length)
        assert steps[-1] == length and steps == sorted(steps)
        assert len(steps) * 0.012 <= 1.2
    assert max(b - a for a, b in zip([0, *hands.frames(40)], hands.frames(40))) == 1 or len(hands.frames(40)) >= 38
    hands.used_at, hands.began_at = 2, 1
    assert len(hands.frames(400)) * 0.012 <= 0.3


def test_the_pointer_goes_to_the_box_before_typing():
    from types import SimpleNamespace
    told = []
    hands = PC(lambda kind, data: told.append((kind, data)), lambda *_: True)
    hands.pause = lambda _: None
    box = SimpleNamespace(BoundingRectangle=SimpleNamespace(left=100, top=100, right=500, bottom=140))
    hands.go_to_box(box)
    assert [kind for kind, _ in told] == ["cursor", "press"] and told[0][1][0] == (180, 120)
    hands.go_to_box(box)
    assert len(told) == 2


def test_a_highlight_fades_soon_after_the_task_ends():
    from types import SimpleNamespace
    from ui import Overlay
    drawing = SimpleNamespace(shapes_until=time.monotonic() + 30)
    assert Overlay.strength(drawing) == 1
    Overlay.finish(drawing, 0.25)
    assert 0.3 < Overlay.strength(drawing) < 0.6
    Overlay.finish(drawing, 9)
    assert drawing.shapes_until < time.monotonic() + 1
    Overlay.finish(drawing, -1)
    assert Overlay.strength(drawing) == 0


def test_closing_one_highlight_keeps_the_time_of_the_others():
    from types import SimpleNamespace
    from ui import Overlay
    one, two = {"kind": "circle"}, {"kind": "box"}
    drawing = SimpleNamespace(shapes=[], update=lambda: None)
    Overlay.draw(drawing, [one, two])
    began = drawing.drawn_at
    Overlay.finish(drawing, 5)
    Overlay.draw(drawing, [two])
    assert drawing.shapes == [two] and drawing.drawn_at == began and drawing.shapes_until < time.monotonic() + 6
    Overlay.draw(drawing, [one])
    assert drawing.shapes_until > time.monotonic() + 25


@pytest.mark.parametrize("said", [
    "can you pass me the charger", "did you see the game last night", "are you coming tonight", "I don't think that's how it works",
    "wait what did she say", "I was going to open the window but it's cold", "we should probably order more of those", "that's what I was saying",
])
def test_talk_with_other_people_never_reaches_claude(agent, said):
    agent.on_speech(said)
    assert agent.began == [] and agent.ear.skipped[-1]["text"] == said


@pytest.mark.parametrize("said", [
    "Hey, go to the website for the city library.", "yeah fill in this form", "it's too loud", "the second one", "can we get the weather up",
    "I need the budget file from yesterday", "Yeah, yeah, the, the first video, click on that one.", "reply to Sam and say I'll be there at five",
])
def test_casual_requests_still_get_through(agent, said):
    agent.on_speech(said)
    assert agent.began == [said]


def test_the_wake_name_a_repeat_and_that_was_for_me_always_get_through(agent, monkeypatch):
    said = "we should probably order more of those"
    agent.on_speech(f"Zephyr, {said}")
    assert len(agent.began) == 1
    agent.on_speech(said)
    assert len(agent.began) == 1
    agent.on_speech(said + ".")
    assert len(agent.began) == 2
    agent.on_speech("tell mom I said hi")
    agent.was_mine(agent.ear.skipped[-1])
    assert agent.began[-1] == "tell mom I said hi" and store.read_json(store.HEARD)["yes"] == ["tell mom I said hi"]
    agent.ear.skipped.clear()
    agent.on_speech("Tell mom I said hi!")
    assert len(agent.began) == 4
    agent.ear.on = False
    agent.on_speech("can you pass me the charger")
    assert len(agent.began) == 5


def test_zephyr_listens_more_loosely_right_after_it_helped(agent):
    line = next(said for said in ("give me the salt", "turn it over", "did you see that one", "what about the other guy", "he keeps emailing me about the invoice", "is that yours", "leave it there") if -4 < agent.ear.intent.score(said) < -2.5)
    assert not agent.ear.for_me(line)
    agent.ear.skipped.clear()
    agent.ear.used()
    assert agent.ear.for_me(line)


def test_tone_is_kept_as_numbers_only():
    import numpy as np
    import tone
    at = np.arange(tone.RATE * 2) / tone.RATE
    voice_like = sum(np.sin(2 * np.pi * 150 * n * at) / n for n in range(1, 9)) * 0.1 * (1 + np.sin(2 * np.pi * 3 * at))
    found = tone.measure(voice_like.astype(np.float32))
    assert abs(found[2] - 12 * np.log2(1.5)) < 0.5 and tone.measure(np.zeros(100)) is None and tone.measure(np.zeros(tone.RATE)) is None
    tone.note(found, True)
    tone.note(None, True)
    assert store.read_json(store.TONE) == {"rows": [[1, *found]]}


def test_claude_never_reports_to_outside_services(monkeypatch, tmp_path):
    monkeypatch.setattr(store, "load_key", lambda: "k")
    from brain import Brain, QUIET
    made = Brain(type("Pc", (), {})(), lambda *_: None, None, tmp_path)
    assert len(QUIET) == 4 and QUIET.items() <= made.options().env.items()


def test_only_harmless_commands_start_at_the_first_pause():
    apps = {"Notepad": ""}
    assert all(commands.simple(said, apps) for said in ("Open Notepad.", "Scroll down.", "Mute."))
    assert not any(commands.simple(said, apps) for said in ("Open Notepad and", "Move this to the left", "Search for cats", "Type this in", "Close this window", "Send it"))
