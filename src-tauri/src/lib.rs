//! RF Workbench desktop shell.
//!
//! The Rust side owns the RF engine, the instrument adapters and the files. The
//! web UI only presents data and calls the typed commands in [`commands`].

mod commands;
mod state;
mod storage;

use state::SharedAppState;
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(SharedAppState::default())
        .setup(|app| {
            if let Ok(dir) = app.path().app_data_dir() {
                let _ = std::fs::create_dir_all(&dir);
                if let Some(state) = app.try_state::<SharedAppState>() {
                    if let Ok(mut st) = state.0.lock() {
                        st.cores = storage::load_json(&dir.join("cores.json"));
                        st.inventory = storage::load_json(&dir.join("inventory.json"));
                        st.log(
                            "info",
                            format!("RF Workbench {} started.", env!("CARGO_PKG_VERSION")),
                        );
                    }
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::app_log,
            commands::device_log,
            commands::synthesize,
            commands::estimated_order,
            commands::realize_design,
            commands::simulate,
            commands::simulate_response,
            commands::metrics_for,
            commands::analyze_design,
            commands::power_analysis,
            commands::compare,
            commands::tune,
            commands::list_ports,
            commands::connect,
            commands::disconnect,
            commands::device_info,
            commands::calibration_status,
            commands::calibrate,
            commands::acquire,
            commands::import_touchstone,
            commands::export_touchstone,
            commands::save_project,
            commands::load_project,
            commands::write_export,
            commands::read_import,
            commands::list_cores,
            commands::save_core,
            commands::delete_core,
            commands::list_inventory,
            commands::save_inventory_item,
            commands::delete_inventory_item,
            commands::list_capacitors,
            commands::design_inductor,
            commands::design_air_core,
            commands::list_bands,
            commands::load_libraries,
            commands::touchstone_summary
        ])
        .run(tauri::generate_context!())
        .expect("RF Workbench failed to start");
}
