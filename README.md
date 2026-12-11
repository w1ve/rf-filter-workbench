# RF Workbench

Design, simulate, build and measure amateur-radio RF filters. A Rust engine, a
Tauri shell and one shared web interface for Windows, macOS, Linux and Android.

Copyright (c) 2026 Gerry Hull, W1VE, Downeast Skunkworks. MIT licensed.

![Filter designer](docs/screenshots/designer-synthesised.png)

![Magnitude response](docs/screenshots/simulation-magnitude.png)

S21 and S11 phase are one click away: the same chart plots phase in degrees,
wrapped to ±180°, with the same zoom, pan and markers.

## What it does

* **Synthesis** of low-pass, high-pass, band-pass and band-stop ladders from
  1 MHz to 432 MHz, with Butterworth, Chebyshev I and Bessel responses. The
  order is chosen numerically from your rejection requirement.
* **Real two-port analysis** of every result: ABCD cascade, S-parameters with
  unequal reference impedances, group delay, VSWR, return loss and stopband
  rejection. No "ideal filter" curves are drawn.
* **Standard values** from E6 to E96, including series and parallel
  combinations, with a re-simulation after the values are snapped. The
  deviation from the ideal response is stated, not hidden.
* **Build list and schematic**: reference designators, the chosen parts, how
  each part is made, and a vector schematic of the realisable ladder.
* **Tolerance and sensitivity analysis**: Monte Carlo envelope, pass rate, and
  which component moves the response most.
* **Power and stress estimate**: peak voltage, RMS current and dissipation per
  element, with inductor flux when a core and turn count are known.
* **NanoVNA measurement**: NanoVNA-H / H4 / F (text protocol) and NanoVNA V2 /
  SAA-2 / LiteVNA (binary protocol), plus a mock instrument. Calibration state
  is read from the instrument where the protocol allows it and never assumed.
* **Compare and tune**: measured against modelled response, then a
  least-squares hint for which component to change. The hint refuses to suggest
  implausible changes and says so.
* **Reports**: a Markdown build record and CSV component list, with the
  provenance of every number.

## Quick start

```bash
npm install
npm run build          # type-check the UI and bundle it
cargo test -p rf-core  # 103 engine tests
cargo test -p rf-devices
npm run tauri dev      # desktop application (Rust + web UI)
```

The browser build (the Vite dev server alone) runs the interface with sample
data from `public/demo.json`. It is for design review; synthesis, simulation
and file access need the desktop application.

Requirements: Rust 1.92 or newer, Node 18 or newer, and on Windows the MSVC
build tools. See [docs/build.md](docs/build.md).

## Honesty rules

These are design rules, not aspirations:

* No manufacturer data is bundled. Cores and parts you enter carry a
  provenance label (user entered, datasheet, measured, example, unverified).
* Nothing is labelled "calibrated" unless the instrument reports it.
* A model that cannot represent a design says so. Above roughly 150 MHz a
  lumped ladder is a starting point, not a promise.
* The mock instrument is labelled synthetic everywhere its data appears.
* The serial adapters are tested against recorded protocol frames. They are
  **not hardware verified** in this repository; see
  [docs/nanovna.md](docs/nanovna.md) for the test plan.

## Documentation

| Document | Contents |
|---|---|
| [docs/user-guide.md](docs/user-guide.md) | The workflow from requirement to report |
| [docs/architecture.md](docs/architecture.md) | Crates, command boundary, data flow |
| [docs/rf-model.md](docs/rf-model.md) | Synthesis and simulation methods, limits |
| [docs/nanovna.md](docs/nanovna.md) | Supported instruments, protocols, calibration |
| [docs/nanovna-compatibility.md](docs/nanovna-compatibility.md) | Compatibility matrix and verification status |
| [docs/build.md](docs/build.md) | Build, test, package |
| [docs/android.md](docs/android.md) | Android build, USB-OTG, permissions |
| [docs/signing.md](docs/signing.md) | Windows, macOS and Android signing |

## Status

Version 0.1.0. The engine, the desktop shell and the browser demo build and
pass their tests. Physical NanoVNA testing and the Android APK build need
hardware and an Android SDK respectively; both are documented and neither is
claimed as verified.

## Licence

MIT. See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
