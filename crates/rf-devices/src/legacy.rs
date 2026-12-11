//! Text ("shell") protocol adapter for NanoVNA-H, -H4, -F and -F V2.
//!
//! Evidence: the firmware command table and shell implementation in
//! `hugen79/NanoVNA-H` (`main.c`), the NanoVNA-F V2 user guide, and the host
//! code in NanoVNA-Saver (`VNA.py`, `NanoVNA.py`). See
//! `docs/nanovna-compatibility.md` for the exact references.
//!
//! Wire format
//! -----------
//! * host command: ASCII, terminated by `\r`
//! * reply lines: `\r\n`; prompt `ch> `
//! * `frequencies`: one integer Hz per line
//! * `data 0` / `data 1`: one line per point, `real imag` in ASCII floats
//! * `cal` with no argument: space-separated state tokens
//!
//! The binary `scan ... 0x80` fast path exists in the firmware but is not used
//! here: text transfers are slower but survive buffering differences across
//! clones and USB-serial bridges.

use crate::error::{DeviceError, Result};
use crate::transport::Transport;
use crate::{Acquisition, CalStandard, CalibrationStatus, Capabilities, DeviceInfo, NanoVnaDevice};
use rf_core::cx::Cx;

const PROMPT: &[u8] = b"ch> ";

/// NanoVNA text-protocol adapter.
#[derive(Debug)]
pub struct LegacyAdapter {
    transport: Box<dyn Transport>,
    info: DeviceInfo,
    timeout_ms: u32,
    sweep: (f64, f64, usize),
    last_cal: CalibrationStatus,
}

impl LegacyAdapter {
    pub fn new(transport: Box<dyn Transport>) -> Result<Self> {
        let mut adapter = Self {
            transport,
            info: DeviceInfo {
                model: "NanoVNA (unidentified)".into(),
                firmware: "unknown".into(),
                profile: "legacy-text".into(),
                serial: None,
                capabilities: Capabilities::default(),
                hardware_verified: false,
                notes: vec![
                    "Adapter written from published firmware behaviour; not yet verified on \
                     physical hardware."
                        .into(),
                ],
            },
            timeout_ms: 2500,
            sweep: (0.0, 0.0, 0),
            last_cal: CalibrationStatus::default(),
        };
        adapter.identify()?;
        Ok(adapter)
    }

