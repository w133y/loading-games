"""Installs Minecraft with a mod loader into a folder of its own and starts it like a launcher does.

    python tools/play.py install forge-1.20.1 fabric-1.21.1
    python tools/play.py run forge-1.20.1 build/libs

Instead of a folder with the jars of the mod also any other files can be given.

The folder is LOADINGGAMES_PLAY or build/play. The game starts offline, so only the title screen and
single player work. Sounds are not downloaded.
"""

import argparse
import hashlib
import json
import os
import platform
import shutil
import subprocess
import time
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HOME = Path(os.environ.get("LOADINGGAMES_PLAY", ROOT / "build" / "play")).resolve()
SYSTEM = {"Windows": "windows", "Linux": "linux", "Darwin": "osx"}[platform.system()]
MANIFEST = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
FORGE = "https://maven.minecraftforge.net/net/minecraftforge/forge/{0}/forge-{0}-installer.jar"
NEOFORGE = "https://maven.neoforged.net/releases/net/neoforged/neoforge/{0}/neoforge-{0}-installer.jar"
# For 1.20.1 it was still a copy of Forge under the same name.
FIRST_NEOFORGE = "https://maven.neoforged.net/releases/net/neoforged/forge/{0}/forge-{0}-installer.jar"
FABRIC = "https://meta.fabricmc.net/v2/versions/loader/{1}/{0}/profile/json"

# Name, version of Minecraft, version of the loader.
LOADERS = {
    "forge-1.18.2": ("1.18.2", "40.3.12"),
    "forge-1.19.2": ("1.19.2", "43.5.2"),
    "forge-1.20.1": ("1.20.1", "47.4.32"),
    "forge-1.20.6": ("1.20.6", "50.2.17"),
    "forge-1.21.1": ("1.21.1", "52.1.24"),
    "forge-1.21.5": ("1.21.5", "55.1.18"),
    "forge-1.21.8": ("1.21.8", "58.1.26"),
    "forge-1.21.10": ("1.21.10", "60.1.18"),
    "forge-1.21.11": ("1.21.11", "61.2.7"),
    "forge-26.1.2": ("26.1.2", "64.1.9"),
    "forge-26.2": ("26.2", "65.1.11"),
    "forge-26.3": ("26.3", "66.1.14"),
    "forge-26.4.1": ("26.4.1", "68.0.4"),
    "neoforge-1.20.1": ("1.20.1", "47.1.106"),
    "neoforge-1.20.6": ("1.20.6", "20.6.144"),
    "neoforge-1.21.1": ("1.21.1", "21.1.269"),
    "neoforge-1.21.3": ("1.21.3", "21.3.100"),
    "neoforge-1.21.4": ("1.21.4", "21.4.161"),
    "neoforge-1.21.5": ("1.21.5", "21.5.101"),
    "neoforge-1.21.8": ("1.21.8", "21.8.57"),
    "neoforge-1.21.10": ("1.21.10", "21.10.64"),
    "neoforge-1.21.11": ("1.21.11", "21.11.48"),
    "neoforge-26.1.2": ("26.1.2", "26.1.2.130"),
    "neoforge-26.2": ("26.2", "26.2.0.95"),
    "neoforge-26.3": ("26.3", "26.3.0.119"),
    "neoforge-26.4.1": ("26.4.1", "26.4.1.9-beta"),
} | {
    f"fabric-{game}": (game, "0.20.1")
    for game in (
        *("1.18.2", "1.19.2", "1.20.1", "1.20.4", "1.20.6", "1.21.1", "1.21.4", "1.21.5", "1.21.8"),
        *("1.21.10", "1.21.11", "26.1.2", "26.2", "26.3", "26.4.1"),
    )
}


def fetch(url):
    for count, pause in enumerate((5, 10, 20, 40, 60, 60, 0)):
        # A wrong answer is kept for its address, see tools/forge.py.
        request = urllib.request.Request(f"{url}?{count}" if count else url, headers={"User-Agent": "generic-client"})
        try:
            with urllib.request.urlopen(request, timeout=30) as answer:
                return answer.read()
        except OSError as e:
            # Also every error of urllib. The server of Forge now and then does not find a file that it has.
            print(f"{url}: {e}", flush=True)
            time.sleep(pause)
    raise SystemExit(f"{url} can not be downloaded")


def download(url, file, sha1=None):
    if file.exists() and (sha1 is None or hashlib.sha1(file.read_bytes()).hexdigest() == sha1):
        return
    content = fetch(url)
    if sha1 is not None and hashlib.sha1(content).hexdigest() != sha1:
        raise SystemExit(f"{url} has a wrong hash")
    file.parent.mkdir(parents=True, exist_ok=True)
    part = file.with_name(file.name + ".part")
    part.write_bytes(content)
    part.replace(file)


def version_file(name, kind="json"):
    return HOME / "versions" / name / f"{name}.{kind}"


