import asyncio
import time
from types import SimpleNamespace

import pytest

import brain
import pc
from flow import Preview
from pc import PC, Element

OPEN = {1: ("chrome.exe", "Reports - Helium"), 2: ("t3 code (nightly).exe", "Garden / watering plan"), 3: ("notepad.exe", "notes - Notepad"), 4: ("windowsterminal.exe", "PowerShell")}


def box(name, kind="edit", state=""):
    return Element(kind, name, "", state, (0, 0, 200, 30), None)


@pytest.fixture
def hands(monkeypatch):
    made = PC(lambda *_: None, lambda *_: True)
    made.apps, made.hwnd, made.elements, made.open = {"T3 Code (Nightly)": "", "Notepad": "", "Google Chrome": ""}, 1, {}, dict(OPEN)
    monkeypatch.setattr(pc, "windows", lambda: list(made.open))
    monkeypatch.setattr(pc, "exe_of", lambda hwnd: made.open[hwnd][0])
    monkeypatch.setattr(pc.win32gui, "GetWindowText", lambda hwnd: made.open[hwnd][1])
    monkeypatch.setattr(pc.win32gui, "GetClassName", lambda hwnd: "Window")
    monkeypatch.setattr(pc.monitors, "monitors", lambda: [None])
    return made


def test_open_windows_are_listed_with_the_app_they_belong_to(hands):
    assert hands.others() == ["T3 Code: Garden / watering plan", "notes - Notepad", "Terminal: PowerShell"]
    assert hands.windows_named("T3 Code: Garden / watering plan") == hands.windows_named("T3 Code") == hands.windows_named("watering plan") == [2]
    hands.hwnd = 2
    assert hands.others()[0] == "Reports - Helium"


def test_short_spoken_button_request_finishes_locally(hands):
    mind = brain.Brain(hands, lambda *_: None, lambda *_: None)
    hands.speech_start = time.monotonic(), 1, OPEN[1][1], (0, 0)
    hands.shield.begin("Click cancel")
    hands.quick_click = lambda target, start, claim: target == "cancel" and start == hands.speech_start and claim()
    assert asyncio.run(mind.answer("Click cancel")) == "Clicked cancel"
    assert hands.journal[-1].kind == "safe" and "cancel" in hands.journal[-1].what


def test_no_early_click_on_a_stale_hidden_or_unrelated_target(hands, monkeypatch):
    hands.front = lambda: 1
    hands.foreign = lambda _: True
    item = SimpleNamespace(CurrentIsEnabled=True, CurrentIsOffscreen=False, CurrentName="Cancel",
                           CurrentBoundingRectangle=SimpleNamespace(left=1, top=2, right=20, bottom=30))
    hands.quick_target = lambda *_: item
    monkeypatch.setattr(pc.win32gui, "WindowFromPoint", lambda _: 2)
    monkeypatch.setattr(pc.win32gui, "GetAncestor", lambda hwnd, _: hwnd)
    monkeypatch.setattr(pc, "host_of", lambda hwnd: hwnd)
    for age, hwnd, title in [(0, 1, OPEN[1][1]), (0, 2, "Other"), (0, 1, "Payment"), (10, 1, "Old")]:
        start = time.monotonic() - age, hwnd, title, (0, 0)
        assert not hands.quick_click("cancel", start, lambda: pytest.fail("Should not claim this click"))


@pytest.fixture
def routine(hands):
    hands.keys, hands.prompts = [], []
    hands.guard = lambda: hands.hwnd
    hands.follow = lambda: None
    hands.pause = lambda _: None
    hands.press = lambda codes: hands.keys.append(codes)
    hands.confirm = lambda what, detail: hands.prompts.append(what) or False

    def start(words):
        hands.routine = pc.commands.routine(words)
        hands.shield.begin(words)
        return hands

    return start


