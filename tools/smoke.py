"""Starts the game with the mod and tells whether the minigame works.

    python tools/smoke.py fabric-1.20.1 build/libs

The version has to be installed with tools/play.py. At first the minigame plays itself. On Linux and
macOS the game is then started once more and gets real key presses and clicks, also on the icon of
the title screen, so nobody should use the computer meanwhile. Pictures of the screen and the logs
are put together into one page in build/smoke.

Both need the Python package pillow. Linux also needs xdotool, xprop, wmctrl and ImageMagick, macOS
needs the Python package pyobjc-framework-Quartz.
With --wayland the game uses a Wayland compositor, sway, whose screen is a window of an X server. That
needs grim too.
"""

import argparse
import base64
import html
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import time
import traceback
from pathlib import Path

import play

SYSTEM = platform.system()
LIMIT = 240
# From the right bottom corner of the window.
ICON = (24, 64)
# Minecraft draws everything twice as big only in a window of at least this size.
NARROW = (640, 480)
# Of the panel.
BACKGROUND = (0xEF, 0x32, 0x3D)
# The share of the screen that has this color with the panel in a narrow window.
LEAST = 0.03
OPTIONS = {
    "version": "3465",
    "onboardAccessibility": "false",
    "narrator": "0",
    "tutorialStep": "none",
    "pauseOnLostFocus": "false",
    "guiScale": "2",
}


class Linux:
    """The game, or the compositor that it uses, has the only usual window."""

    KEYS = {"space": "space", "tab": "Tab", "escape": "Escape", "full screen": "F11"}

    def window(self):
        command = ["xprop", "-root", "_NET_CLIENT_LIST"]
        answer = subprocess.run(command, check=True, capture_output=True, text=True).stdout
        return re.search(r"0x\w+", answer)[0]

    def activate(self, _process):
        """The window manager has done it."""

    def key(self, name):
        subprocess.run(["xdotool", "key", self.KEYS[name]], check=True)

    def corner(self):
        """The right bottom one, inside of the window."""
        command = ["xdotool", "getwindowgeometry", "--shell", self.window()]
        answer = subprocess.run(command, check=True, capture_output=True, text=True).stdout
        size = dict(line.split("=") for line in answer.splitlines())
        return int(size["WIDTH"]), int(size["HEIGHT"])

    def click_icon(self, _process, hold=0.5):
        right, bottom = self.corner()
        # Inside of the window: xdotool is wrong about its place when it has a frame.
        place = ["--window", self.window(), str(right - ICON[0]), str(bottom - ICON[1])]
        click = ["sleep", "0.3", "mousedown", "1", "sleep", str(hold), "mouseup", "1"]
        subprocess.run(["xdotool", "mousemove", *place, *click], check=True)

    def narrow(self, _process):
        """Makes the window as narrow as it can be without a change of the size of the icon."""
        subprocess.run(["xdotool", "windowsize", self.window(), *map(str, NARROW)], check=True)

    def quit(self):
        """Closes the window the usual way."""
        subprocess.run(["wmctrl", "-i", "-c", self.window()], check=True)


class Wayland(Linux):
    """The window of the compositor shows only the game."""

    def corner(self):
        """Of the game in the window of the compositor."""

        def windows(node):
            if "pid" in node:
                yield node["rect"]
            for inner in node["nodes"] + node["floating_nodes"]:
                yield from windows(inner)

        command = ["swaymsg", "--raw", "--type", "get_tree"]
        place = next(windows(json.loads(subprocess.run(command, check=True, capture_output=True).stdout)))
        return place["x"] + place["width"], place["y"] + place["height"]

    def narrow(self, _process):
        width, height = NARROW
        size = f"floating enable, resize set width {width} px height {height} px, move position center"
        subprocess.run(["swaymsg", size], check=True)

    def quit(self):
        subprocess.run(["swaymsg", "kill"], check=True)


