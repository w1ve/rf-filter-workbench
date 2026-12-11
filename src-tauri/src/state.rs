use std::sync::{Arc, Mutex};

use rf_core::inventory::{CoreLibrary, Inventory};
use rf_devices::transport::LogLine;
use rf_devices::{DeviceInfo, NanoVnaDevice};
use serde::Serialize;

/// One line of the application log shown in Diagnostics.
#[derive(Clone, Debug, Serialize)]
pub struct LogEntry {
    pub at: u64,
    pub level: String,
    pub message: String,
}

/// Everything the command layer needs to remember between calls.
pub struct AppState {
    pub device: Option<Box<dyn NanoVnaDevice>>,
    pub device_info: Option<DeviceInfo>,
    pub device_log: Arc<Mutex<Vec<LogLine>>>,
    pub app_log: Vec<LogEntry>,
    pub cores: CoreLibrary,
    pub inventory: Inventory,

    pub connected_label: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            device: None,
            device_info: None,
            device_log: Arc::new(Mutex::new(Vec::new())),
            app_log: Vec::new(),
            cores: CoreLibrary::default(),
            inventory: Inventory::default(),
            connected_label: None,
        }
    }
}

impl AppState {
    pub fn log(&mut self, level: &str, message: impl Into<String>) {
        self.app_log.push(LogEntry {
            at: rf_core::project::now_unix(),
            level: level.to_string(),
            message: message.into(),
        });
        if self.app_log.len() > 1000 {
            self.app_log.drain(0..200);
        }
    }

    pub fn disconnect(&mut self) {
        self.device = None;
        self.device_info = None;
        self.connected_label = None;
    }
}

/// Tauri managed state wrapper. `Mutex` keeps the device and project in one
/// place; commands hold it briefly and never across an await point.
pub struct SharedAppState(pub Mutex<AppState>);

impl Default for SharedAppState {
    fn default() -> Self {
        Self(Mutex::new(AppState::default()))
    }
}
