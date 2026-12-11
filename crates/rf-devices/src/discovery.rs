//! Serial port discovery.
//!
//! USB IDs are hints, not proof. `0483:5740` is the STM32 virtual COM port, and
//! it is used by the NanoVNA-H/H4/F **and** by many other STM32 devices
//! (tinySA, ArduPilot boards). The protocol probe decides what the device is;
//! this module only helps the user find the right port.

use serde::{Deserialize, Serialize};

use crate::ProtocolChoice;

/// A serial port offered to the user.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PortInfo {
    pub path: String,
    pub label: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub serial_number: Option<String>,
    /// A known device name, if the USB ID is recognised.
    pub known_model: Option<String>,
    /// Suggested protocol; auto-detection is the default.
    pub protocol: ProtocolChoice,
    pub note: String,
}

/// Recognise a USB ID.
pub fn identify_usb(vid: u16, pid: u16) -> Option<(&'static str, ProtocolChoice, &'static str)> {
    match (vid, pid) {
        (0x0483, 0x5740) => Some((
            "NanoVNA-H / -H4 / -F (STM32 virtual COM port)",
            ProtocolChoice::Auto,
            "This USB ID is also used by other STM32 instruments such as the tinySA. \
             The protocol probe confirms the model.",
        )),
        (0x04b4, 0x0008) => Some((
            "NanoVNA V2 / S-A-A-2",
            ProtocolChoice::V2,
            "Cypress-based V2 family. The binary protocol applies.",
        )),
        (0x16c0, 0x0483) => Some((
            "AVNA (Teensy)",
            ProtocolChoice::Auto,
            "Not a NanoVNA. Compatibility is not claimed.",
        )),
        _ => None,
    }
}

/// List serial ports. When the serial feature is disabled this returns an empty
/// list with no error, and the UI offers manual entry instead.
pub fn list_ports() -> Vec<PortInfo> {
    #[cfg(feature = "serial")]
    {
        match serialport::available_ports() {
            Ok(ports) => {
                let mut out: Vec<PortInfo> = ports
                    .into_iter()
                    .map(|p| match &p.port_type {
                        serialport::SerialPortType::UsbPort(usb) => {
                            let known = identify_usb(usb.vid, usb.pid);
                            PortInfo {
                                path: p.port_name.clone(),
                                label: format!(
                                    "{}{}",
                                    p.port_name,
                                    usb.product
                                        .as_ref()
                                        .map(|s| format!(" - {s}"))
                                        .unwrap_or_default()
                                ),
                                vid: Some(usb.vid),
                                pid: Some(usb.pid),
                                serial_number: usb.serial_number.clone(),
                                known_model: known.map(|k| k.0.to_string()),
                                protocol: known.map(|k| k.1).unwrap_or(ProtocolChoice::Auto),
                                note: known.map(|k| k.2.to_string()).unwrap_or_else(|| {
                                    "Not a recognised NanoVNA USB ID. Select it manually only \
                                         if you know the instrument is a NanoVNA."
                                        .into()
                                }),
                            }
                        }
                        _ => PortInfo {
                            path: p.port_name.clone(),
                            label: p.port_name.clone(),
                            vid: None,
                            pid: None,
                            serial_number: None,
                            known_model: None,
                            protocol: ProtocolChoice::Auto,
                            note: "Not a USB device; cannot be identified from its USB ID.".into(),
                        },
                    })
                    .collect();
                out.sort_by(|a, b| {
                    b.known_model
                        .is_some()
                        .cmp(&a.known_model.is_some())
                        .then_with(|| a.path.cmp(&b.path))
                });
                out
            }
            Err(_) => Vec::new(),
        }
    }
    #[cfg(not(feature = "serial"))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_ids_are_recognised() {
        assert_eq!(
            identify_usb(0x0483, 0x5740).unwrap().1,
            ProtocolChoice::Auto
        );
        assert_eq!(identify_usb(0x04b4, 0x0008).unwrap().1, ProtocolChoice::V2);
        assert!(identify_usb(0x1234, 0x5678).is_none());
    }

    #[test]
    fn listing_never_panics() {
        let ports = list_ports();
        for p in ports {
            assert!(!p.path.is_empty());
        }
    }
}
