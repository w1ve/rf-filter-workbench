# Changelog

All notable changes to RF Filter Workbench. The format follows Keep a Changelog and the
project uses semantic versioning.

## [Unreleased]

## [0.2.0] - 2026-12-12

Beta release. Adds the Android app with USB-OTG, the phone layout and
commercial capacitor matching.

### Added

* Android app with USB-OTG support for the NanoVNA. Both families present a
  CDC-ACM port: the H/H4/F on `0483:5740` and the V2/S-A-A-2/LiteVNA on
  `04b4:0008`. Android asks for USB permission on the first connection. The
  APK builds, but it has not been run with a VNA on a phone yet.
* Responsive layout for phones and narrow windows: the navigation rail becomes
  a drawer with a menu button, the grids stack, charts shrink and wide tables
  scroll inside their card instead of widening the page.
* A build workflow for Windows, macOS, Linux and Android. It runs on every push
  to `main` and on demand, and uploads the installers and the APK. The APK is
  signed with a key generated for that run, so it installs for a test.
* A release workflow for a version tag. It builds the four platforms, creates a
  draft release with the notes from `docs/release-notes.md`, and publishes the
  beta when every job passes. Without a repository keystore it signs the APK
  with a key made for that run and names it `...-sideload.apk`.
* Commercial capacitor compensation. The designer now tries library capacitor
  values from half to twice the calculated value and re-tunes the hand-wound
  coils for each trial. A set is kept only when the passband stays within
  0.5 dB, the -3 dB edges within 2 % and the stopband within 1 dB of the ideal.
  The result card shows how many capacitor positions use a library part and
  the worst passband error. The notices list every substitution and every coil
  adjustment.
* Calculated-value fallback. When no commercial capacitor keeps the response,
  or no part fits the voltage and value window, the position keeps its
  calculated value. The build list marks it **calculated**, the ideal and
  chosen columns show the same number, and the notices give the reason and,
  when a library value was near, its value. The CSV adds a status column.

### Changed

* The serial transport is chosen by target: desktop builds use `serialport`,
  and Android uses `tauri-plugin-serialplugin` with the Rust protocol adapters
  unchanged. On Android, text replies return as soon as bytes arrive instead of
  waiting for a full 512-byte buffer, and binary frames use the byte-exact read. The Android build no longer needs `--no-default-features` or a
  manifest patch script.
* The application window can be made as narrow as 360 px, so the same layout can
  be checked on a desktop before it goes on a phone. Charts take their height
  from the stylesheet and redraw on a window resize or a phone rotation.
* The build-list control is now **Match commercial capacitor values and
  re-tune the coils**. The search window still applies to E-series values and
  stocked coils; commercial capacitors use the wider half-to-twice window.
* Build-list notes now state the calculated value, the chosen part and the
  coil change, for example `L2: adjusted from 574.6 nH to 536.1 nH (-6.7 %)`.
* The nearest library value now wins when several values keep the response.
  A clean-up pass returns each commercial position to the nearest value that
  still passes the 0.5 dB / 2 % / 1 dB checks, and a position that lost its
  part gets every offered value tried against the accepted set.
* The result tag now says **within 0.5 dB of specification** when a part change
  costs a small part of the margin, instead of calling a 0.03 dB ripple change
  a short design. The report and the build wizard use the same wording.

## [0.1.0] - 2026-12-11

First implementation of the workbench.

### Added

* Capacitor catalogue: 40 real RF capacitors from KYOCERA AVX (ATC),
  Cornell Dubilier and High Energy Corp. Each row has value, tolerance,
  working voltage, package, typical ESR where published, current rating where
  published, a datasheet URL and a seller link (RF Parts, Digi-Key) where
  known. It covers 500 V silver mica up to 15 kV doorknobs. Sources are listed
  in the app and in `docs/capacitors.md`.
* Real-part selection: the Designer and the wizard now pick the closest
  capacitor from the inventory (then the catalogue) that fits the value window
  and is rated for the estimated peak voltage plus the design margin. The
  build list marks each part **in stock** or **catalogue** and links its
  datasheet. Parts that do not fit keep the calculated value with a warning
  when commercial matching is on; E-series remains the fallback when it is off.
  Parts rated far above the lowest usable rating are not offered, so a
  low-power filter gets a 500 V part when one fits instead of a 15 kV doorknob.
  When only an over-specified part fits, the build list says so and names the
  lowest rating and the stress figure.
* Part choice in the build list: when more than one library part fits a
  capacitor position, the Part cell is a drop-down. Every entry has the same
  value and an adequate voltage rating, so the response does not change.
  Stocked inductors inside the search window are candidates; otherwise the
  position is manual wound, with a button that opens the winding design at
  that inductance. Band-pass and band-stop resonator coils get a coil choice
  beside the capacitor, with the same manual-wound fallback.
* Every core, capacitor and inventory row now links its datasheet or seller
  page. Links open in the system browser.
* Build wizard: a guided path from the power class (QRP/receive, 100 W,
  1500 W) through filter type, band and rejection, design, part stress, winding
  targets and the NanoVNA test. It fills the same project state as the
  Designer, and **Exit to designer** is on every step.
* Rust engine: Butterworth, Chebyshev I and Bessel synthesis for low-pass,
  high-pass, band-pass and band-stop ladders from 1 MHz to 432 MHz, with
  numerical order selection and published-table validation in the tests.
