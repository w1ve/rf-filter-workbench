# Android

## Status: prepared, not built here

The repository contains the Android build configuration, the USB host
declarations and the signing/release pipeline. **An APK has not been built or
run from this machine**: there is no Android SDK or NDK installed and the
available JDK is 11 (Tauri mobile needs 17). The Android USB-OTG transport is
also **not implemented**: the Rust serial transport used on desktop cannot open
`/dev/ttyUSB*` on stock Android.

Do not describe the Android build as working until the steps below have been
run and the APK has been installed on a device.

## What is in place

* `src-tauri/Cargo.toml` builds without the desktop serial feature
  (`--no-default-features`), so the Android target does not pull in
  `serialport`;
* `android/device_filter.xml` lists the NanoVNA USB identifiers;
* `tools/patch_android_manifest.py` adds the USB host feature, the attach
  intent filter and the device filter to the generated manifest, idempotently;
* `.github/workflows/release.yml` has an `android` job that builds and signs an
  APK from repository secrets.

## What is missing

A Kotlin/Tauri plugin that opens the USB device through
`android.hardware.usb.UsbManager`, performs the CDC-ACM handshake, and exposes a
`Read + Write` pipe to Rust. The protocol adapters in `rf-devices` are transport
agnostic, so the work is confined to that bridge:

1. a Tauri mobile plugin with commands `usb_open(vid, pid)`, `usb_write(bytes)`,
   `usb_read(len, timeout)`, `usb_close()`;
2. a Rust `Transport` implementation in `src-tauri` that calls the plugin;
3. passing that transport to `rf_devices::open()` in `commands::connect`.

Until then the Android build shows the mock instrument and an explicit message
for real ports.

## Prerequisites

| Tool | Version |
|---|---|
| JDK | 17 or newer (`JAVA_HOME` must point at it) |
| Android SDK platform | 34 |
| Android build tools | 34.0.0 |
| NDK | 26.1.10909125 |
| Rust targets | `aarch64-linux-android`, `armv7-linux-androideabi`, `i686-linux-android`, `x86_64-linux-android` |

Install with the command-line tools:

```bash
sdkmanager "platform-tools" "platforms;android-34" "build-tools;34.0.0" \
           "ndk;26.1.10909125"
rustup target add aarch64-linux-android armv7-linux-androideabi \
                  i686-linux-android x86_64-linux-android
```

Set `ANDROID_HOME`, `NDK_HOME` and `JAVA_HOME`, then:

```bash
npm run tauri android init
python tools/patch_android_manifest.py
npm run tauri android build -- --apk --no-default-features
```

The APK lands in `src-tauri/gen/android/app/build/outputs/apk/`.

## USB host declarations

The generated manifest gets:

```xml
<uses-feature android:name="android.hardware.usb.host" android:required="false" />

<activity ...>
    <intent-filter>
        <action android:name="android.hardware.usb.action.USB_DEVICE_ATTACHED" />
    </intent-filter>
    <meta-data android:name="android.hardware.usb.action.USB_DEVICE_ATTACHED"
               android:resource="@xml/device_filter" />
</activity>
```

`res/xml/device_filter.xml`:

```xml
<resources>
    <usb-device vendor-id="1155" product-id="22336" /> <!-- 0x0483:0x5740 -->
    <usb-device vendor-id="1204" product-id="8" />     <!-- 0x04b4:0x0008 -->
</resources>
```

With this, Android offers RF Filter Workbench when a matching device is attached and
grants permission for that device. `required="false"` keeps the app installable
on tablets and phones without host support, where only the mock makes sense.

## Known device quirks

* **NanoVNA-H/H4/F** use the STM32 CDC bridge (`0483:5740`). The same ID is
  used by other instruments (tinySA, some dev boards). Confirm the device
  before granting permission.
* **NanoVNA V2 / SAA-2 / LiteVNA** use `04b4:0008`. Some clones ship with a
  different PID; the port list will show them as unknown.
* **Power** — a phone can supply the VNA, but a weak OTG port browns out during
  a sweep. Use a powered hub for long measurements.
* **Cables** — many USB-C cables are charge-only. Use a data cable and check
  that the attachment prompt appears before blaming the software.

## Signing

Android requires every APK to be signed. See [docs/signing.md](signing.md) for
the keystore steps. The build produces a debug-signed APK by default; the
release job signs with the repository keystore and verifies with `apksigner`.
