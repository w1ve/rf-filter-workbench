# RF Filter Workbench: a practical guide

This guide is for the ham who wants a filter built, aligned and measured. It
takes you from "I need a low-pass for 40 m" to a filter you can sweep with a
NanoVNA. It does not teach network theory. The app does the maths and shows
its work.

The app designs LC ladder filters from 1 to 432 MHz. It picks real capacitors,
warns about voltage stress, draws the schematic and helps you measure and trim
the result. It is not a PCB layout tool. It does not model your ground plane,
your connectors or stray coupling. The response uses ideal L and C values, so a
real filter will have a little more loss, mostly in the coils.

## Before you start

You need four things:

1. The band and the job. A transmitter low-pass, a receiver front end, a
   band-pass for one band, or a notch to remove one signal.
2. The power level. A receive filter and a 1500 W linear need very different
   parts.
3. The rejection you need at the stopband edge. More rejection means a higher
   order and more parts.
4. Your parts, if you want the design to use them. You can also design first
   and shop afterwards.

The app assumes a 50 Ω source and a 50 Ω load by default. Most amateur gear is
close enough. If your rig is not 50 Ω, change the source and load on the
Designer before you press **Synthesise design**.

For capacitors, use C0G/NP0 ceramic, silver mica or porcelain. X7R and unknown
types change value with voltage and temperature, and the app will not offer
them. For inductors, a toroid or an air-core solenoid is fine. The winding
designer covers both.

## The quick path: the Build wizard

**Start → Build wizard** is the short route. It has seven steps and uses the
same engine as the full Designer. You can leave at any step with **Exit to
designer**, and nothing is lost.

1. **Power**. Choose QRP or receive (milliwatts to 5 W), a 100 W station, or
   high power (up to 1500 W). The step shows the peak voltage in 50 Ω and the
   capacitor rating to look for. The rating includes the design margin, 50 %
   by default.
2. **Filter**. Low-pass is the usual choice after a transmitter. High-pass is
   useful at a receiver to reject broadcast signals. Band-pass keeps one band
   and rejects both sides. Band-stop, or notch, removes one narrow signal.
3. **Band**. Pick an amateur band preset and set the rejection in dB. For a
   low-pass, the stopband lands at the lowest second harmonic. For a high-pass
   it sits below the band. For a band filter it sits a tenth of the frequency
   away. These are starting points. You can type your own edges in the
   Designer.
4. **Design**. Press **Design the filter**. The app synthesises the ladder,
   matches the capacitors, re-tunes the coils, simulates the result and runs
   the stress check. Read the tag before you go on. Green means the requirement
   is met. Amber means the parts cost a little margin, within 0.5 dB. Red means
   the design is short of the requirement, and the notes say why.
5. **Parts**. The table gives the peak voltage at each part, the rating it
   needs and the rating on record. A part rated below the needed value is
   marked in red. **Not stated** means the part has no voltage rating on
   record, so check the datasheet. The part drop-down, the library capacitor
   count and the worst passband error are on **Components → Build list**.
6. **Build**. Each inductor gets a target. Press **Wind it** to open the
   inductor design with the value and frequency filled in. Choose a core, enter
   the wire diameter and press **Design winding**. The plan gives the turns,
   the actual inductance, its error, wire length, DC resistance and a Q
   estimate. A stocked coil shows **stock coil** instead.
7. **Test**. Connect the NanoVNA, calibrate at the end of your test leads, set
   the sweep, acquire and compare. The step keeps a checklist. **Finish** takes
   you to the Designer.

The wizard is a shortcut. Everything it makes can be changed later.

## A worked example: 40 m low-pass at 100 W

This is a common first project. The values depend on your settings. The app
calculates them. Here is the order of work.

1. Open **Start → Build wizard**.
2. Choose **100 W station**.
3. Choose **Low-pass**.
4. Pick the 40 m band and set the rejection you need. Your licence, your rig
   and your neighbours decide that number. The app does not guess it.
5. Press **Design the filter**. Check that the tag is green or amber. Read the
   notes. If the design is red, read the reason before you change anything.
6. Go to **Parts**. Check every voltage rating and the peak voltage at each
   part.
