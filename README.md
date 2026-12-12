# RF Filter Workbench

Design, simulate, build and measure amateur-radio RF filters. A Rust engine, a
Tauri shell and one shared web interface for Windows, macOS, Linux and Android.

Copyright (c) 2026 Gerry Hull, W1VE, Downeast Skunkworks. MIT licensed.

![Filter designer](docs/screenshots/designer-synthesised.png)

![Magnitude response](docs/screenshots/simulation-magnitude.png)

S21 and S11 phase are one click away: the same chart plots phase in degrees,
wrapped to ±180°, with the same zoom, pan and markers.

## What it does

* **Build wizard**: a guided path from the power level (QRP to 1500 W) to a
  measured filter — filter type, band, design, part stress, winding targets and
  the NanoVNA test. You can leave it at any step and continue in the full
  interface.
* **Synthesis** of low-pass, high-pass, band-pass and band-stop ladders from
  1 MHz to 432 MHz, with Butterworth, Chebyshev I and Bessel responses. The
  order is chosen numerically from your rejection requirement.
* **Real two-port analysis** of every result: ABCD cascade, S-parameters with
  unequal reference impedances, group delay, VSWR, return loss and stopband
  rejection. No "ideal filter" curves are drawn.
* **Commercial capacitor matching**: the designer tries real library values
  from half to twice the calculated value, re-tunes the hand-wound coils for
  each trial and keeps a set only when the passband stays within 0.5 dB, the
  edges within 2 % and the stopband within 1 dB. If no part keeps the response,
  the calculated value is shown and the notes name the nearest library value.
  E6–E96 standard values, including series and parallel combinations, remain
  available when commercial matching is off. The deviation from the ideal
  response is stated, not hidden.
* **Build list and schematic**: reference designators, the chosen parts, how
  each part is made, and a vector schematic of the realisable ladder.
* **Tolerance and sensitivity analysis**: Monte Carlo envelope, pass rate, and
  which component moves the response most.
* **Power and stress estimate**: peak voltage, RMS current and dissipation per
  element.
* **Cited core catalogue**: 434 toroidal cores from Micrometals, Amidon,
  Magnetics and Ferroxcube, with AL, dimensions, Bsat, frequency limits and a
  datasheet link for every row. It covers RF mixes and power cores, loads on
  request, refreshes unedited copies when the catalogue version rises, and
  never overwrites a core you saved.
* **Cited capacitor catalogue**: 40 real RF capacitors from KYOCERA AVX (ATC)
  porcelain, Cornell Dubilier silver mica and High Energy doorknobs to 15 kV,
  with value, tolerance, voltage, typical ESR, current rating, a datasheet link
  and a seller link where known. The design step tries commercial values from
  your inventory and the catalogue that meet the voltage margin, and re-tunes
  the coils to compensate. It does not offer parts rated far above the lowest usable rating,
  and it warns when only an over-specified part fits. When more than one part
  fits a capacitor position, a drop-down lists every choice. A stocked inductor
  inside the search window is a candidate; otherwise the position is marked
  manual wound. Resonator coils in band-pass and band-stop ladders get the same
  treatment. A capacitor with no commercial match keeps its calculated value
  and is marked **calculated** in the build list.
* **NanoVNA measurement**: NanoVNA-H / H4 / F (text protocol) and NanoVNA V2 /
  SAA-2 / LiteVNA (binary protocol), plus a mock instrument. Calibration state
  is read from the instrument where the protocol allows it and never assumed.
* **Compare and tune**: measured against modelled response, then a
  least-squares hint for which component to change. The hint refuses to suggest
  implausible changes and says so.
* **Coax stub filters**: band-stop notches and the six K2TR band-pass plans for
  160–10 m, with a cable library (velocity factor and typical loss), multi-stub
  designs, a to-scale length diagram, a 1/4-wave open-end arcing warning, and a
  bounded VNA fit of the as-built stub lengths.
* **Reports**: a Markdown build record and CSV component list, with the
  provenance of every number.

## Quick start

```bash
npm install
npm run build          # type-check the UI and bundle it
cargo test -p rf-core  # 173 engine tests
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

* Manufacturer core data is bundled as a separate, cited catalogue. It is
  copied into your library only when you ask. Every row names its maker and
  links the source document. No datasheet text or image is included. Coax cable
  data (impedance, typical velocity factor and typical loss) is also labelled.
  Cores and parts you enter carry a provenance label (user entered, datasheet,
  measured, example, unverified).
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
| [docs/user-guide.md](docs/user-guide.md) | Practical guide: first filter, parts, winding, measurement |
| [docs/architecture.md](docs/architecture.md) | Crates, command boundary, data flow |
| [docs/rf-model.md](docs/rf-model.md) | Synthesis and simulation methods, limits |
| [docs/cores.md](docs/cores.md) | Core catalogue: makers, fields, sources, limits |
| [docs/capacitors.md](docs/capacitors.md) | Capacitor catalogue: makers, pick rules, limits |
| [docs/coax-stub-filters.md](docs/coax-stub-filters.md) | Coax stub design, K2TR plans, VNA fit, arcing warning |
| [docs/nanovna.md](docs/nanovna.md) | Supported instruments, protocols, calibration |
| [docs/nanovna-compatibility.md](docs/nanovna-compatibility.md) | Compatibility matrix and verification status |
| [docs/build.md](docs/build.md) | Build, test, package |
| [docs/android.md](docs/android.md) | Android build, USB-OTG, permissions |
| [docs/signing.md](docs/signing.md) | Windows, macOS and Android signing |

## Status

Version 0.2.0, a beta. The engine, the desktop shell and the browser demo build
and pass their tests. The Android APK builds; it has no automated tests of its
own. GitHub Actions builds Windows, macOS, Linux and Android artefacts.
Physical NanoVNA testing is still outstanding on every platform: the protocols
are tested against recorded frames, and the Android USB-OTG path is built but
has not been run with a VNA on a phone.

The latest beta is on the
[Releases](https://github.com/w1ve/rf-filter-workbench/releases) page. It holds
the Windows installers, the universal macOS app, the Linux packages and the
Android sideload APK. The release notes give the Android install steps. Send
feedback to gerry@w1ve.com.

## Licence

MIT. See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
