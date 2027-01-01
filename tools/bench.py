"""Compares the load time with and without the mod.

    python tools/play.py install forge-1.20.1
    python tools/bench.py forge-1.20.1 build/libs/loadinggames-1.1.0+forge-1.20.1.jar

Runs alternate, the first two are thrown away. While the mod is installed the minigame plays itself
for the whole loading time, which is the worst case for the load time. With --pack the game gets the
mods and settings from a folder with mods/ and config/ inside.

The clock stops at the last "Created: ... atlas" in the output. Every version of Minecraft writes
these lines at the end of the loading, when the textures are ready.
"""

import argparse
import re
import shutil
import statistics
import time
from pathlib import Path

import play

# The textures are followed by nothing for so long when the loading is over.
QUIET = 4
FINISHED = re.compile(rb"Created: \S+ \S*textures/atlas/")


def load_time(name, game, mods, memory, timeout):
    """Seconds until the textures were ready, or None if the game has stopped."""
    shutil.rmtree(game / "mods", ignore_errors=True)
    start = time.perf_counter()
    process = play.start(name, game, mods, memory, environment={"LOADINGGAMES_AUTOPLAY": "0"})
    finished = None
    rest = b""
    try:
        with open(game / "console.log", "rb") as console:
            while True:
                now = time.perf_counter() - start
                new = console.read()
                *lines, rest = (rest + new).split(b"\n")
                if any(FINISHED.search(line) for line in lines):
                    finished = now
                if finished is not None and now - finished > QUIET:
                    return finished
                if process.poll() is not None or now > timeout:
                    return None
                time.sleep(0.01)
    finally:
        process.kill()
        process.wait()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name", choices=play.LOADERS)
    parser.add_argument("mod", type=Path)
    parser.add_argument("--pack", type=Path, help="folder with mods/ and config/")
    parser.add_argument("--runs", type=int, default=10, help="counted runs of each kind")
    parser.add_argument("--memory", default="4G")
    parser.add_argument("--timeout", type=int, default=600)
    args = parser.parse_args()

    game = play.HOME / "bench" / args.name
    game.mkdir(parents=True, exist_ok=True)
    if not (game / "options.txt").exists():
        options = "version:3465\nonboardAccessibility:false\npauseOnLostFocus:false\n"
        (game / "options.txt").write_text(options, encoding="utf-8")
    pack = []
    if args.pack:
        pack = sorted((args.pack / "mods").glob("*.jar"))
        if (args.pack / "config").is_dir():
            shutil.copytree(args.pack / "config", game / "config", dirs_exist_ok=True)

    times = {True: [], False: []}
    for run in range(args.runs + 1):
        for with_mod in (run % 2 == 0, run % 2 != 0):  # None of them always comes first.
            mods = [*pack, args.mod] if with_mod else pack
            seconds = load_time(args.name, game, mods, args.memory, args.timeout)
            if seconds is None:
                raise SystemExit(f"The game does not finish loading, see {game / 'console.log'}")
            line = f"{'with mod   ' if with_mod else 'without mod'} {seconds:7.2f} s"
            if with_mod:
                log = (game / "loadinggames" / "latest.log").read_text(encoding="utf-8")
                line += "  " + log.strip().splitlines()[-1]
            print(line + ("  (warm-up)" if run == 0 else ""), flush=True)
            if run > 0:
                times[with_mod].append(seconds)

    for with_mod, values in times.items():
        print(
            f"{'with' if with_mod else 'without':8} median {statistics.median(values):.2f} s, "
            f"range {min(values):.2f}..{max(values):.2f} s"
        )
    difference = statistics.median(times[True]) - statistics.median(times[False])
    print(f"{args.name}: difference {difference:+.2f} s ({difference / statistics.median(times[False]):+.1%})")


if __name__ == "__main__":
    main()
