"""Generate the RF Filter Workbench icons from ``appicon.svg``.

The Tauri icon generator writes 16, 24, 32, 48, 64 and 256 pixel images in
``icon.ico``. Windows also asks for 128 pixels, so this script adds the
``128x128.png`` file to the ICO after the generator runs.

Run: python tools/make_icons.py
"""

import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ICONS = ROOT / "src-tauri" / "icons"
ICO = ICONS / "icon.ico"
PNG_128 = ICONS / "128x128.png"


def run_tauri_icon():
    npx = "npx.cmd" if sys.platform == "win32" else "npx"
    subprocess.run(
        [npx, "tauri", "icon", "appicon.svg", "--output", "src-tauri/icons"],
        cwd=ROOT,
        check=True,
    )


def add_128():
    data = ICO.read_bytes()
    count = struct.unpack_from("<H", data, 4)[0]
    items = []
    for index in range(count):
        width, height, _, _, planes, bits, size, offset = struct.unpack_from(
            "<BBBBHHII", data, 6 + 16 * index
        )
        items.append((width, height, planes, bits, data[offset : offset + size]))

    png = PNG_128.read_bytes()
    if struct.unpack(">II", png[16:24]) != (128, 128):
        raise SystemExit("128x128.png is not 128 x 128")
    if not any(item[0] == 128 for item in items):
        items.append((128, 128, 1, 32, png))
    items.sort(key=lambda item: item[0] or 256)

    header = struct.pack("<HHH", 0, 1, len(items))
    offset = 6 + 16 * len(items)
    directory = b""
    blobs = b""
    for width, height, planes, bits, blob in items:
        directory += struct.pack(
            "<BBBBHHII", width, height, 0, 0, planes, bits, len(blob), offset + len(blobs)
        )
        blobs += blob
    ICO.write_bytes(header + directory + blobs)
    print("ICO sizes:", [width or 256 for width, *_ in items])


def main():
    run_tauri_icon()
    add_128()


if __name__ == "__main__":
    main()
