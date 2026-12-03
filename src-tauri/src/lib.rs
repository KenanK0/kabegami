//! Kabegami's desktop app: wires the engine (`kabegami-core`) and the platform layer
//! (`kabegami-desktop`) to the tray, the windows and the scheduler. For now it only opens the
//! main window; the tray, scheduler and palette arrive in steps 3 and 4 of the plan.

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .run(tauri::generate_context!())
        .expect("error while running Kabegami");
}
