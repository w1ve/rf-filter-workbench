//! Binary protocol adapter for NanoVNA V2 / SAA-2 / LiteVNA.
//!
//! Evidence: the NanoVNA V2 user manual, Appendix II ("Data Communication
//! Protocol"), the LiteVNA user guide, the firmware `command_parser.cpp`, and
//! the vendor Python client. See `docs/nanovna-compatibility.md`.
//!
//! Wire format (host to device)
//! ----------------------------
//! | opcode | meaning |
//! |--------|---------|
//! | `0x00` | NOP, resets the parser |
//! | `0x10`/`0x11`/`0x12` | read 1/2/4 bytes from a register |
//! | `0x18` | read N records from the values FIFO |
//! | `0x20`/`0x21`/`0x22`/`0x23` | write 1/2/4/8 bytes to a register |
//!
//! Registers: `0x00..07` sweep start (u64 Hz), `0x10..17` step (u64 Hz),
//! `0x20..21` points (u16), `0x22..23` values per point (u16),
//! `0x30` values FIFO, `0xf0` variant, `0xf1` protocol, `0xf2` hardware
//! revision, `0xf3`/`0xf4` firmware major/minor.
//!
//! Each FIFO record is 32 bytes of little-endian `int32`: fwd0 re/im, rev0 re/im,
//! rev1 re/im, then a `uint16` frequency index at offset 0x18 and six reserved
//! bytes. `S11 = rev0/fwd0`, `S21 = rev1/fwd0`.
//!
//! The device does **not** apply its on-screen calibration over USB, and the
//! host cannot read or set it. Every acquisition therefore reports
//! "not accessible" rather than claiming to be calibrated.

use crate::error::{DeviceError, Result};
use crate::transport::{read_exact, Transport};
use crate::{Acquisition, CalStandard, CalibrationStatus, Capabilities, DeviceInfo, NanoVnaDevice};
use rf_core::cx::Cx;

const REG_SWEEP_START: u8 = 0x00;
const REG_SWEEP_STEP: u8 = 0x10;
const REG_SWEEP_POINTS: u8 = 0x20;
const REG_VALUES_PER_POINT: u8 = 0x22;
const REG_VALUES_FIFO: u8 = 0x30;
const REG_DEVICE_VARIANT: u8 = 0xf0;
const REG_PROTOCOL_VERSION: u8 = 0xf1;
const REG_HARDWARE_REV: u8 = 0xf2;
const REG_FW_MAJOR: u8 = 0xf3;
const REG_FW_MINOR: u8 = 0xf4;

const RECORD_BYTES: usize = 32;

/// NanoVNA V2 binary-protocol adapter.
#[derive(Debug)]
pub struct V2Adapter {
    transport: Box<dyn Transport>,
    info: DeviceInfo,
    sweep: (f64, f64, usize),
    timeout_ms: u32,
}

impl V2Adapter {
    pub fn new(transport: Box<dyn Transport>) -> Result<Self> {
        let mut adapter = Self {
            transport,
            info: DeviceInfo {
                model: "NanoVNA V2 / SAA-2".into(),
                firmware: "unknown".into(),
                profile: "v2-binary".into(),
                serial: None,
                capabilities: Capabilities {
                    s11: true,
                    s21: true,
                    s12: false,
                    s22: false,
                    reverse_requires_swap: true,
                    host_calibration: false,
                    readable_cal_status: false,
                    min_points: 1,
                    max_points: 1024,
                    max_freq_hz: 1500e6,
                    raw_samples: true,
                },
                hardware_verified: false,
                notes: vec![
                    "Adapter written from the published protocol; not yet verified on physical \
                     hardware."
                        .into(),
                ],
            },
            sweep: (0.0, 0.0, 0),
            timeout_ms: 2000,
        };
        adapter.identify()?;
        Ok(adapter)
    }

    fn write_cmd(&mut self, bytes: &[u8]) -> Result<()> {
        self.transport.write_all(bytes)
    }

