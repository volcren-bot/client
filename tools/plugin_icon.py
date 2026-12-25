import struct
import subprocess
import sys
from pathlib import Path

DETAIL = 8
BORDER = 0xFF000001
NEIGHBOURS = ((1, 0), (-1, 0), (0, 1), (0, -1))


def render(svg, side):
    side *= DETAIL
    png = subprocess.run(
        ["rsvg-convert", "-w", str(side), "-h", str(side), svg],
        check=True,
        capture_output=True,
    ).stdout
    return subprocess.run(
        ["magick", "png:-", "-depth", "8", "RGBA:-"],
        input=png,
        check=True,
        capture_output=True,
    ).stdout


def pixel(art, side, column, row):
    total = [0, 0, 0]
    coverage = 0
    for y in range(row * DETAIL, (row + 1) * DETAIL):
        for x in range(column * DETAIL, (column + 1) * DETAIL):
            at = (y * side * DETAIL + x) * 4
            alpha = art[at + 3]
            coverage += alpha
            for channel in range(3):
                total[channel] += art[at + channel] * alpha
    if coverage < 128 * DETAIL * DETAIL:
        return 0
    red, green, blue = (round(channel / coverage) for channel in total)
    return 0xFF000000 | red << 16 | green << 8 | blue


def bordered(pixels):
    size = len(pixels)

    def touches(x, y):
        return any(
            0 <= x + i < size and 0 <= y + j < size and pixels[y + j][x + i]
            for i, j in NEIGHBOURS
        )

    return [
        [
            pixels[y][x] or (BORDER if touches(x, y) else 0)
            for x in range(size)
        ]
        for y in range(size)
    ]


def main():
    if len(sys.argv) < 3:
        sys.exit("usage: plugin_icon.py <size> <icon.svg>...")
    size = int(sys.argv[1])
    side = size - 2
    for name in sys.argv[2:]:
        art = render(name, side)
        pixels = [[0] * size for _ in range(size)]
        for y in range(side):
            for x in range(side):
                pixels[y + 1][x + 1] = pixel(art, side, x, y)
        flat = [value for row in bordered(pixels) for value in row]
        Path(name).with_suffix(".bin").write_bytes(
            struct.pack(f"<{size * size}I", *flat)
        )


main()
