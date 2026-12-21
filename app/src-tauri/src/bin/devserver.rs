//! Run the window's pages in any browser, against the real back end, without Tauri.
//!
//!     cargo run --features devserver --bin devserver [port]      then open http://127.0.0.1:5180/
//!     http://127.0.0.1:5180/?demo=review     a step filled with sample data (Priya Shah, a nurse)
//!
//! For development and screenshots only. Data goes to CVB_ROOT (the repository by default).

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use tiny_http::{Header, Method, Response, Server};

fn content_type(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "woff2" => "font/woff2",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn main() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    if std::env::var_os("CVB_ROOT").is_none() {
        std::env::set_var("CVB_ROOT", &repo);
    }
    // The screens from CVB_ROOT (the repository), so edits show on reload without a rebuild.
    let ui = cv_builder::paths::dev_root().unwrap_or(repo).join("app").join("ui");
    let port: u16 = std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(5180);
    let server = Server::http(("127.0.0.1", port)).expect("could not start the dev server");
    let runtime = tokio::runtime::Runtime::new().unwrap();
    println!("CV Builder dev server on http://127.0.0.1:{port}/");
    for mut req in server.incoming_requests() {
        let ui = ui.clone();
        let handle = runtime.handle().clone();
        std::thread::spawn(move || {
            let no_store = Header::from_bytes("Cache-Control", "no-store").unwrap();
            if req.method() == &Method::Post && req.url() == "/api" {
                // Only this server's own page may call the back end: a JSON content type means a
                // cross-site request needs a preflight this server never grants, and a foreign
                // Origin is refused outright.
                let header = |name: &'static str| req.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string());
                let json_body = header("Content-Type").is_some_and(|v| v.starts_with("application/json"));
                let own = [format!("http://127.0.0.1:{port}"), format!("http://localhost:{port}")];
                let origin_ok = header("Origin").is_none_or(|o| own.contains(&o));
                if !json_body || !origin_ok {
                    let _ = req.respond(Response::from_string("Forbidden").with_status_code(403));
                    return;
                }
                let mut body = String::new();
                let _ = req.as_reader().read_to_string(&mut body);
                let call: Value = serde_json::from_str(&body).unwrap_or(json!({}));
                let cmd = call["cmd"].as_str().unwrap_or("").to_string();
                let args = call.get("args").cloned().unwrap_or(json!({}));
                let reply = if cmd == "demo_state" {
                    let step = args["step"].as_str().unwrap_or("").to_string();
                    json!({"ok": true, "data": cv_builder::demo::demo_state(&step)})
                } else {
                    match handle.block_on(cv_builder::commands::handle(&cmd, args)) {
                        Ok(data) => json!({"ok": true, "data": data}),
                        Err(e) => json!({"ok": false, "error": e.0}),
                    }
                };
                let resp = Response::from_string(reply.to_string())
                    .with_header(Header::from_bytes("Content-Type", "application/json").unwrap())
                    .with_header(no_store);
                let _ = req.respond(resp);
                return;
            }
            let path = req.url().split('?').next().unwrap_or("/").trim_start_matches('/').to_string();
            let path = if path.is_empty() { "index.html".to_string() } else { path };
            let file = ui.join(&path);
            let inside = file.canonicalize().ok().zip(ui.canonicalize().ok()).is_some_and(|(f, u)| f.starts_with(u));
            match std::fs::read(&file) {
                Ok(bytes) if inside => {
                    let ct = Header::from_bytes("Content-Type", content_type(&file)).unwrap();
                    let _ = req.respond(Response::from_data(bytes).with_header(ct).with_header(no_store));
                }
                _ => {
                    let _ = req.respond(Response::from_string("Not found").with_status_code(404));
                }
            }
        });
    }
}
