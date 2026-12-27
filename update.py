import ast
import hashlib
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

import win32event

HERE = Path(__file__).parent
SOURCE = HERE / "zephyr"
sys.path.insert(0, str(SOURCE))
OUT, APP = HERE / "build", Path(os.environ["LOCALAPPDATA"]) / "Programs/Zephyr"
CODE = ("alerts", "alongside", "app", "bar", "brain", "calls", "commands", "desk", "eyes", "files", "flight", "flow", "glass", "history", "intent", "kit", "mastermind", "media", "mem", "memory", "monitors", "motion", "papers", "pc", "pictures", "puzzles", "reflex", "routines", "safe", "settings_window", "sharing", "shield", "skills", "store", "switches", "tone", "tongues", "tools", "ui", "updates", "voice", "workshop")
UNUSED = ("tkinter", "matplotlib", "pytest", "PIL.ImageQt", "PySide6.QtQml", "PySide6.QtQuick", "PySide6.QtNetwork")
STANDARD = (
    "base64", "calendar", "collections", "concurrent", "csv", "dataclasses", "datetime", "decimal", "difflib", "email", "enum", "fractions", "functools", "getpass", "glob", "gzip", "hashlib", "heapq", "html", "http",
    "itertools", "json", "locale", "logging", "mimetypes", "platform", "queue", "random", "sched", "secrets", "shlex", "shutil", "socket", "sqlite3", "statistics", "string", "tempfile", "textwrap", "tomllib", "unicodedata",
    "urllib", "uuid", "wave", "webbrowser", "winreg", "winsound", "xml", "zipfile", "zoneinfo",
)
SHORTCUTS = r"""
$shell = New-Object -ComObject WScript.Shell
foreach ($folder in [Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop')) {
    $link = $shell.CreateShortcut("$folder\Zephyr.lnk")
    $link.TargetPath = $env:ZEPHYR_EXE
    $link.WorkingDirectory = Split-Path $env:ZEPHYR_EXE
    $link.Description = 'Talk to your PC'
    $link.Save()
}
"""


def outside_modules():
    found = set()
    for name in CODE:
        for node in ast.walk(ast.parse((SOURCE / f"{name}.py").read_text(encoding="utf-8"))):
            if isinstance(node, ast.Import):
                found |= {alias.name for alias in node.names}
            elif isinstance(node, ast.ImportFrom):
                found.add(node.module)
                found |= {f"{node.module}.{alias.name}" for alias in node.names if node.module.split(".")[0] not in sys.stdlib_module_names and importlib.util.find_spec(node.module).submodule_search_locations and importlib.util.find_spec(f"{node.module}.{alias.name}")}
    return sorted(module for module in found if module.split(".")[0] not in {*CODE, *sys.stdlib_module_names})


def runtime_mark():
    digest = hashlib.sha256("\n".join(outside_modules()).encode())
    for path in (HERE / "uv.lock", SOURCE / "launch.py"):
        digest.update(path.read_bytes().replace(b"\r\n", b"\n"))
    return digest.hexdigest()


def draw_icon(path):
    os.environ["QT_QPA_PLATFORM"] = "offscreen"
    from PIL import Image
    from PySide6.QtCore import QPointF, QRectF, Qt
    from PySide6.QtGui import QColor, QGuiApplication, QImage, QPainter

    from ui import THEMES, paint_pointer
    app = QGuiApplication([])
    image = QImage(256, 256, QImage.Format_ARGB32)
    image.fill(Qt.transparent)
    brush = QPainter(image)
    brush.setRenderHint(QPainter.Antialiasing)
    brush.setPen(Qt.NoPen)
    brush.setBrush(QColor(THEMES["Dark"]["base"]))
    brush.drawRoundedRect(QRectF(8, 8, 240, 240), 56, 56)
    paint_pointer(brush, QPointF(76, 48), 6.4)
    brush.end()
    image.save(str(path.with_suffix(".png")))
    Image.open(path.with_suffix(".png")).save(path, sizes=[(s, s) for s in (16, 20, 24, 32, 48, 64, 128, 256)])
    del app