    fn read_bytes(&mut self, n: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; n];
        read_exact(&mut *self.transport, &mut buf, self.timeout_ms)?;
        Ok(buf)
    }

    fn read_regs(&mut self, addrs: &[u8]) -> Result<Vec<u8>> {
        let mut req = Vec::with_capacity(addrs.len() * 2);
        for a in addrs {
            req.push(0x10);
            req.push(*a);
        }
        self.write_cmd(&req)?;
        self.read_bytes(addrs.len())
    }

    fn write_u64(&mut self, addr: u8, value: u64) -> Result<()> {
        let mut buf = vec![0x23, addr];
        buf.extend_from_slice(&value.to_le_bytes());
        self.write_cmd(&buf)
    }

    fn write_u16(&mut self, addr: u8, value: u16) -> Result<()> {
        let mut buf = vec![0x21, addr];
        buf.extend_from_slice(&value.to_le_bytes());
        self.write_cmd(&buf)
    }

    fn identify(&mut self) -> Result<()> {
        let ver = self.read_regs(&[REG_FW_MAJOR, REG_FW_MINOR])?;
        if ver[0] == 0xff {
            return Err(DeviceError::Protocol(
                "The instrument is in firmware-update (DFU) mode. It cannot take measurements \
                 until normal firmware starts."
                    .into(),
            ));
        }
        let hw = self.read_regs(&[REG_DEVICE_VARIANT, REG_HARDWARE_REV, REG_PROTOCOL_VERSION])?;
        let (variant, hw_rev, protocol) = (hw[0], hw[1], hw[2]);
        self.info.firmware = format!("{}.{}", ver[0], ver[1]);
        self.info.model = match variant {
            0x00 => "NanoVNA V2 / SAA-2".to_string(),
            0x02 => "NanoVNA V2 (variant 2)".to_string(),
            other => format!("NanoVNA V2 family (variant {other})"),
        };
        self.info.notes.push(format!(
            "Hardware revision byte {hw_rev}, protocol version {protocol}."
        ));
        if hw_rev == 0 && protocol == 0 {
            self.info.notes.push(
                "Hardware and protocol registers read zero. Some clones do not implement them; \
                 the point limit below is a conservative default."
                    .into(),
            );
            self.info.capabilities.max_points = 201;
        }
        self.info.notes.push(
            "The V2 family does not expose its calibration to the host. Use the instrument's own \
             calibration menu, then measure at the same reference plane."
                .into(),
        );
        Ok(())
    }

    fn read_fifo(&mut self, points: usize, start_hz: f64, step_hz: f64) -> Result<Acquisition> {
        // Reset the parser and flush any stale records.
        self.write_cmd(&[0u8; 8])?;
        self.write_cmd(&[0x20, REG_VALUES_FIFO, 0x00])?;

        let mut s11: Vec<Option<Cx>> = vec![None; points];
        let mut s21: Vec<Option<Cx>> = vec![None; points];
        let mut remaining = points;
        let mut warnings = Vec::new();

        while remaining > 0 {
            let n = remaining.min(255);
            let timeout = 500 + (n as u32) * 40;
            self.write_cmd(&[0x18, REG_VALUES_FIFO, n as u8])?;
            let mut buf = vec![0u8; n * RECORD_BYTES];
            read_exact(&mut *self.transport, &mut buf, timeout)?;
            // `chunks_exact` (rather than `as_chunks`) keeps this readable on
            // the minimum supported Rust version.
            #[allow(clippy::chunks_exact_to_as_chunks)]
            for rec in buf.chunks_exact(RECORD_BYTES) {
                let i32_at = |offset: usize| -> i32 {
                    i32::from_le_bytes([
                        rec[offset],
                        rec[offset + 1],
                        rec[offset + 2],
                        rec[offset + 3],
                    ])
                };
                let fwd = Cx::new(i32_at(0) as f64, i32_at(4) as f64);
                let rev0 = Cx::new(i32_at(8) as f64, i32_at(12) as f64);
                let rev1 = Cx::new(i32_at(16) as f64, i32_at(20) as f64);
                let index = u16::from_le_bytes([rec[24], rec[25]]) as usize;
                if index >= points {
                    warnings.push(format!(
                        "The instrument returned frequency index {index}, outside the {points} \
                         points requested."
                    ));
                    continue;
                }
                if fwd.mag() < 1.0 {
                    warnings.push(
                        "A record has a near-zero forward sample; the ratio for that point is not \
                         meaningful."
                            .into(),
                    );
                }
                let denom = if fwd.mag() < 1.0 { Cx::ONE } else { fwd };
                s11[index] = Some(rev0 / denom);
                s21[index] = Some(rev1 / denom);
            }
            remaining -= n;
        }

        let missing = s11.iter().filter(|s| s.is_none()).count();
        if missing > 0 {
            return Err(DeviceError::Protocol(format!(
                "{missing} of {points} points were not returned. Increase the timeout or reduce \
                 the point count."
            )));
        }

        let frequencies: Vec<f64> = (0..points).map(|i| start_hz + step_hz * i as f64).collect();
        Ok(Acquisition {
            frequencies,
            s11: s11.into_iter().map(|s| s.unwrap_or(Cx::ZERO)).collect(),
            s21: s21.into_iter().map(|s| s.unwrap_or(Cx::ZERO)).collect(),
            calibrated: false,
            calibration_note:
                "The V2 family does not expose calibration state over USB. This data \
                 is raw unless the device itself applied calibrated output."
                    .into(),
            notes: warnings,
        })
    }
}

