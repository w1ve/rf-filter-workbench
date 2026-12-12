//! Manufacturer core catalogue.
//!
//! The data is a JSON file bundled with the engine. Every row carries the
//! manufacturer, the product family, the datasheet URL and the date the table
//! was collected. Nothing here is interpolated or invented: the values are
//! transcribed from the linked manufacturer document.
//!
//! The catalogue is loaded on request from the Core library; it is not mixed
//! into the user's library until the user asks for it. A later merge refreshes
//! unedited catalogue copies and never overwrites a core the user has saved.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::inductor::Core;

const CATALOG_JSON: &str = include_str!("../data/core_catalog.json");

/// One manufacturer document that the catalogue rows cite.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CatalogSource {
    pub maker: String,
    pub document: String,
    pub url: String,
}

/// The complete bundled catalogue.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CoreCatalog {
    pub version: u32,
    pub retrieved: String,
    pub sources: Vec<CatalogSource>,
    /// Rows from the version before this one that changed. A library row that
    /// still matches one of them is an unedited copy and can be refreshed.
    #[serde(default)]
    pub previous: Vec<Core>,
    pub cores: Vec<Core>,
}

/// Number of catalogue rows for one maker.
#[derive(Clone, Debug, Serialize)]
pub struct MakerCount {
    pub maker: String,
    pub count: usize,
}

/// Summary shown in the UI before the catalogue is loaded.
#[derive(Clone, Debug, Serialize)]
pub struct CatalogInfo {
    pub version: u32,
    pub retrieved: String,
    pub total: usize,
    pub makers: Vec<MakerCount>,
}

static CATALOG: OnceLock<CoreCatalog> = OnceLock::new();

/// The bundled catalogue, parsed once.
pub fn catalog() -> &'static CoreCatalog {
    CATALOG.get_or_init(|| {
        serde_json::from_str(CATALOG_JSON).expect("bundled core catalogue is valid JSON")
    })
}

/// Catalogue rows, in the order stored in the file.
pub fn cores() -> &'static [Core] {
    &catalog().cores
}

/// Catalogue schema version.
pub fn version() -> u32 {
    catalog().version
}

/// Rows from the version before this one that differ from the current rows.
pub fn previous() -> &'static [Core] {
    &catalog().previous
}

/// True when `core` is exactly a row from the previous catalogue version and
/// has not been saved since. Used to refresh a library loaded before rows had
/// their own catalogue mark.
pub fn is_previous_copy(core: &Core) -> bool {
    previous().iter().any(|old| old == core)
}

