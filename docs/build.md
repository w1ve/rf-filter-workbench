# Build and test

## Requirements

| Tool | Version | Notes |
|---|---|---|
| Rust | 1.92 or newer | `rustup` recommended |
| Node.js | 18 or newer | Vite 5 |
| C++ build tools | MSVC 2022 on Windows, Xcode command line tools on macOS, `build-essential` on Linux | For the Tauri shell |
| WebView2 | Windows 10/11 | Present on current Windows; the installer can bootstrap it |
| `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf` | Ubuntu | Tauri runtime |

## Commands

```bash
npm install                # once
npm run build              # type check + bundle the UI
cargo test -p rf-core      # engine tests
cargo test -p rf-devices   # protocol and mock tests
cargo clippy --all-targets
cargo fmt --check
npm run tauri dev          # desktop app with hot reload
npm run tauri build        # installers for the host platform
```

The first Tauri build downloads and compiles the WebView bindings and takes
several minutes. Later builds are incremental.

## The browser build

`npm run dev` serves the interface at <http://127.0.0.1:1420>. Outside Tauri it
answers from `public/demo.json`; a "Browser demo" pill is shown and every
generated design carries a note that the data is a sample. Use it for design
review and screenshots, not for engineering decisions.

Regenerate the fixture after changing the engine:

```bash
cargo run -p rf-devices --example demo_fixture
```

The example computes the design, the simulation, a mock measurement, the
tolerance statistics and the tuning report with the real engine, then writes
`public/demo.json`. Nothing in the fixture is typed by hand.

## Tests

* `rf-core`: 173 tests covering each response family, element values for
  LP/HP/BP/BS, the ABCD and S-parameter identities (including unequal
  references), Touchstone round trips, standard series, inductor and air-core
  winding formulas, Monte Carlo determinism, tuning identification and project
  round trips.
* `rf-devices`: 19 tests covering legacy identification (longest-prefix match),
  a complete text acquisition with a scripted transport, point-limit refusal,
  V2 register identification, FIFO decoding and record order, calibration
  unavailability, mock determinism and discovery.

Run one test with output:

```bash
cargo test -p rf-core tuning -- --nocapture
```

## Packaging

`npm run tauri build` produces the full set:

* Windows: NSIS `.exe` and MSI (WiX);
* macOS: `.app` and `.dmg`;
* Linux: `.deb` and AppImage.

`npm run build:single` builds the one-file distribution for the host:

* Windows: the NSIS `.exe` installer (the standalone
  `target/release/rfworkbench.exe` is also one file);
* macOS: `.dmg`;
* Linux: `.AppImage`.

The NSIS installer adds the WebView2 runtime when it is missing. The standalone
Windows executable also needs WebView2.

The bundle list is in `src-tauri/tauri.conf.json`. Icons are generated from
`appicon.svg` by `python tools/make_icons.py`; no binary asset is checked in
that cannot be reproduced.

## Android

The Android app uses the same engine and interface. The desktop serial driver is
not compiled for Android; the app uses the USB host plugin instead, so a phone
can talk to a NanoVNA over USB-OTG. See [docs/android.md](android.md) for the
SDK, NDK and signing steps.

```bash
npm run tauri android init -- --ci
npm run tauri android build -- --apk
```

The APK lands in `src-tauri/gen/android/app/build/outputs/apk/`. The generated
project is not committed.

## Continuous integration

`.github/workflows/build.yml` builds the four platforms on every push to `main`
and on demand: Windows installers, a universal macOS app and DMG, Linux `.deb`
and AppImage, and the Android APK. Each job uploads its artefacts.

The Android artefact contains `rf-filter-workbench-test.apk`, signed with a key
that is generated for that run, so it installs for a test. Android will not
update an app signed with a different key: uninstall an older test build first.

`.github/workflows/ci.yml` runs, on every push and pull request:

1. `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` on Ubuntu,
   Windows and macOS;
2. `npm ci`, `npm run build`;
3. a Tauri build on Ubuntu only (fast feedback that the shell still links).

`.github/workflows/release.yml` runs on a version tag. It creates a draft
release with the notes from `docs/release-notes.md`, builds the installers, the
Android APK and the provenance attestation, and publishes the beta when every
job passes. Without the repository keystore the APK is signed with a key made
for that run and named `...-sideload.apk`; see [docs/signing.md](signing.md).

## Troubleshooting

* **`cargo` not found on Windows** — the Rust installer does not always update
  the current shell. `export PATH="$USERPROFILE/.cargo/bin:$PATH"` or open a new
  terminal.
* **Port 1420 already in use** — stop the other dev server. The port is fixed
  because `tauri.conf.json` points at it.
* **Blank window in `tauri dev`** — the web server must be running first;
  `npm run tauri dev` does that for you, `tauri dev` alone does not.
* **Serial port busy** — close other VNA software. Ports are opened
  exclusively.
