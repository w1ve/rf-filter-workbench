#!/usr/bin/env python3
"""Add USB host support to the generated Tauri Android project.

Run after `npm run tauri android init` and before the Android build:

    python tools/patch_android_manifest.py

The script is idempotent: it inserts each declaration once and does nothing on
a second run. It only edits files under src-tauri/gen/android, which is
generated and not tracked by git.
"""

from __future__ import annotations

import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ANDROID = ROOT / "src-tauri" / "gen" / "android"
MANIFEST = ANDROID / "app" / "src" / "main" / "AndroidManifest.xml"
RES_XML = ANDROID / "app" / "src" / "main" / "res" / "xml" / "device_filter.xml"
SOURCE_FILTER = ROOT / "android" / "device_filter.xml"

FEATURE = (
    '    <uses-feature android:name="android.hardware.usb.host" '
    'android:required="false" />\n'
)

INTENT = """            <intent-filter>
                <action android:name="android.hardware.usb.action.USB_DEVICE_ATTACHED" />
            </intent-filter>
            <meta-data android:name="android.hardware.usb.action.USB_DEVICE_ATTACHED"
                android:resource="@xml/device_filter" />
"""


def fail(message: str) -> None:
    print(f"error: {message}", file=sys.stderr)
    raise SystemExit(1)


def main() -> None:
    if not MANIFEST.exists():
        fail(
            "AndroidManifest.xml is missing. Run `npm run tauri android init` first "
            f"(expected {MANIFEST})."
        )
    if not SOURCE_FILTER.exists():
        fail(f"device filter not found at {SOURCE_FILTER}")

    text = MANIFEST.read_text(encoding="utf-8")
    original = text

    if "android.hardware.usb.host" not in text:
        marker = "<application"
        index = text.find(marker)
        if index < 0:
            fail("no <application> element in the manifest")
        text = text[:index] + FEATURE + text[index:]
        print("added <uses-feature android.hardware.usb.host>")

    if "USB_DEVICE_ATTACHED" not in text:
        index = text.rfind("</activity>")
        if index < 0:
            fail("no </activity> element in the manifest")
        text = text[:index] + INTENT + text[index:]
        print("added the USB attach intent filter and device filter reference")

    RES_XML.parent.mkdir(parents=True, exist_ok=True)
    if not RES_XML.exists() or RES_XML.read_bytes() != SOURCE_FILTER.read_bytes():
        shutil.copyfile(SOURCE_FILTER, RES_XML)
        print(f"wrote {RES_XML.relative_to(ROOT)}")

    if text != original:
        MANIFEST.write_text(text, encoding="utf-8")
        print(f"updated {MANIFEST.relative_to(ROOT)}")
    else:
        print("manifest already patched; nothing to do")


if __name__ == "__main__":
    main()
