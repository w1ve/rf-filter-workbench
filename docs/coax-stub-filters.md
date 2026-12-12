# Coaxial stub filters

A shunt stub on a coaxial through line is one of the oldest HF filter tricks:
a length of coax, open or shorted at the far end, presents a low impedance at
the frequencies where it is an odd quarter-wave (open) or a half-wave
(shorted). Put the stub across the line and that band is notched out.

The feature follows the K2TR article, *Coax Stub Filters*, kept at the K1TTT
technical reference:

* <http://www.k1ttt.net/technote/k2trstub.html>
* <http://www.k1ttt.net/technote/onestub.html>
* <http://www.k1ttt.net/technote/stubpair.html>

The application designs band-stop (notch) filters with one to four stubs and
the six classic K2TR band-pass plans, draws the stub lengths to scale, and fits
the stub lengths to a VNA measurement. Parallel stubs at one point deepen a
notch; the K2TR plans are the multi-stub band-pass designs.

## The two rules

| Stub end | Low impedance at | Use |
|---|---|---|
| Open | odd quarter-waves: 90°, 270°, 450° ... | notch at the design frequency |
| Shorted | half-waves: 180°, 360° ... | notch at the design frequency |

At other frequencies the stub is reactive but not a short, so it loads the line
without notching it. This is why a stub notch has a wide skirt: the same stub
that gives 30 dB at 14.17 MHz is already about 3 dB down at 10 MHz and 18 MHz.
A stub filter is a notch, not a diplexer with a clean passband.

Length for an open quarter-wave stub:

```
L = 75 * VF / f(MHz)   metres
L = 246 * VF / f(MHz)  feet
```

For a shorted stub at the same notch, use twice that length.

## K2TR plans

The plans are stored for VF 0.66 (RG-8/RG-213, solid polyethylene) and scaled
to the velocity factor of the selected cable. The notch list is the bands the
plan is intended to reject; the wanted band passes.

| Band | Stubs (VF 0.66) | Notches |
|---|---|---|
| 160 m | 92 ft shorted | 80, 40, 20, 15, 10 m |
| 80 m | 46 ft shorted | 40, 20, 15, 10 m |
| 40 m | 23 ft shorted + 15 ft 3 in shorted + 7 ft 8 in open | 20, 15, 10 m |
| 20 m | 23 ft open + 11 ft 6 in shorted | 40, 15, 10 m |
| 15 m | 23 ft shorted | 20, 10 m |
| 10 m | 11 ft 6 in open + 23 ft open | 20, 40, 15 m |

The 7 ft 8 in open stub in the 40 m plan compensates the 15 ft 3 in shorted
stub. The 160 m plan is the most compromised: its 92 ft stub is a half-wave
near 3.5 MHz, not at the 3.75 MHz centre of 80 m, so the depth across 80 m is
much lower than the peak depth. The notch table shows both figures.

The plans are starting points: velocity factor tolerance, connectors and the
exact tap point move the notches. Measure the built filter.

## Cable library

The library lists manufacturer, model, characteristic impedance, velocity
factor and a typical loss at 10 MHz. It includes 50 Ω cables (RG-8X, RG-213,
RG-58, RG-8, LMR-240/400, LDF4-50A, RG-405) and 75 Ω cables (RG-11, RG-6,
RG-59, CATV hardline).

* The velocity factor sets every length. A 2 % VF error is a 2 % length error
  and moves a 20 m notch by about 280 kHz. The figures are typical published
  values, not cited datasheets; check the manufacturer before cutting.
* The loss figure is a typical 10 MHz value, scaled by `sqrt(f)`. It sets the
  notch depth: a lossier cable gives a shallower notch. It is not a
  manufacturer guarantee.
* A 75 Ω cable in a 50 Ω system is a mismatch at both ports. The engine warns
  and the response includes the mismatch loss. Use a 50 Ω cable, or a
  transformer, unless the system really is 75 Ω.

## Model

Each stub is a transmission line of characteristic impedance `Z0`, velocity
factor `VF` and length `L`. With `γ = α + jβ`:

```
β = 2π f / (c VF)
α = (loss_dB_per_100m_at_10MHz / 100) * sqrt(f / 10MHz) / 8.686   Np/m
Z_open  = Z0 coth(γL)
Z_short = Z0 tanh(γL)
```

The through line is an ABCD section; each stub is a shunt admittance
`Y = 1/Z`. The cascade is converted to S-parameters with the system impedance
(50 Ω by default). Cable loss is applied to the through line and to each stub.

The response is evaluated on the requested sweep (1–30 MHz by default, 801
points). Metrics:

* **Band-pass:** insertion loss and ripple in the passband, worst VSWR, and the
  depth at each target notch. The notch depth, not the minimum across a whole
  5 % band, is the figure: a single stub cannot hold 15 dB across a whole band.
* **Band-stop:** the worst attenuation inside the notch band, the notch
  frequency, and the −3 dB width. The width is reported honestly: a single
  open stub is within 3 dB of the passband over a wide range.
* **Passband loss** for a band-stop is the best-case loss outside the notch.

## VNA characterisation and fitting

The VNA view acquires or imports a sweep; attach it to the project, then select
it in **Coax stubs → VNA characterisation**.

The table compares each target notch with the model and the measurement: the
measured notch is the lowest S21 within ±10 % of the target. A measured point
that never drops 3 dB below the passband is shown as **no notch**, not as a
frequency.

**Fit stub lengths** resamples the measured S21 onto the model sweep and runs a
coordinate search over each stub length. The search is bounded to ±10 % of the
design length, in 0.5 % steps, three passes. It reports:

* the fitted (as-built) length of each stub;
* the build error against the design;
* the residual, the fraction of the original difference the fit does not
  explain, and a confidence level.

The fitted length is what the measurement says was built. To hit the design
target, trim by the build error: a stub that fits 5 % long should be shortened
by 5 %. **Adopt fitted lengths** updates the design to the as-built lengths;
use it only when the built filter is the new reference. The notices show what
changing the design does to the notch targets.

The fit uses S21 only. It does not adjust cable loss, connector loss or the
reference plane. A residual above 70 % means the stub lengths do not explain
the measurement; the application refuses to offer the adopt button and asks
you to check the calibration plane and connectors.

## The 1/4-wave open-end warning

An open stub at an odd quarter-wave is a voltage maximum. The RF voltage at the
open end can be several times the matched-line value, and at transmit power it
can arc across a poor cut, a dry joint or a nearby metal part.

The application marks every open stub that is within 5° of an odd quarter-wave
at the design frequency, in the stub table and on the length diagram, and shows
a red notice:

> Insulate the open end carefully: the RF voltage there is high and can arc.
> Keep it clear of metal and seal the end.

A shorted stub has the voltage minimum at the far end, but the short itself
carries the full stub current: use a solid connection and a current-rated
connector.

## Limits

* Cable loss is a typical 10 MHz figure scaled by `sqrt(f)`. It is not a
  measured loss curve.
* Connector parasitics, the enclosure, the tap geometry and radiation are not
  modelled. Stubs at one point give the deepest notch; spacing them changes the
  passband and the notch impedance, and the model only approximates that.
* The velocity factor is taken as nominal. Measure the built stub or trim it
  against the VNA.
* The plans are HF plans (160–10 m). The transmission-line model itself works
  above 30 MHz, but the K2TR lengths and the cable loss estimate do not.
* A stub filter is a notch filter. It does not isolate a band the way a
  diplexer does.