    /// Send one command and return its reply lines, echo and prompt removed.
    fn command(&mut self, cmd: &str) -> Result<Vec<String>> {
        self.transport.flush_input()?;
        let mut line = String::with_capacity(cmd.len() + 1);
        line.push_str(cmd);
        line.push('\r');
        self.transport.write_all(line.as_bytes())?;

        let mut raw: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 512];
        loop {
            let n = self.transport.read(&mut chunk, self.timeout_ms)?;
            if n == 0 {
                return Err(DeviceError::Timeout(self.timeout_ms));
            }
            raw.extend_from_slice(&chunk[..n]);
            if raw.len() > 8 * 1024 * 1024 {
                return Err(DeviceError::Protocol(
                    "The instrument sent more data than a sweep can contain.".into(),
                ));
            }
            if raw.ends_with(PROMPT) {
                break;
            }
        }
        let text = String::from_utf8_lossy(&raw).to_string();
        let mut lines = Vec::new();
        for part in text.split(['\r', '\n']) {
            let t = part.trim();
            if t.is_empty() || t == cmd || t.starts_with("ch>") {
                continue;
            }
            lines.push(t.to_string());
        }
        Ok(lines)
    }

    fn identify(&mut self) -> Result<()> {
        let info = self.command("info").unwrap_or_default();
        let version = self.command("version").unwrap_or_default();
        if info.is_empty() && version.is_empty() {
            return Err(DeviceError::Protocol(
                "The instrument answered no identification query. Check that it is not in \
                 DFU/bootloader mode and that the right port is selected."
                    .into(),
            ));
        }
        let joined = info.join(" ");
        let (model, caps, notes) = classify(&joined);
        self.info.model = model;
        self.info.firmware = version.first().cloned().unwrap_or_else(|| "unknown".into());
        self.info.capabilities = caps;
        self.info.notes.extend(notes);
        if self.info.firmware.trim().is_empty() || self.info.firmware == "unknown" {
            self.info.notes.push(
                "The firmware did not report its version. Point limits are conservative.".into(),
            );
        }
        Ok(())
    }

    fn parse_pairs(&mut self, cmd: &str) -> Result<Vec<Cx>> {
        let lines = self.command(cmd)?;
        let mut out = Vec::with_capacity(lines.len());
        for l in &lines {
            let mut it = l.split_whitespace();
            let re: f64 = it
                .next()
                .ok_or_else(|| DeviceError::Protocol(format!("'{l}' is not a data line")))?
                .parse()
                .map_err(|_| DeviceError::Protocol(format!("'{l}' is not a number")))?;
            let im: f64 = it
                .next()
                .ok_or_else(|| DeviceError::Protocol(format!("'{l}' has only one number")))?
                .parse()
                .map_err(|_| DeviceError::Protocol(format!("'{l}' is not a number")))?;
            out.push(Cx::new(re, im));
        }
        Ok(out)
    }

    fn read_calibration(&mut self) -> Result<CalibrationStatus> {
        let lines = self.command("cal")?;
        let joined = lines.join(" ");
        let tokens: Vec<&str> = joined.split_whitespace().collect();
        let apply = tokens.iter().any(|t| t.eq_ignore_ascii_case("cal'ed"));
        let standards: Vec<String> = tokens
            .iter()
            .filter(|t| {
                matches!(
                    t.to_ascii_lowercase().as_str(),
                    "load" | "open" | "short" | "thru" | "isoln"
                )
            })
            .map(|t| t.to_uppercase())
            .collect();
        Ok(CalibrationStatus {
            status: if apply {
                "calibrated".to_string()
            } else if standards.is_empty() {
                "not calibrated".to_string()
            } else {
                "partial".to_string()
            },
            standards,
            applied: apply,
            detail: if apply {
                "The instrument reports that correction is applied (cal'ed).".into()
            } else {
                "The instrument does not report an applied correction. Treat the data as \
                 uncalibrated until you complete a SOL(T) run at the measurement plane."
                    .into()
            },
        })
    }
}

/// Model classification from the `info` reply.
///
/// Order matters: `NanoVNA-H 4` must be tested before `NanoVNA-H`, and
/// `NanoVNA-F V2` before `NanoVNA-F`.
fn classify(info: &str) -> (String, Capabilities, Vec<String>) {
    let upper = info.to_ascii_uppercase();
    let mut caps = Capabilities {
        host_calibration: true,
        readable_cal_status: true,
        ..Capabilities::default()
    };
    let (model, notes) = if upper.contains("NANOVNA-H 4") || upper.contains("NANOVNA-H4") {
        caps.max_points = 401;
        caps.max_freq_hz = 1500e6;
        ("NanoVNA-H4".to_string(), vec![])
    } else if upper.contains("NANOVNA-H") {
        caps.max_points = 101;
        caps.max_freq_hz = 900e6;
        ("NanoVNA-H".to_string(), vec![])
    } else if upper.contains("NANOVNA-F_V2") || upper.contains("NANOVNA-F V2") {
        caps.max_points = 201;
        caps.min_points = 11;
        caps.max_freq_hz = 1500e6;
        ("NanoVNA-F V2".to_string(), vec![])
    } else if upper.contains("NANOVNA-F_V3") || upper.contains("NANOVNA-F V3") {
        caps.max_points = 401;
        caps.max_freq_hz = 4000e6;
        (
            "NanoVNA-F V3".to_string(),
            vec!["The F V3 point limit varies with firmware; 401 is a conservative value.".into()],
        )
    } else if upper.contains("NANOVNA-F") {
        caps.max_points = 101;
        caps.max_freq_hz = 1500e6;
        ("NanoVNA-F".to_string(), vec![])
    } else if upper.contains("NANOVNA") {
        (
            "NanoVNA (generic)".to_string(),
            vec![
                "The model was not identified. Point limit and frequency range use conservative \
                 defaults; set the real limits in Settings if your instrument allows more."
                    .into(),
            ],
        )
    } else {
        (
            "Unknown serial instrument".to_string(),
            vec![
                "No NanoVNA identification string was found. The device may answer the text \
                 protocol but it is not a known NanoVNA model."
                    .into(),
            ],
        )
    };
    (model, caps, notes)
}

