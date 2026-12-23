// CV Builder: the window. The page calls one command, `call`, which runs in the back end
// (src/lib.rs and its modules) and answers {ok, data} or {ok: false, error}.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod backdrop;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Whether the page holds work that is not saved yet, as it last said. Quitting a Mac app asks
/// the app, not its window, so the answer has to be here.
static UNSAVED: AtomicBool = AtomicBool::new(false);

/// The one command the page calls. Updates and unsaved work are handled here, as they belong to
/// the window's app; everything else goes to the back end.
#[tauri::command]
async fn call(app: AppHandle, cmd: String, args: Value) -> Value {
    let out = match cmd.as_str() {
        "unsaved" => {
            UNSAVED.store(args["on"] == true, Ordering::Relaxed);
            Ok(Value::Null)
        }
        #[cfg(windows)]
        "glass" => {
            let n = |k: &str| args[k].as_f64().unwrap_or(0.0).round() as i32;
            let (panel, dark) = ([n("x"), n("y"), n("w"), n("below")], args["dark"] == true);
            if let Some(window) = app.get_webview_window("main") {
                let w = window.clone();
                let _ = window.run_on_main_thread(move || {
                    if let Ok(hwnd) = w.hwnd() {
                        backdrop::update(hwnd.0, panel, dark);
                    }
                });
            }
            Ok(json!(backdrop::exists()))
        }
        "update_check" => update_check(&app).await,
        "update_download" => update_download(&app).await,
        "update_install" => update_install(&app),
        _ => cv_builder::commands::handle(&cmd, args).await.map_err(|e| e.0),
    };
    match out {
        Ok(data) => json!({"ok": true, "data": data}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// An update found by update_check, waiting for the user to choose to install it, and its file
/// once downloaded.
#[derive(Default)]
struct PendingUpdate(Mutex<Option<(Update, Option<Vec<u8>>)>>);

/// Ask GitHub for a newer release (the endpoint and public key are in tauri.conf.json).
/// Answers {version} or null. Development builds never update.
async fn update_check(app: &AppHandle) -> Result<Value, String> {
    if cfg!(debug_assertions) {
        return Ok(Value::Null);
    }
    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = tokio::time::timeout(Duration::from_secs(20), updater.check())
        .await
        .map_err(|_| "GitHub did not answer.".to_string())?
        .map_err(|e| format!("Could not check for updates: {e}"))?;
    let info = update.as_ref().map(|u| json!({"version": u.version}));
    *app.state::<PendingUpdate>().0.lock().unwrap() = update.map(|u| (u, None));
    Ok(info.unwrap_or(Value::Null))
}

/// Download the waiting update. Separate from installing it, so the page can look once more for
/// unsaved work in between. Gives up when nothing has arrived for 30 seconds.
async fn update_download(app: &AppHandle) -> Result<Value, String> {
    let update = app.state::<PendingUpdate>().0.lock().unwrap().as_ref().map(|(u, _)| u.clone()).ok_or("No update is waiting.")?;
    let heard = Mutex::new(Instant::now());
    let silence = async {
        while heard.lock().unwrap().elapsed() < Duration::from_secs(30) {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    };
    let bytes = tokio::select! {
        got = update.download(|_, _| *heard.lock().unwrap() = Instant::now(), || {}) => got.map_err(|e| format!("The update could not be downloaded: {e}"))?,
        () = silence => return Err("The download stopped.".into()),
    };
    *app.state::<PendingUpdate>().0.lock().unwrap() = Some((update, Some(bytes)));
    Ok(Value::Null)
}

/// Check the downloaded update's signature, install it and restart. On Windows the installer
/// takes over and reopens the app itself.
fn update_install(app: &AppHandle) -> Result<Value, String> {
    let waiting = app.state::<PendingUpdate>().0.lock().unwrap().take();
    let Some((update, Some(bytes))) = waiting else { return Err("No update is waiting.".into()) };
    update.install(bytes).map_err(|e| format!("The update could not be installed: {e}"))?;
    app.restart();
}

/// An empty toolbar on the Mac window. macOS gives windows with one the rounder corners, larger
/// window buttons and 52px top row of its own apps, such as System Settings.
#[cfg(target_os = "macos")]
mod mac {
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{class, msg_send, rc::Retained, sel, MainThreadMarker};
    use objc2_app_kit::{
        NSTitlebarSeparatorStyle, NSToolbar, NSWindow, NSWindowDidExitFullScreenNotification, NSWindowToolbarStyle,
        NSWindowWillEnterFullScreenNotification,
    };
    use objc2_foundation::{NSNotification, NSNotificationCenter};
    use tauri::Manager;

    static APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

    /// Cmd+Q, Quit in the menu or the Dock, and logging out end the app without closing its
    /// window, so its question about unsaved work never came up. With unsaved work, quitting
    /// now closes the window instead, which asks.
    extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: &AnyObject) -> usize {
        const CANCEL: usize = 0;
        const NOW: usize = 1;
        if !super::UNSAVED.load(std::sync::atomic::Ordering::Relaxed) {
            return NOW;
        }
        let Some(window) = APP.get().and_then(|app| app.get_webview_window("main")) else { return NOW };
        let _ = window.unminimize();
        let _ = window.set_focus();
        if window.close().is_ok() { CANCEL } else { NOW }
    }

    pub fn ask_before_quitting(app: &tauri::AppHandle) {
        let _ = APP.set(app.clone());
        // SAFETY: on the main thread, with the live application and its delegate. The method has
        // the signature AppKit documents for applicationShouldTerminate:, which Tauri's delegate
        // does not have itself. Setting the delegate again makes AppKit notice the new method.
        unsafe {
            let ns_app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let delegate: *mut AnyObject = msg_send![ns_app, delegate];
            let Some(object) = delegate.as_ref() else { return };
            let imp: extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize = should_terminate;
            objc2::ffi::class_addMethod(
                (object.class() as *const AnyClass).cast_mut(),
                sel!(applicationShouldTerminate:),
                std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize, Imp>(imp),
                c"Q@:@".as_ptr(),
            );
            let _: () = msg_send![ns_app, setDelegate: delegate];
        }
    }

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
            #[cfg(windows)]
            if let Some(hwnd) = _app.get_webview_window("main").and_then(|w| w.hwnd().ok()) {
                backdrop::guard_closing(hwnd.0);
                backdrop::create(hwnd.0);
            }
            #[cfg(target_os = "macos")]
            mac::ask_before_quitting(_app.handle());
            #[cfg(target_os = "macos")]
            if let Some(window) = _app.get_webview_window("main") {
                mac::add_toolbar(&window);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("CV Builder could not start");
}
