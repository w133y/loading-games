"""The versions of the game that GitHub Actions tries the mod with, as its matrix."""

import json
import re
from pathlib import Path

from play import LOADERS, numbers

LAUNCHERS = Path(__file__).resolve().parent.parent / "launchers"
# Its library for the window does not run on a Mac with an Apple processor.
NOT_ON_MAC = "1.18.2"


def main():
    jars = [folder.name for folder in LAUNCHERS.iterdir() if re.fullmatch(r"\w+-[\d.]+", folder.name)]
    games = []
    newest = {}
    for name in LOADERS:
        loader, game = name.split("-")
        games.append({"version": name, "desktop": "Linux"})
        if numbers(game) >= (26, 3):
            games.append({"version": name, "desktop": "Wayland"})
        fitting = [jar for jar in jars if jar.startswith(loader + "-") and numbers(jar.split("-")[1]) <= numbers(game)]
        if fitting and game != NOT_ON_MAC:
            jar = max(fitting, key=lambda jar: numbers(jar.split("-")[1]))
            newest[jar] = max(newest.get(jar, name), name, key=lambda name: numbers(name.split("-")[1]))
    games += [{"version": name, "desktop": "macOS"} for name in newest.values()]
    print(json.dumps(games))


if __name__ == "__main__":
    main()
