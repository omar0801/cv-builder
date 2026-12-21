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
    // `--self-test`: check this build can typeset and read a CV, write self-test.txt in the
    // current folder (a Windows app has no console) and exit 0 or 1. Used by the release build.
    if std::env::args().any(|a| a == "--self-test") {
        let (text, code) = match cv_builder::selftest::run() {
            Ok(log) => (log, 0),
            Err(e) => (format!("FAILED: {e}"), 1),
        };
        println!("{text}");
        let _ = std::fs::write("self-test.txt", format!("{text}\n"));
        std::process::exit(code);
    }
    let builder = tauri::Builder::default();
    // Windows 11: hovering our maximise button shows the Snap Layouts flyout.
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_snap_layout::init().button_id("win-max").build());
    builder
        .invoke_handler(tauri::generate_handler![call])
        .run(tauri::generate_context!())
        .expect("CV Builder could not start");
}
