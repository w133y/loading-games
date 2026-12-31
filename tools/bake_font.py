"""Turns Monocraft into the bitmap table of the panel: python tools/bake_font.py Monocraft.ttf

At size 9 one unit of the font is exactly one pixel. Monocraft is under the SIL Open Font
License, see licenses/Monocraft-OFL.txt.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROWS = 12
# Latin and Cyrillic of the European languages: everybody can translate the panel in its config.
WANTED = [*range(0x21, 0x7F), *range(0xA1, 0x180), *range(0x400, 0x460), 0x490, 0x491, 0x2019, 0x2026]

# Letters that the font does not have: another one and what is added to its rows.
MADE_OF = {"Ґ": ("Г", {1: 0x08}), "ґ": ("г", {3: 0x08})}


def bake(font, char):
    if char in MADE_OF:
        base, added = MADE_OF[char]
        return [row | added.get(y, 0) for y, row in enumerate(bake(font, base))]
    image = Image.new("1", (8, ROWS))
    ImageDraw.Draw(image).text((0, 1), char, font=font, fill=1)
    return [sum((128 >> x) if image.getpixel((x, y)) else 0 for x in range(8)) for y in range(ROWS)]


def main():
    font = ImageFont.truetype(sys.argv[1], 9)
    missing = bake(font, "\uFFFF")
    lines = []
    for char in map(chr, WANTED):
        rows = bake(font, char)
        if rows == missing or not any(rows):
            print(f"not in the font: U+{ord(char):04X} {char}")
            continue
        name = {"'": "\\'", "\\": "\\\\"}.get(char, char)
        lines.append(f"    ('{name}', [{', '.join(f'0x{row:02X}' for row in rows)}]),\n")
    output = Path(__file__).resolve().parent.parent / "games" / "native" / "src" / "font.rs"
    output.write_text(
        "//! Monocraft at its native pixel size, made by tools/bake_font.py.\n\n"
        f"pub const ROWS: usize = {ROWS};\n\n"
        "/// Sorted by character. One byte per row, the leftmost pixel is the highest bit.\n"
        f"pub static GLYPHS: [(char, [u8; ROWS]); {len(lines)}] = [\n{''.join(lines)}];\n",
        encoding="utf-8",
        newline="\n",
    )


if __name__ == "__main__":
    main()
