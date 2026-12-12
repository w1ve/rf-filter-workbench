# RF model and methods

This document states what the engine computes, how, and where the model stops
being trustworthy. Numbers in the application come from these equations; no
response is stored or interpolated from a table of finished designs.

## Synthesis

### Prototype

The low-pass prototype g-values are computed from the defining equations, not
copied from a table:

* **Butterworth**: `g_k = 2 sin((2k-1)π / 2n)`, with `g_0 = g_{n+1} = 1`.
* **Chebyshev I**: with `β = ln(coth(ripple/17.37))` and
  `γ = sinh(β / 2n)`,
  `a_k = sin((2k-1)π / 2n)`, `b_k = γ² + sin²(kπ/n)`,
  `g_1 = 2a_1/γ`, and for `k ≥ 2`
  `g_k = 4 a_{k-1} a_k / (b_{k-1} g_{k-1})`.
  The last term `g_{n+1}` is not 1 for even orders; the engine uses it.
* **Bessel**: the prototype is derived from the reverse Bessel polynomial and
  numerically normalised so that the −3.01 dB point lands exactly on the
  requested cut-off. A Bessel filter's cut-off is a delay criterion, not a
  ripple edge, so the frequency axis must be renormalised.

The tests compare these values with published tables (Pozar, Matthaei): for
example a 3rd-order 0.5 dB Chebyshev gives 1.5963, 1.0967, 1.5963.

### Transformation

For a low-pass prototype with cut-off `ω_c` and impedance `R0`:

* low-pass: `L = g R0 / ω_c`, `C = g / (R0 ω_c)`;
* high-pass: `C = 1 / (ω_c R0 g)`, `L = R0 / (ω_c g)`;
* band-pass, centre `ω0`, bandwidth `B`: a series element becomes a series LC
  with `L = g R0 / B`, `C = B / (L ω0²)`; a shunt element becomes a parallel
  LC with `C = g / (B R0)`, `L = B R0 / (g ω0²)`;
* band-stop uses the dual.

The ladder always starts with a series element. This matters for even-order
Chebyshev designs, where the load term `g_{n+1} ≠ 1`.

### Terminations and the ideal transformer

When the source and load impedances differ, or when `g_{n+1} ≠ 1` (even-order
Chebyshev), the ladder is terminated in an impedance other than `R0`. The
engine inserts an **ideal** transformer and says so in a warning. An ideal
transformer is not a part: a real build needs a transformer, a resistive pad,
or an odd order at equal impedances. The warning names the impedance on each
side.

## Analysis

Each branch is a two-port in ABCD form:

* series impedance `Z`: `[[1, Z], [0, 1]]`;
* shunt admittance `Y`: `[[1, 0], [Y, 1]]`;
* ideal transformer ratio `n`: `[[n, 0], [0, 1/n]]`.

The cascade gives the ABCD matrix of the whole filter. S-parameters use power
waves with real reference impedances:

```
S11 = (A + B/Z02 - C Z01 - D) / Δ
S21 = 2 sqrt(Z01/Z02) / Δ
S12 = 2 sqrt(Z01 Z02) (AD - BC) / Δ ... (reciprocal networks: S12 = S21)
S22 = (-A + B/Z02 - C Z01 + D) / Δ
Δ   = A + B/Z02 + C Z01 + D
```

With unequal references this gives the physical mismatch loss of a through
connection (−0.51 dB for 50 Ω to 100 Ω), which a naive equal-reference
calculation hides. A test pins that number.

Metrics are evaluated on the sweep:

* passband gain: maximum and minimum |S21| inside the passband;
* insertion loss: `-max|S21|` in dB;
* ripple: `max − min` in the passband;
* return loss: `-max|S11|` in dB, and VSWR from it;
* stopband rejection: `-max|S21|` in the stopband;
* cut-off: the −3.01 dB crossing, found by interpolation between sweep points;
* group delay: `-dφ/dω` from the unwrapped S21 phase.

For a Chebyshev design the requested cut-off is the ripple-band edge; the −3 dB
point sits above it (about 13 % for 0.1 dB ripple). Both numbers are reported
and labelled.

## Standard and commercial values

Two selection paths share one optimiser.

**Commercial capacitors (default).** Each capacitor position gets up to eight
library values between half and twice the calculated value, nearest first,
filtered by the voltage and type rules. Plain inductors get a grid of winding
values from half to twice the calculated value, so the optimiser can move them.
A resonator coil is tied to its capacitor and follows it, which keeps the
resonance fixed. A coordinate descent scores each candidate against the ideal
sweep, not only against the ideal value, and re-simulates. A commercial set is
kept only when the passband stays within 0.5 dB, the -3 dB edges within 2 % and
the stopband within 1 dB of the ideal design. Among the values that pass, the
nearest value to the calculated one wins. If no set passes, the position keeps
its calculated value and the notices say why.

