import ast
import os
import re
import subprocess
import tempfile
import threading
import time
from pathlib import Path

import files
import safe
import shield
from kit import group, says, tool

LONGEST, MOST_OUT, PATIENCE = 3000, 4000, 120
NEVER = re.compile(
    r"\b(?:format-volume|clear-disk|initialize-disk|remove-partition|diskpart|bcdedit|bootrec|vssadmin|wbadmin|cipher\s+/w|(?:set|add|remove)-mppreference|set-executionpolicy|netsh|new-netfirewallrule|set-netfirewallprofile|disable-\w+|invoke-expression|iex|start-bitstransfer|certutil|bitsadmin|mshta|regsvr32|rundll32|new-localuser|net\s+(?:user|localgroup)|schtasks|register-scheduledtask|new-service|sc(?:\.exe)?\s+(?:create|delete|config)|cmdkey|vaultcmd|takeown|icacls|runas|start-process\b.*\brunas|convertto-securestring|convertfrom-securestring|get-clipboard)\b"
    r"|\bformat\s+[a-z]:|\breg(?:\.exe)?\s+(?:add|delete|import|save)\b|\bhk(?:lm|cu|cr|u):|downloadstring|downloadfile|frombase64string|net\.webclient|\.sockets|reflection\.assembly|\|\s*(?:cmd|powershell|pwsh|bash|sh)\b|\bgit\s+clean\s+-\w*f|\brobocopy\b.*/(?:mir|purge)\b|::delete\(|\bclear-recyclebin\b", re.I)
SWEEPS = re.compile(r"\b(?:remove-item|rm|del|rd|rmdir|erase|ri)\b", re.I)
WIDE = re.compile(r"(?:[a-z]:|~|\$home|\$pwd|%userprofile%|%systemdrive%|\$env:\w+|\.\.?)?(?:[\\/](?:\.\.)?)*(?:\*(?:\.\*)?)?|.*[\\/]\*(?:\.\*)?|(?:[a-z]:)?[\\/](?:(?:windows|program files[^\\/]*|programdata)(?:[\\/].*)?|users(?:[\\/][^\\/]+)?[\\/]?)|(?:~|\$home|%userprofile%|\$env:userprofile)[\\/](?:desktop|documents|downloads|pictures|videos|music|onedrive|appdata)[\\/]?|(?:[a-z]:)?[\\/]users[\\/][^\\/]+[\\/](?:desktop|documents|downloads|pictures|videos|music|onedrive[^\\/]*|appdata)[\\/]?", re.I)
PRIVATE_NAMES = re.compile(r"KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL|ANTHROPIC|CLAUDE|AWS_|AZURE_", re.I)
SCRIPT = {
    "photoshop": re.compile(r"\b(?:File|Folder|Socket|system|eval|Function|BridgeTalk|callSystem|ExternalObject|loadLibrary|include|evalFile|executeScript|doJavaScript)\b|#include|#target|\\[xu][0-9a-f]", re.I),
    "autocad": re.compile(r"\b(?:shell|sh|start|startapp|netload|appload|arx|arxload|vbaload|vbarun|vbastmt|vl-\w+|vlax-\w+|open|load|autoload|script|dos_\w+|filedia|secureload|trustedpaths|acadlspasdoc|eval|read)\b", re.I),
}
SCRIPT["illustrator"] = SCRIPT["photoshop"]
IDS = {"photoshop": "Photoshop.Application", "illustrator": "Illustrator.Application", "autocad": "AutoCAD.Application"}
IMPORTS = {"bpy", "bmesh", "math", "mathutils", "random"}
BANNED = {"exec", "eval", "compile", "open", "input", "getattr", "setattr", "delattr", "globals", "locals", "vars", "breakpoint", "memoryview"}
BANNED_PARTS = {"app", "utils", "msgbus", "preferences", "extensions", "script", "text", "texts", "libraries", "driver_add", "driver_namespace", "url_open", "path_open", "console", "wm", "image", "sound", "export_scene", "import_scene", "export_mesh", "import_mesh", "export_anim", "import_anim", "render", "sys", "os"}

