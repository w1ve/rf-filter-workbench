# Capacitor catalogue

**Components → Capacitor library** lists 40 real RF capacitors. Every row
carries the maker, the family, the value, the tolerance, the working voltage,
the package and a link to the manufacturer document it came from. Where a
seller page is known, the row also links the seller.

The file is `crates/rf-core/data/capacitor_catalog.json`; the engine embeds it
at build time. It is data only: no datasheet text or image is copied.

## What is in it

| Maker | Family | Values in the catalogue | Voltage | Type |
|---|---|---|---|---|
| KYOCERA AVX (ATC) | 100B | 10, 100 pF | 500 V | porcelain multilayer |
| KYOCERA AVX (ATC) | 100C | 10, 100 pF | 2500 V | porcelain multilayer |
| KYOCERA AVX (ATC) | 100E | 10 pF | 3600 V | porcelain multilayer |
| Cornell Dubilier | CD15, CD19, CD30 | 10 pF to 10 nF | 500 V | silver mica |
| Cornell Dubilier | CDV19 | 47 pF to 2.2 nF | 1000 V | silver mica |
| Cornell Dubilier | CDV30 | 680 pF to 4.7 nF | 1500 to 2500 V | silver mica |
| High Energy Corp. | HT57 | 10 to 500 pF | 15 kV | ceramic doorknob |

The HT57 rows link the RF Parts product table, because RF Parts sells those
doorknobs. Digi-Key is linked for the ATC 100 pF 500 V part.

The values are facts copied from these documents:

* [KYOCERA AVX 100 Series selection table](https://rfs.kyocera-avx.com/multilayer-capacitors)
  and the 100B, 100C and 100E datasheets it links.
* [Cornell Dubilier, Mica Capacitors, Standard Dipped](https://www.cde.com/resources/catalogs/STD-DIPPED.pdf).
* [High Energy Corp. ceramic capacitor catalogue](https://www.highenergycorp.com/High%20Energy%20Corp.%20Ceramic%20Capacitors.pdf).
* [RF Parts HT57 table](https://www.rfparts.com/capacitors/capacitors-cerdoorknob/capacitors-ht57.html).

## How the design step picks a part

The Designer and the wizard use the same rule when **Match commercial
capacitor values and re-tune the coils** is on (the default):

1. **Value.** The app tries library values from half to twice the calculated
   value, nearest first. It tries up to eight values at each position.
2. **Voltage.** The part must be rated for the estimated peak voltage plus the
   design margin. The estimate uses the power and mode in the project; the
   default is 100 W SSB with a 50 % margin. A part with no voltage rating is
   not offered, because it cannot be shown to work.
3. **Type.** C0G, silver mica, porcelain, RF ceramic and film pass. X7R and
   unknown parts do not. A film part is only sensible when the maker rates it
   for RF.
4. **Voltage class.** Parts rated above four times the lowest rating that fits
   the value and the stress are not offered. This stops a 15 kV doorknob from
   being chosen for a low-power filter when a 500 V part can do the job.
5. **Compensation.** For each trial set, the hand-wound coils are re-tuned and
   the network is simulated again. A resonator coil follows its capacitor, so
   the resonance stays put. With the optimiser off, the coils stay at their
   calculated values. The set is kept only when the passband stays within
   0.5 dB of the ideal, the -3 dB edges stay within 2 %, and the stopband loses
   no more than 1 dB. The comparison is with the ideal design, so a design that
   was already short of its request can still use real parts.
6. **Choice.** For each position, the nearest value that keeps the response
   wins. If the optimiser first picks a farther value, a clean-up pass moves it
   back to the nearest value that still passes. Among parts with the same
   value, the lower voltage rating wins.
7. **Fallback.** If no value can be used, or no value keeps the response, that
   position keeps its calculated value. Every offered library value (up to
   eight) is tried at that position against the accepted set before the app
   gives up. The build list marks it **calculated**, and the notices give the
   reason. When a library value was near, the notice names it. The original
   number is shown in both the Ideal and Chosen columns.

When the lowest-rated part that fits is still more than 20 times the stress,
the build list warns that the chosen part is over-specified. It names the
rating and the stress figure, so you can add a smaller part to the inventory.

Parts in your inventory and the catalogue are treated alike for the value.
Among parts that fit, the lowest voltage rating wins, so a low-power filter
does not get a doorknob when a 500 V part will do. When the ratings tie, a part
you own is chosen first. The build list marks each chosen part **in stock** or
**catalogue**, links its datasheet, and marks a position with no part
**calculated**.

## Keep the same response

Changing a capacitor value changes the filter. The app compensates by changing
the coils, which are wound in the workshop anyway. It reports the result, it
does not hide it:

* **Worst passband error.** The largest difference between the buildable and
  ideal S21 in the passband, in dB. It must be 0.5 dB or less for the set to be
  kept.
* **-3 dB edge shift.** The largest move of the passband edge, as a percentage.
  It must be 2 % or less.
* **Stopband loss.** How much rejection the parts cost, in dB. It must be
  1 dB or less.

The result table shows the calculated value, the chosen value, the error and
the build. The notices list each substitution and each coil adjustment, for
example `L2: adjusted from 574.6 nH to 536.1 nH (-6.7 %)`. If no library set
passes these checks, the app keeps the calculated values and says why. A
custom capacitor or a series/parallel combination is then the build path.

## Choose another part

When two or more parts fit a capacitor position, the Part cell in the build
list becomes a drop-down. Every entry has the same value, an adequate voltage
rating and a sensible voltage class, so the choice changes the maker, the
package and the datasheet, not the simulated response. Pick the part you will
buy or the one you own. The Designer result table and the schematic Component
card show the same list.

Inductors come from your inventory. A stocked coil inside the search window is
a candidate; the optimiser picks the one that keeps the response closest. A
drop-down appears when more than one stocked coil has the chosen value. A
resonator (`L1+C1`) has a coil choice beside its capacitor choice; only an
exact value match is offered, because a different coil would move the
resonance. If no stocked coil matches, the position is **manual wound**: wind
it to the tuned value. The **Design winding** button opens Components →
Inductor design with the target inductance and frequency filled in. The
winding plan shows the turns for the core you choose.

## Put parts in the inventory

Press **Add** on a row. The part goes into the inventory with its value,
tolerance, voltage, technology, datasheet URL and the figures the inventory
form does not show (ESR, current, package, seller link). Adding the same part
again only raises the quantity. The inventory shows a **Part page** link for
every item whose source is a URL.

## Limits

* **No ESL.** The documents do not publish it, so the engine does not use it.
* **Mica ESR is blank.** The CDE datasheet publishes no ESR or RF current, so
  the power check sees only the ideal capacitance for those parts.
* **Doorknob temperature coefficient.** HT57 parts above 60 pF are N750, N3300
  or N5250, not NP0. Their capacitance moves with temperature. The row notes
  say so, the build list warns when one is chosen, and the part details repeat
  the note. Check the drift before you use one in a narrow filter.
* **HT57 current rating.** The catalogue current is the maximum RMS value at
  30 MHz. It is not a DC rating.
* **No price or stock.** A seller link is not a stock check. Confirm the part
  is available before you order.
* **The catalogue is a snapshot.** It was collected on 2026-12-11. Open the
  linked document before you buy or build.

## Update the data

Edit `crates/rf-core/data/capacitor_catalog.json`, then run:

```bash
cargo test -p rf-core capacitor_catalog
```

The tests pin the row count, the maker counts, representative values and the
rule that every row has an https source and a note. Raise `version` and put the
retrieval date in `retrieved` when you change rows.
