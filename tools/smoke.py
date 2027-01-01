"""Starts the game with the mod and tells whether the minigame works.

    python tools/smoke.py fabric-1.20.1 build/libs/loadinggames-1.0.1+fabric-1.20.1.jar

The version has to be installed with tools/play.py. At first the minigame plays itself. On Linux and
macOS the game is then started once more and gets real key presses and clicks, also on the icon of
the title screen, so nobody should use the computer meanwhile. Pictures of the screen and the logs
are put together into one page in build/smoke.

Linux needs xdotool and ImageMagick, macOS needs the Python package pyobjc-framework-Quartz.
"""

import argparse
import base64
import html
import platform
import re
import subprocess
import sys
import time
import traceback
from pathlib import Path

import play

SYSTEM = platform.system()
LIMIT = 240
OPTIONS = {
    "version": "3465",
    "onboardAccessibility": "false",
    "narrator": "0",
    "tutorialStep": "none",
    "pauseOnLostFocus": "false",
    "guiScale": "2",
}


class Linux:
    KEYS = {"space": "space", "tab": "Tab", "escape": "Escape"}

    def key(self, name):
        subprocess.run(["xdotool", "key", self.KEYS[name]], check=True)

    def click(self, x, y):
        place = [str(x), str(y)]
        subprocess.run(["xdotool", "mousemove", *place, "sleep", "0.3", "click", "1"], check=True)

    def window(self, _process):
        search = ["xdotool", "search", "--onlyvisible", "--name", "^Minecraft"]
        found = subprocess.run(search, capture_output=True, text=True).stdout.split()
        windows = []
        for window in found:
            answer = subprocess.run(
                ["xdotool", "getwindowgeometry", "--shell", window], capture_output=True, text=True
            ).stdout
            values = dict(line.split("=") for line in answer.splitlines())
            windows.append(tuple(int(values[name]) for name in ("X", "Y", "WIDTH", "HEIGHT")))
        return max(windows, key=lambda window: window[2] * window[3])


class Mac:
    KEYS = {"space": 49, "tab": 48, "escape": 53}

    def __init__(self):
        import Quartz

        self.quartz = Quartz

    def post(self, event, wait):
        self.quartz.CGEventPost(self.quartz.kCGHIDEventTap, event)
        time.sleep(wait)

    def key(self, name):
        for down in (True, False):
            self.post(self.quartz.CGEventCreateKeyboardEvent(None, self.KEYS[name], down), 0.06)

    def click(self, x, y):
        q = self.quartz
        for kind, wait in ((q.kCGEventMouseMoved, 0.3), (q.kCGEventLeftMouseDown, 0.06), (q.kCGEventLeftMouseUp, 0)):
            self.post(q.CGEventCreateMouseEvent(None, kind, (x, y), q.kCGMouseButtonLeft), wait)

    def window(self, process):
        q = self.quartz
        windows = q.CGWindowListCopyWindowInfo(q.kCGWindowListOptionOnScreenOnly, q.kCGNullWindowID)
        places = [window["kCGWindowBounds"] for window in windows if window["kCGWindowOwnerPID"] == process]
        place = max(places, key=lambda place: place["Width"] * place["Height"])
        return tuple(int(place[name]) for name in ("X", "Y", "Width", "Height"))


def take_picture(file):
    command = {"Linux": ["import", "-window", "root"], "Darwin": ["screencapture", "-x"]}.get(SYSTEM)
    if command:
        subprocess.run([*command, str(file)], check=False, timeout=20)


def test_environment(pictures):
    """What a computer without a graphics card needs to start the game."""
    if SYSTEM == "Linux":
        # Minecraft 26 wants a window with sRGB, which Xvfb only has through EGL.
        return {"SDL_VIDEO_FORCE_EGL": "1"}
    if SYSTEM == "Darwin":
        library = pictures / "software_gl.dylib"
        source = Path(__file__).with_name("software_gl.m")
        options = ["-dynamiclib", "-DGL_SILENCE_DEPRECATION", "-framework", "AppKit"]
        subprocess.run(["clang", *options, "-o", str(library), str(source)], check=True)
        return {"DYLD_INSERT_LIBRARIES": str(library)}
    return {}