group("commands", r"\b(?:run|execute|use)\b.{0,30}\b(?:command|terminal|power ?shell|cmd|git|npm|pip|script)\b|\b(?:git|npm|pip|uv|pytest|ipconfig|ping) \w+|\bcommand (?:line|prompt)\b", "tool command | POWERSHELL COMMAND runs it and gives back what it prints. The user approves it first.")
group("scripts", r"\b(?:photoshop|illustrator|auto ?cad|blender)\b", "tool script | APP | CODE runs code inside open Photoshop or Illustrator (JavaScript) or AutoCAD (command text), or in Blender (bpy, on a new copy; APP may be blender FILE). The user approves it first.")


def refused_command(command):
    if len(command) > LONGEST:
        return "That command is too long to check"
    if shield.INLINE_CODE.search(command) or shield.BLOB.search(command) or re.search(r"[\u200b-\u200f\u202a-\u202e\u2066-\u2069]|\[char\]|-join\b.*\d{2,3},", command, re.I):
        return "That command hides what it does"
    if shield.VALUABLE_FILE.search(command):
        return "That command reaches for private files"
    if NEVER.search(command):
        return "I never run commands that change protection, accounts, disks or the registry, or that fetch and run code"
    if any(sweeps(part) for part in re.split(r"[;&|\n]", command)):
        return "That would delete far more than one thing"
    return ""


def sweeps(part):
    if not SWEEPS.search(part):
        return False
    targets = [found.strip("\"',") for found in re.findall(r"\"[^\"]*\"|'[^']*'|[^\s,]+", part) if not re.match(r"[-/]\w{1,12}$", found)]
    targets = [target for target in targets if target and not SWEEPS.fullmatch(target)]
    return not targets or any(WIDE.fullmatch(target) for target in targets)


def surroundings():
    return {name: value for name, value in os.environ.items() if not PRIVATE_NAMES.search(name)}


def end(job):
    subprocess.run(["taskkill", "/PID", str(job.pid), "/T", "/F"], capture_output=True, creationflags=subprocess.CREATE_NO_WINDOW)


def run_quietly(command, folder, tick, patience=PATIENCE):
    job = subprocess.Popen(command, cwd=folder, env=surroundings(), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW)
    out, size = [], 0

    def read():
        nonlocal size
        while block := job.stdout.read1(65536):
            size += len(block)
            out.append(block)
            while len(out) > 1 and sum(map(len, out)) > 1_000_000:
                out.pop(0)
    reader, until = threading.Thread(target=read, daemon=True), time.monotonic() + patience
    reader.start()
    try:
        while job.poll() is None:
            tick()
            if time.monotonic() > until:
                raise RuntimeError(f"It was still running after {patience} seconds, so I stopped it")
            time.sleep(0.05)
    except BaseException:
        end(job)
        raise
    reader.join(1)
    return job.returncode, b"".join(out).decode("utf-8", "replace").strip()


def clear_of_secrets(text):
    return shield.SECRET_VALUE.sub("[hidden]", re.sub(r"(?im)^(.*(?:password|token|secret|api.?key)\w*\s*[=:]\s*)\S.*$", r"\1[hidden]", text))


@tool("command", "commands")
def command(k, text):
    text = shield.clean(text).strip()
    if k.careful:
        raise PermissionError("Careful mode is on, so I don't run commands")
    why = refused_command(text) or ("" if k.pc.sure else k.pc.shield.command(text))
    if why:
        k.pc.sure = False
        k.pc.refuse(why)
    k.ask("Run this command", text)
    k.final()
    k.doing("Running it")
    ended, said = run_quietly(["powershell", "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", f"[Console]::OutputEncoding=[Text.Encoding]::UTF8; {text}"], Path.home(), k.tick)
    said = clear_of_secrets(said)
    short = said if len(said) <= MOST_OUT else f"{said[:1000]}\n...\n{said[-MOST_OUT + 1000:]}"
    head = "It worked" if not ended else f"It ended with error {ended}"
    return f"{head}. {k.reveal('The command', short)}" if said else f"{head} and printed nothing"