7. Open **Components → Build list**. Look at the **Commercial caps** figure and
   the **Worst passband error**. Use the Part drop-down to pick another part
   with the same value. If a position says **calculated**, read the notice
   before you order parts.
8. Go to **Build** and press **Wind it** for each coil. Measure each coil before
   you solder it, as the assembly list says.
9. Open **Simulation**. Check S21 across 40 m and at the second harmonic. Place
   markers if you want exact numbers.
10. Open **Report** and save the Markdown record with the hardware.

## The Designer in detail

The Designer is the full control panel. Set the requirement on the left:

- **Response**: low-pass, high-pass, band-pass or band-stop.
- **Approximation**: Butterworth for a flat passband, Chebyshev I for a steep
  transition, Bessel for a flat group delay.
- **Amateur band preset**: fills the edges, the stopband and the rejection for
  the chosen band. Pick **Custom / none** to type your own.
- **Edges and rejection**: the passband edges and the stopband edge with the
  attenuation you need.
- **Ripple**: the passband ripple for a Chebyshev design.
- **Source R and Load R**: 50 Ω unless your station is different.
- **Order**: leave it on **Automatic**. The app picks the lowest order that
  meets the rejection. Choose a number only when you want to force a design.

Press **Synthesise design**. The result card shows the order and the main
figures: insertion loss, passband ripple, return loss, VSWR, rejection and the
cut-off. A green tag says **Meets the specification**. Amber says **within
0.5 dB of specification**. It means the real parts moved the passband by no
more than 0.5 dB, and the notes name the change. Red means the design misses
the requirement. The notes tell you which figure
moved.

Below the ideal ladder is the **Buildable realisation** card. It compares the
ideal part values with the values you can buy or wind. The **Error** column is
the change from the ideal value. The **Built from** column names the part, or
says **calculated**, **manual wound** or **ideal**.

## Capacitors: what the app changes and why

With **Match commercial capacitor values and re-tune the coils** on (the
default), the app tries real parts from your inventory and the built-in
catalogue. The catalogue has 40 RF capacitors from KYOCERA AVX (ATC), Cornell
Dubilier and High Energy. It covers 500 V silver mica up to 15 kV doorknobs.
Every row links its source document.

The app follows these rules:

- It tries values from half to twice the calculated value, nearest first, up
  to eight values at each position.
- The part must be rated for the estimated peak voltage plus the design
  margin. A part with no voltage rating is not offered.
- The type must be suitable for RF. X7R and unknown types are out.
- It ignores parts rated far above the lowest rating that fits. A low-power
  filter should not get a 15 kV doorknob when a 500 V part will do.
- With the optimiser on (the default), each trial re-tunes the hand-wound
  coils and simulates the network again. A resonator coil follows its
  capacitor, so the resonance stays put.
- A set is kept only when the passband stays within 0.5 dB of the ideal, the
  -3 dB edges within 2 %, and the stopband loses no more than 1 dB.
- When several values pass, the nearest value to the calculated one wins.

If no part keeps the response, the position keeps its calculated value. The
Part column says **calculated**, and the ideal and chosen columns show the same
number. The notice gives the reason and, when a library value was near, names
it. This is a library limit, not a design error. It means you need a value that
is not in the library. You can:

- use two capacitors in series or parallel to make the value,
- add the part you plan to use to your inventory, or
- turn the commercial matching off and use the E-series and combination
  options.

The app does not build series or parallel capacitor banks for you while
commercial matching is on. That choice stays with you.

If two parts have the same value and both fit, the lower voltage rating wins.
If the ratings tie, a part you own wins. The drop-down in the Part column lists
every suitable part with that value and a sensible voltage class. Changing the
maker or the package does not change the simulated response.

## Inductors

Inductors are treated as hand-wound unless you stock them. A stocked coil
inside the search window is a candidate. A coil with no match is marked
**manual wound**, and the build list gives you the target value.

A resonator coil in a band-pass or band-stop ladder must match exactly. A
different value would move the resonance, so the app does not offer a near
value.

