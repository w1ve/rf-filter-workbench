//! Manufacturer capacitor catalogue.
//!
//! The data is a JSON file bundled with the engine. Every row carries the
//! maker, the family, the working voltage and the URL of the manufacturer
//! document it was copied from. Retail links (for example RF Parts for High
//! Energy doorknobs) are kept beside the maker link so the builder can buy the
//! part.
//!
//! Nothing here is interpolated or invented: the value, tolerance, voltage,
//! package and typical ESR are transcribed from the linked document. A blank
//! field means the document does not publish that figure. The catalogue is not
//! copied into the inventory until the user adds a part.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::capacitor::{CapTechnology, CapacitorPart};
use crate::inventory::{Inventory, InventoryItem, InventoryKind};
use crate::network::Provenance;

const CAPACITOR_JSON: &str = include_str!("../data/capacitor_catalog.json");

/// One manufacturer or retail document that the rows cite.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CatalogSource {
    pub maker: String,
    pub document: String,
    pub url: String,
}

/// One real capacitor.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct CatalogCapacitor {
    /// Manufacturer order code, e.g. `100B101JT500XT`.
    pub id: String,
    pub maker: String,
    pub series: String,
    pub value_pf: f64,
    pub tolerance_pct: f64,
    pub voltage_v: f64,
    pub technology: CapTechnology,
    pub package: String,
    /// Typical equivalent series resistance, when the document publishes it.
    #[serde(default)]
    pub esr_ohm: Option<f64>,
    /// Frequency at which `esr_ohm` was measured.
    #[serde(default)]
    pub esr_ref_hz: Option<f64>,
    /// Maximum RMS current, when the document publishes it.
    #[serde(default)]
    pub irms_a: Option<f64>,
    /// Frequency at which `irms_a` applies.
    #[serde(default)]
    pub irms_ref_hz: Option<f64>,
    /// Retail seller, when a product page is known.
    #[serde(default)]
    pub vendor: Option<String>,
    #[serde(default)]
    pub vendor_url: Option<String>,
    /// Manufacturer datasheet that holds the values.
    pub source: String,
    pub notes: String,
}

/// The complete bundled catalogue.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CapCatalog {
    pub version: u32,
    pub retrieved: String,
    pub sources: Vec<CatalogSource>,
    pub parts: Vec<CatalogCapacitor>,
}

/// Number of catalogue rows for one maker.
#[derive(Clone, Debug, Serialize)]
pub struct MakerCount {
    pub maker: String,
    pub count: usize,
}

/// Summary for the UI before a part is added.
#[derive(Clone, Debug, Serialize)]
pub struct CatalogInfo {
    pub version: u32,
    pub retrieved: String,
    pub total: usize,
    pub makers: Vec<MakerCount>,
    pub min_voltage_v: f64,
    pub max_voltage_v: f64,
}

static CATALOG: OnceLock<CapCatalog> = OnceLock::new();

/// The bundled catalogue, parsed once.
pub fn catalog() -> &'static CapCatalog {
    CATALOG.get_or_init(|| {
        serde_json::from_str(CAPACITOR_JSON).expect("bundled capacitor catalogue is valid JSON")
    })
}

/// Catalogue rows, in the order stored in the file.
pub fn parts() -> &'static [CatalogCapacitor] {
    &catalog().parts
}

/// Look one part up by its manufacturer order code.
pub fn find(id: &str) -> Option<&'static CatalogCapacitor> {
    parts().iter().find(|part| part.id == id)
}

/// Catalogue schema version.
pub fn version() -> u32 {
    catalog().version
}

/// Summary for the UI.
pub fn info() -> CatalogInfo {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut min_v = f64::INFINITY;
    let mut max_v = 0.0_f64;
    for part in parts() {
        *counts.entry(part.maker.as_str()).or_default() += 1;
        min_v = min_v.min(part.voltage_v);
        max_v = max_v.max(part.voltage_v);
    }
    CatalogInfo {
        version: catalog().version,
        retrieved: catalog().retrieved.clone(),
        total: parts().len(),
        makers: counts
            .into_iter()
            .map(|(maker, count)| MakerCount {
                maker: maker.to_string(),
                count,
            })
            .collect(),
        min_voltage_v: if min_v.is_finite() { min_v } else { 0.0 },
        max_voltage_v: max_v,
    }
}