class Run:
    """One start of the game."""

    def __init__(self, args, name, pictures, environment):
        self.name = name
        self.pictures = pictures
        self.problems = []
        self.folder = play.HOME / "games" / args.name
        self.folder.mkdir(parents=True, exist_ok=True)
        options = "".join(f"{key}:{value}\n" for key, value in OPTIONS.items())
        (self.folder / "options.txt").write_text(options, encoding="utf-8")
        self.log_file = self.folder / "loadinggames" / "latest.log"
        self.log_file.unlink(missing_ok=True)
        self.start = time.time()
        self.game = play.start(args.name, self.folder, args.mods, args.memory, environment=environment)

    def __enter__(self):
        return self

    def __exit__(self, _kind, error, _trace):
        self.game.kill()
        self.game.wait()
        self.log = self.read_log()
        self.console = (self.folder / "console.log").read_text(encoding="utf-8", errors="replace")
        print(f"== {self.name}\n{self.log or 'The minigame has not started'}")
        if isinstance(error, Exception):
            traceback.print_exception(error)
            self.problems.append(f"{self.name}: {error!r}")
            return True
        return False

    def read_log(self):
        return self.log_file.read_text(encoding="utf-8") if self.log_file.exists() else ""

    def picture(self, name=""):
        take_picture(self.pictures / f"{self.name} {time.time() - self.start:05.1f} {name}.png")

    def check(self, what, good):
        if not good:
            self.problems.append(f"{self.name}: {what}")
        return good

    def loading(self):
        """True while the game loads."""
        if time.time() - self.start > LIMIT or self.game.poll() is not None:
            return False
        return "Closed" not in self.read_log() and "nothing to do" not in self.read_log()

    def check_end(self):
        if not self.check("the game has stopped", self.game.poll() is None):
            return False
        end = re.search(r"Closed: loading finished\. (\d+) frames", self.read_log())
        if self.check("the panel has not closed together with the loading screen", end):
            return self.check("the minigame has not been played", int(end[1]) >= 30)
        return False


def watch(run):
    while run.loading():
        time.sleep(2)
        if run.read_log():
            run.picture()
    time.sleep(5)
    run.picture("title screen")
    run.check_end()


def press(run, desktop):
    while run.loading() and "Panel is open" not in run.read_log():
        time.sleep(0.1)
    time.sleep(0.6)
    desktop.key("tab")
    presses = 0
    while run.loading():
        desktop.key("space")
        presses += 1
        time.sleep(0.5)
        if presses == 4:
            run.picture("keys")
    if not run.check_end():
        return
    inputs = int(re.search(r"(\d+) inputs", run.read_log())[1])
    run.check(f"only {inputs} of {presses + 1} keys have come", inputs > presses // 2)

    time.sleep(6)
    x, y, width, height = desktop.window(run.game.pid)
    icon = (x + width - 24, y + height - 64)
    desktop.click(*icon)
    time.sleep(1)
    run.picture("icon")
    desktop.key("space")
    time.sleep(0.5)
    desktop.key("escape")
    time.sleep(1)
    run.check("Esc does not close the panel", "closed by the player" in run.read_log())
    desktop.click(*icon)
    time.sleep(1)
    desktop.click(*icon)
    time.sleep(1)
    run.check("the icon does not close the panel", "closed from the title screen" in run.read_log())
    run.picture("closed")
    run.check("the game has stopped", run.game.poll() is None)


def write_report(file, runs, pictures):
    parts = [
        f"<!doctype html><meta charset=utf-8><title>{file.stem}</title>",
        "<style>body{margin:0;background:#888} div{display:flex;flex-wrap:wrap;gap:4px}"
        "figure{margin:0;width:24.5vw} img{width:100%}</style><div>",
    ]
    for picture in sorted(pictures.glob("*.png")):
        content = base64.b64encode(picture.read_bytes()).decode()
        parts.append(f"<figure>{picture.stem}<img src='data:image/png;base64,{content}'></figure>")
    parts.append("</div>")
    for run in runs:
        for name, text in (("mod", run.log), ("console", run.console)):
            parts.append(f"<h2>{run.name}, {name}</h2><pre>{html.escape(text)}</pre>")
    file.write_text("\n".join(parts), encoding="utf-8")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name", choices=play.LOADERS)
    parser.add_argument("mods", nargs="+", type=Path)
    parser.add_argument("--game", default="1", help="number of the minigame that plays itself")
    parser.add_argument("--memory", default="3G")
    args = parser.parse_args()

    pictures = play.ROOT / "build" / "smoke" / args.name
    pictures.mkdir(parents=True, exist_ok=True)
    for old in pictures.glob("*.png"):
        old.unlink()
    environment = test_environment(pictures)

    runs = []
    with Run(args, "1 by itself", pictures, environment | {"LOADINGGAMES_AUTOPLAY": args.game}) as run:
        runs.append(run)
        watch(run)
    desktop = {"Linux": Linux, "Darwin": Mac}.get(SYSTEM)
    if desktop:
        with Run(args, "2 by hand", pictures, environment) as run:
            runs.append(run)
            press(run, desktop())

    write_report(pictures.with_name(f"{args.name}-{SYSTEM}.html"), runs, pictures)
    problems = [problem for run in runs for problem in run.problems]
    if problems:
        for run in runs:
            if run.problems:
                print("\n".join(run.console.splitlines()[-60:]))
        sys.exit("\n".join(problems))
    print(f"{args.name}: fine")


if __name__ == "__main__":
    main()