class Mac:
    KEYS = {"space": 49, "tab": 48, "escape": 53, "full screen": 103}

    def __init__(self):
        import Quartz

        self.quartz = Quartz

    def quit(self):
        """Command and Q."""
        for down in (True, False):
            event = self.quartz.CGEventCreateKeyboardEvent(None, 12, down)
            self.quartz.CGEventSetFlags(event, self.quartz.kCGEventFlagMaskCommand)
            self.post(event, 0.06)

    def post(self, event, wait):
        self.quartz.CGEventPost(self.quartz.kCGHIDEventTap, event)
        time.sleep(wait)

    def key(self, name):
        for down in (True, False):
            self.post(self.quartz.CGEventCreateKeyboardEvent(None, self.KEYS[name], down), 0.06)

    def activate(self, process):
        """A program that was not started from the desktop may stay behind the others."""
        x, y, width, height = self.window(process)
        self.click(x + width // 2, y + height // 2)

    def click_icon(self, process, hold=0.5):
        x, y, width, height = self.window(process)
        self.click(x + width - ICON[0], y + height - ICON[1], hold)

    def click(self, x, y, hold=0.06):
        q = self.quartz
        for kind, wait in ((q.kCGEventMouseMoved, 0.3), (q.kCGEventLeftMouseDown, hold), (q.kCGEventLeftMouseUp, 0)):
            self.post(q.CGEventCreateMouseEvent(None, kind, (x, y), q.kCGMouseButtonLeft), wait)

    def narrow(self, process):
        """Drags the corner of the window, as a player does. The frame is a part of this height."""
        q = self.quartz
        x, y, width, height = self.window(process)
        x, y, left = x + width - 3, y + height - 3, width - NARROW[0]
        self.post(q.CGEventCreateMouseEvent(None, q.kCGEventMouseMoved, (x, y), q.kCGMouseButtonLeft), 0.3)
        self.post(q.CGEventCreateMouseEvent(None, q.kCGEventLeftMouseDown, (x, y), q.kCGMouseButtonLeft), 0.1)
        for step in range(1, 21):
            place = (x - left * step // 20, y)
            self.post(q.CGEventCreateMouseEvent(None, q.kCGEventLeftMouseDragged, place, q.kCGMouseButtonLeft), 0.02)
        self.post(q.CGEventCreateMouseEvent(None, q.kCGEventLeftMouseUp, place, q.kCGMouseButtonLeft), 0.3)
        # Who drags the window of the game gives it the keyboard.
        self.activate(process)

    def window(self, process):
        q = self.quartz
        windows = q.CGWindowListCopyWindowInfo(q.kCGWindowListOptionOnScreenOnly, q.kCGNullWindowID)
        places = [window["kCGWindowBounds"] for window in windows if window["kCGWindowOwnerPID"] == process]
        place = max(places, key=lambda place: place["Width"] * place["Height"])
        return tuple(int(place[name]) for name in ("X", "Y", "Width", "Height"))


# What takes a picture of the whole screen. Nobody needs one of a computer that is in use.
CAMERAS = {
    "Linux": ("import", "-window", "root"),
    "Wayland": ("grim",),
    "Darwin": ("screencapture", "-x"),
}


def test_environment(pictures, wayland):
    """What a computer without a graphics card needs to start the game."""
    if wayland:
        return {"SDL_VIDEO_DRIVER": "wayland"}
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
        self.camera = CAMERAS.get("Wayland" if args.wayland else SYSTEM)
        self.problems = []
        # Without a loading window of the mod loader the panel takes the whole window.
        self.covers_icon = args.name.startswith(
            ("fabric", "forge-1.18", "forge-1.19", "forge-26.3", "forge-26.4")
        )
        self.folder = play.HOME / "games" / args.name
        self.folder.mkdir(parents=True, exist_ok=True)
        # Another version of the mod may be in there.
        shutil.rmtree(self.folder / "mods", ignore_errors=True)
        options = "".join(f"{key}:{value}\n" for key, value in OPTIONS.items())
        (self.folder / "options.txt").write_text(options, encoding="utf-8")
        self.log_file = self.folder / "loadinggames" / "latest.log"
        self.log_file.unlink(missing_ok=True)
        self.start = time.time()
        # Newer versions would use Vulkan, which draws nothing on a Mac without a graphics card.
        more = ("--graphicsBackend", "opengl") if SYSTEM == "Darwin" else ()
        self.game = play.start(args.name, self.folder, args.mods, args.memory, more, environment)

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
        if self.camera:
            file = self.pictures / f"{self.name} {time.time() - self.start:05.1f} {name}.png"
            subprocess.run([*self.camera, str(file)], check=False, timeout=20)

    def check_picture(self, name, shows_panel):
        """The log does not tell whether the panel can really be seen. Returns its share of the screen."""
        self.picture(name)
        from PIL import Image

        file = max(self.pictures.glob(f"{self.name} *{name}.png"))
        pixels = list(Image.open(file).convert("RGB").resize((320, 180), Image.Resampling.NEAREST).getdata())
        # Every screen has its own idea of colors.
        near = sum(all(abs(a - b) < 40 for a, b in zip(pixel, BACKGROUND)) for pixel in pixels)
        share = near / len(pixels)
        print(f"{self.name}, {name}: {share:.1%} of the screen look like the panel")
        self.check(f"{name}: the panel {'can not' if shows_panel else 'can still'} be seen", (share > LEAST) == shows_panel)
        return share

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
        time.sleep(1)
        if run.read_log():
            run.picture()
    time.sleep(5)
    run.picture("title screen")
    run.check_end()


def press(run, desktop):
    while run.loading() and "Panel is open" not in run.read_log():
        time.sleep(0.1)
    time.sleep(0.6)
    desktop.activate(run.game.pid)
    time.sleep(0.4)
    desktop.key("tab")
    presses = 0
    while run.loading():
        desktop.key("space")
        presses += 1
        # Often enough that one comes while the title screen is already there behind the panel.
        time.sleep(0.5 if presses < 4 else 0.1)
        if presses == 4:
            run.picture("keys")
    if not run.check_end():
        return
    # Nobody stops in time. This one is for the game and must not press a button of its title screen.
    desktop.key("space")
    inputs = int(re.search(r"(\d+) inputs", run.read_log())[1])
    # Fewer means that the game had the keyboard for a while.
    run.check(f"only {inputs} of {presses + 1} keys have come", inputs > presses * 3 // 4)
    print(f"{inputs} of {presses + 1} keys", flush=True)

    def last(line):
        """True when the log ends with this line."""
        time.sleep(1)
        return line in run.read_log().splitlines()[-1]

    time.sleep(6)
    # Shorter than any person can, like from a touchpad.
    desktop.click_icon(run.game.pid, hold=0.01)
    run.check("the icon does not open the panel", last("Opened from the title screen"))
    check_sizes(run, desktop, run.check_picture("icon", True))
    desktop.key("space")
    time.sleep(0.5)
    desktop.key("escape")
    run.check("Esc does not close the panel", last("closed by the player"))
    run.check_picture("closed", False)
    if not run.covers_icon:
        desktop.click_icon(run.game.pid)
        run.check("the icon does not open the panel again", last("Opened from the title screen"))
        desktop.click_icon(run.game.pid)
        run.check("the icon does not close the panel", last("closed from the title screen"))
    if not run.check("the game has stopped", run.game.poll() is None):
        return
    # The panel must not disturb the end of the game.
    desktop.click_icon(run.game.pid)
    run.check("the icon does not open the panel before the end", last("Opened from the title screen"))
    run.check_picture("before the end", True)
    desktop.quit()
    run.check("the game has not closed well", run.game.wait(timeout=30) == 0)


def check_sizes(run, desktop, usual):
    """The panel follows the window, and F11 in the panel is for the game."""
    desktop.narrow(run.game.pid)
    time.sleep(1)
    narrow = run.check_picture("narrow", True)
    run.check("the window has not got narrower", narrow < usual * 0.9)
    desktop.key("full screen")
    time.sleep(3)
    full = run.check_picture("full screen", True)
    run.check("F11 in the panel does not make the game full screen", full > narrow * 1.5)
    desktop.key("full screen")
    time.sleep(3)
    again = run.check_picture("narrow again", True)
    run.check("the panel has another size after the full screen", abs(again - narrow) < 0.02)


def write_report(file, runs, pictures, problems):
    parts = [
        f"<!doctype html><meta charset=utf-8><title>{file.stem}</title>",
        "<style>body{margin:0;background:#888} div{display:flex;flex-wrap:wrap;gap:4px}"
        "figure{margin:0;width:24.5vw} img{width:100%}</style>",
        *(f"<h2>{html.escape(problem)}</h2>" for problem in problems),
        "<div>",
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
    parser.add_argument("--wayland", action="store_true")
    args = parser.parse_args()

    pictures = play.ROOT / "build" / "smoke" / args.name
    pictures.mkdir(parents=True, exist_ok=True)
    for old in pictures.glob("*.png"):
        old.unlink()
    environment = test_environment(pictures, args.wayland)
    # NeoForge 26 has no early window where this is set.
    os.environ.pop("CI", None)

    runs = []
    with Run(args, "1 by itself", pictures, environment | {"LOADINGGAMES_AUTOPLAY": args.game}) as run:
        runs.append(run)
        watch(run)
    desktop = Wayland if args.wayland else {"Linux": Linux, "Darwin": Mac}.get(SYSTEM)
    if desktop:
        with Run(args, "2 by hand", pictures, environment) as run:
            runs.append(run)
            press(run, desktop())

    system = "Wayland" if args.wayland else SYSTEM
    problems = [problem for run in runs for problem in run.problems]
    write_report(pictures.with_name(f"{args.name}-{system}.html"), runs, pictures, problems)
    if problems:
        for run in runs:
            if run.problems:
                print("\n".join(run.console.splitlines()[-60:]))
        sys.exit("\n".join(problems))
    print(f"{args.name}: fine")


if __name__ == "__main__":
    main()
