//! Android USB-OTG transport for the NanoVNA.
//!
//! Stock Android does not expose `/dev/ttyUSB*`, so the desktop `serialport`
//! transport cannot be used. The `tauri-plugin-serialplugin` Android library
//! asks for USB permission, claims the CDC-ACM interface and passes bulk
//! traffic to Rust.
//!
//! Both NanoVNA families present a CDC-ACM port: the H/H4/F through the STM32
//! virtual COM port (`0483:5740`), and the V2 / S-A-A-2 / LiteVNA through a
//! Cypress CDC bridge (`04b4:0008`). The protocol adapters above the transport
//! are unchanged, so the same text and binary commands run over OTG.

use rf_devices::error::{DeviceError, Result};
use rf_devices::transport::Transport;
use tauri::Wry;
use tauri_plugin_serialplugin::api::SerialPort;
use tauri_plugin_serialplugin::state::ClearBuffer;

/// The NanoVNA ignores the line rate over USB, but the CDC interface still
/// needs a valid line coding before it passes data.
const BAUD: u32 = 115_200;
const OPEN_TIMEOUT_MS: u64 = 3_000;

/// A USB device opened through Android's USB host API.
pub struct AndroidUsbTransport {
    serial: SerialPort<Wry>,
    path: String,
    /// True after the first binary frame. The plugin's text read returns as
    /// soon as bytes arrive, but decodes them as UTF-8, so binary frames need
    /// the byte-exact read. The text read also avoids the plugin's fill mode,
    /// which would wait for the whole buffer (or the timeout) on every short
    /// text reply.
    binary: bool,
}

/// The V2 family sends frames with control and high bytes; the H family sends
/// printable ASCII commands ending in `\r`.
fn looks_binary(data: &[u8]) -> bool {
    data.iter()
        .any(|b| (*b < 0x20 && !matches!(*b, b'\r' | b'\n' | b'\t')) || *b >= 0x7f)
}

impl std::fmt::Debug for AndroidUsbTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AndroidUsbTransport")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl AndroidUsbTransport {
    pub fn open(serial: SerialPort<Wry>, path: &str) -> Result<Self> {
        serial
            .open(
                path.to_string(),
                BAUD,
                None,
                None,
                None,
                None,
                Some(OPEN_TIMEOUT_MS),
            )
            .map_err(|e| {
                DeviceError::Transport(format!(
                    "Cannot open USB device {path}: {e}. Check the OTG cable, grant the USB \
                     permission prompt, and close any other app that uses the NanoVNA."
                ))
            })?;
        Ok(Self {
            serial,
            path: path.to_string(),
            binary: false,
        })
    }
}

impl Transport for AndroidUsbTransport {
    fn write_all(&mut self, data: &[u8]) -> Result<()> {
        if looks_binary(data) {
            self.binary = true;
        }
        self.serial
            .write_binary(self.path.clone(), data.to_vec())
            .map_err(|e| {
                DeviceError::Transport(format!("Write to USB device {} failed: {e}", self.path))
            })?;
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8], timeout_ms: u32) -> Result<usize> {
        if self.binary {
            let data = self
                .serial
                .read_binary(self.path.clone(), Some(timeout_ms as u64), Some(buf.len()))
                .map_err(|e| {
                    DeviceError::Transport(format!(
                        "Read from USB device {} failed: {e}",
                        self.path
                    ))
                })?;
            let n = data.len().min(buf.len());
            buf[..n].copy_from_slice(&data[..n]);
            return Ok(n);
        }
        // Text replies are ASCII. The text read returns each chunk as soon as
        // it arrives instead of waiting for a full buffer or the timeout.
        let text = self
            .serial
            .read(self.path.clone(), Some(timeout_ms as u64), Some(buf.len()))
            .map_err(|e| {
                DeviceError::Transport(format!("Read from USB device {} failed: {e}", self.path))
            })?;
        let bytes = text.as_bytes();
        let n = bytes.len().min(buf.len());
        buf[..n].copy_from_slice(&bytes[..n]);
        Ok(n)
    }

    fn flush_input(&mut self) -> Result<()> {
        self.serial
            .clear_buffer(self.path.clone(), ClearBuffer::Input)
            .map_err(|e| {
                DeviceError::Transport(format!("Cannot clear USB input {}: {e}", self.path))
            })
    }

    fn describe(&self) -> String {
        format!("USB OTG {}", self.path)
    }
}

impl Drop for AndroidUsbTransport {
    fn drop(&mut self) {
        let _ = self.serial.close(self.path.clone());
    }
}
