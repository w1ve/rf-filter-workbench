# Security

## Reporting

Report a vulnerability privately through GitHub's "Report a vulnerability"
button on the repository, or by email to the maintainer listed in `Cargo.toml`.
Please do not open a public issue for a security problem. Expect an
acknowledgement within a week.

## What this application does with your data

* It reads and writes files only at paths you choose in a native dialog, plus
  its own data directory (cores, inventory, logs).
* It opens one serial port at a time, only when you ask it to.
* It makes no network requests. There is no telemetry, no update check and no
  remote logging.
* The webview has a Content Security Policy that allows only the bundled
  scripts and styles (`src-tauri/tauri.conf.json`).

## Input that is treated as hostile

* **Serial data.** Bytes from the instrument are parsed with bounds checks; a
  malformed frame returns an error and drops the acquisition. The communication
  log stores direction, length and a short printable summary, not raw hex.
* **Project files.** A project is JSON parsed with serde into typed structs.
  Unknown fields are ignored; out-of-range values are rejected by the same
  validation used for typed input. A project cannot execute code.
* **Touchstone files.** The parser bounds the number of points and frequencies
  and rejects files above 10 GHz; it does not allocate from the header alone.
* **Numeric input.** Every command validates ranges before use. A NaN or an
  infinity is rejected with a message.

## Out of scope

* Physical damage to an instrument from an unsupported command. The adapters
  write only sweep, read and calibration-collection commands documented by the
  firmware, and never write to flash.
* A compromised operating system, a malicious USB device that is not a VNA, or
  a modified build without the repository's provenance.
