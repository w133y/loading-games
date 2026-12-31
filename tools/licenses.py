"""Collects the licenses of everything inside loadinggames.dll: python tools/licenses.py

Writes licenses/Rust-libraries.txt. Run it after every change of games/native/Cargo.lock; with
--check it only tells whether the file is up to date.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NATIVE = ROOT / "games" / "native"
OUTPUT = ROOT / "licenses" / "Rust-libraries.txt"
TARGET = "x86_64-pc-windows-msvc"
# Published without a license file; the line comes from LICENSE-MIT in its repository.
NO_FILE = {"jni": "Copyright (c) 2016 Prevoty, Inc. and jni-rs contributors"}


def cargo(*arguments):
    command = ["cargo", *arguments, "--locked"]
    return subprocess.run(command, cwd=NATIVE, check=True, capture_output=True, encoding="utf-8").stdout


def words(text):
    return " ".join(text.split())


def main():
    # Without macros: they run at build time and are not in the library.
    tree = cargo("tree", "-e", "normal,no-proc-macro", "--target", TARGET, "--prefix", "none", "--format", "{p}")
    used = {tuple(line.split()[:2]) for line in tree.splitlines()} - {("loadinggames", "v0.1.0")}
    packages = json.loads(cargo("metadata", "--format-version", "1"))["packages"]

    entries = [("Rust standard library", "MIT OR Apache-2.0", "Copyright (c) The Rust Project Contributors")]
    for package in sorted(packages, key=lambda package: (package["name"], package["version"])):
        if (package["name"], "v" + package["version"]) not in used or package["name"] == "loadinggames":
            continue
        if "MIT" not in package["license"]:
            raise SystemExit(f"{package['name']} is not under the MIT license: {package['license']}")
        folder = Path(package["manifest_path"]).parent
        files = [f for f in folder.iterdir() if re.fullmatch(r"(?i)license([-.]mit)?(\.md|\.txt)?", f.name)]
        files.sort(key=lambda file: "mit" not in file.name.lower())
        if files:
            text = files[0].read_text(encoding="utf-8")
            if "Permission is hereby granted, free of charge" not in words(text):
                raise SystemExit(f"{files[0]} does not look like the MIT license")
            lines = [words(line) for line in text.splitlines() if re.match(r"(?i)\s*copyright\b", line)]
            copyright = "\n".join(lines) or "Copyright (c) the authors"
        else:
            copyright = NO_FILE[package["name"]]
        entries.append((f"{package['name']} {package['version']}", package["license"], copyright))

    listed = "\n\n".join(f"{name} ({license})\n{copyright}" for name, license, copyright in entries)
    license = (ROOT / "LICENSE").read_text(encoding="utf-8").split("\n\n", 2)[2].strip()
    text = (
        "loadinggames.dll contains these libraries. All of them are used here under the MIT license,\n"
        f"its text is below the list.\n\n{listed}\n\n\nMIT License\n\n{license}\n"
    )
    if "--check" in sys.argv:
        if not OUTPUT.exists() or OUTPUT.read_text(encoding="utf-8") != text:
            raise SystemExit(f"{OUTPUT.name} is out of date, run tools/licenses.py")
        return
    OUTPUT.write_text(text, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