* Two-port analysis: ABCD cascade, power-wave S-parameters with unequal
  references, group delay, return loss, VSWR, rejection and −3 dB points.
* Standard value realisation (E6–E96, series and parallel combinations) with
  re-simulation, deviation reporting and a build sheet.
* Tolerance (Monte Carlo) and sensitivity analysis, deterministic by seed.
* Power and stress estimate per element.
* Manufacturer core catalogue: 434 toroidal cores from Micrometals (RF and
  power mixes), Amidon, Magnetics (Kool Mu, MPP, High Flux, XFlux) and
  Ferroxcube (3C94, 3E, 3C90, 4C65). Every row has AL, dimensions where
  published, Bsat, frequency limits and a datasheet URL. It loads on request,
  merges without overwriting cores you saved, refreshes unedited copies when
  the catalogue version rises, and drives a filterable Core library and the
  winding design. Ferrite designs warn when AL was measured far below the
  design frequency.
* NanoVNA adapters: legacy text protocol and V2 binary protocol, capability
  reporting, calibration state, sanitised communication log, manual port and
  protocol choice, mock instrument and deterministic fixtures.
* Measurement comparison and a least-squares tuning suggestion that refuses
  implausible changes.
* Coaxial stub filters: band-stop (notch) and the six K2TR band-pass plans for
  160–10 m, one to four stubs, a 14-cable library with velocity factor and
  typical loss, a length diagram with the stub lengths to scale, and a
  1/4-wave open-end arcing warning. Parallel notches deepen the notch; the
  40 m K2TR plan is a three-stub band-pass. Cable choices cover 50 Ω and 75 Ω
  parts from Belden, Times Microwave, CommScope/Andrew and generic
  RG-6/RG-59/hardline.
* Coax VNA characterisation: measured-versus-model notch table, a bounded
  coordinate fit of the stub lengths to measured S21, and as-built build-error
  suggestions that the user can adopt or trim to.
* Coax designs are stored in the project (`coax` field). Project schema is 2;
  schema 1 files migrate without change and older builds refuse the new file
  instead of silently dropping the coax design.
* Touchstone import and export, versioned JSON projects, Markdown reports and
  CSV build lists.
* Tauri shell with 45 typed commands, native dialogs and per-platform storage.
* D3 charts with zoom, pan, crosshair, markers, trace toggles and CSV export;
  clickable SVG schematic.
* Simulation plot switch: S21 and S11 magnitude in dB, or phase in degrees,
  with per-trace visibility kept across the two modes.
* Browser demo generated from the engine (`public/demo.json`).
* 157 engine tests and 19 device tests; CI for Windows, macOS and Ubuntu.
* Android build configuration, USB host declarations, manifest patch tool,
  signing and release workflow (build not yet verified on hardware).
* Documentation: user guide, architecture, RF model and limits, core catalogue,
  NanoVNA compatibility and test plan, build, Android, signing.

### Fixed

* Search fields (catalogue and core filters) used the browser's default box:
  white background with dim text. They now use the same box, font and text
  colour as every other input, and hints are dimmer than typed text.
* Two-part capacitor combinations had their series and parallel labels
  swapped in the build list, reports and demo data. A pair of 91 pF and 220 pF
  was labelled "in series" although it gives 311 pF, which is a parallel pair.
  A test now checks every two-part candidate against the capacitor formula.
* Band presets asked for an unbuildable skirt: a 20 m low-pass wanted 40 dB
  from 14.35 MHz to 14.91 MHz. A low-pass now puts the stopband at the lowest
  second harmonic, a high-pass below the band, and a band filter a tenth of the
  frequency away, as the wizard does.
* The power analysis now warns when its own estimate exceeds the input power.
  An ideal lossless notch has no finite voltage bound; the wizard leaves the
  voltage and rating columns blank in that case instead of offering the number.

* Loading a newer catalogue refreshes rows that are still unedited copies of an
  older version, including a library loaded from version 1. Cores you save are
  kept, because saving clears the row's catalogue version mark.
* Ferroxcube 2016 TX rows now hold the datasheet AL and effective permeability.
  The two columns were read in the wrong order, so AL showed the µe value (for
  example TX36/23/15-3C94 had AL 2300 instead of 3110 nH). The tests pin every
  row to the datasheet, and TX36/23/15-3E27 and 3E6 use the 2016 values instead
  of the superseded 2004 table.
* Toroid winding plans use the whole turns that can be wound for the actual
  inductance, error, wire length, resistance and Q. Previously the plan showed
  14 turns but reported the inductance of 14.29 turns as 0.00 % error. A 1000 nH
  T50-2 design now reports 14 turns, 960 nH and −3.96 %.
* The project Save As dialog starts in the last project folder, or in Documents
  on the first save. It can no longer open in a virtual search folder and fail
  with "You can't save here".

### Known limitations

* NanoVNA adapters are not hardware-verified in this repository.
* Android had no USB-OTG bridge in 0.1.0. See 0.2.0 for the implemented
  transport and the Android build.
* Lumped models only; no layout, enclosure or connector parasitics. Coax
  cable loss is a typical 10 MHz figure scaled by sqrt(f), not a measured
  loss curve, and stub tap geometry is not modelled.
* Elliptic (Cauer) responses are not implemented.