def refused_python(code):
    try:
        tree = ast.parse(code)
    except SyntaxError as error:
        raise ValueError(f"That code has a mistake on line {error.lineno}") from error
    for node in ast.walk(tree):
        if isinstance(node, ast.Import) and any(name.name.split(".")[0] not in IMPORTS for name in node.names) or isinstance(node, ast.ImportFrom) and ((node.module or "").split(".")[0] not in IMPORTS or any(name.name in BANNED_PARTS or name.name.startswith("_") for name in node.names)):
            return "Blender code can only use bpy, bmesh and maths"
        if isinstance(node, ast.Import) and any(part in BANNED_PARTS for name in node.names for part in name.name.split(".")[1:]) or isinstance(node, ast.ImportFrom) and any(part in BANNED_PARTS for part in (node.module or "").split(".")[1:]):
            return "Blender code can only use bpy, bmesh and maths"
        if isinstance(node, ast.Name) and (node.id in BANNED or node.id.startswith("__")) or isinstance(node, ast.Attribute) and (node.attr in BANNED_PARTS or node.attr in BANNED or node.attr.startswith("_") or node.attr in ("filepath", "directory", "handlers", "expression", "as_module")):
            return "That code reaches outside the scene"
    return ""


def blender():
    homes = [Path(os.environ[name]) / "Blender Foundation" for name in ("ProgramFiles", "ProgramW6432") if os.environ.get(name)]
    found = sorted((path for home in homes if home.is_dir() for path in home.glob("*/blender.exe")), key=lambda path: [int(part) for part in re.findall(r"\d+", path.parent.name)])
    if not found:
        raise ValueError("Blender isn't installed")
    return found[-1]


def in_blender(k, code, which):
    program = blender()
    source = k.one(which) if which else None
    if source and source.suffix.lower() != ".blend":
        raise ValueError(f"{source.name} isn't a Blender file")
    if why := refused_python(code):
        raise PermissionError(why)
    k.ask(f"Run this in Blender{f' on a copy of {source.name}' if source else ''}", code)
    target = safe.beside(source, "changed") if source else safe.fresh(safe.known("documents") / "Blender scene.blend")
    with tempfile.TemporaryDirectory() as folder:
        script = Path(folder) / "work.py"
        script.write_text(f"{code}\n\nimport bpy as _finished\n_finished.ops.wm.save_as_mainfile(filepath={str(target)!r}, copy=True)\n", encoding="utf-8")
        ended, said = run_quietly([str(program), "--background", "--factory-startup", *([str(source)] if source else []), "--disable-autoexec", "--python-exit-code", "3", "--python", str(script)], folder, k.tick, 300)
    if ended or not target.exists():
        lines = [line for line in said.splitlines() if re.search(r"\bError\b", line)]
        raise RuntimeError(f"Blender said: {(lines or ['it did not finish'])[-1][:200]}")
    k.keep([target])
    return f"Saved {target.name} in {target.parent.name}"


@tool("script", "scripts")
def script(k, app, code):
    if k.careful:
        raise PermissionError("Careful mode is on, so I don't run code")
    code = shield.clean(code).strip()
    if not code or len(code) > LONGEST * 2:
        raise ValueError("There is no code" if not code else "That's too much code to check at once")
    name = re.sub(r"\s", "", app.split()[0].lower()) if app.split() else ""
    name = "autocad" if app.lower().replace(" ", "").startswith("autocad") else name
    if name == "blender":
        return in_blender(k, code, app.partition(" ")[2].strip())
    if name not in IDS:
        raise ValueError("I can script Photoshop, Illustrator, AutoCAD and Blender")
    if found := SCRIPT[name].search(code):
        raise PermissionError(f"That code uses {found[0]}, which reaches outside the drawing")
    from win32com.client import GetActiveObject
    try:
        running = GetActiveObject(IDS[name])
    except Exception as error:
        raise ValueError(f"Open {app.strip()} first") from error
    k.ask(f"Run this in {app.strip()}", code)
    k.tick()
    if name == "autocad":
        running.ActiveDocument.SendCommand(code.rstrip() + "\n")
        k.pc.note.sure(lambda: running.ActiveDocument.SendCommand("_.U\n"), loose=True)
        return "Sent it to AutoCAD"
    before = running.ActiveDocument.ActiveHistoryState if name == "photoshop" and running.Documents.Count else None
    said = running.DoJavaScript(code)
    if before is not None:
        k.pc.note.sure(lambda: setattr(running.ActiveDocument, "ActiveHistoryState", before), loose=True)
    return f"Done in {app.strip()}" + (f". {k.reveal('It', str(said)[:500])}" if said and str(said) != "undefined" else "")


says(r"run (?:the |this )?(?:command|terminal command) (?P<c>[^|]+)", lambda m: f"command | {m['c']}")