impl NanoVnaDevice for V2Adapter {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn capabilities(&self) -> &Capabilities {
        &self.info.capabilities
    }

    fn configure_sweep(&mut self, start_hz: f64, stop_hz: f64, points: usize) -> Result<()> {
        let caps = self.info.capabilities.clone();
        if start_hz <= 0.0 || stop_hz <= start_hz {
            return Err(DeviceError::InvalidConfig(
                "Stop frequency must be above the start frequency.".into(),
            ));
        }
        if !(caps.min_points..=caps.max_points).contains(&points) {
            return Err(DeviceError::InvalidConfig(format!(
                "{} accepts {} to {} points, not {}.",
                self.info.model, caps.min_points, caps.max_points, points
            )));
        }
        let step = (stop_hz - start_hz) / (points.saturating_sub(1).max(1)) as f64;
        self.write_u64(REG_SWEEP_START, start_hz.round() as u64)?;
        self.write_u64(REG_SWEEP_STEP, step.round() as u64)?;
        self.write_u16(REG_SWEEP_POINTS, points as u16)?;
        self.write_u16(REG_VALUES_PER_POINT, 1)?;
        self.sweep = (start_hz, stop_hz, points);
        Ok(())
    }

    fn acquire(&mut self) -> Result<Acquisition> {
        if self.sweep.2 == 0 {
            return Err(DeviceError::InvalidConfig(
                "Set the sweep before acquiring data.".into(),
            ));
        }
        let (start, stop, points) = self.sweep;
        let step = (stop - start) / (points.saturating_sub(1).max(1)) as f64;
        self.read_fifo(points, start, step)
    }

    fn calibration_status(&mut self) -> Result<CalibrationStatus> {
        Ok(CalibrationStatus::not_accessible(
            "NanoVNA V2 / SAA-2 / LiteVNA do not expose calibration over USB. Calibrate on the \
             instrument and measure with the same cables and reference plane.",
        ))
    }

    fn collect_standard(&mut self, standard: CalStandard) -> Result<()> {
        Err(DeviceError::Unsupported(format!(
            "This instrument cannot collect the {} standard from the host. Use its own \
             calibration menu.",
            standard.label()
        )))
    }

    fn finish_calibration(&mut self) -> Result<()> {
        Err(DeviceError::Unsupported(
            "This protocol has no host calibration command.".into(),
        ))
    }

    fn save_calibration(&mut self, _slot: u32) -> Result<()> {
        Err(DeviceError::Unsupported(
            "Calibration slots are managed on the instrument, not by the host.".into(),
        ))
    }

    fn recall_calibration(&mut self, _slot: u32) -> Result<()> {
        Err(DeviceError::Unsupported(
            "Calibration slots are managed on the instrument, not by the host.".into(),
        ))
    }

    fn reset_calibration(&mut self) -> Result<()> {
        Err(DeviceError::Unsupported(
            "Reset the calibration from the instrument's menu.".into(),
        ))
    }

    fn describe(&self) -> String {
        format!(
            "{} (binary) on {}",
            self.info.model,
            self.transport.describe()
        )
    }
}

