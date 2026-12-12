//! User inventory and core library types.
//!
//! The engine only defines the data; the application stores it in JSON files
//! under the user's application-data directory. A manufacturer catalogue is
//! bundled separately and is copied in only when the user asks for it. Every
//! entry carries provenance, and entries the user did not verify are marked as
//! such.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::capacitor::{CapTechnology, CapacitorPart};
use crate::inductor::Core;
use crate::network::Provenance;

/// Kind of stock item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InventoryKind {
    Capacitor,
    Inductor,
    Resistor,
    Core,
    Connector,
    Other,
}

impl InventoryKind {
    pub fn label(self) -> &'static str {
        match self {
            InventoryKind::Capacitor => "capacitor",
            InventoryKind::Inductor => "inductor",
            InventoryKind::Resistor => "resistor",
            InventoryKind::Core => "core",
            InventoryKind::Connector => "connector",
            InventoryKind::Other => "other",
        }
    }
}

/// One stock item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InventoryItem {
    pub id: String,
    pub kind: InventoryKind,
    pub label: String,
    /// Value in SI units: farads, henries or ohms.
    pub value: Option<f64>,
    pub quantity: u32,
    pub tolerance_pct: Option<f64>,
    pub voltage_v: Option<f64>,
    pub technology: Option<CapTechnology>,
    pub provenance: Provenance,
    pub source: Option<String>,
    pub notes: Option<String>,
    /// Free-form attributes (package, size, core id, ...).
    pub attributes: BTreeMap<String, String>,
}

impl InventoryItem {
    pub fn new(id: impl Into<String>, kind: InventoryKind, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind,
            label: label.into(),
            value: None,
            quantity: 0,
            tolerance_pct: None,
            voltage_v: None,
            technology: None,
            provenance: Provenance::UserEntered,
            source: None,
            notes: None,
            attributes: BTreeMap::new(),
        }
    }

    pub fn from_capacitor(part: &CapacitorPart, quantity: u32) -> Self {
        Self {
            id: part.id.clone(),
            kind: InventoryKind::Capacitor,
            label: if part.label.is_empty() {
                crate::units::format_si(part.value_f, "F", 3)
            } else {
                part.label.clone()
            },
            value: Some(part.value_f),
            quantity,
            tolerance_pct: Some(part.tolerance_pct),
            voltage_v: part.voltage_v,
            technology: Some(part.technology),
            provenance: part.provenance,
            source: part.source.clone(),
            notes: part.notes.clone(),
            attributes: BTreeMap::new(),
        }
    }
}

/// The whole stock list.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Inventory {
    pub schema_version: u32,
    pub items: Vec<InventoryItem>,
}

impl Inventory {
    pub fn find_variant(&self, value: f64, kind: InventoryKind) -> Option<&InventoryItem> {
        self.items.iter().find(|i| {
            i.kind == kind
                && i.value
                    .map(|v| (v - value).abs() < 1e-6 * value.max(1e-18))
                    .unwrap_or(false)
        })
    }

    pub fn in_stock(&self, value: f64, kind: InventoryKind) -> bool {
        self.find_variant(value, kind)
            .map(|i| i.quantity > 0)
            .unwrap_or(false)
    }
}

/// The user's core library.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CoreLibrary {
    pub schema_version: u32,
    /// Version of the manufacturer catalogue most recently merged in. Zero
    /// means no catalogue has been loaded.
    #[serde(default)]
    pub catalog_version: u32,
    pub cores: Vec<Core>,
}

impl CoreLibrary {
    pub fn find(&self, id: &str) -> Option<&Core> {
        self.cores.iter().find(|c| c.id == id)
    }

    /// Store a core the user saved. The catalogue mark is cleared here, not in
    /// the command, so every save path keeps the rule: a saved row is never
    /// replaced by a later catalogue merge.
    pub fn upsert(&mut self, mut core: Core) {
        core.catalog_version = None;
        match self.cores.iter_mut().find(|c| c.id == core.id) {
            Some(existing) => *existing = core,
            None => self.cores.push(core),
        }
    }