def allowed(rules, features=()):
    """The rules of a launcher: the last one that fits decides."""
    if not rules:
        return True
    result = False
    for rule in rules:
        system = rule.get("os", {})
        fits = system.get("name", SYSTEM) == SYSTEM
        arch = {"AMD64": "x86_64", "x86_64": "x86_64", "arm64": "arm64", "aarch64": "arm64"}[platform.machine()]
        fits = fits and system.get("arch", arch) == arch
        fits = fits and all(key in features for key in rule.get("features", {}))
        if fits:
            result = rule["action"] == "allow"
    return result


def library_path(name):
    name, _, extension = name.partition("@")
    group, artifact, version, *classifier = name.split(":")
    file = "-".join([artifact, version, *classifier]) + "." + (extension or "jar")
    return Path(*group.split("."), artifact, version, file)


def read(name):
    """The description of a version together with the one it is based on."""
    own = json.loads(version_file(name).read_text(encoding="utf-8"))
    if "inheritsFrom" not in own:
        return own
    base = read(own["inheritsFrom"])
    result = base | own
    # The loader may bring a newer version of the same library.
    known = {library_key(library) for library in own["libraries"]}
    result["libraries"] = own["libraries"] + [
        library for library in base["libraries"] if library_key(library) not in known
    ]
    result["arguments"] = {
        kind: base["arguments"].get(kind, []) + own.get("arguments", {}).get(kind, [])
        for kind in ("game", "jvm")
    }
    return result


def library_key(library):
    group, artifact, _, *classifier = library["name"].split(":")
    return group, artifact, *classifier


def java_home(major):
    found = os.environ.get(f"JAVA_{major}") or os.environ.get("JAVA_HOME")
    if not found:
        raise SystemExit(f"Set JAVA_{major} to a Java {major}")
    return Path(found)


def java(major):
    return java_home(major) / "bin" / ("java.exe" if SYSTEM == "windows" else "java")


def install_game(version):
    manifest = json.loads(fetch(MANIFEST))
    entry = next(entry for entry in manifest["versions"] if entry["id"] == version)
    download(entry["url"], version_file(version), entry["sha1"])
    info = read(version)
    client = info["downloads"]["client"]
    jobs = [(client["url"], version_file(version, "jar"), client["sha1"])]
    for library in info["libraries"]:
        artifact = library["downloads"].get("artifact")
        if artifact and allowed(library.get("rules")):
            jobs.append((artifact["url"], HOME / "libraries" / artifact["path"], artifact["sha1"]))
    natives = [
        library["downloads"]["classifiers"][library["natives"][SYSTEM]]
        for library in info["libraries"]
        if SYSTEM in library.get("natives", {}) and allowed(library.get("rules"))
    ]
    for artifact in natives:
        jobs.append((artifact["url"], HOME / "libraries" / artifact["path"], artifact["sha1"]))
    index = HOME / "assets" / "indexes" / f"{info['assetIndex']['id']}.json"
    download(info["assetIndex"]["url"], index, info["assetIndex"]["sha1"])
    for name, entry in json.loads(index.read_text(encoding="utf-8"))["objects"].items():
        if "/sounds/" not in name:
            path = f"{entry['hash'][:2]}/{entry['hash']}"
            url = f"https://resources.download.minecraft.net/{path}"
            jobs.append((url, HOME / "assets" / "objects" / path, entry["hash"]))
    with ThreadPoolExecutor(16) as pool:
        # Some textures have two names, but must not be downloaded by two threads at once.
        list(pool.map(lambda job: download(*job), set(jobs)))
    # Until 1.18.2 the launcher unpacked the libraries of the system.
    for artifact in natives:
        with zipfile.ZipFile(HOME / "libraries" / artifact["path"]) as jar:
            jar.extractall(HOME / "natives" / version)
    return info["javaVersion"]["majorVersion"]


def download_loader(name):
    """The installer of Forge or NeoForge and what it would download. Returns it and the name of its version."""
    game, loader = LOADERS[name]
    if name.startswith("forge"):
        url = FORGE.format(f"{game}-{loader}")
    elif game == "1.20.1":
        url = FIRST_NEOFORGE.format(f"{game}-{loader}")
    else:
        url = NEOFORGE.format(loader)
    installer = HOME / "installers" / url.rsplit("/", 1)[1]
    download(url, installer)
    with zipfile.ZipFile(installer) as jar:
        info = [json.loads(jar.read(file)) for file in ("version.json", "install_profile.json")]
    # The installer gives up when a server does not answer.
    artifacts = [library["downloads"]["artifact"] for part in info for library in part["libraries"]]
    jobs = {(a["url"], HOME / "libraries" / a["path"], a["sha1"]) for a in artifacts if a["url"]}
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(lambda job: download(*job), jobs))
    return installer, info[0]["id"]


