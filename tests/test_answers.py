from types import SimpleNamespace

import pytest

import store


@pytest.fixture
def agent(monkeypatch):
    import app
    made = app.Agent(dict(store.DEFAULTS))
    made.began, made.is_busy, made.job = [], True, SimpleNamespace(replaced=False, story=["message Dana"], notes=[], pending="", quiet=False)
    monkeypatch.setattr(made, "busy", lambda: made.is_busy)
    monkeypatch.setattr(made, "begin", lambda text, spoken=False, other="", earlier=None, **_: made.began.append((text, earlier and earlier.pending)))
    monkeypatch.setattr(made, "halt", lambda *_: made.answer(""))
    return made


def asks(agent, about, options, deciding=False):
    agent.answered.clear()
    agent.reply, agent.options, agent.about, agent.deciding = None, options, about, deciding
    agent.question.set()


@pytest.mark.parametrize("said", [
    "No, no, no, move it to the middle of my screen.", "The middle of my screen.", "Neither, just put it in the center.", "Not the left one.", "What do you mean by main?", "Can you put it at the bottom instead?", "I want it in the middle of the main monitor, lower down.",
])
def test_a_choice_can_be_answered_in_your_own_words(agent, said):
    asks(agent, "Which monitor should I move Zephyr to?", ["Left monitor", "Main monitor"])
    agent.on_speech(said)
    assert agent.answered.is_set() and agent.reply.startswith(said)


@pytest.mark.parametrize("said, reply", [("The left one", "Left monitor"), ("Main monitor please", "Main monitor"), ("The second one", "Main monitor")])
def test_picking_a_choice_still_works(agent, said, reply):
    asks(agent, "Which monitor?", ["Left monitor", "Main monitor"])
    agent.on_speech(said)
    assert agent.reply == reply


@pytest.mark.parametrize("said", ["So I told her we could meet on Tuesday after the game.", "I'm so tired.", "Um.", "They were saying the food there was really not that great honestly."])
def test_chatter_does_not_answer_a_choice(agent, said):
    asks(agent, "Which monitor?", ["Left monitor", "Main monitor"])
    agent.on_speech(said)
    assert not agent.answered.is_set()


@pytest.mark.parametrize("said", ["Who is it going to?", "Make it a bit friendlier.", "No, say Tuesday instead.", "Change Monday to Tuesday."])
def test_talking_over_a_yes_or_no_never_says_yes(agent, said):
    asks(agent, "Press Enter in Slack? See you Monday", ["Yes", "No"], deciding=True)
    agent.on_speech(said)
    assert agent.reply == "" and agent.began == [(said, "Press Enter in Slack? See you Monday")]


def test_typed_answers_are_understood_too(agent):
    asks(agent, "Press Enter in Slack?", ["Yes", "No"], deciding=True)
    agent.write_answer("make it shorter")
    assert agent.began and agent.reply == ""
    asks(agent, "Press Enter in Slack?", ["Yes", "No"], deciding=True)
    agent.write_answer("Yes")
    assert agent.reply == "Yes"
