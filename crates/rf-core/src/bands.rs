//! Amateur-band presets.
//!
//! These are **starting points**, not regulatory limits. Band edges differ
//! between IARU regions and national licences, and a filter's passband is a
//! design decision, not a legal one. The user must be able to edit every entry;
//! the application stores the edited list in its settings file.

use serde::{Deserialize, Serialize};

/// A named frequency range.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BandPreset {
    pub id: String,
    pub name: String,
    pub low_hz: f64,
    pub high_hz: f64,
    /// Typical use in this project.
    pub note: String,
}

fn band(id: &str, name: &str, low_mhz: f64, high_mhz: f64, note: &str) -> BandPreset {
    BandPreset {
        id: id.to_string(),
        name: name.to_string(),
        low_hz: low_mhz * 1e6,
        high_hz: high_mhz * 1e6,
        note: note.to_string(),
    }
}

/// The built-in list. Editable and deliberately region-neutral in wording.
pub fn presets() -> Vec<BandPreset> {
    vec![
        band(
            "160m",
            "160 m",
            1.8,
            2.0,
            "Top band; large inductors, watch core loss",
        ),
        band("80m", "80 m", 3.5, 4.0, "High-pass filters here are common"),
        band("60m", "60 m", 5.33, 5.41, "Channelised in many countries"),
        band("40m", "40 m", 7.0, 7.3, "Popular low-pass and notch band"),
        band("30m", "30 m", 10.1, 10.15, "Narrow; sharp skirts needed"),
        band(
            "20m",
            "20 m",
            14.0,
            14.35,
            "Preselector and harmonic filter band",
        ),
        band("17m", "17 m", 18.068, 18.168, "Narrow band"),
        band(
            "15m",
            "15 m",
            21.0,
            21.45,
            "Low-pass harmonic filters common",
        ),
        band("12m", "12 m", 24.89, 24.99, "Narrow band"),
        band("10m", "10 m", 28.0, 29.7, "Wide band; test at the top edge"),
        band(
            "6m",
            "6 m",
            50.0,
            54.0,
            "Lumped designs need care above 50 MHz",
        ),
        band(
            "2m",
            "2 m",
            144.0,
            148.0,
            "Stub or helical filters often beat lumped LC",
        ),
        band(
            "70cm",
            "70 cm",
            420.0,
            432.0,
            "Adjust to your allocation; 432 MHz is the top of the validated range",
        ),
    ]
}

pub fn find(id: &str) -> Option<BandPreset> {
    presets().into_iter().find(|b| b.id == id)
}

/// Suggested measurement sweep for a band, with margin.
pub fn sweep_for(preset: &BandPreset) -> (f64, f64) {
    (
        (preset.low_hz / 2.0).max(1e6),
        (preset.high_hz * 1.5).min(500e6),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_presets_are_sane() {
        for p in presets() {
            assert!(p.low_hz > 0.0);
            assert!(p.high_hz > p.low_hz);
            assert!(p.low_hz >= 1.0e6);
            assert!(p.high_hz <= 432.0e6, "{} above 432 MHz", p.name);
        }
        assert_eq!(presets().len(), 13);
    }

    #[test]
    fn find_works() {
        assert_eq!(find("20m").unwrap().name, "20 m");
        assert!(find("nope").is_none());
    }
}
