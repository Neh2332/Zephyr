import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parent.parent / "zephyr"))


@pytest.fixture(autouse=True)
def own_data(monkeypatch, tmp_path):
    import safe
    import store
    for name, value in list(vars(store).items()):
        if isinstance(value, Path) and store.DATA in value.parents:
            monkeypatch.setattr(store, name, tmp_path / "data" / value.name)
    monkeypatch.setattr(safe, "LOG", tmp_path / "data" / "activity.jsonl")