def install(name):
    game, loader = LOADERS[name]
    major = install_game(game)
    kind = name.partition("-")[0]
    before = {file.name for file in (HOME / "versions").iterdir()}
    if kind == "fabric":
        profile = json.loads(fetch(FABRIC.format(loader, game)))
        file = version_file(profile["id"])
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(json.dumps(profile), encoding="utf-8")
        for library in profile["libraries"]:
            path = library_path(library["name"])
            download(library["url"] + path.as_posix(), HOME / "libraries" / path, library.get("sha1"))
        version = profile["id"]
    else:
        installer, version = download_loader(name)
        if version not in before:
            # The installers ask for the file of the official launcher.
            (HOME / "launcher_profiles.json").write_text('{"profiles":{}}', encoding="utf-8")
            command = [java(major), "-jar", installer, "--installClient", HOME]
            for _ in range(3):
                done = subprocess.run(command, cwd=installer.parent, capture_output=True, text=True, errors="replace")
                if done.returncode == 0:
                    break
                print(*(done.stdout + done.stderr).splitlines()[-15:], sep="\n", flush=True)
            else:
                raise SystemExit(f"{name}: the installer failed")
    # Launchers name the game after the version of the loader, and the loaders rely on that.
    if not version_file(version, "jar").exists():
        shutil.copyfile(version_file(game, "jar"), version_file(version, "jar"))
    (HOME / f"{name}.txt").write_text(version, encoding="utf-8")
    print(f"{name}: installed as {version}", flush=True)


def command(name, game_dir, memory="4G"):
    """How a launcher starts this version."""
    version = (HOME / f"{name}.txt").read_text(encoding="utf-8")
    info = read(version)
    paths = []
    for library in info["libraries"]:
        if allowed(library.get("rules")):
            artifact = library.get("downloads", {}).get("artifact")
            path = artifact["path"] if artifact else library_path(library["name"])
            if (HOME / "libraries" / path) not in paths:
                paths.append(HOME / "libraries" / path)
    paths.append(version_file(version, "jar"))
    values = {
        "auth_player_name": "Player",
        "version_name": version,
        "game_directory": game_dir,
        "assets_root": HOME / "assets",
        "assets_index_name": info["assetIndex"]["id"],
        "auth_uuid": "00000000000000000000000000000000",
        "auth_access_token": "0",
        "clientid": "0",
        "auth_xuid": "0",
        "user_type": "legacy",
        "version_type": "release",
        "natives_directory": HOME / "natives" / LOADERS[name][0],
        "launcher_name": "loadinggames",
        "launcher_version": "1",
        "classpath": os.pathsep.join(map(str, paths)),
        "library_directory": HOME / "libraries",
        "classpath_separator": os.pathsep,
    }

    def fill(arguments):
        for argument in arguments:
            if isinstance(argument, dict):
                if not allowed(argument["rules"]):
                    continue
                argument = argument["value"]
            for text in [argument] if isinstance(argument, str) else argument:
                for key, value in values.items():
                    text = text.replace("${" + key + "}", str(value))
                yield text

    return [
        str(java(info["javaVersion"]["majorVersion"])),
        f"-Xmx{memory}",
        *fill(info["arguments"]["jvm"]),
        info["mainClass"],
        *fill(info["arguments"]["game"]),
    ]


def numbers(version):
    return tuple(int(number) for number in version.split("."))


def find_jar(name, folder):
    """The jar of this mod for a version. They are named after the oldest one that they are for."""
    loader, game = ("forge", "1.20.1") if name == "neoforge-1.20.1" else name.split("-")
    jars = {numbers(jar.stem.rsplit("-", 1)[1]): jar for jar in Path(folder).glob(f"loadinggames-*+{loader}-*.jar")}
    fitting = [version for version in jars if version <= numbers(game)]
    if not fitting:
        raise SystemExit(f"There is no jar for {name} in {folder}")
    return jars[max(fitting)]


def start(name, game_dir, mods, memory="4G", more=(), environment=None):
    """Puts the mods into the game folder and starts the game. Its output goes to console.log.

    A folder stands for the jar of this mod in there.

    `more` is added to the arguments of the game.
    """
    game_dir = Path(game_dir).resolve()
    folder = game_dir / "mods"
    folder.mkdir(parents=True, exist_ok=True)
    for mod in mods:
        mod = find_jar(name, mod) if Path(mod).is_dir() else Path(mod)
        shutil.copyfile(mod, folder / mod.name)
    with open(game_dir / "console.log", "w", encoding="utf-8") as console:
        return subprocess.Popen(
            [*command(name, game_dir, memory), *more],
            cwd=game_dir,
            env=os.environ | (environment or {}),
            stdout=console,
            stderr=console,
        )


def main():
    parser = argparse.ArgumentParser()
    actions = parser.add_subparsers(dest="action", required=True)
    action = actions.add_parser("install")
    action.add_argument("names", nargs="+", choices=LOADERS)
    action = actions.add_parser("download", help="only the files of a mod loader, for every version")
    action.add_argument("loader", choices=("forge", "neoforge"))
    action = actions.add_parser("run")
    action.add_argument("name", choices=LOADERS)
    action.add_argument("mods", nargs="*", type=Path)
    args = parser.parse_args()
    if args.action == "install":
        for name in args.names:
            install(name)
    elif args.action == "download":
        for name in LOADERS:
            if name.startswith(args.loader + "-"):
                download_loader(name)
                print(f"{name}: downloaded", flush=True)
    else:
        game_dir = HOME / "games" / args.name
        shutil.rmtree(game_dir / "mods", ignore_errors=True)
        raise SystemExit(start(args.name, game_dir, args.mods).wait())


if __name__ == "__main__":
    main()