**Components → Inductor design** works out the winding. Pick a core from your
library, or use the air-core form. Enter the wire diameter. The plan gives the
turns, the actual inductance and its error, wire length, DC resistance and a Q
estimate. A toroid plan uses whole turns. An air-core plan can give a
fractional turn count. The plan warns when the core's AL was
measured far below the design frequency, and when the design is above the
maker's frequency limit. A power
core needs a core-loss check at the design frequency. Do that check before you
run high power.

Practical notes:

- Spread the turns over the whole toroid. A crowded winding adds capacitance
  and lowers the self-resonance.
- Measure each coil before you solder it. Toroid AL tolerance is often 5 % or
  worse.
- Keep the leads short, especially at VHF.
- Above roughly 150 MHz, treat the lumped design as a starting point. Stray
  capacitance and layout matter more than the calculated values.

## Check the design before you solder

**Simulation** plots S21 and S11 for the buildable network. The ideal response
is available as a dashed trace. Wheel zooms, drag pans, and a click places a
marker. The marker row keeps the value at each marker. **Magnitude, dB** and
**Phase, degrees** switch the plot. **Export CSV** saves the visible traces.

**Tolerance envelope** runs 200 Monte Carlo trials over the component
tolerances. It shows the 5 to 95 % envelope, the pass rate and the sensitivity
ranking. If the pass rate is low, the sensitivity table tells you which part to
buy tighter. A 5 % capacitor may be the problem, not the coil.

**Power and voltage stress** takes the forward power, mode, duty cycle and
ambient temperature. It reports peak voltage, current and dissipation per
element. The power view does not know your cores, so the flux column stays
blank. Check core saturation yourself, from the core data, the turns and the
power level.

**Report** builds a Markdown record with the requirement, the ideal and chosen
values, the predicted performance, the tolerance result, the stress estimate,
the measurement and where each kind of number came from. Save it with the
hardware.

## Measure and trim

**NanoVNA** lists the serial ports and names the model from the USB ID. It
supports the NanoVNA-H, H4 and F, and the V2, SAA-2 and LiteVNA. The mock
instrument lets you practise the workflow. Its data is labelled synthetic
everywhere it appears.

Calibrate at the plane where the filter will live. Use open, short, load and
through, then press **Finish**. **Save** and **Recall** store calibration slots
in the instrument. The app reads the instrument's calibration state where the
protocol allows it and says so when it cannot. It never labels data
"calibrated" on its own.

Set the sweep to cover the passband and the stopband. More points give a
smoother trace, but the sweep takes longer. Press **Acquire sweep**. The sweep
shows on screen. Press **Add to project** to keep it, with its calibration
state and note. You can also import a `.s2p`
file with **Import .s2p**.

**Compare and tune** overlays the model and the measurement. The table gives
each metric with the model value, the measured value and the difference.
**Suggest tuning** fits the measured S21 and names the parts that explain the
difference.

Read the residual and the confidence first. A suggestion is a hypothesis.
Change one part, measure again, and keep the result as a revision. The tool
refuses to suggest a change larger than 35 %. A large correction is usually a
calibration plane, connector or lead-length problem, not a part tolerance.

## Use a phone or tablet

The Android app has the same screens. It talks to a NanoVNA through the phone's
USB-OTG port.

1. Use a USB-C OTG adapter and a data cable. Many charge-only cables do not
   work.
2. Plug the VNA into the phone. Android asks which app should open it. Choose
   RF Filter Workbench.
3. Open **NanoVNA** and press **Refresh ports**. The VNA appears in the Port
   list.
4. Press **Connect**. Android asks for USB permission the first time. Allow it.
5. Calibrate and acquire as on a desktop.

A phone may not supply enough current for a long sweep. Use a powered OTG hub if
the VNA disconnects or the app stops during a sweep. The Android emulator cannot
pass a USB device through, so test with a real phone.

The app stores projects in its own folder on the phone. Set a project name and
press **Save project** to keep one. The export buttons write a copy you can move
to a computer.

## Coax stub filters

**Design → Coax stubs** covers HF stub filters from 1 to 30 MHz. Choose
band-pass to pass one band, or band-stop to reject one. Pick the band and the
cable. Every length follows the cable's velocity factor.

For a band-pass, leave **Stubs** on **Auto** to use the K2TR plan for the band.
A manual count puts open quarter-wave stubs at the nearest other HF bands. For
a notch, choose an open (quarter-wave) or shorted (half-wave) stub and one to
four parallel stubs. More stubs deepen the notch.