/// Summary for the UI and the report.
pub fn info() -> CatalogInfo {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for core in cores() {
        *counts.entry(core.maker.as_str()).or_default() += 1;
    }
    CatalogInfo {
        version: catalog().version,
        retrieved: catalog().retrieved.clone(),
        total: cores().len(),
        makers: counts
            .into_iter()
            .map(|(maker, count)| MakerCount {
                maker: maker.to_string(),
                count,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inductor::CoreKind;
    use crate::network::Provenance;

    fn core(id: &str) -> &'static Core {
        cores()
            .iter()
            .find(|core| core.id == id)
            .unwrap_or_else(|| panic!("missing catalogue core {id}"))
    }

    #[test]
    fn catalogue_parses_and_has_the_expected_size() {
        let c = catalog();
        assert_eq!(c.version, 2);
        assert_eq!(c.retrieved, "2026-12-11");
        assert_eq!(cores().len(), 434);
        assert_eq!(c.previous.len(), 44);
        assert!(c.sources.len() >= 4);
    }

    #[test]
    fn catalogue_covers_every_maker_with_exact_counts() {
        let info = info();
        for (maker, expected) in [
            ("Micrometals", 76),
            ("Amidon", 103),
            ("Magnetics", 211),
            ("Ferroxcube", 44),
        ] {
            let n = info
                .makers
                .iter()
                .find(|m| m.maker == maker)
                .map(|m| m.count)
                .unwrap_or(0);
            assert_eq!(n, expected, "{maker} count");
        }
        assert_eq!(
            info.makers.iter().map(|m| m.count).sum::<usize>(),
            info.total
        );
    }

    #[test]
    fn catalogue_pins_representative_values() {
        let t50_2 = core("T50-2");
        assert_eq!(t50_2.al_nh_per_turn2, Some(4.9));
        assert_eq!(t50_2.ae_mm2, Some(11.2));
        assert_eq!(t50_2.al_test_freq_hz, Some(1e6));

        let t50_26 = core("T50-26");
        assert_eq!(t50_26.al_nh_per_turn2, Some(33.0));
        assert_eq!(t50_26.al_test_freq_hz, Some(1e4));
        assert!(
            t50_26.material.starts_with("Power · "),
            "{}",
            t50_26.material
        );

        assert_eq!(core("T106-8").al_nh_per_turn2, Some(45.0));
        assert_eq!(core("0077023A7").al_nh_per_turn2, Some(6.0));
    }

    /// The 2016 TX datasheets print AL on the left and mu_e on the right.
    /// Extraction reading the columns in the other order put AL = mu_e and
    /// mu_e = AL. These pins come from the datasheet table, not from the
    /// bundled file, so a swap fails here.
    #[test]
    fn ferroxcube_2016_rows_hold_the_datasheet_al_and_mu() {
        let rows: [(&str, f64, f64); 38] = [
            ("TX25/15/10-3C94", 2350.0, 2300.0),
            ("TX25/15/10-3E10", 10200.0, 10000.0),
            ("TX25/15/10-3E12", 12300.0, 12000.0),
            ("TX25/15/10-3E27", 5620.0, 5500.0),
            ("TX25/15/10-3E6", 10200.0, 10000.0),
            ("TX25/15/10-3E65", 5310.0, 5200.0),
            ("TX29/19/15-3C94", 2920.0, 2300.0),
            ("TX29/19/15-3E10", 12700.0, 10000.0),
            ("TX29/19/15-3E12", 15200.0, 12000.0),
            ("TX29/19/15-3E26", 8880.0, 7000.0),
            ("TX29/19/15-3E27", 6980.0, 5500.0),
            ("TX29/19/15-3E6", 12700.0, 10000.0),
            ("TX29/19/15-3E65", 6600.0, 5200.0),
            ("TX36/23/15-3C94", 3110.0, 2300.0),
            ("TX36/23/15-3E10", 13500.0, 10000.0),
            ("TX36/23/15-3E12", 16200.0, 12000.0),
            ("TX36/23/15-3E26", 9450.0, 7000.0),
            ("TX36/23/15-3E27", 7430.0, 5500.0),
            ("TX36/23/15-3E6", 13500.0, 10000.0),
            ("TX36/23/15-3E65", 7020.0, 5200.0),
            ("TX42/26/18-3C94", 3900.0, 2300.0),
            ("TX42/26/18-3E10", 17000.0, 10000.0),
            ("TX42/26/18-3E12", 20400.0, 12000.0),
            ("TX42/26/18-3E26", 11900.0, 7000.0),
            ("TX42/26/18-3E27", 9340.0, 5500.0),
            ("TX42/26/18-3E6", 17000.0, 10000.0),
            ("TX42/26/18-3E65", 8830.0, 5200.0),
            ("TX50/30/19-3C94", 4510.0, 2300.0),
            ("TX50/30/19-3E10", 18600.0, 9500.0),
            ("TX50/30/19-3E27", 10800.0, 5500.0),
            ("TX50/30/19-3E6", 18600.0, 9500.0),
            ("TX50/30/19-3E65", 10200.0, 5200.0),
            ("TX63/38/25-3C11", 11000.0, 4300.0),
            ("TX63/38/25-3C94", 5900.0, 2300.0),
            ("TX63/38/25-3E10", 24400.0, 9500.0),
            ("TX63/38/25-3E26", 17900.0, 7000.0),
            ("TX63/38/25-3E27", 14100.0, 5500.0),
            ("TX63/38/25-3E6", 24400.0, 9500.0),
        ];
        let from_2016: Vec<&Core> = cores()
            .iter()
            .filter(|c| {
                c.maker == "Ferroxcube" && c.source.as_deref().unwrap().contains("ferroxcube.com")
            })
            .collect();
        assert_eq!(from_2016.len(), rows.len(), "2016 TX row count");
        for (id, al, mue) in rows {
            let c = core(id);
            assert_eq!(c.al_nh_per_turn2, Some(al), "{id} AL");
            assert_eq!(c.mu_i, Some(mue), "{id} mu_e");
            assert!(
                c.material.ends_with(&format!("effective mu {mue}")),
                "{id} material: {}",
                c.material
            );
            assert_eq!(c.al_test_freq_hz, Some(10e3), "{id} AL test frequency");
        }
    }

    /// The 2004 TX36/23/15 datasheet prints AL before mu_i, so those rows were
    /// already in the right order. Keep them pinned too, so a later bulk fix
    /// does not swap them by mistake.
    #[test]
    fn ferroxcube_2004_rows_keep_their_order() {
        for (id, al, mue) in [
            ("TX36/23/15-3C90", 3090.0, 2300.0),
            ("TX36/23/15-3C81", 3670.0, 2700.0),
            ("TX36/23/15-3C11", 5800.0, 4300.0),
            ("TX36/23/15-3E25", 7390.0, 5500.0),
            ("TX36/23/15-3E5", 11400.0, 8500.0),
            ("TX36/23/15-4C65", 170.0, 125.0),
        ] {
            let c = core(id);
            assert!(
                c.source.as_deref().unwrap().contains("ferrite.de"),
                "{id} source"
            );
            assert_eq!(c.al_nh_per_turn2, Some(al), "{id} AL");
            assert_eq!(c.mu_i, Some(mue), "{id} mu_i");
            // The 2004 column is mu_i, not mu_e.
            assert!(
                c.material.ends_with(&format!("initial mu {mue}")),
                "{id} material: {}",
                c.material
            );
        }
    }

    /// AL = mu0 * mu_e * Ae / Le for the 2016 rows, which publish mu_e. A
    /// swapped pair misses this by a factor of several, so 10 % catches any
    /// swap or transcription slip. The 2004 rows publish mu_i, not mu_e, and
    /// are pinned by name instead.
    #[test]
    fn ferroxcube_2016_al_agrees_with_mu_and_the_effective_parameters() {
        let rows = cores().iter().filter(|c| {
            c.maker == "Ferroxcube"
                && c.source
                    .as_deref()
                    .map(|s| s.contains("ferroxcube.com"))
                    .unwrap_or(false)
        });
        let mut seen = 0;
        for c in rows {
            seen += 1;
            let al = c.al_nh_per_turn2.unwrap();
            let mue = c.mu_i.unwrap();
            let pred = 4.0 * std::f64::consts::PI * 1e-7 * mue * c.ae_mm2.unwrap() * 1e-6
                / (c.le_mm.unwrap() * 1e-3)
                * 1e9;
            let dev = (al / pred - 1.0).abs();
            assert!(dev < 0.10, "{}: AL {al} vs {pred:.0} nH from mu_e", c.id);
        }
        assert_eq!(seen, 38, "2016 rows checked");
    }

    #[test]
    fn catalogue_ids_are_unique() {
        let mut ids = std::collections::HashSet::new();
        for core in cores() {
            assert!(ids.insert(core.id.as_str()), "duplicate id {}", core.id);
        }
    }

    #[test]
    fn catalogue_rows_are_sane() {
        for core in cores() {
            assert!(!core.id.is_empty(), "empty id");
            assert!(!core.maker.is_empty(), "{} has no maker", core.id);
            assert!(!core.series.is_empty(), "{} has no series", core.id);
            assert!(
                core.al_nh_per_turn2.map(|al| al > 0.0).unwrap_or(false),
                "{} has no AL",
                core.id
            );
            assert!(
                core.od_mm.map(|v| v > 0.0).unwrap_or(false)
                    && core.id_mm.map(|v| v > 0.0).unwrap_or(false)
                    && core.height_mm.map(|v| v > 0.0).unwrap_or(false),
                "{} has incomplete dimensions",
                core.id
            );
            assert!(core.od_mm.unwrap() > core.id_mm.unwrap(), "{}", core.id);
            assert!(core.ae_mm2.map(|v| v > 0.0).unwrap_or(true), "{}", core.id);
            assert!(core.le_mm.map(|v| v > 0.0).unwrap_or(true), "{}", core.id);
            assert!(
                core.b_sat_mt.map(|v| v > 0.0).unwrap_or(true),
                "{}",
                core.id
            );
            assert!(
                core.al_test_freq_hz.map(|v| v > 0.0).unwrap_or(true),
                "{}",
                core.id
            );
            if let (Some(min), Some(max)) = (core.min_freq_hz, core.max_freq_hz) {
                assert!(max >= min, "{} has an inverted frequency range", core.id);
            }
            assert!(
                core.source
                    .as_deref()
                    .map(|s| s.starts_with("https://"))
                    .unwrap_or(false),
                "{} has no https source",
                core.id
            );
            assert_eq!(
                core.provenance,
                Provenance::ManufacturerDatasheet,
                "{}",
                core.id
            );
            assert!(matches!(
                core.kind,
                CoreKind::PowderedIronToroid | CoreKind::FerriteToroid
            ));
        }
    }

    #[test]
    fn catalogue_includes_marked_power_cores_and_ferrites() {
        assert!(cores().iter().any(|c| c.maker == "Micrometals"
            && c.material.starts_with("Power · ")
            && c.material.contains("Mix -26")));
        assert!(cores().iter().any(|c| c.maker == "Magnetics"
            && c.series == "Kool Mu"
            && c.material.starts_with("Power · ")));
        assert!(cores().iter().any(|c| c.maker == "Ferroxcube"
            && c.kind == CoreKind::FerriteToroid
            && c.material.starts_with("Power · ")
            && c.material.contains("3C94")));
        assert!(!core("TX36/23/15-4C65").material.starts_with("Power · "));
        assert!(!core("T50-2").material.starts_with("Power · "));
    }

    #[test]
    fn catalogue_sources_are_cited() {
        for source in &catalog().sources {
            assert!(!source.maker.is_empty());
            assert!(!source.document.is_empty());
            assert!(source.url.starts_with("https://"));
        }
    }
}