def compile_app():
    OUT.mkdir(exist_ok=True)
    draw_icon(OUT / "zephyr.ico")
    command = [
        sys.executable, "-m", "PyInstaller", "--noconfirm", "--windowed", "--name", "Zephyr", "--icon", str(OUT / "zephyr.ico"),
        "--distpath", str(OUT / "dist"), "--workpath", str(OUT / "work"), "--specpath", str(OUT), "--log-level", "WARN",
        "--collect-all", "transcribe_cpp", "--collect-all", "transcribe_cpp_native", "--copy-metadata", "transcribe-cpp", "--copy-metadata", "transcribe-cpp-native",
        "--collect-data", "claude_agent_sdk", "--collect-all", "uiautomation", "--collect-submodules", "comtypes", "--collect-all", "winrt",
    ]
    for name in STANDARD:
        command += ["--collect-submodules" if importlib.util.find_spec(name).submodule_search_locations else "--hidden-import", name]
    for name in UNUSED:
        command += ["--exclude-module", name]
    subprocess.run([*command, str(SOURCE / "launch.py")], check=True, cwd=HERE)
    built = OUT / "dist/Zephyr"
    place_code(built)
    (built / "runtime.txt").write_text(runtime_mark())
    return built


def ask_git(*words):
    return subprocess.run(["git", *words], cwd=HERE, capture_output=True, text=True).stdout.strip()


def place_code(root):
    fresh, old = root / "code.new", root / "code.old"
    for leftover in (fresh, old):
        shutil.rmtree(leftover, ignore_errors=True)
    fresh.mkdir()
    for name in CODE:
        shutil.copy2(SOURCE / f"{name}.py", fresh)
    shutil.copy2(SOURCE / "intent.npz", fresh)
    shutil.copytree(SOURCE / "fonts", fresh / "fonts")
    (fresh / "installed.json").write_text(json.dumps({"at": int(time.time()), "from": ask_git("remote", "get-url", "origin"), "commit": ask_git("rev-parse", "HEAD")}))
    if (root / "code").exists():
        (root / "code").rename(old)
    fresh.rename(root / "code")


def running():
    try:
        return win32event.OpenEvent(win32event.EVENT_MODIFY_STATE, False, "ZephyrQuit")
    except win32event.error:
        return None


def close_app():
    call = running()
    if call:
        win32event.SetEvent(call)
        del call
        deadline = time.monotonic() + 15
        while running():
            if time.monotonic() > deadline:
                sys.exit("Zephyr didn't close. Quit it from the tray and run this again.")
            time.sleep(0.05)


def start_app():
    started = win32event.CreateEvent(None, True, False, "ZephyrStarted")
    program = subprocess.Popen([str(APP / "Zephyr.exe")], cwd=APP, creationflags=subprocess.DETACHED_PROCESS, env={name: value for name, value in os.environ.items() if name != "QT_QPA_PLATFORM"})
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline and program.poll() is None:
        if win32event.WaitForSingleObject(started, 100) == win32event.WAIT_OBJECT_0:
            return True
    return False


def swap(root, fresh):
    old = root.with_name(root.name + ".old")
    shutil.rmtree(old, ignore_errors=True)
    if root.exists():
        root.rename(old)
    fresh.rename(root)
    return old


def go_back(root):
    old, bad = root.with_name(root.name + ".old"), root.with_name(root.name + ".bad")
    if not old.exists():
        sys.exit("The new version did not start, and there is no earlier one to go back to.")
    log = Path(os.environ["LOCALAPPDATA"]) / "Zephyr/zephyr.log"
    trouble = log.read_text(encoding="utf-8")[-1500:] if log.exists() else ""
    shutil.rmtree(bad, ignore_errors=True)
    root.rename(bad)
    old.rename(root)
    os.environ["ZEPHYR_UPDATED"] = "failed"
    start_app()
    sys.exit(f"The new version did not start, so the previous one is back.\n{trouble}")


def main():
    began = time.monotonic()
    if subprocess.run([sys.executable, "-m", "pytest", "-q", "-x"], cwd=HERE, stderr=subprocess.DEVNULL).returncode:
        sys.exit("A test failed, so nothing was updated.")
    mark = APP / "runtime.txt"
    if "--full" in sys.argv or not mark.exists() or mark.read_text() != runtime_mark():
        print("The runtime changed, so this is a full build. It takes a minute or two.", flush=True)
        built, fresh = compile_app(), APP.with_name("Zephyr.new")
        shutil.rmtree(fresh, ignore_errors=True)
        shutil.move(built, fresh)
        close_app()
        swap(APP, fresh)
        subprocess.run(["powershell", "-NoProfile", "-Command", SHORTCUTS], check=True, env={**os.environ, "ZEPHYR_EXE": str(APP / "Zephyr.exe")})
        changed = APP
    else:
        close_app()
        place_code(APP)
        changed = APP / "code"
    if not start_app():
        close_app()
        go_back(changed)
    if changed == APP:
        shutil.rmtree(APP.with_name("Zephyr.old"), ignore_errors=True)
    print(f"Zephyr is updated and running ({time.monotonic() - began:.1f} s).")


if __name__ == "__main__":
    main()