Press **Design**. The table gives each length in metres and feet and inches,
the electrical length and a build note. The drawing is to scale for the stubs.
The through line and the spacing are illustrative.

An open stub near an odd quarter-wave is marked in red and raises an arcing
warning. Insulate the open end, keep it clear of metal and seal it.

To trim a built filter, acquire or import a sweep, attach it to the project,
select it under **VNA characterisation** and press **Fit stub lengths**. The
table shows the design length, the fitted as-built length and the build error.
Trim by the build error. **Adopt fitted lengths** makes the as-built filter the
new reference. Use it only when that is what you want. A high residual means
the setup explains the difference, not the stubs.

## Save your work

Press **Save project** before you close the app. The app does not save the
project for you. A sweep stays temporary until you press **Add to project**.

The **Projects** page holds your files. Use **New project**, **Open...** and
**Save project**. The file is plain JSON, so you can keep it in version control
or email it. The project holds the requirement, the parts, the measurements and
the revision history.

**Import Touchstone** adds a `.s2p` file. **Attach current measurement** links
the measurement on screen to the project. You can export a measurement as an
`.s2p` file for other tools.

The **Report** page has **Component CSV**, **Save report (Markdown)** and
**Print / Save as PDF**. The CSV is handy for a parts order. The Markdown
record is handy for the build folder.

The **File** menu has **About** and **Exit**. Project save and open live on the
Projects page, not in the File menu.

## When something does not look right

| What you see | What it means | What to do |
|---|---|---|
| **calculated** in the Part column | No library part kept the response, or no part fitted the value and voltage window. | Read the notice. Use the calculated value, add a part, or try a series/parallel pair. |
| **manual wound** | No stocked coil matched the tuned value. | Wind to the target in the build list. The **Design winding** button fills in the value. |
| **Over-specified** warning | The only part that fits is rated far above the stress. | Add a lower-voltage part to the inventory. |
| A red result tag | The design or the parts miss the requirement. | Read the notes. Increase the order, relax the rejection, or improve the parts. |
| **No usable stress bound** | The lossless model cannot bound the voltage, often at a notch. | Check the capacitor voltage and current against your power and tank Q. |
| VNA trace is flat or wrong | Wrong port, bad calibration, or a solder bridge. | Recalibrate at the reference plane. Check the board with an ohmmeter. |
| Response is shifted after assembly | Part tolerance, lead length or a wrong coil. | Compare and tune. Change one part at a time. |
| The design on screen is from older answers | You changed the wizard choices after designing. | Press **Design the filter** again. The banner says so. |

## What to trust

- Element values and the predicted response are computed from the network you
  see. They reproduce.
- The design uses 50 Ω source and load unless you change them.
- The response uses ideal inductors and capacitors. It does not add ESR, coil
  Q, lead inductance or layout loss. The catalogue ESR is recorded with the
  part, but it is not added to the S21 curve. Expect a little more loss in the
  built filter, mostly in the coils.
- The power check uses the same ideal element values. Use the voltage and
  current ratings as a guide and keep a margin.
- The measurement is only as good as the calibration and the fixture.
- Above roughly 150 MHz, the lumped model is a starting point. Measure the
  built filter.
- The serial adapters are tested against recorded protocol data. Check your
  own instrument and firmware before you trust a long measurement run.

## Keyboard and mouse

| Action | Effect |
|---|---|
| Wheel over a chart | Zoom the frequency axis |
| Drag on a chart | Pan |
| Click on a chart | Place a marker |
| Click a schematic component | Show its values and part details |
| Tab | Move between form fields |

## More detail

The reference pages go deeper without repeating this guide:

- [capacitors.md](capacitors.md): the capacitor catalogue and the matching
  rules.
- [cores.md](cores.md): the core catalogue, sources and limits.
- [coax-stub-filters.md](coax-stub-filters.md): stub design, K2TR plans and the
  VNA fit.
- [nanovna.md](nanovna.md): supported instruments, protocols and calibration.
- [rf-model.md](rf-model.md): synthesis and simulation methods, and their
  limits.
- [build.md](build.md): build, test and package the app.
