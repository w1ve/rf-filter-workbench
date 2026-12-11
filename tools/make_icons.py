"""Generate the RF Workbench application icons.

Draws a filter passband response on a dark instrument background and writes
PNG sizes plus a Windows .ico. Pure Python (zlib + struct), no dependencies.

Run: python tools/make_icons.py
"""

import math
import os
import struct
import zlib

W = 1024
BG_TOP = (10, 16, 24)
BG_BOTTOM = (18, 30, 42)
AMBER = (240, 170, 48)
GRID = (36, 52, 66)
SIZE = W


def rounded(x, y, margin, radius):
    """True if (x, y) is inside a rounded square."""
    x0, y0 = margin, margin
    x1, y1 = SIZE - margin, SIZE - margin
    if x < x0 or x > x1 or y < y0 or y > y1:
        return False
    cx = min(max(x, x0 + radius), x1 - radius)
    cy = min(max(y, y0 + radius), y1 - radius)
    return (x - cx) ** 2 + (y - cy) ** 2 <= radius * radius


def response(x):
    """Normalised passband response: 1.0 at DC, falling below 0.58."""
    if x < 0.52:
        return 0.90 - 0.035 * math.cos(x * 34.0)
    t = (x - 0.52) / 0.48
    return 0.90 - 2.6 * (t ** 1.6)


def main():
    pixels = bytearray(W * W * 4)
    margin = 60
    radius = 190
    # Background with a vertical gradient inside the rounded square.
    for y in range(SIZE):
        for x in range(SIZE):
            i = (y * W + x) * 4
            if rounded(x, y, margin, radius):
                t = y / SIZE
                r = int(BG_TOP[0] * (1 - t) + BG_BOTTOM[0] * t)
                g = int(BG_TOP[1] * (1 - t) + BG_BOTTOM[1] * t)
                b = int(BG_TOP[2] * (1 - t) + BG_BOTTOM[2] * t)
                pixels[i:i + 4] = bytes((r, g, b, 255))

    # Grid.
    for k in range(1, 8):
        x = margin + (SIZE - 2 * margin) * k // 8
        for y in range(margin, SIZE - margin):
            i = (y * W + x) * 4
            if pixels[i + 3]:
                pixels[i:i + 4] = bytes((*GRID, 255))
        y = margin + (SIZE - 2 * margin) * k // 8
        for x in range(margin, SIZE - margin):
            i = (y * W + x) * 4
            if pixels[i + 3]:
                pixels[i:i + 4] = bytes((*GRID, 255))

    # Response curve, drawn as a thick polyline with a distance test.
    pts = []
    for k in range(240):
        x = margin + 40 + (SIZE - 2 * margin - 80) * k / 239.0
        v = response((x - margin - 40) / (SIZE - 2 * margin - 80))
        y = margin + 110 + (SIZE - 2 * margin - 240) * (1.0 - v)
        pts.append((x, y))

    thick = 16
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        lo_x = max(margin, int(min(x0, x1)) - thick)
        hi_x = min(SIZE - margin, int(max(x0, x1)) + thick)
        lo_y = max(margin, int(min(y0, y1)) - thick)
        hi_y = min(SIZE - margin, int(max(y0, y1)) + thick)
        dx, dy = x1 - x0, y1 - y0
        seg2 = dx * dx + dy * dy or 1.0
        for y in range(lo_y, hi_y):
            for x in range(lo_x, hi_x):
                t = ((x - x0) * dx + (y - y0) * dy) / seg2
                t = max(0.0, min(1.0, t))
                px, py = x0 + t * dx, y0 + t * dy
                d = math.hypot(x - px, y - py)
                if d <= thick:
                    i = (y * W + x) * 4
                    alpha = 1.0 - (d / thick) ** 4
                    base = pixels[i:i + 3]
                    mix = tuple(
                        int(base[c] * (1 - alpha) + AMBER[c] * alpha) for c in range(3)
                    )
                    pixels[i:i + 4] = bytes((*mix, 255))

    # Port markers: a filled dot at each end of the curve.
    for (cx, cy) in (pts[0], pts[-1]):
        for y in range(int(cy) - 26, int(cy) + 26):
            for x in range(int(cx) - 26, int(cx) + 26):
                if 0 <= x < SIZE and 0 <= y < SIZE and math.hypot(x - cx, y - cy) <= 26:
                    i = (y * W + x) * 4
                    pixels[i:i + 4] = bytes((*AMBER, 255))

    os.makedirs("src-tauri/icons", exist_ok=True)
    write_png("src-tauri/icons/icon.png", pixels, W, W)
    for size in (512, 256, 128, 64, 32):
        small = downsample(pixels, W, size)
        name = f"src-tauri/icons/{size}x{size}.png"
        write_png(name, small, size, size)
    write_png("src-tauri/icons/128x128@2x.png", downsample(pixels, W, 256), 256, 256)
    write_ico("src-tauri/icons/icon.ico", [downsample(pixels, W, s) for s in (256, 64, 32, 16)], [256, 64, 32, 16])
    print("icons written to src-tauri/icons")


def downsample(pixels, src, dst):
    factor = src // dst
    out = bytearray(dst * dst * 4)
    for y in range(dst):
        for x in range(dst):
            r = g = b = a = 0
            for dy in range(factor):
                for dx in range(factor):
                    i = ((y * factor + dy) * src + (x * factor + dx)) * 4
                    r += pixels[i]
                    g += pixels[i + 1]
                    b += pixels[i + 2]
                    a += pixels[i + 3]
            n = factor * factor
            o = (y * dst + x) * 4
            out[o:o + 4] = bytes((r // n, g // n, b // n, a // n))
    return out


def write_png(path, pixels, w, h):
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        raw.extend(pixels[y * w * 4:(y + 1) * w * 4])

    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )
    with open(path, "wb") as f:
        f.write(png)


def write_ico(path, images, sizes):
    """ICO with PNG-compressed entries (supported since Windows Vista)."""
    count = len(images)
    header = struct.pack("<HHH", 0, 1, count)
    entries = b""
    data = b""
    offset = 6 + 16 * count
    for pixels, size in zip(images, sizes):
        png_path = f"src-tauri/icons/_tmp_{size}.png"
        write_png(png_path, pixels, size, size)
        with open(png_path, "rb") as f:
            blob = f.read()
        os.remove(png_path)
        entries += struct.pack(
            "<BBBBHHII",
            0 if size >= 256 else size,
            0 if size >= 256 else size,
            0,
            0,
            1,
            32,
            len(blob),
            offset + len(data),
        )
        data += blob
    with open(path, "wb") as f:
        f.write(header + entries + data)


if __name__ == "__main__":
    main()
