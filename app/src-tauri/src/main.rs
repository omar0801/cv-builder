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

/// An empty toolbar on the Mac window. macOS gives windows with one the rounder corners, larger
/// window buttons and 52px top row of its own apps, such as System Settings.
#[cfg(target_os = "macos")]
mod mac {
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2::{rc::Retained, MainThreadMarker};
    use objc2_app_kit::{
        NSTitlebarSeparatorStyle, NSToolbar, NSWindow, NSWindowDidExitFullScreenNotification, NSWindowToolbarStyle,
        NSWindowWillEnterFullScreenNotification,
    };
    use objc2_foundation::{NSNotification, NSNotificationCenter};

    pub fn add_toolbar(window: &tauri::WebviewWindow) {
        let (Some(mtm), Ok(ptr)) = (MainThreadMarker::new(), window.ns_window()) else { return };
        // SAFETY: Tauri answers its live NSWindow, and this is the main thread.
        let Some(win) = (unsafe { Retained::retain(ptr.cast::<NSWindow>()) }) else { return };
        win.setToolbarStyle(NSWindowToolbarStyle::Unified);
        win.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
        win.setToolbar(Some(&NSToolbar::new(mtm)));

        // In full screen a toolbar is an empty bar over the page, so it goes for that time. It comes
        // back only once the window has finished leaving: during the animation macOS crashes.
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: AppKit posts both on the main thread. The window lives as long as the app, so the
        // observers are never removed and the blocks may hold on to it.
        unsafe {
            let w = win.clone();
            let enter = RcBlock::new(move |_: NonNull<NSNotification>| w.setToolbar(None));
            center.addObserverForName_object_queue_usingBlock(Some(NSWindowWillEnterFullScreenNotification), Some(&win), None, &enter);
            let w = win.clone();
            let exit = RcBlock::new(move |_: NonNull<NSNotification>| {
                if let Some(mtm) = MainThreadMarker::new() {
                    w.setToolbar(Some(&NSToolbar::new(mtm)));
                }
            });
            center.addObserverForName_object_queue_usingBlock(Some(NSWindowDidExitFullScreenNotification), Some(&win), None, &exit);
        }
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
        .manage(PendingUpdate::default())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![call])
        .setup(|_app| {
            #[cfg(target_os = "macos")]
            if let Some(window) = _app.get_webview_window("main") {
                mac::add_toolbar(&window);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("CV Builder could not start");
}
