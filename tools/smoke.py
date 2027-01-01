"""Starts the game with the mod, lets the minigame play itself and tells whether it worked.

    python tools/smoke.py fabric-1.20.1 build/libs/loadinggames-1.0.1+fabric-1.20.1.jar

Works on Windows, Linux and macOS. The version has to be installed with tools/play.py. On Linux and
macOS it also takes pictures of the screen, into build/smoke.
"""

import argparse
import platform
import re
import subprocess
import sys
import time
from pathlib import Path

import play

LIMIT = 240
OPTIONS = {
    "version": "3465",
    "onboardAccessibility": "false",
    "narrator": "0",
    "tutorialStep": "none",
    "pauseOnLostFocus": "false",
    "guiScale": "2",
}


def take_picture(file):
    command = {"Linux": ["import", "-window", "root"], "Darwin": ["screencapture", "-x"]}
    command = command.get(platform.system())
    if command:
        subprocess.run([*command, str(file)], check=False, timeout=20)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name", choices=play.LOADERS)
    parser.add_argument("mods", nargs="+", type=Path)
    parser.add_argument("--game", default="1", help="number of the minigame that plays itself")
    parser.add_argument("--memory", default="3G")
    args = parser.parse_args()

    pictures = play.ROOT / "build" / "smoke" / args.name
    pictures.mkdir(parents=True, exist_ok=True)
    game_dir = play.HOME / "games" / args.name
    game_dir.mkdir(parents=True, exist_ok=True)
    options = "".join(f"{key}:{value}\n" for key, value in OPTIONS.items())
    (game_dir / "options.txt").write_text(options, encoding="utf-8")
    log = game_dir / "loadinggames" / "latest.log"
    log.unlink(missing_ok=True)

    environment = {"LOADINGGAMES_AUTOPLAY": args.game}
    game = play.start(args.name, game_dir, args.mods, args.memory, environment=environment)
    start = time.time()
    text = ""
    try:
        for number in range(LIMIT):
            time.sleep(1)
            text = log.read_text(encoding="utf-8") if log.exists() else ""
            if text and number % 2 == 0:
                take_picture(pictures / f"{time.time() - start:05.1f}.png")
            if "Closed" in text or "nothing to do" in text or game.poll() is not None:
                break
        time.sleep(5)
        take_picture(pictures / "after.png")
        alive = game.poll() is None
    finally:
        game.kill()
        game.wait()

    print(text or "The minigame has not started")
    done = re.search(r"Closed: loading finished\. (\d+) frames, (\d+) late", text)
    problems = []
    if not alive:
        problems.append(f"the game has stopped with the code {game.returncode}")
    if not done:
        problems.append("the panel has not closed together with the loading screen")
    elif int(done[1]) < 30:
        problems.append("the minigame has not been played")
    if problems:
        console = (game_dir / "console.log").read_text(encoding="utf-8", errors="replace")
        print("\n".join(console.splitlines()[-60:]))
        sys.exit(f"{args.name}: " + ", ".join(problems))
    print(f"{args.name}: fine")


if __name__ == "__main__":
    main()
