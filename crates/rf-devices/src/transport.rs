//! Byte transports.
//!
//! A transport moves bytes and nothing else. Protocol logic lives in the
//! adapters, so protocol parsing can be tested with [`ScriptedTransport`] and no
//! hardware or serial port.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fmt::Debug;

use crate::error::{DeviceError, Result};

/// A bidirectional byte link with a per-call read timeout.
pub trait Transport: Send + Debug {
    fn write_all(&mut self, data: &[u8]) -> Result<()>;
    /// Read at least one byte. Returns `Ok(0)` when nothing arrived before the
    /// timeout; callers decide whether that is fatal.
    fn read(&mut self, buf: &mut [u8], timeout_ms: u32) -> Result<usize>;
    /// Discard anything already buffered.
    fn flush_input(&mut self) -> Result<()>;
    /// Human-readable port name for the diagnostics log.
    fn describe(&self) -> String;
}

/// Read exactly `buf.len()` bytes or fail with a timeout.
pub fn read_exact(t: &mut dyn Transport, buf: &mut [u8], timeout_ms: u32) -> Result<()> {
    let mut off = 0;
    let mut idle = 0;
    while off < buf.len() {
        let n = t.read(&mut buf[off..], timeout_ms)?;
        if n == 0 {
            idle += 1;
            if idle >= 2 {
                return Err(DeviceError::Timeout(timeout_ms));
            }
        } else {
            idle = 0;
            off += n;
        }
    }
    Ok(())
}

/// Protocol family found by the probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Legacy,
    V2,
    Unknown,
}

/// Probe which protocol family answers.
///
/// The V2 firmware answers a bare carriage return with the ASCII byte `'2'`
/// (the INDICATE response); the text firmware answers with its `ch>` prompt.
/// Neither probe writes to flash, changes a sweep, or can damage a device.
pub fn probe_family(t: &mut dyn Transport) -> Result<Family> {
    t.flush_input()?;
    t.write_all(b"\r")?;
    let mut buf = [0u8; 64];
    let mut got = Vec::new();
    for _ in 0..4 {
        let n = t.read(&mut buf, 250)?;
        if n == 0 {
            break;
        }
        got.extend_from_slice(&buf[..n]);
        if got.contains(&b'2') || String::from_utf8_lossy(&got).contains("ch>") {
            break;
        }
    }
    if got.contains(&b'2') {
        return Ok(Family::V2);
    }
    if String::from_utf8_lossy(&got).contains("ch>") {
        return Ok(Family::Legacy);
    }
    Ok(Family::Unknown)
}

/// One line of the sanitized communication log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
    /// `>>` host to instrument, `<<` instrument to host.
    pub direction: String,
    pub bytes: usize,
    /// Printable rendering. Binary replies show a hex preview only.
    pub text: String,
}

/// Wraps a transport and records a printable, sanitized log.
///
/// Commands contain no user data, and bulk measurement replies are reduced to
/// a byte count plus a short hex preview, so the log is safe to share.
#[derive(Debug)]
pub struct LoggingTransport {
    inner: Box<dyn Transport>,
    lines: std::sync::Arc<std::sync::Mutex<Vec<LogLine>>>,
    limit: usize,
}

impl LoggingTransport {
    pub fn new(
        inner: Box<dyn Transport>,
        lines: std::sync::Arc<std::sync::Mutex<Vec<LogLine>>>,
    ) -> Self {
        Self {
            inner,
            lines,
            limit: 4000,
        }
    }

    fn push(&self, direction: &str, bytes: usize, text: String) {
        if let Ok(mut guard) = self.lines.lock() {
            if guard.len() >= self.limit {
                let trim = guard.len() / 4;
                guard.drain(0..trim);
            }
            guard.push(LogLine {
                direction: direction.to_string(),
                bytes,
                text,
            });
        }
    }

    fn render(data: &[u8]) -> String {
        let printable = data
            .iter()
            .all(|b| *b == b'\r' || *b == b'\n' || (0x20..0x7f).contains(b));
        if printable && data.len() <= 256 {
            String::from_utf8_lossy(data)
                .replace('\r', "\\r")
                .replace('\n', "\\n")
        } else {
            let preview: Vec<String> = data.iter().take(16).map(|b| format!("{b:02x}")).collect();
            format!("[{} bytes] {}", data.len(), preview.join(" "))
        }
    }
}

impl Transport for LoggingTransport {
    fn write_all(&mut self, data: &[u8]) -> Result<()> {
        self.push(">>", data.len(), Self::render(data));
        self.inner.write_all(data)
    }

    fn read(&mut self, buf: &mut [u8], timeout_ms: u32) -> Result<usize> {
        let n = self.inner.read(buf, timeout_ms)?;
        if n > 0 {
            self.push("<<", n, Self::render(&buf[..n]));
        }
        Ok(n)
    }

    fn flush_input(&mut self) -> Result<()> {
        self.inner.flush_input()
    }

    fn describe(&self) -> String {
        self.inner.describe()
    }
}

/// Transport used by tests and by the UI's protocol self-check.
///
/// Each written command is matched against the script by prefix; the matching
/// reply is queued for reading and the command is recorded.
#[derive(Debug, Default)]
pub struct ScriptedTransport {
    script: Vec<(Vec<u8>, Vec<u8>)>,
    pub written: Vec<Vec<u8>>,
    rx: VecDeque<u8>,
    label: String,
}