@pytest.mark.parametrize("words", ["Delete the SoundCloud tab", "Yeah, just close the tab on my left", "Can you close the one on the left side?", "Remove that tab"])
def test_requested_browser_close_skips_prompt_and_retains_undo(routine, words):
    hands = routine(words)
    assert pc.commands.meant(words) == "request"
    hands.carry_out(pc.parse_step("key ctrl+w"))
    assert hands.keys == [[17, 87]] and not hands.prompts
    assert hands.note.kind == "sure" and hands.note.back
    assert not hands.routine


def test_bulk_tab_close_does_not_repeat_prompts(routine):
    hands = routine("Close all the tabs on the right")
    for _ in range(3):
        hands.carry_out(pc.parse_step("key ctrl+w"))
    assert len(hands.keys) == 3 and not hands.prompts
    hands.alive = lambda _: True
    hands.begin(again=True)
    assert not hands.routine


def test_a_browser_tab_title_is_not_an_action_button(routine, monkeypatch):
    hands = routine("Close the Order tab")
    hands.target = lambda _: ((5, 5), object(), "tab", "Order")
    hands.window_at = lambda _: (1, 1)
    hands.front = lambda: 1
    hands.hand_back = lambda _: None
    hands.travel = lambda _: 0
    hands.use = lambda item, kind, count: True
    monkeypatch.setattr(pc, "is_page", lambda _: False)
    hands.carry_out({"do": "click", "id": 1})
    assert not hands.prompts
    hands.target = lambda _: ((5, 5), object(), "button", "Order")
    with pytest.raises(PermissionError):
        hands.carry_out({"do": "click", "id": 2})
    assert len(hands.prompts) == 1


def test_delete_current_tab_runs_locally_from_a_direct_request(hands, routine, monkeypatch, tmp_path):
    hands.front = lambda: 1
    hands.begin = lambda *_: None
    hands.routine = ""
    monkeypatch.setattr(brain, "exe_of", pc.exe_of)
    mind = brain.Brain(hands, lambda *_: None, None, tmp_path)
    async def unexpected(*args, **kwargs):
        pytest.fail("A simple close shouldn't need a model call")
    mind.think = unexpected
    result = asyncio.run(mind.run("Delete this tab", job=SimpleNamespace(direct=True)))
    assert result == "Closed the tab" and hands.keys == [[17, 87]] and not hands.prompts


@pytest.mark.parametrize("request_text,shortcut", [("Save this page", "ctrl+s"), ("Bookmark this page", "ctrl+d"), ("Close the browser window", "alt+f4")])
def test_matching_routine_actions_skip_confirmation(routine, request_text, shortcut):
    hands = routine(request_text)
    hands.carry_out(pc.parse_step("key " + shortcut))
    assert hands.keys == [pc.parse_keys(shortcut)] and not hands.prompts


def test_requested_search_enter_is_not_a_message(routine):
    hands = routine("Search for music on Instagram")
    hands.open[1] = ("chrome.exe", "Instagram")
    hands.field_name = lambda _: "Search"
    hands.carry_out(pc.parse_step("key enter"))
    assert hands.keys == [[13]] and not hands.prompts
    hands.field_name = lambda _: "Message @Dana"
    assert not hands.routine_key(1, "enter")


@pytest.mark.parametrize("condition", ["careful", "tricky", "different app", "different action", "negated"])
def test_tab_permission_cannot_authorize_an_unrelated_action(routine, condition):
    hands = routine("Don't close the tab" if condition == "negated" else "Close the second tab")
    hands.kit.careful = condition == "careful"
    hands.shield.tricky = condition == "tricky"
    if condition == "different app":
        hands.hwnd = 4
    with pytest.raises(PermissionError):
        hands.carry_out(pc.parse_step("key delete" if condition == "different action" else "key ctrl+w"))
    assert hands.prompts and not hands.keys