impl NanoVnaDevice for LegacyAdapter {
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
        if stop_hz > caps.max_freq_hz * 1.001 {
            return Err(DeviceError::InvalidConfig(format!(
                "{} is specified to {:.0} MHz. Reduce the stop frequency or change the model \
                 profile in Settings.",
                self.info.model,
                caps.max_freq_hz / 1e6
            )));
        }
        if !(caps.min_points..=caps.max_points).contains(&points) {
            return Err(DeviceError::InvalidConfig(format!(
                "{} accepts {} to {} points, not {}.",
                self.info.model, caps.min_points, caps.max_points, points
            )));
        }
        let cmd = format!("sweep {} {} {}", start_hz as i64, stop_hz as i64, points);
        self.command(&cmd)?;
        self.sweep = (start_hz, stop_hz, points);
        Ok(())
    }

    fn acquire(&mut self) -> Result<Acquisition> {
        if self.sweep.2 == 0 {
            return Err(DeviceError::InvalidConfig(
                "Set the sweep before acquiring data.".into(),
            ));
        }
        // Make sure the instrument is free-running, then read the three blocks.
        let _ = self.command("resume");
        let freq_lines = self.command("frequencies")?;
        let mut freqs = Vec::with_capacity(freq_lines.len());
        for l in &freq_lines {
            let token = l.split_whitespace().next().unwrap_or(l);
            let f: f64 = token
                .parse()
                .map_err(|_| DeviceError::Protocol(format!("'{token}' is not a frequency")))?;
            freqs.push(f);
        }
        let s11 = self.parse_pairs("data 0")?;
        let s21 = self.parse_pairs("data 1")?;
        if freqs.is_empty() || freqs.len() != s11.len() || freqs.len() != s21.len() {
            return Err(DeviceError::Protocol(format!(
                "The sweep is inconsistent: {} frequencies, {} S11 points, {} S21 points.",
                freqs.len(),
                s11.len(),
                s21.len()
            )));
        }
        let cal = self.read_calibration()?;
        self.last_cal = cal.clone();
        Ok(Acquisition {
            frequencies: freqs,
            s11,
            s21,
            calibrated: cal.applied,
            calibration_note: cal.detail,
            notes: vec!["Acquired with the text protocol (frequencies, data 0, data 1).".into()],
        })
    }

    fn calibration_status(&mut self) -> Result<CalibrationStatus> {
        let s = self.read_calibration()?;
        self.last_cal = s.clone();
        Ok(s)
    }

    fn collect_standard(&mut self, standard: CalStandard) -> Result<()> {
        let cmd = format!("cal {}", standard.command());
        self.command(&cmd)?;
        Ok(())
    }

    fn finish_calibration(&mut self) -> Result<()> {
        self.command("cal done")?;
        Ok(())
    }

    fn save_calibration(&mut self, slot: u32) -> Result<()> {
        if slot > 6 {
            return Err(DeviceError::InvalidConfig(
                "Calibration slots run from 0 to 6 on the models this adapter supports.".into(),
            ));
        }
        self.command(&format!("save {slot}"))?;
        Ok(())
    }

    fn recall_calibration(&mut self, slot: u32) -> Result<()> {
        if slot > 6 {
            return Err(DeviceError::InvalidConfig(
                "Calibration slots run from 0 to 6 on the models this adapter supports.".into(),
            ));
        }
        self.command(&format!("recall {slot}"))?;
        Ok(())
    }

    fn reset_calibration(&mut self) -> Result<()> {
        self.command("cal reset")?;
        Ok(())
    }

    fn describe(&self) -> String {
        format!(
            "{} (legacy text) on {}",
            self.info.model,
            self.transport.describe()
        )
    }
}

