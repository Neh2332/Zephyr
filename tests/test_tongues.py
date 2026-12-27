import types
from concurrent.futures import ThreadPoolExecutor

import commands
import pytest
import store
import tongues
import voice


@pytest.fixture
def speaking():
    yield lambda name: setattr(tongues, "now", name)
    tongues.now = "English"


@pytest.mark.parametrize("name", list(tongues.ANSWERS))
def test_yes_no_and_stop_work_in_each_language(speaking, name):
    speaking(name)
    yes, no, stop = tongues.ANSWERS[name]
    assert all(commands.verdict(f"{word}.") == "yes" for word in yes.split("|"))
    assert all(commands.verdict(word) == "no" for word in no.split("|"))
    assert all(commands.stopping(f"{word}!") == "" for word in stop.split("|"))


def test_a_longer_sentence_is_not_an_answer(speaking):
    speaking("Spanish")
    assert commands.verdict("sí pero cambia el asunto") == "" and commands.stopping("para mañana abre el correo") is None


def test_other_languages_do_nothing_in_english():
    assert commands.verdict("oui") == "" and commands.stopping("para") is None


def test_every_language_is_offered_and_has_its_words():
    assert set(tongues.ANSWERS) == set(tongues.NAMES) - {"English"} and store.CHOICES["language"] == tuple(tongues.NAMES)


def test_another_language_only_uses_the_model_that_knows_it():
    ear = voice.Voice.__new__(voice.Voice)
    ran = []
    ear.language, ear.sharp, ear.words = "fr", types.SimpleNamespace(run=lambda audio, language: ran.append(language) or types.SimpleNamespace(text=" ouvre Paint ")), None
    ear.turn = None
    ear.thinker = ear.judge = ThreadPoolExecutor(1)
    ear.urgent, ear.names = lambda text: False, []
    assert ear.settle(ear.start_reading(None)) == "ouvre Paint" and ran == ["fr"]


def test_own_words_are_tidied():
    assert store.own_words({"words": " Bleed ,  Pantone 485,Bleed,, \n die  line"}) == ["Bleed", "Pantone 485", "die line"]
    assert len(store.own_words({"words": ",".join(str(n) for n in range(500))})) == 60
