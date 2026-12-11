//! Mock instrument: a synthetic NanoVNA for development, CI and demonstrations.
//!
//! The mock is a real filter model with deliberate, realistic defects: 3 % low
//! inductance, finite inductor Q and capacitor ESR, plus measurement noise. It
//! exists so that the whole workflow - design, compare, tune, report - can be
//! exercised with no hardware. Its data is labelled synthetic everywhere.

use serde::{Deserialize, Serialize};

use crate::error::{DeviceError, Result};
use crate::{Acquisition, CalStandard, CalibrationStatus, Capabilities, DeviceInfo, NanoVnaDevice};
use rf_core::cx::Cx;
use rf_core::network::{Network, SweepConfig};
use rf_core::synthesis::{synthesize, Family, Requirements, ResponseType};

/// How the mock behaves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MockSpec {
    pub model: String,
    pub firmware: String,
    /// Standard deviation of the added magnitude noise, in dB.
    pub noise_db: f64,
    pub max_points: usize,
    pub max_freq_hz: f64,
    /// Report a calibrated instrument.
    pub calibrated: bool,
    /// Build error applied to every inductor (1.0 = perfect).
    pub build_error: f64,
}

impl Default for MockSpec {
    fn default() -> Self {
        Self {
            model: "NanoVNA-H4 (mock)".into(),
            firmware: "1.2.50-mock".into(),
            noise_db: 0.03,
            max_points: 401,
            max_freq_hz: 1500e6,
            calibrated: true,
            build_error: 0.97,
        }
    }
}

/// Synthetic instrument.
pub struct MockDevice {
    net: Network,
    spec: MockSpec,
    info: DeviceInfo,
    cfg: SweepConfig,
    rng: u64,
    collected: Vec<CalStandard>,
    cal_slot: Option<u32>,
}

impl MockDevice {
    pub fn new(spec: MockSpec) -> Self {
        Self::from_network(spec, demo_network())
    }

    pub fn from_network(spec: MockSpec, mut net: Network) -> Self {
        // Apply the specified build error to inductors.
        for b in net.branches.iter_mut() {
            if let Some(l) = b.l_series {
                if b.kind == rf_core::network::ElementKind::Inductor {
                    b.l_series = Some(l * spec.build_error);
                }
            }
        }
        let info = DeviceInfo {
            model: spec.model.clone(),
            firmware: spec.firmware.clone(),
            profile: "mock".into(),
            serial: Some("MOCK-0001".into()),
            capabilities: Capabilities {
                s11: true,
                s21: true,
                s12: false,
                s22: false,
                reverse_requires_swap: true,
                host_calibration: true,
                readable_cal_status: true,
                min_points: 11,
                max_points: spec.max_points,
                max_freq_hz: spec.max_freq_hz,
                raw_samples: false,
            },
            hardware_verified: false,
            notes: vec![
                "Synthetic instrument. Measurements are generated from a circuit model, not taken \
                 from hardware."
                    .into(),
            ],
        };
        Self {
            net,
            spec,
            info,
            cfg: SweepConfig::new(1e6, 60e6, 201),
            rng: 0x1234_5678_9ABC_DEF0,
            collected: Vec::new(),
            cal_slot: None,
        }
    }

    pub fn network(&self) -> &Network {
        &self.net
    }

    fn noise(&mut self) -> f64 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let u1 = ((z >> 11) as f64 + 0.5) / ((1u64 << 53) as f64);
        let u2 = ((self.rng.rotate_left(17) >> 11) as f64 + 0.5) / ((1u64 << 53) as f64);
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

/// A realistic 5th-order 30 MHz low-pass with loss and a build error.
pub fn demo_network() -> Network {
    let req = Requirements {
        family: Family::LowPass,
        response: ResponseType::ChebyshevI,
        order: Some(5),
        passband_low_hz: 0.0,
        passband_high_hz: 30e6,
        stopband_low_hz: Some(60e6),
        stopband_high_hz: None,
        stopband_attenuation_db: 30.0,
        ripple_db: 0.1,
        rs_ohm: 50.0,
        rl_ohm: 50.0,
    };
    let mut net = match synthesize(&req) {
        Ok(s) => s.network,
        Err(_) => Network::new(50.0, 50.0, Vec::new()),
    };
    let f = 30e6;
    for b in net.branches.iter_mut() {
        match b.kind {
            rf_core::network::ElementKind::Inductor => {
                if let Some(l) = b.l_series {
                    // Q = 180 at 30 MHz.
                    b.r_series = Some(2.0 * std::f64::consts::PI * f * l / 180.0);
                }
            }
            rf_core::network::ElementKind::Capacitor => {
                b.r_series = Some(0.04);
            }
            _ => {}
        }
    }
    net
}

impl NanoVnaDevice for MockDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn capabilities(&self) -> &Capabilities {
        &self.info.capabilities
    }

