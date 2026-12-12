# NanoVNA compatibility

Quick reference. Full protocol and test-plan detail is in
[docs/nanovna.md](nanovna.md).

| Instrument | USB ID | Protocol | Sweep | Calibration |
|---|---|---|---|---|
| NanoVNA-H | `0483:5740` | text | yes | state readable (`cal`) |
| NanoVNA-H4 | `0483:5740` | text | yes | state readable (`cal`) |
| NanoVNA-F | `0483:5740` | text | yes | state readable (`cal`) |
| NanoVNA V2 | `04b4:0008` | binary | yes | not exposed by this adapter |
| NanoVNA V2 Plus | `04b4:0008` | binary | yes | not exposed |
| SAA-2 / SAA-2N | `04b4:0008` | binary | yes | not exposed |
| LiteVNA | `04b4:0008` | binary | yes | not exposed |
| tinySA | `0483:5740` | — | no | not a VNA; not claimed |
| Any other serial port | — | — | no | listed as unknown |

## Capability matrix

| Capability | Legacy | V2 | Mock |
|---|---|---|---|
| S11, S21 | yes | yes | yes |
| S12, S22 | no (swap ports) | no (swap ports) | no |
| Host calibration | yes | no | yes |
| Reads calibration state | yes | no | yes |
| Point limit reported | yes | yes | yes |
| Frequency limit reported | yes | yes | yes |

"S12/S22: no" is a property of the instrument: a two-port VNA drives port 1 and
measures both ports. To measure the reverse direction, swap the cables and take
a second sweep; the application does not fabricate the missing terms.

## Verification status

| Item | Status |
|---|---|
| Protocol decoding | Unit tested against recorded/scripted frames |
| Mock workflow | Tested end to end |
| Real NanoVNA-H/H4 | **Not hardware verified** |
| Real NanoVNA V2 / LiteVNA | **Not hardware verified** |
| Android USB-OTG | Implemented through CDC-ACM (H and V2 families). The APK builds; **not hardware verified** |

When hardware is available, follow the eight-step test plan in
[docs/nanovna.md](nanovna.md) and record model, firmware and VID:PID.