/// Parse the reply of a `sweep` query (start, stop, points).
pub fn parse_sweep_reply(line: &str) -> Option<(f64, f64, usize)> {
    let mut it = line.split_whitespace();
    let a = it.next()?.parse().ok()?;
    let b = it.next()?.parse().ok()?;
    let c = it.next()?.parse().ok()?;
    Some((a, b, c))
}

/// Read a NanoVNA-H4 device over a serial port.
#[cfg(feature = "serial")]
pub fn open_serial(path: &str) -> Result<LegacyAdapter> {
    let transport = crate::transport::serial::SerialTransport::open(path, 115_200)?;
    LegacyAdapter::new(Box::new(transport))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::ScriptedTransport;

    fn lines(n: usize, f: impl Fn(usize) -> String) -> Vec<u8> {
        let mut out = String::new();
        for i in 0..n {
            out.push_str(&f(i));
            out.push_str("\r\n");
        }
        out.push_str("ch> ");
        out.into_bytes()
    }

    fn h4_transport(points: usize) -> ScriptedTransport {
        let sweep = format!("sweep 1000000 2000000 {points}\r");
        ScriptedTransport::new()
            .respond(
                "info\r",
                b"NanoVNA-H 4\r\nBoard: STM32F303\r\nch> ".to_vec(),
            )
            .respond("version\r", b"1.2.50\r\nch> ".to_vec())
            .respond(sweep, b"ch> ".to_vec())
            .respond(
                "frequencies\r",
                lines(points, |i| format!("{}", 1_000_000 + i as i64 * 100_000)),
            )
            .respond("data 0\r", lines(points, |i| format!("0.{} -0.2", i % 10)))
            .respond(
                "data 1\r",
                lines(points, |i| format!("0.{} -0.1", 9 - i % 10)),
            )
            .respond("cal\r", b"load open short thru cal'ed\r\nch> ".to_vec())
            .respond("resume\r", b"ch> ".to_vec())
    }

    #[test]
    fn identifies_h4_from_info() {
        let adapter = LegacyAdapter::new(Box::new(h4_transport(11))).unwrap();
        assert_eq!(adapter.info().model, "NanoVNA-H4");
        assert_eq!(adapter.info().capabilities.max_points, 401);
        assert_eq!(adapter.info().firmware, "1.2.50");
        assert!(!adapter.info().hardware_verified);
    }

    #[test]
    fn acquires_a_consistent_sweep() {
        let mut adapter = LegacyAdapter::new(Box::new(h4_transport(11))).unwrap();
        adapter.configure_sweep(1e6, 2e6, 11).unwrap();
        let a = adapter.acquire().unwrap();
        assert_eq!(a.frequencies.len(), 11);
        assert_eq!(a.s11.len(), 11);
        assert!((a.frequencies[1] - 1.1e6).abs() < 1.0);
        assert!((a.s21[2].re - 0.7).abs() < 1e-12);
        assert!(a.calibrated);
    }

    #[test]
    fn refuses_out_of_range_points() {
        let mut adapter = LegacyAdapter::new(Box::new(h4_transport(11))).unwrap();
        let e = adapter
            .configure_sweep(1e6, 50e6, 5000)
            .unwrap_err()
            .to_string();
        assert!(e.contains("accepts 11 to 401 points"), "{e}");
    }

    #[test]
    fn classifies_models_in_the_right_order() {
        assert_eq!(classify("NanoVNA-H 4").0, "NanoVNA-H4");
        assert_eq!(classify("NanoVNA-H").0, "NanoVNA-H");
        assert_eq!(classify("NanoVNA-F V2").0, "NanoVNA-F V2");
        assert_eq!(classify("NanoVNA-F").0, "NanoVNA-F");
        assert_eq!(classify("NanoVNA-H 4").1.max_points, 401);
        assert_eq!(classify("NanoVNA-H").1.max_points, 101);
    }

    #[test]
    fn sweep_reply_parser() {
        assert_eq!(
            parse_sweep_reply("50000 3000000000 101"),
            Some((50000.0, 3e9, 101))
        );
        assert_eq!(parse_sweep_reply("garbage"), None);
    }
}