/// Decode one 32-byte FIFO record. Exposed for fixtures and diagnostics.
pub fn decode_record(rec: &[u8]) -> Option<(usize, Cx, Cx)> {
    if rec.len() < RECORD_BYTES {
        return None;
    }
    let i32_at =
        |o: usize| -> i32 { i32::from_le_bytes([rec[o], rec[o + 1], rec[o + 2], rec[o + 3]]) };
    let fwd = Cx::new(i32_at(0) as f64, i32_at(4) as f64);
    let rev0 = Cx::new(i32_at(8) as f64, i32_at(12) as f64);
    let rev1 = Cx::new(i32_at(16) as f64, i32_at(20) as f64);
    let index = u16::from_le_bytes([rec[24], rec[25]]) as usize;
    let denom = if fwd.mag() < 1.0 { Cx::ONE } else { fwd };
    Some((index, rev0 / denom, rev1 / denom))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::ScriptedTransport;

    fn record(fwd: (i32, i32), rev0: (i32, i32), rev1: (i32, i32), index: u16) -> Vec<u8> {
        let mut v = Vec::with_capacity(32);
        for part in [fwd.0, fwd.1, rev0.0, rev0.1, rev1.0, rev1.1] {
            v.extend_from_slice(&part.to_le_bytes());
        }
        v.extend_from_slice(&index.to_le_bytes());
        v.extend_from_slice(&[0u8; 6]);
        v
    }

    fn v2_transport(points: usize) -> ScriptedTransport {
        let mut replies = Vec::new();
        for i in 0..points {
            // S11 = j0.5, S21 = 0.9 at every point.
            replies.extend(record((1000, 0), (0, 500), (900, 0), i as u16));
        }
        ScriptedTransport::new()
            .respond("", vec![])
            .respond(
                [0x10u8, REG_FW_MAJOR, 0x10, REG_FW_MINOR].as_slice(),
                vec![1, 2],
            )
            .respond(
                [
                    0x10u8,
                    REG_DEVICE_VARIANT,
                    0x10,
                    REG_HARDWARE_REV,
                    0x10,
                    REG_PROTOCOL_VERSION,
                ]
                .as_slice(),
                vec![0x02, 0x14, 0x01],
            )
            .respond([0x18u8, REG_VALUES_FIFO, points as u8].as_slice(), replies)
    }

    #[test]
    fn decodes_a_record() {
        let rec = record((1000, 0), (0, 500), (900, 0), 3);
        let (idx, s11, s21) = decode_record(&rec).unwrap();
        assert_eq!(idx, 3);
        assert!((s11.im - 0.5).abs() < 1e-12);
        assert!((s21.re - 0.9).abs() < 1e-12);
    }

    #[test]
    fn rejects_short_records() {
        assert!(decode_record(&[0u8; 12]).is_none());
    }

    #[test]
    fn identifies_from_registers() {
        let adapter = V2Adapter::new(Box::new(v2_transport(3))).unwrap();
        assert_eq!(adapter.info().firmware, "1.2");
        assert!(adapter.info().model.contains("variant 2"));
        assert_eq!(adapter.info().capabilities.max_points, 1024);
        assert!(!adapter.info().capabilities.s12);
    }

    #[test]
    fn acquires_points_in_order() {
        let mut adapter = V2Adapter::new(Box::new(v2_transport(3))).unwrap();
        adapter.configure_sweep(1e6, 3e6, 3).unwrap();
        let a = adapter.acquire().unwrap();
        assert_eq!(a.frequencies, vec![1e6, 2e6, 3e6]);
        assert_eq!(a.s11.len(), 3);
        assert!((a.s21[1].re - 0.9).abs() < 1e-12);
        assert!(!a.calibrated);
    }

    #[test]
    fn calibration_is_reported_as_unavailable() {
        let mut adapter = V2Adapter::new(Box::new(v2_transport(2))).unwrap();
        let s = adapter.calibration_status().unwrap();
        assert_eq!(s.status, "not accessible");
        assert!(!s.applied);
        assert!(adapter.collect_standard(CalStandard::Open).is_err());
        assert!(adapter.save_calibration(0).is_err());
    }
}
