"""Compares the load time with and without the mod.

    gradlew benchmarkSetup
    python tools/bench.py --game <game folder with mods/ and config/> --runs 10

Runs alternate, the first two are thrown away. A start that crashes is reported and repeated.
While the mod is installed the minigame plays itself for the whole loading time, which is the worst
case for the load time.
"""

import argparse
import os
import shutil
import statistics
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUILD = ROOT / "launchers" / "neoforge-1.21.1" / "build"
SETUP = BUILD / "benchmark"


def setup(name):
    return (SETUP / f"{name}.txt").read_text(encoding="utf-8")


def launch(game, with_mod, memory, timeout, autoplay="0", keep_open=False):
    """`autoplay` is the number of the minigame that plays itself, None leaves it to a person."""
    mods = game / "mods"
    mods.mkdir(parents=True, exist_ok=True)
    for name, source, wanted in [
        ("loadinggames.jar", setup("mod"), with_mod),
        ("loadinggames-benchmark.jar", setup("benchmark-mod"), not keep_open),
    ]:
        (mods / name).unlink(missing_ok=True)
        if wanted:
            shutil.copyfile(source, mods / name)
    result = game / "benchmark.txt"
    result.unlink(missing_ok=True)

    moddev = BUILD / "moddev"
    env = dict(os.environ)
    env.pop("LOADINGGAMES_AUTOPLAY", None)
    if autoplay is not None:
        env["LOADINGGAMES_AUTOPLAY"] = autoplay
    env["CLASSPATH"] = setup("classpath")
    command = [
        setup("java"),
        f"-Xmx{memory}",
        f"@{moddev / 'clientRunVmArgs.txt'}",
        "net.neoforged.devlaunch.Main",
        f"@{moddev / 'clientRunProgramArgs.txt'}",
    ]
    with open(game / "console.log", "w", encoding="utf-8") as console:
        process = subprocess.Popen(command, cwd=game, env=env, stdout=console, stderr=console)
        if keep_open:
            return process
        try:
            process.wait(timeout)
        finally:
            process.kill()
    return int(result.read_text()) / 1000 if result.exists() else None


def measure(game, with_mod, memory, timeout, attempts=3):
    """Some modpacks crash now and then by themselves, so one crash does not stop the comparison."""
    for attempt in range(1, attempts + 1):
        seconds = launch(game, with_mod, memory, timeout)
        if seconds is not None:
            return seconds
        kept = game / f"console-crash-{'with' if with_mod else 'without'}-{attempt}.log"
        shutil.copyfile(game / "console.log", kept)
        print(f"{'with mod   ' if with_mod else 'without mod'} CRASHED, see {kept}", flush=True)
    raise SystemExit("The game does not finish loading")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--game", type=Path, default=ROOT / "run")
    parser.add_argument("--runs", type=int, default=10, help="counted runs of each kind")
    parser.add_argument("--memory", default="6G")
    parser.add_argument("--timeout", type=int, default=600)
    args = parser.parse_args()
    game = args.game.resolve()

    times = {True: [], False: []}
    for run in range(args.runs + 1):
        for with_mod in (True, False):
            seconds = measure(game, with_mod, args.memory, args.timeout)
            label = "with mod   " if with_mod else "without mod"
            print(f"{label} {seconds:7.2f} s{'  (warm-up)' if run == 0 else ''}", flush=True)
            if with_mod:
                log = (game / "loadinggames" / "latest.log").read_text(encoding="utf-8")
                print("  " + log.strip().splitlines()[-1], flush=True)
            if run > 0:
                times[with_mod].append(seconds)

    for with_mod, values in times.items():
        print(
            f"{'with' if with_mod else 'without':8} median {statistics.median(values):.2f} s, "
            f"range {min(values):.2f}..{max(values):.2f} s"
        )
    difference = statistics.median(times[True]) - statistics.median(times[False])
    print(f"difference {difference:+.2f} s ({difference / statistics.median(times[False]):+.1%})")


if __name__ == "__main__":
    main()