def test_complaining_about_prompts_does_not_close_a_tab(routine):
    words = "Yeah, when I'm telling you to close tabs, why are you asking me?"
    hands = routine(words)
    hands.explaining = pc.commands.permission_question(words)
    assert not hands.routine
    for step in ("click 1", "key ctrl+w"):
        with pytest.raises(PermissionError, match="without taking action"):
            hands.carry_out(pc.parse_step(step))
    assert not hands.keys and not hands.prompts


def test_context_follows_pointer_and_selection_without_copying_drafts(hands):
    hands.speech_start = time.monotonic(), 1, OPEN[1][1], (20, 10)
    pairs = [(1, box("Page", "document")), (2, box("Send", "button")), (3, box("Message @Dana", state=" (focused)")._replace(value="private draft", rect=(80, 30, 100, 60))), (4, box("Reports", "tab", " (selected)"))]
    scene = hands.scene(pairs, "Browser")
    assert "pointer at speech start: 2 Send" in scene and "focused: edit Message @Dana" in scene and "selected: tab Reports" in scene
    assert "private draft" not in hands.last_scene[1]
    hands.alive = lambda _: True
    hands.begin(again=True)
    assert "Reports" in hands.previous_scene
    hands.last_scene = time.monotonic() - 120, "old screen"
    hands.begin(again=True)
    assert not hands.previous_scene
    hands.kit.careful = True
    assert not hands.scene(pairs, "Browser") and not hands.last_scene


def test_speech_pointer_is_not_reused_after_a_tab_change(hands):
    hands.speech_start = time.monotonic(), 1, "Other page", (20, 10)
    scene = hands.scene([(1, box("Delete", "button"))], "Browser")
    assert "Other page" in scene and "Delete" not in scene


def test_live_context_is_bounded_and_preparation_does_not_act(hands):
    preview = Preview(hands)
    preview.words = "Open Notepad"
    states = iter(["first", "second", "second", "third", "fourth"])
    hands.observe = lambda: next(states)
    calls = []
    preview.stopped.wait = lambda _: calls.append(True) or (len(calls) == 5 and preview.stopped.set())
    preview.observe()
    changes, plan = preview.finish("Open Notepad.")
    assert changes == ("second", "third", "fourth")
    assert plan.app == "Notepad" and not hands.journal
    assert preview.finish("Open Calculator")[1] is None
    plan.at -= 7
    assert preview.finish("Open Notepad")[1] is None
    assert hands.predict("send it") is None and hands.predict("delete my photos") is None
    assert hands.predict("Open Notepad and then scroll down").found[1] == ["open Notepad", "scroll 6"]


def tab_item(name, selected=False):
    return SimpleNamespace(CurrentName=name, GetCurrentPropertyValue=lambda _: selected,
                           CurrentIsOffscreen=False, CurrentIsEnabled=True,
                           CurrentBoundingRectangle=SimpleNamespace(left=30, top=10, right=140, bottom=40))


@pytest.mark.parametrize("label,identity,ok", [
    ("Notepad, System, Press right to switch preview", "PP\ue000Notepad\ue001", True),
    ("Notepad++, App", "PPNotepad++", False),
    ("Notepad, App", "C:/Downloads/Notepad", False),
    ("Notepad, Web", "PPNotepad", False),
])
def test_search_requires_an_exact_installed_application(label, identity, ok):
    item = SimpleNamespace(CurrentAutomationId=identity, CurrentName=label)
    assert PC.app_result(item, "Notepad") == ok


def test_click_rechecks_the_window_after_moving(hands):
    hands.front = lambda: 2
    hands.pause = lambda _: None
    hands.use = lambda *_: pytest.fail("Wrong window")
    assert not hands.tap_control(tab_item("Send"), 1)