/// Convert a catalogue row into an inventory item.
///
/// The catalogue part is marked as manufacturer data, keeps the datasheet URL
/// and stores the figures that the inventory form does not show (ESR, current,
/// package, retail link) as attributes. `list_capacitors` reads them back.
pub fn inventory_item(part: &CatalogCapacitor, quantity: u32) -> InventoryItem {
    let mut item = InventoryItem::new(
        part.id.clone(),
        InventoryKind::Capacitor,
        format!(
            "{} {} {:.0} pF {:.0} V {}",
            part.maker,
            part.series,
            part.value_pf,
            part.voltage_v,
            part.technology.label()
        ),
    );
    item.value = Some(part.value_pf * 1e-12);
    item.quantity = quantity;
    item.tolerance_pct = Some(part.tolerance_pct);
    item.voltage_v = Some(part.voltage_v);
    item.technology = Some(part.technology);
    item.provenance = Provenance::ManufacturerDatasheet;
    item.source = Some(part.source.clone());
    item.notes = Some(part.notes.clone());

    let mut a = BTreeMap::new();
    a.insert("series".into(), part.series.clone());
    a.insert("package".into(), part.package.clone());
    a.insert("technology".into(), part.technology.label().into());
    if let Some(esr) = part.esr_ohm {
        a.insert("esr_ohm".into(), format!("{esr}"));
    }
    if let Some(f) = part.esr_ref_hz {
        a.insert("esr_ref_hz".into(), format!("{f}"));
    }
    if let Some(i) = part.irms_a {
        a.insert("irms_a".into(), format!("{i}"));
    }
    if let Some(f) = part.irms_ref_hz {
        a.insert("irms_ref_hz".into(), format!("{f}"));
    }
    if let Some(vendor) = &part.vendor {
        a.insert("vendor".into(), vendor.clone());
    }
    if let Some(url) = &part.vendor_url {
        a.insert("vendor_url".into(), url.clone());
    }
    item.attributes = a;
    item
}

/// Add a catalogue part to the inventory.
///
/// An item with the same id is kept, and only its quantity grows, so values the
/// user edited are not overwritten. Returns the stored item.
pub fn add_to_inventory(inv: &mut Inventory, id: &str, quantity: u32) -> Option<InventoryItem> {
    let part = find(id)?;
    let qty = quantity.max(1);
    if let Some(existing) = inv.items.iter_mut().find(|i| i.id == id) {
        existing.quantity = existing.quantity.saturating_add(qty);
        return Some(existing.clone());
    }
    let item = inventory_item(part, qty);
    inv.items.push(item.clone());
    Some(item)
}

/// The engine's view of a catalogue part. Used when the design step offers
/// real parts that the user has not put in the inventory yet.
pub fn capacitor_part(part: &CatalogCapacitor) -> CapacitorPart {
    let mut c = CapacitorPart::new(part.id.clone(), part.value_pf * 1e-12, part.technology);
    c.label = format!(
        "{} {} {:.0} pF {:.0} V",
        part.maker, part.series, part.value_pf, part.voltage_v
    );
    c.tolerance_pct = part.tolerance_pct;
    c.voltage_v = Some(part.voltage_v);
    c.esr_ohm = part.esr_ohm;
    c.esr_ref_hz = part.esr_ref_hz;
    c.irms_a = part.irms_a;
    c.package = Some(part.package.clone());
    c.source = Some(part.source.clone());
    c.notes = Some(part.notes.clone());
    c.provenance = Provenance::ManufacturerDatasheet;
    c
}

