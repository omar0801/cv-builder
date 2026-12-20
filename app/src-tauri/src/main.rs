// CV Builder: the window. All the work is done by the Python helper (src/bridge.py),
// started here as a hidden child process and spoken to in JSON lines over stdin and stdout.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::Manager;
use tokio::sync::oneshot;

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>;

struct Helper {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    pending: Pending,
    next_id: AtomicU64,
}

const HELPER_DOWN: &str = "CV Builder's helper stopped. Restart the app to carry on.";

/// Where the helper is: a bundled helper next to the app, or `python -m src.bridge` for development.
fn helper_command(app_dir: &PathBuf) -> Command {
    let exe = if cfg!(windows) { "cvbuilder-helper.exe" } else { "cvbuilder-helper" };
    let bundled = app_dir.join("helper").join(exe);
    let mut cmd = if bundled.exists() {
        Command::new(bundled)
    } else {
        // Development: CVB_PYTHON is the interpreter, CVB_ROOT the repository.
        let python = std::env::var("CVB_PYTHON").unwrap_or_else(|_| "python".into());
        let mut c = Command::new(python);
        c.args(["-m", "src.bridge"]);
        if let Ok(root) = std::env::var("CVB_ROOT") {
            c.current_dir(root);
        }
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashes up
    }
    cmd.env("PYTHONIOENCODING", "utf-8");
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
    cmd
}

fn start_helper(app_dir: PathBuf) -> std::io::Result<Helper> {
    let mut child = helper_command(&app_dir).spawn()?;
    let stdin = child.stdin.take().expect("helper stdin");
    let stdout = child.stdout.take().expect("helper stdout");
    let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
    let reader_pending = pending.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
            if let Some(id) = msg.get("id").and_then(Value::as_u64) {
                if let Some(tx) = reader_pending.lock().unwrap().remove(&id) {
                    let _ = tx.send(msg);
                }
            }
        }
        // The helper has gone: fail everything still waiting so no screen hangs.
        for (_, tx) in reader_pending.lock().unwrap().drain() {
            let _ = tx.send(json!({"ok": false, "error": HELPER_DOWN}));
        }
    });
    Ok(Helper { child: Mutex::new(child), stdin: Mutex::new(stdin), pending, next_id: AtomicU64::new(1) })
}

/// The one command the page calls: forward {cmd, args} to the helper and return its reply.
#[tauri::command]
async fn py(state: tauri::State<'_, Helper>, cmd: String, args: Value) -> Result<Value, ()> {
    let id = state.next_id.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    state.pending.lock().unwrap().insert(id, tx);
    let line = json!({"id": id, "cmd": cmd, "args": args}).to_string() + "\n";
    let written = {
        let mut stdin = state.stdin.lock().unwrap();
        stdin.write_all(line.as_bytes()).and_then(|_| stdin.flush())
    };
    if written.is_err() {
        state.pending.lock().unwrap().remove(&id);
        return Ok(json!({"ok": false, "error": HELPER_DOWN}));
    }
    Ok(rx.await.unwrap_or_else(|_| json!({"ok": false, "error": HELPER_DOWN})))
}

fn main() {
    let builder = tauri::Builder::default();
    // Windows 11: hovering our maximise button shows the Snap Layouts flyout.
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_snap_layout::init().button_id("win-max").build());
    builder
        .setup(|app| {
            let app_dir = std::env::current_exe()?.parent().map(PathBuf::from).unwrap_or_default();
            let helper = start_helper(app_dir).map_err(|e| format!("Could not start CV Builder's helper: {e}"))?;
            app.manage(helper);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![py])
        .build(tauri::generate_context!())
        .expect("CV Builder could not start")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(h) = app.try_state::<Helper>() {
                    let _ = h.child.lock().unwrap().kill();
                }
            }
        });
}
