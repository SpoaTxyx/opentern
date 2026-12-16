#!/usr/bin/env python3
"""Regenerates the OpenDesk Terminal icons from the design in
packaging/linux/opentern.svg (dark green tile, three candlesticks and a
rising line).

Pure Python 3, no dependencies: the shapes are simple enough to rasterise
from their signed distances, so this runs anywhere the packaging scripts
run (the Windows CI runner included) without resvg or ImageMagick. That
matters because the binary icons can't be committed through every tool
that edits this repo; the packaging scripts regenerate them before
building, so installers and release zips always carry the current icon.

Writes:
  packaging/linux/icon-1024.png   (macOS .icns source)
  crates/app/assets/icon-512.png  (window icon fallback asset)
  crates/app/assets/opentern.ico  (Windows exe + installer icon)

The SVG files in packaging/linux/ are the same design for Linux desktops;
keep them in sync with the constants below. The app's window icon is drawn
procedurally in crates/app/src/windows.rs from the same shapes.

    python3 scripts/make-icons.py
"""

import math
import pathlib
import struct
import zlib
from array import array

ROOT = pathlib.Path(__file__).resolve().parent.parent

# The design, in the SVG's 1024x1024 space.
BG_TOP = (0x12, 0x3B, 0x2A)
BG_BOTTOM = (0x0A, 0x1F, 0x16)
BORDER = (0x2E, 0x7D, 0x5B)
LINE = (0xE8, 0xF5, 0xEE)
# (wick x, wick top, wick bottom, body x, body y, body w, body h, colour)
CANDLES = [
    (300, 300, 700, 232, 400, 136, 210, (0xE4, 0x57, 0x2E)),
    (512, 220, 640, 444, 320, 136, 230, (0x2F, 0xBF, 0x71)),
    (724, 330, 730, 656, 430, 136, 200, (0xF2, 0xB7, 0x05)),
]
POLYLINE = [(190, 760), (400, 640), (560, 680), (830, 430)]


def _rrect(x, y, cx, cy, hx, hy, r):
    qx = abs(x - cx) - (hx - r)
    qy = abs(y - cy) - (hy - r)
    ax = qx if qx > 0 else 0.0
    ay = qy if qy > 0 else 0.0
    return math.hypot(ax, ay) + min(max(qx, qy), 0.0) - r


def _capsule(x, y, ax, ay, bx, by, r):
    pax, pay = x - ax, y - ay
    bax, bay = bx - ax, by - ay
    h = (pax * bax + pay * bay) / (bax * bax + bay * bay)
    h = 0.0 if h < 0 else 1.0 if h > 1 else h
    return math.hypot(pax - bax * h, pay - bay * h) - r


def render(size):
    """RGBA bytes for the icon at `size` px, anti-aliased from signed
    distances (coverage = clamp(0.5 - distance in output pixels))."""
    scale = size / 1024.0
    # Tiny sizes get a slightly bigger mark and bolder strokes, so the
    # candles survive at 16 px in Explorer and the taskbar.
    zoom = 1.12 if size <= 32 else 1.0
    bold = 1.8 if size <= 32 else 1.0
    px = array("f", bytes(16 * size * size))  # premultiplied RGBA, 0..1

    def blend(i, colour, cov):
        if cov <= 0:
            return
        a = cov  # every shape is opaque where it covers
        keep = 1.0 - a
        px[i] = colour[0] / 255.0 * a + px[i] * keep
        px[i + 1] = colour[1] / 255.0 * a + px[i + 1] * keep
        px[i + 2] = colour[2] / 255.0 * a + px[i + 2] * keep
        px[i + 3] = a + px[i + 3] * keep

    for row in range(size):
        y = (row + 0.5) / scale
        my = 512.0 + (y - 512.0) / zoom
        for col in range(size):
            x = (col + 0.5) / scale
            mx = 512.0 + (x - 512.0) / zoom
            i = (row * size + col) * 4

            def cov(d):
                c = 0.5 - d * scale * zoom
                return 0.0 if c < 0 else 1.0 if c > 1 else c

            # Tile with its diagonal gradient, then the border stroke.
            d = _rrect(x, y, 512, 512, 480, 480, 208)
            t = (x + y) / 2048.0
            t = 0.0 if t < 0 else 1.0 if t > 1 else t
            bg = tuple(BG_TOP[k] + (BG_BOTTOM[k] - BG_TOP[k]) * t for k in range(3))
            blend(i, bg, cov(d))
            blend(i, BORDER, cov(abs(d) - 5 * bold))
            # Candles: wick first, body over it.
            for wx, top, bottom, bx, by, bw, bh, colour in CANDLES:
                blend(i, colour, cov(_capsule(mx, my, wx, top, wx, bottom, 13 * bold)))
                blend(
                    i,
                    colour,
                    cov(_rrect(mx, my, bx + bw / 2, by + bh / 2, bw / 2, bh / 2, 18)),
                )
            # Rising line and its end dot.
            for (ax, ay), (bx, by) in zip(POLYLINE, POLYLINE[1:]):
                blend(i, LINE, cov(_capsule(mx, my, ax, ay, bx, by, 15 * bold)))
            blend(i, LINE, cov(math.hypot(mx - 830, my - 430) - 34))

    out = bytearray(size * size * 4)
    for i in range(size * size):
        a = px[i * 4 + 3]
        if a <= 0:
            continue
        for k in range(3):
            v = px[i * 4 + k] / a
            out[i * 4 + k] = 255 if v >= 1 else int(v * 255 + 0.5)
        out[i * 4 + 3] = 255 if a >= 1 else int(a * 255 + 0.5)
    return bytes(out)


def png(size, rgba):
    def chunk(kind, data):
        return (
            struct.pack(">I", len(data))
            + kind
            + data
            + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
        )

    raw = b"".join(
        b"\0" + rgba[row * size * 4 : (row + 1) * size * 4] for row in range(size)
    )
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def ico(sizes):
    """An .ico holding a PNG per size (Windows Vista and later)."""
    images = [(s, png(s, render(s))) for s in sizes]
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = len(header) + 16 * len(images)
    entries = b""
    for s, data in images:
        entries += struct.pack(
            "<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(data), offset
        )
        offset += len(data)
    return header + entries + b"".join(data for _, data in images)


def main():
    linux = ROOT / "packaging" / "linux"
    assets = ROOT / "crates" / "app" / "assets"
    (linux / "icon-1024.png").write_bytes(png(1024, render(1024)))
    (assets / "icon-512.png").write_bytes(png(512, render(512)))
    (assets / "opentern.ico").write_bytes(
        ico([16, 20, 24, 32, 40, 48, 64, 96, 128, 256])
    )
    print("wrote icon-1024.png, icon-512.png and opentern.ico (OpenDesk Terminal)")


if __name__ == "__main__":
    main()