/// Capacitor parts from an inventory, with the catalogue figures restored.
pub fn parts_from_inventory(inv: &Inventory) -> Vec<CapacitorPart> {
    inv.items
        .iter()
        .filter(|i| i.kind == InventoryKind::Capacitor)
        .filter_map(|i| {
            let value = i.value?;
            let mut c = CapacitorPart::new(
                i.id.clone(),
                value,
                i.technology.unwrap_or(CapTechnology::Unknown),
            );
            c.label = i.label.clone();
            c.tolerance_pct = i.tolerance_pct.unwrap_or(5.0);
            c.voltage_v = i.voltage_v;
            c.provenance = i.provenance;
            c.source = i.source.clone();
            c.notes = i.notes.clone();
            let attr = |key: &str| i.attributes.get(key).and_then(|v| v.parse::<f64>().ok());
            c.esr_ohm = attr("esr_ohm");
            c.esr_ref_hz = attr("esr_ref_hz");
            c.esl_h = attr("esl_h");
            c.irms_a = attr("irms_a");
            c.package = i.attributes.get("package").cloned();
            Some(c)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: &str) -> &'static CatalogCapacitor {
        find(id).unwrap_or_else(|| panic!("missing catalogue part {id}"))
    }

    #[test]
    fn catalogue_parses_and_has_the_expected_size() {
        let c = catalog();
        assert_eq!(c.version, 1);
        assert_eq!(c.retrieved, "2026-12-11");
        assert_eq!(c.parts.len(), 40);
        assert!(c.sources.len() >= 4);
    }

    #[test]
    fn catalogue_covers_every_maker_with_exact_counts() {
        let info = info();
        for (maker, expected) in [
            ("KYOCERA AVX (ATC)", 5),
            ("Cornell Dubilier", 23),
            ("High Energy Corp.", 12),
        ] {
            let n = info
                .makers
                .iter()
                .find(|m| m.maker == maker)
                .map(|m| m.count)
                .unwrap_or(0);
            assert_eq!(n, expected, "{maker} count");
        }
        assert_eq!(info.total, 40);
        assert_eq!(info.min_voltage_v, 500.0);
        assert_eq!(info.max_voltage_v, 15_000.0);
    }

    #[test]
    fn catalogue_pins_representative_values() {
        let atc = part("100B101JT500XT");
        assert_eq!(atc.value_pf, 100.0);
        assert_eq!(atc.voltage_v, 500.0);
        assert_eq!(atc.tolerance_pct, 5.0);
        assert_eq!(atc.esr_ohm, Some(0.033));
        assert_eq!(atc.esr_ref_hz, Some(30e6));

        let mica = part("CD15FD101JO3F");
        assert_eq!(mica.value_pf, 100.0);
        assert_eq!(mica.voltage_v, 500.0);
        assert_eq!(mica.technology, CapTechnology::SilverMica);
        assert!(mica.esr_ohm.is_none(), "the mica datasheet has no ESR");

        let knob = part("HT57Y501KA");
        assert_eq!(knob.value_pf, 500.0);
        assert_eq!(knob.voltage_v, 15_000.0);
        assert_eq!(knob.irms_a, Some(6.9));
        assert_eq!(knob.vendor.as_deref(), Some("RF Parts"));

        let speaker = part("CD15FD151JO3F");
        assert_eq!(speaker.value_pf, 150.0);
        assert_eq!(speaker.voltage_v, 500.0);
        assert_eq!(speaker.technology, CapTechnology::SilverMica);
    }

    #[test]
    fn catalogue_has_a_part_for_a_1500_w_transmitter() {
        // 1500 W into 50 ohm is 775 V peak. With the default 50 % design
        // margin a part must be rated above about 1.16 kV, and the current
        // must cover several amperes.
        assert!(parts()
            .iter()
            .any(|p| p.voltage_v >= 2000.0 && p.value_pf <= 1000.0));
        assert!(parts()
            .iter()
            .any(|p| p.voltage_v >= 10_000.0 && p.irms_a.unwrap_or(0.0) >= 10.0));
    }

    #[test]
    fn atc_esr_falls_as_capacitance_rises() {
        assert!(part("100B100JT500XT").esr_ohm.unwrap() > part("100B101JT500XT").esr_ohm.unwrap());
        assert!(
            part("100C100GW2500XC").esr_ohm.unwrap() > part("100C101JCA2500XC").esr_ohm.unwrap()
        );
    }

    #[test]
    fn catalogue_ids_are_unique() {
        let mut ids = std::collections::HashSet::new();
        for p in parts() {
            assert!(ids.insert(p.id.as_str()), "duplicate id {}", p.id);
        }
    }

    #[test]
    fn catalogue_rows_are_sane() {
        for p in parts() {
            assert!(!p.id.is_empty(), "empty id");
            assert!(!p.maker.is_empty(), "{} has no maker", p.id);
            assert!(!p.series.is_empty(), "{} has no series", p.id);
            assert!(p.value_pf > 0.0, "{} has no value", p.id);
            assert!(p.voltage_v > 0.0, "{} has no voltage", p.id);
            assert!(
                (0.1..=25.0).contains(&p.tolerance_pct),
                "{} tolerance {}",
                p.id,
                p.tolerance_pct
            );
            assert!(!p.package.is_empty(), "{} has no package", p.id);
            assert!(!p.notes.is_empty(), "{} has no notes", p.id);
            assert!(
                p.source.starts_with("https://"),
                "{} has no https source",
                p.id
            );
            if let Some(url) = &p.vendor_url {
                assert!(url.starts_with("https://"), "{} vendor url", p.id);
            }
            if let Some(esr) = p.esr_ohm {
                assert!(esr > 0.0, "{} ESR", p.id);
                assert!(p.esr_ref_hz.unwrap_or(0.0) > 0.0, "{} ESR frequency", p.id);
            }
            if let Some(i) = p.irms_a {
                assert!(i > 0.0, "{} current", p.id);
                assert!(
                    p.irms_ref_hz.unwrap_or(0.0) > 0.0,
                    "{} current frequency",
                    p.id
                );
            }
            let technology_ok = match p.maker.as_str() {
                "KYOCERA AVX (ATC)" => p.technology == CapTechnology::Porcelain,
                "Cornell Dubilier" => p.technology == CapTechnology::SilverMica,
                _ => matches!(p.technology, CapTechnology::C0g | CapTechnology::RfCeramic),
            };
            assert!(technology_ok, "{} technology", p.id);
        }
    }

    #[test]
    fn catalogue_sources_are_cited() {
        for source in &catalog().sources {
            assert!(!source.maker.is_empty());
            assert!(!source.document.is_empty());
            assert!(source.url.starts_with("https://"));
        }
    }

    #[test]
    fn inventory_item_keeps_the_source_and_the_figures() {
        let item = inventory_item(part("100B101JT500XT"), 2);
        assert_eq!(item.kind, InventoryKind::Capacitor);
        assert_eq!(item.quantity, 2);
        assert_eq!(item.value, Some(100e-12));
        assert_eq!(item.voltage_v, Some(500.0));
        assert_eq!(item.provenance, Provenance::ManufacturerDatasheet);
        assert!(item.source.as_deref().unwrap().starts_with("https://"));
        assert_eq!(
            item.attributes.get("esr_ohm").map(String::as_str),
            Some("0.033")
        );
        assert_eq!(
            item.attributes.get("series").map(String::as_str),
            Some("ATC 100B")
        );
    }

    #[test]
    fn adding_a_catalogue_part_merges_the_quantity() {
        let mut inv = Inventory::default();
        add_to_inventory(&mut inv, "CD15FD101JO3F", 3).unwrap();
        add_to_inventory(&mut inv, "CD15FD101JO3F", 2).unwrap();
        assert_eq!(inv.items.len(), 1);
        assert_eq!(inv.items[0].quantity, 5);
        assert!(add_to_inventory(&mut inv, "NOT-A-PART", 1).is_none());
        let parts = parts_from_inventory(&inv);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].value_f, 100e-12);
        assert_eq!(parts[0].voltage_v, Some(500.0));
    }

    #[test]
    fn every_catalogue_row_becomes_a_usable_part() {
        for row in parts() {
            let p = capacitor_part(row);
            assert_eq!(p.id, row.id);
            assert!((p.value_f - row.value_pf * 1e-12).abs() < 1e-18);
            assert_eq!(p.voltage_v, Some(row.voltage_v));
            assert!(p.source.as_deref().unwrap().starts_with("https://"));
            assert_eq!(p.provenance, Provenance::ManufacturerDatasheet);
        }
    }

    #[test]
    fn parts_from_inventory_reads_esr_and_current() {
        let mut inv = Inventory::default();
        add_to_inventory(&mut inv, "HT57Y501KA", 1).unwrap();
        let parts = parts_from_inventory(&inv);
        assert_eq!(parts[0].irms_a, Some(6.9));
        assert_eq!(
            parts[0].package.as_deref(),
            Some("Doorknob, 30.1 mm diameter x 48 mm")
        );
    }
}