@pytest.mark.parametrize("switched", [False, True])
def test_visible_web_navigation_checks_the_address_before_enter(hands, switched):
    field = tab_item("Address and search bar")
    field.CurrentIsPassword, field.CurrentHasKeyboardFocus = False, True
    events = []
    def fill(url):
        events.append(url)
        field.CurrentHasKeyboardFocus = not switched
        field.CurrentValue = url
    field.SetValue = fill
    field.QueryInterface = lambda _: field
    field.GetCurrentPattern = lambda _: field
    hands.front = lambda: 1
    hands.pause = lambda _: None
    hands.browser_button = lambda *_: events.append("new tab") or True
    hands.browser_parts = lambda *_: [field]
    hands.use = lambda item, kind, _: events.append(kind) or True
    hands.press = lambda keys, verify: events.append(keys) if verify() else pytest.fail("Wrong field")
    if switched:
        with pytest.raises(RuntimeError, match="address bar"):
            hands.visit(1, "https://example.org")
    else:
        hands.visit(1, "https://example.org")
    assert events == ["new tab", "edit", "https://example.org"] + ([] if switched else [[13]])


def test_reuse_an_open_app_before_searching(hands):
    hands.front = lambda: 1
    hands.through_search = lambda *_: pytest.fail("Already open")
    clicked = []
    hands.activate_window = lambda hwnd: clicked.append(hwnd) or True
    hands.do_open({"text": "Notepad"})
    assert clicked == [3] and hands.hwnd == 3


def test_no_blind_launch_if_search_cannot_verify_the_result(hands, monkeypatch):
    hands.front = lambda: 1
    hands.open.pop(3)
    hands.through_search = lambda *_: False
    monkeypatch.setattr(pc.os, "startfile", lambda *_: pytest.fail("Blind launch"))
    with pytest.raises(ValueError, match="Search result"):
        hands.do_open({"text": "Notepad"})


def test_continuous_scroll_requires_a_request_and_stops_on_new_window(hands):
    hands.guard = lambda: 3
    hands.front = lambda: 3
    with pytest.raises(PermissionError):
        hands.do_autoscroll({})
    hands.shield.begin("Go to my feed and start doom scrolling")
    hands.pause = lambda _: setattr(hands, "front", lambda: 1)
    events = []
    hands.do_scroll = events.append
    hands.perform(pc.parse_step("autoscroll"))
    assert events == [{"amount": 3, "owner": 3}]
    assert pc.commands.stopping("stop scrolling") == ""
    assert pc.commands.match("keep scrolling", {})[1] == ["autoscroll"]


def test_prediction_prioritizes_matching_tab_but_rechecks_location(hands, monkeypatch):
    hands.open[7] = ("firefox.exe", "video")
    hands.activate_window = lambda hwnd: hwnd == 7
    tab = tab_item("Video - YouTube", True)
    hands.browser_tabs = lambda h, _: [tab] if h == 7 else []
    plan = hands.predict("go to YouTube")
    assert plan.tab == 7 and not hands.journal
    hands.plan = plan
    checked = []
    hands.pause = lambda _: None
    monkeypatch.setattr(pc.win32gui, "IsIconic", lambda _: False)
    hands.scan = lambda h: checked.append(h) or {1: box("Page", "document")._replace(value="https://example.org/")}
    assert not hands.reuse_tab("https://youtube.com", "") and checked == [7]


@pytest.mark.parametrize("name,host", [("Music - YouTube", "www.youtube.com"), ("Inbox - Gmail", "mail.google.com"), ("Instagram", "www.instagram.com")])
def test_open_uses_an_existing_tab_and_checks_the_site(hands, monkeypatch, name, host):
    tab = tab_item(name)
    hands.browser_tabs = lambda *_: [tab]
    hands.front = lambda: 1
    hands.default_browser = lambda: "chrome.exe"
    hands.pause = hands.glide_to = lambda _: None
    hands.scan = lambda _: {1: box("Page", "document")._replace(value=f"https://{host}/watch?v=123")}
    selected, trail = [], []
    hands.show = lambda kind, data: trail.append((kind, data))
    hands.use = lambda t, kind, n: selected.append(t) or True
    monkeypatch.setattr(pc.win32gui, "IsIconic", lambda _: False)
    monkeypatch.setattr(pc.os, "startfile", lambda *_args, **_kwargs: pytest.fail("duplicate tab"))
    hands.do_open({"text": "https://" + host.removeprefix("www.")})
    assert selected == [tab] and hands.hwnd == 1
    assert [kind for kind, _ in trail][:2] == ["cursor", "press"]


