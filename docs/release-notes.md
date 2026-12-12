# RF Filter Workbench v0.2.0 Beta

This is a beta. It adds an Android app that talks to a NanoVNA over USB-OTG,
a layout for phone screens, and commercial capacitor matching.

**No NanoVNA has been tested with this build, on any platform.** The author's
VNA is broken. The protocols pass tests against recorded data, but a real
connection is not proven. Feedback is welcome: write to **gerry@w1ve.com**.

Tell me which computer or phone, the VNA model and firmware, and what
happened. A short note is enough.

## Downloads

| Platform | File | First run |
|---|---|---|
| Windows 10/11 (x64) | `RF Filter Workbench_0.2.0_x64-setup.exe` or `..._x64_en-US.msi` | Unsigned. SmartScreen: **More info → Run anyway**. |
| macOS (Intel and Apple silicon) | `RF Filter Workbench_0.2.0_universal.dmg` | Unsigned and not notarised. Right-click the app, then **Open**. |
| Linux (x86-64) | `RF Filter Workbench_0.2.0_amd64.deb` or `..._amd64.AppImage` | `.deb`: `sudo apt install "./RF Filter Workbench_0.2.0_amd64.deb"`. AppImage: `chmod +x` the file, then run it. |
| Android 7.0 or newer | `rf-filter-workbench-v0.2.0-android-sideload.apk` | Install by hand. Steps below. |

The desktop files are unsigned. Certificates cost money. Windows and macOS
will warn on the first run. GitHub Actions built every file from this tag.
The Windows installers carry a build provenance record.

## Android: install by hand (sideload)

The app is not on Google Play.

1. Download `rf-filter-workbench-v0.2.0-android-sideload.apk` to the phone.
   Use the phone browser, or copy the file over a USB cable.
2. Allow the file manager or browser to install apps. The menu name changes
   with the Android version: **Settings → Apps → Special app access → Install
   unknown apps**, then pick the app and allow it.
3. Open the APK and tap **Install**. Play Protect may warn about an unknown
   app.
4. Connect the NanoVNA with a USB-OTG adapter. Android asks for permission to
   use the USB device. Tap **OK**.
5. Open RF Filter Workbench. The VNA is in the port list. Select it, then
   connect.

Notes:

* Android asks for USB permission on the first connection. If you tap **Deny**,
  unplug the VNA and plug it in again, or clear the permission in Android
  settings.
* **This APK is signed with a test key made for this release.** A later
  release will use a different key. Uninstall this build before you install a
  new one. Export a project first if you want to keep it.
* A powered OTG hub helps on long sweeps. A weak phone port can brown out.
* The mock instrument is always in the port list. You can try the full
  workflow with no VNA.

## What is new

* Android app, Android 7.0 and newer, with USB-OTG support for the NanoVNA-H,
  H4 and F (text protocol) and the V2, S-A-A-2 and LiteVNA (binary protocol).
* Phone layout: the side bar becomes a menu, cards stack, charts shrink, and
  wide tables scroll inside their card.
* Commercial capacitor matching: the designer tries real parts from half to
  twice the calculated value, re-tunes the coils, and keeps a set only when
  the response stays close to the ideal.
* A calculated value is kept and marked when no commercial part fits.
* Faster Android serial reads: text replies return as soon as data arrives.
* All four platforms build in GitHub Actions.

## Known limits

* NanoVNA hardware is not verified. Treat the first connection as a test.
* Android may stop the app during a long sweep. Keep the screen on.
* Power and stress numbers are estimates. Check them before you transmit at
  high power.
* Lumped models only. Above about 150 MHz, a ladder is a starting point, not a
  promise.
* Elliptic (Cauer) filters are not implemented.
