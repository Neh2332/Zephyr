import ctypes
import hashlib
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

import store

COPY = store.DATA / "source"
LOG = store.DATA / "update.log"
CODE = Path(__file__).parent
STAMP = CODE / "installed.json"
FIRST_CHECK, BETWEEN = 45, 1800


def installed():
    return bool(getattr(sys, "frozen", False)) and STAMP.exists()


def clean_env():
    env = {name: value for name, value in os.environ.items() if not name.startswith(("_PYI", "_MEI")) and name not in ("QT_QPA_PLATFORM", "VIRTUAL_ENV", "PYTHONHOME", "PYTHONPATH")}
    return {**env, "GIT_TERMINAL_PROMPT": "0", "GCM_INTERACTIVE": "never", "PYINSTALLER_RESET_ENVIRONMENT": "1"}


def run(*command, folder=None, seconds=120):
    program = shutil.which(command[0])
    if not program:
        raise RuntimeError(f"Updates need {command[0]}, which isn't installed")
    ctypes.windll.kernel32.SetDllDirectoryW(None)
    done = subprocess.run([program, *command[1:]], cwd=folder, env=clean_env(), capture_output=True, text=True, encoding="utf-8", errors="replace", stdin=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW, timeout=seconds)
    if done.returncode:
        raise RuntimeError((done.stderr.strip().splitlines() or ["It didn't work"])[-1][:200])
    return done.stdout


def fetch():
    address = store.read_json(STAMP).get("from")
    if not address:
        raise RuntimeError("This copy doesn't know where its updates come from")
    if not (COPY / ".git").exists():
        shutil.rmtree(COPY, ignore_errors=True)
        COPY.parent.mkdir(parents=True, exist_ok=True)
        run("git", "clone", "-q", address, str(COPY))
    else:
        run("git", "remote", "set-url", "origin", address, folder=COPY)
        run("git", "fetch", "-q", "--force", "--prune", "origin", "+refs/tags/*:refs/tags/*", folder=COPY)


def newest():
    marks = [mark for mark in run("git", "tag", "--list", folder=COPY).split() if re.fullmatch(r"v\d+\.\d+\.\d+", mark)]
    return max(marks, key=lambda mark: [int(part) for part in mark[1:].split(".")], default="")


def blob(data):
    return hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()


def differs(listing, folder):
    for line in listing.splitlines():
        about, _, path = line.partition("\t")
        name = path.removeprefix("zephyr/")
        if name == "launch.py":
            continue
        here = folder / name
        data = here.read_bytes() if here.exists() else b""
        if about.split()[2] not in (blob(data), blob(data.replace(b"\r\n", b"\n"))):
            return True
    return False


def already_in(commit, release):
    try:
        run("git", "cat-file", "-e", f"{commit}^{{commit}}", folder=COPY)
    except RuntimeError:
        return None
    try:
        run("git", "merge-base", "--is-ancestor", release, commit, folder=COPY)
        return True
    except RuntimeError:
        return False


def waiting():
    fetch()
    release = newest()
    if not release:
        return False
    stamp = store.read_json(STAMP)
    has = already_in(stamp.get("commit") or "none", release)
    if has is None:
        has = int(run("git", "log", "-1", "--format=%ct", release, folder=COPY)) <= stamp.get("at", 0)
    if has:
        return False
    return differs(run("git", "ls-tree", "-r", release, "zephyr/", folder=COPY), CODE)


def install():
    fetch()
    release = newest()
    if not release:
        raise RuntimeError("There is no release to install yet")
    run("git", "reset", "-q", "--hard", release, folder=COPY)
    run("uv", "sync", "-q", folder=COPY, seconds=900)
    with open(LOG, "w", encoding="utf-8") as log:
        work = subprocess.Popen(
            [str(COPY / ".venv/Scripts/python.exe"), "update.py"], cwd=COPY, env={**clean_env(), "ZEPHYR_UPDATED": "1", "PYTHONIOENCODING": "utf-8"},
            stdin=subprocess.DEVNULL, stdout=log, stderr=log, creationflags=subprocess.CREATE_NO_WINDOW,
        )
    if work.wait():
        lines = LOG.read_text(encoding="utf-8", errors="replace").strip().splitlines()
        raise RuntimeError(lines[-1][:200] if lines else "The update didn't finish")
