// CV Builder: the window. The page calls one command, `call`, which runs in the back end
// (src/lib.rs and its modules) and answers {ok, data} or {ok: false, error}.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Mutex;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// The one command the page calls. Updates are handled here, as they need the window's app;
/// everything else goes to the back end.
#[tauri::command]
async fn call(app: AppHandle, cmd: String, args: Value) -> Value {
    let out = match cmd.as_str() {
        "update_check" => update_check(&app).await,
        "update_install" => update_install(&app).await,
        _ => cv_builder::commands::handle(&cmd, args).await.map_err(|e| e.0),
    };
    match out {
        Ok(data) => json!({"ok": true, "data": data}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// An update found by update_check, waiting for the user to choose to install it.
#[derive(Default)]
struct PendingUpdate(Mutex<Option<Update>>);

/// Ask GitHub for a newer release (the endpoint and public key are in tauri.conf.json).
/// Answers {version} or null. Development builds never update.
async fn update_check(app: &AppHandle) -> Result<Value, String> {
    if cfg!(debug_assertions) {
        return Ok(Value::Null);
    }
    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| format!("Could not check for updates: {e}"))?;
    let info = update.as_ref().map(|u| json!({"version": u.version}));
    *app.state::<PendingUpdate>().0.lock().unwrap() = update;
    Ok(info.unwrap_or(Value::Null))
}

/// Download the waiting update, check its signature, install it and restart. On Windows the
/// installer takes over and reopens the app itself.
async fn update_install(app: &AppHandle) -> Result<Value, String> {
    let update = app.state::<PendingUpdate>().0.lock().unwrap().take().ok_or("No update is waiting.")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("The update could not be installed: {e}"))?;
    app.restart();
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
        .manage(PendingUpdate::default())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![call])
        .run(tauri::generate_context!())
        .expect("CV Builder could not start");
}