def test_reuse_respects_browser_new_tab_deep_link_and_wrong_host(hands, monkeypatch):
    taken = []
    hands.front = lambda: 1
    tab = tab_item("YouTube")
    current = tab_item("Reports", True)
    hands.browser_tabs = lambda *_: [current, tab]
    hands.use = lambda item, *_: taken.append(item) or True
    hands.pause = lambda _: None
    hands.scan = lambda _: {1: box("Page", "document")._replace(value="https://youtube.com.example.org/")}
    monkeypatch.setattr(pc.win32gui, "IsIconic", lambda _: False)
    assert not hands.reuse_tab("https://youtube.com/results?search_query=x", "")
    assert not hands.reuse_tab("https://youtube.com", "firefox.exe")
    hands.shield.begin("Open YouTube in a new tab")
    assert not hands.reuse_tab("https://youtube.com", "") and not taken
    hands.shield.begin("Go to YouTube")
    assert not hands.reuse_tab("https://youtube.com", "") and taken == [tab, current]


@pytest.mark.parametrize("said", ["Yeah, type this in", "write that in for me", "okay put this in, what's next", "paste it"])
def test_the_place_to_type_is_worked_out_on_the_pc(hands, said):
    assert hands.goes_to(said) == "T3 Code"
    hands.elements = {1: box("Search")}
    assert hands.goes_to(said) == "T3 Code"
    hands.elements = {1: box("Your name")}
    assert hands.goes_to(said) == ""


def test_the_last_window_typed_in_wins_until_it_is_old_or_closed(hands):
    hands.wrote = 3, "milk", time.monotonic()
    assert hands.goes_to("type this in") == "Notepad"
    hands.wrote = 3, "milk", time.monotonic() - 3600
    assert hands.goes_to("type this in") == "T3 Code"
    hands.wrote = 9, "milk", time.monotonic()
    assert hands.goes_to("type this in") == "T3 Code"
    hands.wrote = 4, "dir", time.monotonic()
    assert hands.goes_to("type this in") == "T3 Code"


def test_no_place_is_guessed_between_two_chats_or_for_other_requests(hands):
    assert hands.goes_to("what does this say") == ""
    hands.open[5] = "slack.exe", "general"
    assert hands.goes_to("type this in") == ""


class Field:
    def __init__(self):
        self.focused = 0

    def SetFocus(self):
        self.focused += 1


@pytest.mark.parametrize("hwnd, kind, names, taken", [(2, 50030, ["Ask anything", "Search threads"], 1), (2, 50004, ["Ask anything"], 0), (2, 50030, ["Ask anything", "Notes"], 0), (1, 50030, ["Ask anything"], 0)])
def test_the_cursor_goes_to_the_only_message_box(hands, monkeypatch, hwnd, kind, names, taken):
    field = Field()
    monkeypatch.setattr(pc.auto, "GetFocusedControl", lambda: type("Focused", (), {"ControlType": kind})())
    hands.scan = lambda _: {name: box(name)._replace(item=field) for name in names}
    hands.await_focus = lambda _: None
    hands.find_box(hwnd)
    assert field.focused == taken


def test_claude_is_told_where_to_type(hands, tmp_path):
    import asyncio
    made = brain.Brain(hands, lambda *_: None, lambda *_: "", tmp_path)

    async def sent(said, **more):
        return [part async for part in made.message(said, [{"type": "text", "text": "Window: Reports"}], **more)][0]["message"]["content"][0]["text"]

    assert "If they name no place, type it in T3 Code." in asyncio.run(sent("yeah type this in"))
    assert "name no place" not in asyncio.run(sent("scroll down"))
    assert "name no place" not in asyncio.run(sent("type this in", telling="Undo it"))
