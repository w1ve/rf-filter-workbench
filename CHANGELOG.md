# Changelog

All notable changes to RF Workbench. The format follows Keep a Changelog and the
project uses semantic versioning.

## [0.1.0] - 2026-12-11

First implementation of the workbench.

### Added

* Rust engine: Butterworth, Chebyshev I and Bessel synthesis for low-pass,
  high-pass, band-pass and band-stop ladders from 1 MHz to 432 MHz, with
  numerical order selection and published-table validation in the tests.
* Two-port analysis: ABCD cascade, power-wave S-parameters with unequal
  references, group delay, return loss, VSWR, rejection and −3 dB points.
* Standard value realisation (E6–E96, series and parallel combinations) with
  re-simulation, deviation reporting and a build sheet.
* Tolerance (Monte Carlo) and sensitivity analysis, deterministic by seed.
* Power and stress estimate per element, including inductor flux when a core is
  known.
* NanoVNA adapters: legacy text protocol and V2 binary protocol, capability
  reporting, calibration state, sanitised communication log, manual port and
  protocol choice, mock instrument and deterministic fixtures.
* Measurement comparison and a least-squares tuning suggestion that refuses
  implausible changes.
* Touchstone import and export, versioned JSON projects, Markdown reports and
  CSV build lists.
* Tauri shell with 38 typed commands, native dialogs and per-platform storage.
* D3 charts with zoom, pan, crosshair, markers, trace toggles and CSV export;
  clickable SVG schematic.
* Simulation plot switch: S21 and S11 magnitude in dB, or phase in degrees,
  with per-trace visibility kept across the two modes.
* Browser demo generated from the engine (`public/demo.json`).
* 103 engine tests and 19 device tests; CI for Windows, macOS and Ubuntu.
* Android build configuration, USB host declarations, manifest patch tool,
  signing and release workflow (build not yet verified on hardware).
* Documentation: user guide, architecture, RF model and limits, NanoVNA
  compatibility and test plan, build, Android, signing.

### Known limitations

* NanoVNA adapters are not hardware-verified in this repository.
* The Android APK has not been built here (no SDK/NDK/JDK 17 available), and the
  Android USB-OTG bridge is not implemented yet.
* Lumped models only; no layout, enclosure or connector parasitics.
* Elliptic (Cauer) responses are not implemented.
