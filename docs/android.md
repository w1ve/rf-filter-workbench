# Android

## Status

The Android app builds, and the USB-OTG transport is implemented. The transport
uses the `tauri-plugin-serialplugin` Android library: Android asks for USB
permission, claims the CDC-ACM interface and passes the bytes to the same Rust
protocol adapters the desktop app uses.

The APK has **not been run on a phone with a NanoVNA in this project yet**. The
code builds; the first real connection is still a test. Record the phone, the
VNA model, its firmware and the USB ID when you try it.

## Supported instruments

Both NanoVNA families present a CDC-ACM port, and both are covered:

| Instrument | USB ID | Port |
|---|---|---|
| NanoVNA-H, -H4, -F | `0483:5740` | STM32 virtual COM port |
| NanoVNA V2, S-A-A-2, LiteVNA | `04b4:0008` | Cypress CDC bridge |

Android shows the attached USB devices in the Port list. The first time a device
is opened, Android shows a permission prompt. Grant it. If you deny it, unplug
and plug the VNA again, or clear the app's USB permission in Android settings.

A powered OTG hub is a good idea for long sweeps: a weak phone port can brown out
when the VNA sweeps continuously.

## What the app does on Android

* Designs, simulates, documents and saves projects like the desktop app.
* Lists USB devices attached by OTG, opens the selected one and runs the text
  (H family) or binary (V2 family) protocol.
* Uses the same measurement, comparison and tuning screens.
* Keeps files in the app's private data directory. Use the export buttons to
  write a file you can share.

The mock instrument is always in the port list, so the whole workflow can be
tried without hardware.

## Build

| Tool | Version |
|---|---|
| JDK | 17 or newer (`JAVA_HOME` must point at it) |
| Android SDK platform | 37.0 |
| Android build tools | 37.0.0 |
| NDK | 26.1.10909125 |
| Rust targets | `aarch64-linux-android`, `armv7-linux-androideabi`, `i686-linux-android`, `x86_64-linux-android` |

Install the SDK pieces with the command-line tools:

```bash
sdkmanager "platform-tools" "platforms;android-37.0" "build-tools;37.0.0" \
           "ndk;26.1.10909125"
rustup target add aarch64-linux-android armv7-linux-androideabi \
                  i686-linux-android x86_64-linux-android
```

Set `ANDROID_HOME`, `NDK_HOME` and `JAVA_HOME`, then:

```bash
npm run tauri android init -- --ci
npm run tauri android build -- --apk
```

For a debug build on one ABI (faster, signed with the debug key):

```bash
npm run tauri android build -- --apk --debug --target aarch64
```

APKs land in `src-tauri/gen/android/app/build/outputs/apk/`. The generated
`src-tauri/gen/android` tree is not committed; `tauri android init` recreates
it.

The build workflow publishes `rf-filter-workbench-test.apk`, signed with a key
generated for that run. The release workflow publishes
`rf-filter-workbench-<tag>-android-sideload.apk` the same way when the repository
keystore is absent. The file installs, but a later build is signed with a
different key, so uninstall the old app before you install the new one. Export
the projects you need first. With the keystore secrets set, the release file is
`rf-filter-workbench-<tag>-android.apk`, signed by your key, and later builds
update in place.

sdkmanager installs Android 37 as `platforms/android-37.0`, while the generated
Gradle file asks for `compileSdk = 37`. Make the link that Gradle expects:

```bash
ln -sfn "$ANDROID_HOME/platforms/android-37.0" "$ANDROID_HOME/platforms/android-37"
```

Desktop releases do not load the serial plugin. The app's Cargo file gives the
serial transport to every target except Android, and gives Android the USB host
plugin instead, so the Android build cannot pick up `serialport`.

## USB declarations

No manual manifest patch is needed. The plugin's Android library brings:

```xml
<uses-feature android:name="android.hardware.usb.host" android:required="false" />
```

and its build script adds the `USB_DEVICE_ATTACHED` intent filter and the
`device_filter.xml` (which matches the CDC class) to the app activity. The app
stays installable on devices without USB host support.

## Sideload

The beta is not on Google Play. To install it by hand:

1. Download `rf-filter-workbench-<tag>-android-sideload.apk` to the phone. Use
   the phone browser or copy the file over a USB cable.
2. Allow the browser or file manager to install apps. The menu name changes by
   Android version: **Settings → Apps → Special app access → Install unknown
   apps**.
3. Open the APK and tap **Install**. Play Protect may warn about an unknown
   app.
4. Connect the NanoVNA with a USB-OTG adapter and tap **OK** on the permission
   prompt.
5. Open the app, choose the VNA in the port list and connect.

The release notes in `docs/release-notes.md` carry the same steps and the
feedback address.

## Continuous integration

`.github/workflows/build.yml` runs on every push to `main` and on demand. It
builds:

* Windows installers (NSIS and MSI);
* a universal macOS app and DMG;
* Linux `.deb` and AppImage;
* an Android APK.

Each job uploads its artefacts. The release workflow in
`.github/workflows/release.yml` runs on a version tag, creates a draft release
with the notes from `docs/release-notes.md`, builds the same four platforms and
publishes the beta when every job passes. It signs the APK with the repository
keystore, or with a key made for that run when the keystore is absent; see
[docs/signing.md](signing.md).

## Known limits

* The Android emulator has no USB passthrough. Test USB with a phone and an OTG
  adapter.
* Android may kill the app in the background during a long sweep. Keep the
  screen on for a long measurement.
* The app has no background measurement service.
* V2 family instruments return uncalibrated data over USB, exactly as on the
  desktop: calibrate in the app and say so in the report.