    fn configure_sweep(&mut self, start_hz: f64, stop_hz: f64, points: usize) -> Result<()> {
        let cfg = SweepConfig::new(start_hz, stop_hz, points);
        cfg.validate()
            .map_err(|e| DeviceError::InvalidConfig(e.to_string()))?;
        if !(11..=self.spec.max_points).contains(&points) {
            return Err(DeviceError::InvalidConfig(format!(
                "The mock accepts 11 to {} points.",
                self.spec.max_points
            )));
        }
        if stop_hz > self.spec.max_freq_hz {
            return Err(DeviceError::InvalidConfig(format!(
                "The mock covers up to {:.0} MHz.",
                self.spec.max_freq_hz / 1e6
            )));
        }
        self.cfg = cfg;
        Ok(())
    }

    fn acquire(&mut self) -> Result<Acquisition> {
        let sweep = self
            .net
            .sweep(&self.cfg)
            .map_err(|e| DeviceError::InvalidConfig(e.to_string()))?;
        let mut s11 = Vec::with_capacity(sweep.len());
        let mut s21 = Vec::with_capacity(sweep.len());
        for i in 0..sweep.len() {
            let n1 = self.noise() * self.spec.noise_db;
            let n2 = self.noise() * self.spec.noise_db;
            let g = sweep.s11[i];
            let t = sweep.s21[i];
            let g = Cx::from_polar(g.mag() * crate::db_to_lin(n1), g.arg());
            let t = Cx::from_polar(t.mag() * crate::db_to_lin(n2), t.arg());
            s11.push(g);
            s21.push(t);
        }
        Ok(Acquisition {
            frequencies: sweep.frequencies.clone(),
            s11,
            s21,
            calibrated: self.spec.calibrated,
            calibration_note: if self.spec.calibrated {
                "Mock instrument reports a complete SOLT calibration at the 50 ohm reference \
                 plane."
                    .into()
            } else {
                "Mock instrument is set to uncalibrated.".into()
            },
            notes: vec![
                "Synthetic measurement: generated from a circuit model with 3 % low inductance, \
                 Q = 180 and 0.04 ohm capacitor ESR."
                    .into(),
            ],
        })
    }

    fn calibration_status(&mut self) -> Result<CalibrationStatus> {
        Ok(CalibrationStatus {
            status: if self.spec.calibrated {
                "calibrated".into()
            } else {
                "not calibrated".into()
            },
            standards: if self.spec.calibrated {
                vec!["OPEN".into(), "SHORT".into(), "LOAD".into(), "THRU".into()]
            } else {
                Vec::new()
            },
            applied: self.spec.calibrated,
            detail: "Mock calibration state from the selected mock profile.".into(),
        })
    }

    fn collect_standard(&mut self, standard: CalStandard) -> Result<()> {
        if !self.collected.contains(&standard) {
            self.collected.push(standard);
        }
        Ok(())
    }

    fn finish_calibration(&mut self) -> Result<()> {
        self.spec.calibrated = true;
        Ok(())
    }

    fn save_calibration(&mut self, slot: u32) -> Result<()> {
        self.cal_slot = Some(slot);
        Ok(())
    }

    fn recall_calibration(&mut self, slot: u32) -> Result<()> {
        self.cal_slot = Some(slot);
        Ok(())
    }

    fn reset_calibration(&mut self) -> Result<()> {
        self.collected.clear();
        self.spec.calibrated = false;
        Ok(())
    }

    fn describe(&self) -> String {
        "mock instrument (synthetic)".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_produces_a_plausible_sweep() {
        let mut dev = MockDevice::new(MockSpec::default());
        dev.configure_sweep(1e6, 60e6, 101).unwrap();
        let a = dev.acquire().unwrap();
        assert_eq!(a.frequencies.len(), 101);
        let at_dc = a.s21[0].db();
        let at_60 = a.s21[99].db();
        assert!(at_dc > -1.0, "S21 at 1 MHz = {at_dc}");
        assert!(at_60 < -30.0, "S21 at 60 MHz = {at_60}");
        assert!(a.calibrated);
    }

    #[test]
    fn mock_rejects_impossible_settings() {
        let mut dev = MockDevice::new(MockSpec::default());
        assert!(dev.configure_sweep(0.0, 1e6, 101).is_err());
        assert!(dev.configure_sweep(1e6, 60e6, 5).is_err());
        assert!(dev.configure_sweep(1e6, 3e9, 101).is_err());
    }

    #[test]
    fn mock_calibration_lifecycle() {
        let mut dev = MockDevice::new(MockSpec {
            calibrated: false,
            ..Default::default()
        });
        assert!(!dev.calibration_status().unwrap().applied);
        dev.collect_standard(CalStandard::Open).unwrap();
        dev.finish_calibration().unwrap();
        assert!(dev.calibration_status().unwrap().applied);
        dev.reset_calibration().unwrap();
        assert!(!dev.calibration_status().unwrap().applied);
    }

    #[test]
    fn mock_is_deterministic() {
        let mut a = MockDevice::new(MockSpec::default());
        let mut b = MockDevice::new(MockSpec::default());
        a.configure_sweep(1e6, 40e6, 51).unwrap();
        b.configure_sweep(1e6, 40e6, 51).unwrap();
        let x = a.acquire().unwrap();
        let y = b.acquire().unwrap();
        assert!((x.s21[7].re - y.s21[7].re).abs() < 1e-12);
    }
}
