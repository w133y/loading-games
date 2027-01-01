"""Draws the icon of the mod: two paddles of Ping Pong and a ball flying between them.

    python tools/icon.py

It looks like the game itself: one red, white and white that lets the red through.
"""

from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SIZE = 25
RED = (239, 50, 61)
# Left, top, width, height, how white. Later shapes cover earlier ones.
SHAPES = [
    *((12, top, 1, 3, 0.35) for top in range(1, SIZE, 4)),
    # The trail of the ball, brighter and bigger towards it.
    (6, 6, 2, 2, 0.25),
    (7, 7, 2, 2, 0.4),
    (8, 8, 3, 3, 0.6),
    (9, 9, 3, 3, 0.8),
    (10, 10, 4, 4, 1),
    (3, 3, 3, 10, 1),
    (19, 12, 3, 10, 1),
]
FILES = {
    "launchers/common/resources/loadinggames.png": 200,
    "publish/icon.png": 400,
}


def main():
    image = Image.new("RGB", (SIZE, SIZE), RED)
    for left, top, width, height, white in SHAPES:
        color = tuple(round(channel + (255 - channel) * white) for channel in RED)
        image.paste(color, (left, top, left + width, min(top + height, SIZE)))
    for file, size in FILES.items():
        output = ROOT / file
        output.parent.mkdir(parents=True, exist_ok=True)
        image.resize((size, size), Image.Resampling.NEAREST).save(output, optimize=True)


if __name__ == "__main__":
    main()
