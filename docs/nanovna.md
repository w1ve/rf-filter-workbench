# NanoVNA support

## Status

The protocol adapters are implemented and unit tested against recorded frames
and scripted transports. **They have not been tested against physical hardware
in this repository.** Treat a first connection as a commissioning exercise, not
as a proven path. The test plan at the end of this document lists what to check.

## Supported instruments

| Instrument | Protocol | Adapter | Notes |
|---|---|---|---|
| NanoVNA-H, H4, F | Text over USB CDC serial | `legacy` | `sweep`, `frequencies`, `data 0`, `data 1`, `cal` |
| NanoVNA V2, V2 Plus, SAA-2, SAA-2N, LiteVNA | Binary over USB CDC serial | `v2` | Documented 0x10/0x18 and 0x20–0x23 opcodes, 32-byte records |
| Anything else on a serial port | — | none | Shown as an unknown port; connect only if you know what it is |

USB identifiers used for discovery:

| VID:PID | Typical device |
|---|---|
| `0483:5740` | STM32 virtual COM port: NanoVNA-H/H4, and also tinySA |
| `04b4:0008` | Cypress/Infineon serial: NanoVNA V2 and clones |

The STM32 ID is shared with other instruments, so the port list names the
model suggested by the ID and asks you to confirm. A port with an unknown ID is
listed but not auto-connected.

## What the application asks the instrument

On connect the adapter reads identification (the `info` response for text
firmware, the registers for V2) and builds a `Capabilities` record:

* S11 and S21: yes for both families;
* S12 and S22: **no**. A two-port NanoVNA drives port 1 and measures both
  ports; it cannot measure the reverse direction without swapping the
  connectors. The application says "swap the ports and measure again" instead of
  pretending.
* Host calibration: whether the adapter can collect standards and finish a
  calibration itself. The V2 protocol used here does not expose the calibration
  engine, so it reports "not accessible" rather than grouping standards it
  cannot apply.
* Readable calibration state: whether the firmware reports its stored
  calibration. Text firmware answers `cal`; V2 data is not read.

## Data path

For the text protocol, a sweep is:

1. `sweep start stop points` (frequencies in Hz),
2. `frequencies` → the actual point list (the instrument may round),
3. `data 0` → S11 as 18-bit pairs, `data 1` → S21,
4. values are converted from the instrument's fixed-point format to complex
   reflection/transmission coefficients.

For V2, a sweep writes the start/stop/points registers, waits for the sweep
counter to change, then reads the FIFO in 32-byte records. The record order and
the `S11 = rev0/fwd0`, `S21 = rev1/fwd0` convention are covered by tests using
recorded frames.

Both paths reject requests outside the instrument's reported limits (points,
frequency) with a message, instead of truncating silently.

## Calibration honesty

The instrument stores its own calibration. RF Filter Workbench:

* reads and displays the reported state;
* never labels a measurement "calibrated" because a standard was collected;
* stores the calibration state, the collected standards and a note with every
  measurement;
* reports "unknown" for imported files, because the file cannot carry proof.

If the firmware does not report a state, the measurement is stored as
uncalibrated and the comparison view says so.

## Mock instrument

The mock is a circuit model, not a recording: it synthesises a 30 MHz low-pass
with finite Q, capacitor ESR, 3 % low inductance and 0.03 dB of noise. It exists
so the full workflow can be exercised without hardware, and every surface that
shows its data labels it "synthetic" or "mock". It is deterministic.

## Communication log

Every transport call goes through `LoggingTransport`, which records direction,
byte count and a short printable summary — never a full hex dump and never the
contents of a calibration record. The log is shown in Diagnostics and is
cleared on connect.

## Test plan for hardware

Run these in order on a real instrument and record the result:

1. **Enumerate**: plug in the VNA, open NanoVNA, refresh ports. The port is
   listed with the expected model hint. Check that no other serial application
   holds the port.
2. **Identify**: connect with Auto. Model, firmware and profile are filled in.
   The capability chips show S12/S22 unavailable.
3. **Sweep**: acquire 1–60 MHz at 101 points. The chart shows a plausible
   response; the point count matches.
4. **Limits**: request 5000 points and 4 GHz. Both are refused with a message.
5. **Calibration state**: reset the instrument's calibration; the application
   reports "not calibrated". Apply a stored calibration on the instrument;
   reconnect and confirm the state changes.
6. **Standards**: with a 50 Ω load on port 1, S11 should be below −30 dB after
   calibration; with an open, near 0 dB at 0°.
7. **Repeatability**: two consecutive sweeps of the same load overlay within
   the instrument's noise.
8. **Cable pull**: unplug during an acquisition. The application reports a
   timeout or I/O error, keeps the previous measurement, and still allows a
   reconnect.

Record model, firmware, VID:PID and the results in an issue; that is what turns
"implemented" into "verified".
