# User guide

## 1. Start a project

**Projects → New project**, give it a name and notes (enclosure, connectors,
build plan). The project file is JSON; measurements live inside it and can also
be exported as Touchstone.

## 2. Design

**Designer** takes the requirement:

1. choose the response (low-pass, high-pass, band-pass, band-stop);
2. choose the approximation — Butterworth for flat passband, Chebyshev I for a
   steep transition, Bessel for flat group delay;
3. enter the passband edges and the stopband edge with the rejection you need;
4. leave the order on **Automatic** unless you want to force one.

An amateur band preset fills the edges for a band; the stopband is placed
1.2–1.6 band widths away, which is a starting point, not a rule.

Press **Synthesise design**. The engine picks the lowest order that meets the
requirement, simulates the ideal ladder, snaps the elements to standard values,
re-simulates and reports both. Green means the specification is met. Amber
notices explain anything that limits the design — including the ideal output
transformer that an even-order Chebyshev needs at equal impedances.

## 3. Parts and schematic

**Components → Build list** shows every element with the ideal value, the
chosen standard value, the error and how the part is built (for example
"39 pF + 110 pF in series"). Change the series or the search window and press
**Re-select parts**; the response is re-simulated and the deviations are listed.

**Inductor design** computes turns for a core you entered, or for an air-core
solenoid, with wire length, DC resistance, a Q estimate and the flux at your
power level. No manufacturer core data is bundled: enter the AL, area and
saturation flux from the datasheet and mark the source.

**Schematic** draws the ladder. Click a component to see its values and part
details. Export the drawing as SVG or the values as CSV.

## 4. Simulate

**Simulation** plots S21 and S11 of the realised network, with the ideal
response available as a dashed trace. Wheel zooms, drag pans, click places a
marker; the marker row keeps the value at each marker. Export the visible traces
as CSV.

The plot switch offers **Magnitude, dB** and **Phase, degrees**. The phase plot
draws the phase of S21 and S11 (and the ideal S21 phase) on the same frequency
axis, wrapped to ±180°. Each trace keeps its own on/off state, so a phase trace
hidden in one mode stays hidden. The marker row shows the unit of the current
mode.

**Tolerance envelope** runs a Monte Carlo analysis over component tolerances,
shows the 5–95 % envelope, the pass rate and the sensitivity ranking.

**Power and stress** estimates peak voltage, current and dissipation per
element for the power and mode you enter. Inductor flux needs a core and a turn
count.

## 5. Measure

**NanoVNA** lists the serial ports, names the model the USB ID suggests, and
connects with auto-detection. Check the capability chips: S12 and S22 are not
available on a two-port VNA without swapping the connectors.

Set the sweep to cover the passband and the stopband, then **Acquire sweep**.
The measurement stores the instrument's calibration state and a note. Import a
`.s2p` file with **Import** if someone else measured it.

If the instrument is not connected, use the mock to walk through the workflow.
Its data is labelled synthetic everywhere it appears.

## 6. Compare and tune

**Compare and tune** overlays the model and the measurement and lists the
difference in cut-off, insertion loss, ripple, return loss, VSWR, rejection and
delay. **Suggest tuning** fits the measured S21 and names the components that
explain the difference.

Read the confidence and the residual first. A suggestion is a hypothesis:
change one part, measure again, keep the result as a revision. The tool refuses
to suggest a change larger than 35 % and tells you to check the calibration
plane and connectors instead — a large "correction" is a construction problem,
not a tolerance.

## 7. Report

**Report** builds a Markdown record with the requirement, the ideal and chosen
values, the predicted performance, the tolerance result, the stress estimate,
the measurement and its calibration state, and the provenance of every number.
Save it next to the hardware.

## Keyboard and mouse

| Action | Effect |
|---|---|
| Wheel over a chart | Zoom the frequency axis |
| Drag on a chart | Pan |
| Click on a chart | Place a marker |
| Click a schematic component | Show its details |
| Tab | Move between form fields |

## What to trust

* Element values and predicted response: computed, reproducible.
* Standard value selection: computed, with the error stated.
* Measurement: only as good as the calibration and the fixture.
* Component loss, Q and parasitics: only present if you entered them.
* Above roughly 150 MHz: treat the numbers as a starting point.
