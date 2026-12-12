# Core catalogue

RF Filter Workbench bundles 434 toroidal cores from four manufacturers. The catalogue
is a table of published facts, not a copy of the datasheets. Every row names its
maker and links the document the values came from.

The catalogue is separate from your core library. It is copied in only when you
press the catalogue button in **Components → Core library** (**Add**, **Refresh**
or **Merge**). A core you saved
is not overwritten, so your edits are safe. When a newer catalogue is loaded,
unedited catalogue copies are refreshed in place.

## What is in it

| Maker | Rows | Families | Main source |
|---|---:|---|---|
| Micrometals | 76 | T-series: RF mixes -2, -6, -7, -10, -17; power mixes -18, -26, -40, -52 | Per-part datasheets and the 2022 Iron Powder Products Catalog |
| Amidon | 103 | T-series sizes not already covered by the Micrometals rows | Amidon iron-powder toroid tables |
| Magnetics | 211 | Kool Mu, MPP, High Flux and XFlux toroids, 6–40 mm outside diameter | Powder Core Catalog (2025) and the linked toroid datasheets |
| Ferroxcube | 44 | TX power and wideband ferrite toroids, including 3C94, 3E series, 3C90 and 4C65 | TX toroid datasheets (2016) and the TX36/23/15 3C90/4C65 datasheet (2004) |

The rows are limited to toroids that the winding form can model. Rods, E-cores,
pot cores and other shapes are not included. Micrometals sells Mix -8 under
`/90` part numbers such as `T50-8/90`; those rows are not in this set, but the
Amidon Mix -8 rows cover the same mix.

## Fields

* **AL** in nH per turn squared. A first turn count is `N = sqrt(L / AL)`.
* **Ae** and **Le** if the maker publishes them.
* **OD, ID, height** for the wire-length and fit estimate.
* **Bsat** for saturation estimates and the power model.
* **Frequency limits** where the maker states them.
* **AL test frequency** where the maker states it.
* **AL tolerance** for the Ferroxcube 2016 rows, in the note of each row.
* **Permeability** as published. For the Ferroxcube 2016 rows this is the
  effective permeability (µe), not the material's initial permeability. The
  2016 datasheets print AL and µe in two separate columns; the catalogue keeps
  both values and the tests pin every pair to the datasheet. The six older
  TX36/23/15 rows (3C11, 3C81, 3C90, 3E5, 3E25 and 4C65) come from the 2004
  datasheet, whose column is the initial permeability (µi); their material
  name says so.
* **Source** as a full URL to the datasheet or table.

## Using it

1. Open **Parts → Core library**.
2. Press **Add catalogue cores**. The table fills with the catalogue. After the
   first load the button reads **Merge**, or **Refresh** when a newer catalogue
   is bundled.
3. Type a part, maker or material in **Filter**, or choose a **Maker**.
4. Click a row to load it into the form. The form shows the fields it can edit;
   Le, OD, ID, height, mu and notes stay with the row.
5. Change what you need and press **Save core**. The saved core keeps its source
   and provenance.
6. Open **Inductor design**, filter the core list, choose the core and design the
   winding.

The catalogue is stored with your library in `cores.json` in the application
data directory. The bundled file is `crates/rf-core/data/core_catalog.json`;
the engine embeds it at build time.

## Limits you must know

* **AL is a low-signal value.** It is measured at 1 MHz for the Micrometals RF
  mixes, at 10 kHz for the Micrometals power mixes and the Ferroxcube rows, and
  the Amidon and Magnetics tables do not state a test frequency. Ferrite
  permeability falls with frequency. The winding plan warns when a ferrite
  design is more than 100 times above the stated AL test frequency. Use the turn
  count as a starting point, then measure the inductance.
* **AL tolerance is not applied.** The datasheet tolerance is often ±5 % to
  ±30 %. The turn count does not include it. Check the maker's tolerance and
  measure the built coil. The Ferroxcube 2016 rows give the tolerance in the
  row note.
* **Core loss is not modelled.** The Q in the winding plan is a copper-loss
  estimate. A power core at 14 MHz can have much more loss than the copper
  estimate; use the maker's loss curve.
* **Power cores are included, not endorsed for every HF use.** Mixes -8, -18,
  -26, -40 and -52 and the Magnetics alloy cores are useful in RF chokes and
  filters, but the loss rises with frequency. The catalogue marks power
  materials in the material name. Check the loss at your design frequency.
* **Amidon rows have no Ae or Le.** Amidon does not publish them in the table
  used here, so the flux estimate is unavailable. The winding fit check uses the
  outside diameter, inside diameter and height, which are present. Bsat is the
  Micrometals material figure for the same mix.
* **Ferroxcube dimensions are nominal.** They come from the type number, for
  example TX36/23/15 is 36 mm outside diameter, 23 mm inside diameter and
  15 mm high. The coated core is a little larger.
* **No DC bias, temperature, gap or winding capacitance model** is applied to
  the core data. The winding plan states its assumptions.

## Provenance and licence

The catalogue contains part numbers, dimensions and material constants. These
are facts. No datasheet text, image or table layout is copied. The names
Micrometals, Amidon, Magnetics, Ferroxcube and their product names are
trademarks of their owners. A catalogue entry is not an endorsement or a
guarantee from the maker.

Each row copied from the catalogue records the catalogue version it came from.
Saving a core clears that mark, so the next catalogue load leaves it alone and
never overwrites a value you set. A row that is still an unedited copy of an
older version is replaced when the bundled version is newer. This includes a row
loaded from version 1, which has no per-row mark: it is replaced only when it
still matches the version 1 row exactly. To keep an old value, load the row and
press **Save core** before you load the new catalogue.

If you refresh the catalogue, open each row's **Source** URL, compare the value,
update `crates/rf-core/data/core_catalog.json`, and run:

```bash
cargo test -p rf-core core_catalog
```

When you change a row, raise `version` and copy the old row into the top-level
`previous` list of the file. The merge uses that list to refresh a library that
was loaded before rows had their own version mark.

The tests check that the file parses, that ids are unique, that dimensions and
AL are positive, that every source is an HTTPS URL, and that all four makers
are present. They also pin the AL and permeability of every Ferroxcube row to
the datasheet table and check that each 2016 AL value agrees with
`AL = µ0 · µe · Ae / Le` within 10 %.
