// CV Builder: the window. The page calls one command, `call`, which runs in the back end
// (src/lib.rs and its modules) and answers {ok, data} or {ok: false, error}.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::{json, Value};

/// The one command the page calls.
#[tauri::command]
async fn call(cmd: String, args: Value) -> Value {
    match cv_builder::commands::handle(&cmd, args).await {
        Ok(data) => json!({"ok": true, "data": data}),
        Err(e) => json!({"ok": false, "error": e.0}),
    }
}

fn main() {
    let builder = tauri::Builder::default();
    // Windows 11: hovering our maximise button shows the Snap Layouts flyout.
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_snap_layout::init().button_id("win-max").build());
    builder
        .invoke_handler(tauri::generate_handler![call])
        .run(tauri::generate_context!())
        .expect("CV Builder could not start");
}
