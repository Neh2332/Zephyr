import hashlib
import json
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

root = Path(__file__).resolve().parent
mc = Path(os.environ.get("MC_HOME") or Path(os.environ.get("APPDATA", Path.home())) / ".minecraft")
jdk = Path(os.environ.get("JDK25") or next(iter(sorted(Path.home().glob(".gradle/jdks/*25*/bin"))), ""))
build = root / "build"
LOADER = "https://meta.fabricmc.net/v2/versions/loader/26.3/0.20.1/profile/json"
BARITONE = "https://github.com/cabaletta/baritone/releases/download/v1.20.0/baritone-api-fabric-1.20.0.jar"
BARITONE_SHA = "49adfc063cfbfd0b6f08e9d814359807baa2d1768c0d39d6c5968268547cbca6"


def digest(path, kind):
    return hashlib.new(kind, path.read_bytes()).hexdigest()


def fetch(path, url, sha=None):
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        part = path.with_suffix(".part")
        subprocess.run(["curl", "-fsSL", "--retry", "3", url, "-o", part], check=True)
        part.replace(path)
    if sha and digest(path, "sha1" if len(sha) == 40 else "sha256") != sha:
        raise SystemExit(f"{path} has the wrong checksum")
    return path


def java(tool, args, cwd=root):
    listed = build / f"{tool}.args"
    listed.write_text("\n".join(f'"{str(one)}"'.replace("\\", "/") for one in args), encoding="utf-8")
    subprocess.run([jdk / tool, f"@{listed}"], cwd=cwd, check=True)


def pack(dest, *folders):
    with zipfile.ZipFile(dest, "w", zipfile.ZIP_DEFLATED) as out:
        for folder in folders:
            for path in sorted(folder.rglob("*")):
                if path.is_file():
                    out.write(path, path.relative_to(folder).as_posix())


def compiled(name, sources, path):
    out = build / name
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    java("javac", ["-encoding", "UTF-8", "-proc:none", "-Xlint:-options", "-cp", os.pathsep.join(map(str, path)), "-d", out, *sorted(sources.rglob("*.java"))])
    return out


def libraries():
    version = json.loads((mc / "versions/26.3/26.3.json").read_bytes())
    loader = json.loads(fetch(build / "loader.json", LOADER).read_bytes())
    paths = [mc / "versions/26.3/26.3.jar"]
    for one in loader["libraries"]:
        group, name, v = one["name"].split(":")
        paths.append(fetch(build / "libs" / f"{name}-{v}.jar", f"{one['url']}{group.replace('.', '/')}/{name}/{v}/{name}-{v}.jar", one.get("sha256")))
    here = {"win32": "windows", "darwin": "osx"}.get(sys.platform, "linux")
    for one in version["libraries"]:
        if "rules" in one and not any(rule.get("os", {}).get("name") == here for rule in one["rules"]):
            continue
        file = one["downloads"]["artifact"]
        path = mc / "libraries" / file["path"]
        if "arm64" not in path.name:
            paths.append(path if path.exists() else fetch(build / "libs" / path.name, file["url"], file["sha1"]))
    return paths, loader["mainClass"]


def main():
    build.mkdir(exist_ok=True)
    paths, start = libraries()
    baritone = fetch(build / "baritone-api-fabric-1.20.0.jar", BARITONE, BARITONE_SHA)
    out = compiled("classes", root / "src", [*paths, baritone])
    tests = compiled("tests", root / "test", [out, *paths, baritone])
    java("java", ["-ea", "-cp", os.pathsep.join(map(str, [out, tests, *paths])), "zephyr.link.Checks"])
    jar = build / "zephyr-link-1.0.0.jar"
    pack(jar, out, root / "resources")
    mod = {"path": f"mods/{baritone.name}", "hashes": {kind: digest(baritone, kind) for kind in ("sha1", "sha512")}, "env": {"client": "required", "server": "unsupported"}, "downloads": [BARITONE], "fileSize": baritone.stat().st_size}
    with zipfile.ZipFile(build / "Zephyr-Minecraft-26.3.mrpack", "w", zipfile.ZIP_DEFLATED) as made:
        made.writestr("modrinth.index.json", json.dumps({"formatVersion": 1, "game": "minecraft", "versionId": "1.0.0", "name": "Zephyr Minecraft", "files": [mod], "dependencies": {"minecraft": "26.3", "fabric-loader": "0.20.1"}}))
        made.write(jar, f"overrides/mods/{jar.name}")
    print("Built", jar)
    if "trial" in sys.argv:
        trial(paths, start, baritone, jar, tests)


def trial(paths, start, baritone, jar, tests):
    run = build / "sandbox"
    shutil.rmtree(run, ignore_errors=True)
    (run / "mods").mkdir(parents=True)
    for one in (baritone, jar):
        shutil.copy(one, run / "mods")
    pack(run / "mods/trial.jar", tests, root / "trial")
    (run / "options.txt").write_text("onboardAccessibility:false\nrenderDistance:8\nsimulationDistance:6\nmaxFps:60\nsoundCategory_master:0.0\npauseOnLostFocus:false\n")
    assets = Path(os.environ.get("MC_ASSETS") or mc / "assets")
    listed = build / "trial.args"
    args = ["-Xmx3G", "--enable-native-access=ALL-UNNAMED", "--add-exports", "java.base/jdk.internal.misc=ALL-UNNAMED", "-cp", os.pathsep.join(map(str, paths)), start, "--username", "ZephyrTest", "--version", "26.3", "--gameDir", run, "--assetsDir", assets, "--assetIndex", "34", "--accessToken", "0", "--width", "1000", "--height", "620"]
    listed.write_text("\n".join(f'"{str(one)}"'.replace("\\", "/") for one in args), encoding="utf-8")
    env = {**os.environ, "ZEPHYR_DATA": str(run / "zephyr")}
    subprocess.run([jdk / "java", f"@{listed}"], cwd=run, env=env, timeout=int(os.environ.get("TRIAL_SECONDS", "1500")))
    print((run / "trial.txt").read_text(encoding="utf-8"))


main()
