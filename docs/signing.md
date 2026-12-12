# Signing and distribution

This page separates what the workflows really do from what needs a paid
account. No signature is claimed that the workflow does not make.

## Windows

* **Authenticode** is the signature Windows checks. A standard code-signing
  certificate from a public CA costs money and, since June 2023, requires a
  hardware token or a cloud HSM.
* **[SignPath Foundation](https://signpath.org/)** signs open-source Windows
  projects for free. It is Windows-only, requires an application and a public
  repository, and signs with a standard (not EV) certificate.
* A standard signature removes the "Unknown publisher" name. It does **not**
  immediately remove SmartScreen warnings: reputation accrues with downloads.

The release workflow does not have a SignPath step. The Windows installers it
publishes are unsigned, and the release notes say so. Add a SignPath step and
its `SIGNPATH_*` secrets before you claim a signed installer.

## macOS

* Gatekeeper requires a Developer ID signature and notarisation for a clean
  first launch. Both need the Apple Developer Program (99 USD/year).
* Ad-hoc signing (`codesign -s -`) does not avoid the warning; it only satisfies
  the linker.
* Apple grants fee waivers only to non-profit, educational and government
  organisations. A hobby project does not qualify.

The workflow builds an unsigned `.dmg` unless these repository secrets are
set:

| Secret | Value |
|---|---|
| `APPLE_CERTIFICATE` | base64 of the Developer ID `.p12` |
| `APPLE_CERTIFICATE_PASSWORD` | password for that `.p12` |
| `APPLE_SIGNING_IDENTITY` | for example `Developer ID Application: Name (TEAMID)` |
| `APPLE_ID` | Apple account email |
| `APPLE_PASSWORD` | app-specific password |
| `APPLE_TEAM_ID` | team ID |

The workflow adds them only when `APPLE_CERTIFICATE` is set, so an empty
secret does not make Tauri import an empty certificate. The release notes tell
macOS users to right-click → Open, or to build from source. That is the honest
option without the paid account.

## Linux

No signing is required. The workflow publishes `.deb` and AppImage files. It
does not publish a checksum file or a PGP signature.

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

The Android release job builds the unsigned release APK, aligns it, signs it
with `apksigner`, and verifies the result:

```bash
"$ANDROID_HOME/build-tools/37.0.0/apksigner" verify --print-certs \
    rf-filter-workbench-v0.2.0-android.apk
```

When `ANDROID_KEYSTORE_BASE64` is set, the job uses that keystore and publishes
`rf-filter-workbench-<tag>-android.apk`. Without the secret it makes a test key
for the run and publishes `rf-filter-workbench-<tag>-android-sideload.apk`
with a warning. The test-key APK installs, but a later build has a different
signature. Testers must uninstall the old app before they install the new one,
and export their projects first. Use the repository keystore for builds that
update in place. The **Build all platforms** workflow also uses a key for the
run.

Sideloading: enable "Install unknown apps" for the browser or file manager,
install the APK, then check **Settings → Apps → RF Filter Workbench → Permissions**.
Android 11+ also shows a USB attachment prompt the first time a VNA is plugged
in.

## Provenance

The Windows release job attaches a build provenance attestation
(`actions/attest-build-provenance`) for the NSIS `.exe` and the MSI. Verify one
of them with:

```bash
gh attestation verify "RF Filter Workbench_0.2.0_x64-setup.exe" \
    --repo w1ve/rf-filter-workbench
```

Provenance answers "was this built by the release workflow from this commit".
It is not a statement that the binary is free of defects, and it is not an OS
trust signature.
