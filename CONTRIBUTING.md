# Contributing

## Ground rules

1. **Do not invent data.** No manufacturer specifications, measurement results
   or calibration claims may be added without a source. If a value is an
   example, mark it `Provenance::Example`.
2. **Do not claim untested behaviour.** If a change touches an instrument
   protocol, say what was tested and on which hardware. A scripted transport is
   not hardware.
3. **Numbers need tests.** Every synthesis family, transformation and metric
   that gains a feature gets a test with a value that can be checked by hand or
   against a published table.

## Setup

```bash
npm install
cargo test -p rf-core
cargo test -p rf-devices
npm run tauri dev
```

See [docs/build.md](docs/build.md) for platform packages.

## Before a pull request

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p rf-core
cargo test -p rf-devices
npm run build
```

All five must pass. Do not weaken an assertion to make a test pass; change the
implementation or explain why the expectation was wrong in the pull request.

## Style

* Rust: `rustfmt` defaults, no `unsafe`, errors as `thiserror` types with
  messages that tell the user what to change.
* TypeScript: strict mode, no `any` in new code, formatting two spaces.
* Comments explain a decision or a physical reason. Do not narrate the code.
* British spelling in prose ("realise", "colour"); identifiers follow the
  existing code (`realize`, `color` in CSS).

## Commits

One logical change per commit. The subject says why, not what:

```
Fix band-pass shunt placement so the notch lands on the centre frequency
```

Reference an issue when one exists. Do not mix formatting-only changes with
behaviour changes.

## Data and fixtures

The demo fixture is generated:

```bash
cargo run -p rf-devices --example demo_fixture
```

Do not edit `public/demo.json` by hand; change the example.

## Licence

Contributions are accepted under the MIT licence of the project.
