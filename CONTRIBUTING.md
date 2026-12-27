# Contributing

Thanks for helping. For a big change, please open an issue first so we can agree on it.

## Set up

You need Windows 10 or 11 and [uv](https://docs.astral.sh/uv/).

```powershell
git clone https://github.com/Neh2332/Zephyr
cd Zephyr
uv sync
uv run pytest
```

The tests never call Claude, so they cost nothing. `tools/bench.py` does, and that counts toward your Claude plan.

## Changes

- Keep each commit to one thing, with a message such as `fix(voice): keep the first word`.
- Add a test for what you change. All tests must pass.
- No comments in the code. Use clear names.
- Zephyr should ask only before something that can't be undone.
- Changes to `shield.py` need a test for the attack and one for a normal request that must still work.
- Never add real names, messages, screenshots of your own windows, or keys.

## Releases

Installed copies update only from tags such as `v1.2.0`, never from `main`. To make one, change the version in `pyproject.toml` and `zephyr/app.py`, add it to `CHANGELOG.md`, and tag the commit.