    /// Copy in the bundled catalogue.
    ///
    /// A missing row is added. A present row is replaced only when it is still
    /// an unedited copy of an older catalogue version, so a corrected value
    /// reaches a library loaded before the correction. A row the user saved
    /// has no catalogue mark and is left alone.
    ///
    /// Libraries loaded from version 1 have no row marks. Such a row is
    /// replaced only when it still matches the version 1 row exactly.
    ///
    /// Returns `(added, updated, skipped)`.
    pub fn merge_catalog(&mut self, cores: &[Core]) -> (usize, usize, usize) {
        let version = crate::core_catalog::version();
        let mut added = 0;
        let mut updated = 0;
        let mut skipped = 0;
        for core in cores {
            let mut fresh = core.clone();
            fresh.catalog_version = Some(version);
            match self.cores.iter_mut().find(|c| c.id == core.id) {
                None => {
                    self.cores.push(fresh);
                    added += 1;
                }
                Some(existing) => {
                    let replace = match existing.catalog_version {
                        Some(have) => have < version,
                        // No mark: an exact match with the previous catalogue
                        // row is the only safe sign that it is an unedited
                        // copy, whatever version the library records.
                        None => crate::core_catalog::is_previous_copy(existing),
                    };
                    if replace {
                        *existing = fresh;
                        updated += 1;
                    } else {
                        // Equal to the catalogue, so it is an unedited copy
                        // from a library that had no marks. Mark it now so a
                        // later version can refresh it.
                        if existing.catalog_version.is_none() && *existing == *core {
                            existing.catalog_version = Some(version);
                        }
                        skipped += 1;
                    }
                }
            }
        }
        self.catalog_version = self.catalog_version.max(version);
        (added, updated, skipped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_lookup_works() {
        let mut inv = Inventory::default();
        let mut item = InventoryItem::new("c1", InventoryKind::Capacitor, "100 pF C0G");
        item.value = Some(100e-12);
        item.quantity = 10;
        inv.items.push(item);
        assert!(inv.in_stock(100e-12, InventoryKind::Capacitor));
        assert!(!inv.in_stock(200e-12, InventoryKind::Capacitor));
    }

    #[test]
    fn cores_upsert_by_id() {
        let mut lib = CoreLibrary::default();
        let mut c = Core::template("t37-2");
        c.al_nh_per_turn2 = Some(12.0);
        lib.upsert(c.clone());
        c.al_nh_per_turn2 = Some(13.0);
        lib.upsert(c);
        assert_eq!(lib.cores.len(), 1);
        assert_eq!(lib.find("t37-2").unwrap().al_nh_per_turn2, Some(13.0));
    }

    #[test]
    fn catalog_merge_adds_missing_and_keeps_edits() {
        let mut lib = CoreLibrary::default();
        let mut edited = Core::template("T50-2");
        edited.al_nh_per_turn2 = Some(99.0);
        lib.upsert(edited);
        let catalog = [
            {
                let mut c = Core::template("T50-2");
                c.al_nh_per_turn2 = Some(4.9);
                c
            },
            {
                let mut c = Core::template("T37-2");
                c.al_nh_per_turn2 = Some(4.0);
                c
            },
        ];
        let (added, updated, skipped) = lib.merge_catalog(&catalog);
        assert_eq!((added, updated, skipped), (1, 0, 1));
        assert_eq!(lib.find("T50-2").unwrap().al_nh_per_turn2, Some(99.0));
        assert_eq!(lib.find("T37-2").unwrap().al_nh_per_turn2, Some(4.0));
        assert_eq!(
            lib.find("T37-2").unwrap().catalog_version,
            Some(crate::core_catalog::version())
        );
        assert_eq!(lib.catalog_version, crate::core_catalog::version());
    }

    #[test]
    fn catalog_merge_replaces_an_unedited_version_one_copy() {
        let fresh = crate::core_catalog::cores()
            .iter()
            .find(|c| c.id == "TX36/23/15-3C94")
            .unwrap();
        // The library version does not matter: the exact old row is the sign.
        for stamped in [0, 1, 2, 3] {
            let mut lib = CoreLibrary {
                catalog_version: stamped,
                ..Default::default()
            };
            let old = crate::core_catalog::previous()
                .iter()
                .find(|c| c.id == "TX36/23/15-3C94")
                .expect("version 1 row")
                .clone();
            assert_eq!(old.al_nh_per_turn2, Some(2300.0));
            lib.cores.push(old);
            let (added, updated, skipped) = lib.merge_catalog(std::slice::from_ref(fresh));
            assert_eq!((added, updated, skipped), (0, 1, 0), "stamped {stamped}");
            let row = lib.find("TX36/23/15-3C94").unwrap();
            assert_eq!(row.al_nh_per_turn2, Some(3110.0));
            assert_eq!(row.mu_i, Some(2300.0));
            assert_eq!(row.catalog_version, Some(2));
            assert_eq!(lib.catalog_version, stamped.max(2));
        }
    }

    #[test]
    fn catalog_merge_keeps_a_saved_version_one_row() {
        let mut lib = CoreLibrary {
            catalog_version: 1,
            ..Default::default()
        };
        let mut edited = crate::core_catalog::previous()
            .iter()
            .find(|c| c.id == "TX36/23/15-3C94")
            .unwrap()
            .clone();
        edited.al_nh_per_turn2 = Some(1234.0);
        lib.cores.push(edited);
        let fresh = crate::core_catalog::cores()
            .iter()
            .find(|c| c.id == "TX36/23/15-3C94")
            .unwrap();
        let (added, updated, skipped) = lib.merge_catalog(std::slice::from_ref(fresh));
        assert_eq!((added, updated, skipped), (0, 0, 1));
        assert_eq!(
            lib.find("TX36/23/15-3C94").unwrap().al_nh_per_turn2,
            Some(1234.0)
        );
        assert_eq!(lib.find("TX36/23/15-3C94").unwrap().catalog_version, None);
    }

    #[test]
    fn catalog_merge_does_not_replace_a_current_copy_again() {
        let mut lib = CoreLibrary::default();
        let (added, updated, skipped) = lib.merge_catalog(crate::core_catalog::cores());
        assert_eq!((added, updated, skipped), (434, 0, 0));
        let (added, updated, skipped) = lib.merge_catalog(crate::core_catalog::cores());
        assert_eq!((added, updated, skipped), (0, 0, 434));
        assert_eq!(
            lib.find("TX36/23/15-3C94").unwrap().catalog_version,
            Some(2)
        );
    }

    #[test]
    fn catalog_merge_marks_an_unchanged_unmarked_row() {
        let mut lib = CoreLibrary {
            catalog_version: 1,
            ..Default::default()
        };
        let row = crate::core_catalog::cores()
            .iter()
            .find(|c| c.id == "T50-2")
            .unwrap()
            .clone();
        lib.cores.push(row.clone());
        let (added, updated, skipped) = lib.merge_catalog(std::slice::from_ref(&row));
        assert_eq!((added, updated, skipped), (0, 0, 1));
        assert_eq!(lib.find("T50-2").unwrap().catalog_version, Some(2));
    }

    #[test]
    fn saving_a_core_clears_the_catalogue_mark() {
        let mut lib = CoreLibrary::default();
        let mut row = crate::core_catalog::cores()
            .iter()
            .find(|c| c.id == "TX36/23/15-3C94")
            .unwrap()
            .clone();
        row.catalog_version = Some(2);
        row.al_nh_per_turn2 = Some(3200.0);
        lib.upsert(row);
        let saved = lib.find("TX36/23/15-3C94").unwrap();
        assert_eq!(saved.catalog_version, None);
        assert_eq!(saved.al_nh_per_turn2, Some(3200.0));
    }

    #[test]
    fn every_previous_row_differs_from_the_current_one() {
        for old in crate::core_catalog::previous() {
            let fresh = crate::core_catalog::cores()
                .iter()
                .find(|c| c.id == old.id)
                .unwrap_or_else(|| panic!("{} is not in the current catalogue", old.id));
            assert_ne!(old, fresh, "{} should change in version 2", old.id);
        }
    }
}
