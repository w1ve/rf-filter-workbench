//! User inventory and core library types.
//!
//! The engine only defines the data; the application stores it in JSON files
//! under the user's application-data directory. No catalogue data is bundled:
//! every entry carries provenance, and entries the user did not verify are
//! marked as such.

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
    pub cores: Vec<Core>,
}

impl CoreLibrary {
    pub fn find(&self, id: &str) -> Option<&Core> {
        self.cores.iter().find(|c| c.id == id)
    }

    pub fn upsert(&mut self, core: Core) {
        match self.cores.iter_mut().find(|c| c.id == core.id) {
            Some(existing) => *existing = core,
            None => self.cores.push(core),
        }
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
}
