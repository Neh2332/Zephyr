# Contributing

Thanks for helping. For a big change, please open an issue first so we can agree on it.

## Set up

You need [Rust](https://rustup.rs). On Windows that includes the Visual Studio C++ build tools, on a Mac the Xcode command line tools. On Ubuntu or Debian:

```bash
sudo apt install build-essential pkg-config clang libasound2-dev libxkbcommon-dev libwayland-dev
```

Then, on any system:

```bash
git clone https://github.com/Neh2332/Zephyr
cd Zephyr
cargo engine
cargo test
cargo pack
```

`cargo pack` makes `dist/Zephyr`. Run the program in it with `--install` to install it.

The tests never call Claude, so they cost nothing. The ignored test `eighteen_tasks` does, and that counts toward your Claude plan.

## Changes

- Keep each commit to one thing, with a message such as `fix(voice): keep the first word`.
- Add a test for what you change. All tests must pass.
- No comments in the code. Use clear names.
- `cargo clippy --all-targets` must stay quiet.
- Code for one system belongs in `src/os`. Say so if you couldn't test the others.
- Zephyr should ask only before something that can't be undone.
- Changes to `shield.rs` need a test for the attack and one for a normal request that must still work.
- Never add real names, messages, screenshots of your own windows, or keys.

## Releases

Installed copies update only from releases such as `v2.1.0`, never from `main`. To make one, change the version in `Cargo.toml`, add it to `CHANGELOG.md`, and push a tag. GitHub then builds the zips and makes a draft release. Check it and publish it.