**E-series (when commercial matching is off, or no library exists).** Elements
snap to E6/E12/E24/E48/E96, optionally to a series or parallel pair. The same
coordinate descent scores the choices, and the engine re-simulates after
snapping. Inductors are **not** snapped to E-series by default. A stocked coil
inside the search window can be used; otherwise the coil is hand-wound to the
computed value. A resonator coil must match exactly, so the resonance does not
move.

The build sheet shows the calculated value, the chosen value and the error, and
the report lists the passband match, cut-off shift, insertion loss, ripple and
rejection. Each capacitor substitution and coil adjustment is named in the
notes.

## Tolerance and sensitivity

Monte Carlo perturbs every reactive element with a normal distribution whose
3σ equals the stated tolerance, clipped at 3σ. The result is the 5–95 %
envelope, the minimum and maximum, the pass rate against the specification and
the worst-case metrics. The generator is deterministic for a given seed, so
results reproduce.

Sensitivity scales one element by 5 % at a time and reports the change in
rejection, insertion loss and cut-off. It answers "which part should be the
tight one", not "what is the probability".

## Power and stress

For a forward power `P` into `R0`, the source voltage is
`V = sqrt(2 P R0)` (peak). Each branch's voltage and current come from the
ABCD cascade at the worst passband frequency; dissipation uses the model's
series resistance. Inductor flux needs a core area and a turn count:
`B = V_rms / (4.44 f N Ae)`, and saturation margin follows from `B_sat`.
Without a core the flux is reported as unavailable, never estimated from a
guess.

## Coaxial stub filters

A coax stub filter is a cascade of transmission-line sections and shunt stubs.
An open stub is a short at odd quarter-waves; a shorted stub is a short at
half-waves. With `γ = α + jβ`, `β = 2πf/(c VF)` and
`α = (loss₁₀ / 100) √(f/10 MHz) / 8.686` Np/m:

```
Z_open  = Z0 coth(γL)
Z_short = Z0 tanh(γL)
```

The through line is an ABCD section; each stub adds a shunt admittance
`Y = 1/Z`. The cascade is converted to S-parameters with the system impedance.
The quarter-wave length is `75 VF / f(MHz)` metres. K2TR plan lengths are
stored for VF 0.66 and scaled by `VF / 0.66`.

A band-pass design is judged on the depth at each target notch, not on the
minimum across a whole 5 % band: a single stub is a notch, not a diplexer. A
band-stop design reports the worst attenuation inside its notch band and the
−3 dB width. The width is wide for one stub because the reactive skirt loads
the line well outside the notch.

The VNA fit is a coordinate search on S21, bounded to ±10 % of each design
length in 0.5 % steps. It reports the fitted as-built length and the build
error; it does not adjust cable loss, connectors or the reference plane. See
[coax-stub-filters.md](coax-stub-filters.md).

## Core data

The bundled catalogue is a table of manufacturer facts: AL, effective area and
length where published, outside and inside diameter, height, saturation flux,
permeability, frequency limits and the source URL. The winding plan uses the
standard toroid relation

\[
L = A_L N^2
\]

so the ideal turn count is `sqrt(L / A_L)`. A toroid is wound with whole turns,
so the plan uses the nearest whole number and reports the actual inductance
`A_L N^2` and its error. Dimensions give the mean turn length and the wire fit.
`A_e` and `B_sat` are carried for the power model; the winding plan itself does
not compute flux.

AL is measured at a stated frequency. It is 1 MHz for the Micrometals RF mixes,
10 kHz for the Micrometals power mixes and the Ferroxcube rows. Ferrite
permeability at 14 MHz is lower
than the 10 kHz value, so the plan warns when the design frequency is more than
100 times the AL test frequency: the turn count is a starting point, not a
final value. Iron-powder AL is much flatter with frequency, but its core loss
still rises. The model has no core-loss, DC-bias, temperature, gap or
winding-capacitance term, and it does not apply the maker's AL tolerance. Check
the loss and the built inductance on the maker's curves and with a measurement.

## Where the model stops

* **Lumped elements only.** A ladder is valid while the largest element is
  small compared with a wavelength. Above roughly 150 MHz a through-hole
  build's parasitics dominate; the result is a starting point.
* **No layout, enclosure or connector model.** Stray capacitance, ground
  inductance and connector discontinuities are not simulated.
* **Ideal components unless you add loss.** The synthesis network has no Q or
  ESR. The build list can carry measured ESR/Q, and the mock instrument models
  Q = 180 and 0.04 Ω ESR to show the effect.
* **No dielectric or magnetic non-linearity** and no temperature drift.
* **Filter only.** The engine does not model baluns, mixers or amplifiers.

When a design is near a limit the application says so in a warning rather than
producing a confident-looking curve.
