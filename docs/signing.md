# Signing and distribution

Free signing is only claimed where it genuinely exists. This page separates
what a project can get for no money from what needs a paid account, and states
what RF Filter Workbench does in each case.

## Windows

* **Authenticode** is the signature Windows checks. A standard code-signing
  certificate from a public CA costs money and, since June 2023, requires a
  hardware token or a cloud HSM.
* **[SignPath Foundation](https://signpath.org/)** signs open-source Windows
  projects for free. It is Windows-only, requires an application and a public
  repository, and signs with a standard (not EV) certificate.
* A standard signature removes the "Unknown publisher" name. It does **not**
  immediately remove SmartScreen warnings: reputation accrues with downloads.
* **`actions/attest-build-provenance`** proves which workflow and commit built
  an artefact. It is not an OS trust signature and does not change SmartScreen.

The release workflow has a SignPath step that runs only when the repository has
`SIGNPATH_*` secrets. Without them the Windows artefacts are unsigned and the
release notes say so. No claim of a "trusted" installer is made without it.

## macOS

* Gatekeeper requires a Developer ID signature and notarisation for a clean
  first launch. Both need the Apple Developer Program (99 USD/year).
* Ad-hoc signing (`codesign -s -`) does not avoid the warning; it only satisfies
  the linker.
* Apple grants fee waivers only to non-profit, educational and government
  organisations. A hobby project does not qualify.

The workflow builds an unsigned `.dmg` and the release notes tell macOS users to
right-click → Open, or to build from source. That is the honest option without
the paid account.

## Linux

No signing is required. The workflow publishes `.deb` and AppImage artefacts
with a SHA-256 checksum file. A PGP signature of the checksums can be added once
a maintainer key exists.

## Android

Every APK must be signed, even for sideloading. Debug builds use a throwaway
debug key; release builds need a keystore you keep.

```bash
keytool -genkeypair -v -keystore rfworkbench-release.jks \
        -alias rfworkbench -keyalg RSA -keysize 4096 -validity 10000
```

Never commit the keystore. Add these repository secrets:

| Secret | Value |
|---|---|
| `ANDROID_KEYSTORE_BASE64` | `base64 -w0 rfworkbench-release.jks` |
| `ANDROID_KEYSTORE_PASSWORD` | keystore password |
| `ANDROID_KEY_ALIAS` | `rfworkbench` |
| `ANDROID_KEY_PASSWORD` | key password |

The workflow decodes the keystore, writes `key.properties`, builds with
`npm run tauri android build -- --apk`, then verifies:

```bash
"$ANDROID_HOME/build-tools/37.0.0/apksigner" verify --print-certs \
    app-release.apk
```

Sideloading: enable "Install unknown apps" for the browser or file manager,
install the APK, then check **Settings → Apps → RF Filter Workbench → Permissions**.
Android 11+ also shows a USB attachment prompt the first time a VNA is plugged
in.

## Checksums and provenance

Every release lists SHA-256 sums for its artefacts and attaches a build
provenance attestation (`actions/attest-build-provenance`). Verify an artefact
with:

```bash
sha256sum -c SHA256SUMS.txt
gh attestation verify rf-workbench_0.1.0_x64-setup.exe --repo w1ve/rfworkbench
```

Provenance answers "was this built by the release workflow from this commit".
It is not a statement that the binary is free of defects, and it is not an OS
trust signature.