impl ScriptedTransport {
    pub fn new() -> Self {
        Self {
            script: Vec::new(),
            written: Vec::new(),
            rx: VecDeque::new(),
            label: "scripted".into(),
        }
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn respond(mut self, command: impl Into<Vec<u8>>, reply: impl Into<Vec<u8>>) -> Self {
        self.script.push((command.into(), reply.into()));
        self
    }

    pub fn commands(&self) -> Vec<String> {
        self.written
            .iter()
            .map(|w| String::from_utf8_lossy(w).trim().to_string())
            .collect()
    }
}

impl Transport for ScriptedTransport {
    fn write_all(&mut self, data: &[u8]) -> Result<()> {
        self.written.push(data.to_vec());
        let mut reply: Option<Vec<u8>> = None;
        for (pattern, response) in &self.script {
            if data.starts_with(pattern) {
                reply = Some(response.clone());
            }
        }
        if let Some(r) = reply {
            self.rx.extend(r);
        }
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8], timeout_ms: u32) -> Result<usize> {
        if self.rx.is_empty() {
            // Match the serial transport contract: no data is not an error.
            let _ = timeout_ms;
            return Ok(0);
        }
        let n = buf.len().min(self.rx.len());
        for slot in buf.iter_mut().take(n) {
            *slot = self.rx.pop_front().expect("length checked");
        }
        Ok(n)
    }

    fn flush_input(&mut self) -> Result<()> {
        self.rx.clear();
        Ok(())
    }

    fn describe(&self) -> String {
        self.label.clone()
    }
}

/// Serial port transport (desktop).
#[cfg(feature = "serial")]
pub mod serial {
    use super::*;
    use serialport::SerialPort;
    use std::time::Duration;

    pub struct SerialTransport {
        port: Box<dyn SerialPort>,
        name: String,
    }

    impl Debug for SerialTransport {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("SerialTransport")
                .field("name", &self.name)
                .finish_non_exhaustive()
        }
    }

    impl SerialTransport {
        pub fn open(path: &str, baud: u32) -> Result<Self> {
            let port = serialport::new(path, baud)
                .timeout(Duration::from_millis(100))
                .open()
                .map_err(|e| {
                    DeviceError::Transport(format!("Cannot open serial port {path}: {e}"))
                })?;
            Ok(Self {
                port,
                name: path.to_string(),
            })
        }
    }

    impl Transport for SerialTransport {
        fn write_all(&mut self, data: &[u8]) -> Result<()> {
            use std::io::Write;
            self.port.write_all(data).map_err(|e| {
                DeviceError::Transport(format!("Write to {} failed: {e}", self.name))
            })?;
            self.port
                .flush()
                .map_err(|e| DeviceError::Transport(format!("Flush to {} failed: {e}", self.name)))
        }

        fn read(&mut self, buf: &mut [u8], timeout_ms: u32) -> Result<usize> {
            use std::io::Read;
            self.port
                .set_timeout(Duration::from_millis(timeout_ms as u64))
                .map_err(|e| DeviceError::Transport(format!("Timeout setup failed: {e}")))?;
            match self.port.read(buf) {
                Ok(n) => Ok(n),
                Err(e)
                    if e.kind() == std::io::ErrorKind::TimedOut
                        || e.kind() == std::io::ErrorKind::WouldBlock =>
                {
                    Ok(0)
                }
                Err(e) => Err(DeviceError::Transport(format!(
                    "Read from {} failed: {e}",
                    self.name
                ))),
            }
        }

        fn flush_input(&mut self) -> Result<()> {
            self.port
                .clear(serialport::ClearBuffer::Input)
                .map_err(|e| DeviceError::Transport(format!("Cannot clear input: {e}")))
        }

        fn describe(&self) -> String {
            self.name.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripted_transport_returns_scripted_bytes() {
        let mut t = ScriptedTransport::new()
            .respond("version\r", b"0.3.0\r\nch> ".to_vec())
            .respond("info\r", b"NanoVNA-H 4\r\nch> ".to_vec());
        t.write_all(b"version\r").unwrap();
        let mut buf = [0u8; 32];
        let n = t.read(&mut buf, 100).unwrap();
        assert_eq!(&buf[..n], b"0.3.0\r\nch> ");
        assert_eq!(t.commands(), vec!["version"]);
    }

    #[test]
    fn probe_detects_v2_and_legacy() {
        let mut v2 = ScriptedTransport::new().respond("\r", vec![b'2']);
        assert_eq!(probe_family(&mut v2).unwrap(), Family::V2);

        let mut legacy = ScriptedTransport::new().respond("\r", b"\r\nch> ".to_vec());
        assert_eq!(probe_family(&mut legacy).unwrap(), Family::Legacy);

        let mut silent = ScriptedTransport::new();
        assert_eq!(probe_family(&mut silent).unwrap(), Family::Unknown);
    }

    #[test]
    fn read_exact_times_out_cleanly() {
        let mut t = ScriptedTransport::new();
        let mut buf = [0u8; 4];
        assert!(matches!(
            read_exact(&mut t, &mut buf, 10),
            Err(DeviceError::Timeout(10))
        ));
    }
}
