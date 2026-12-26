//! settings.json in the data folder. The API key is never here: it lives in the system keychain.

use serde_json::{json, Map, Value};

use crate::{io_err, paths, write_safely, Result};

/// Model choices, best first: id, name, and what to say of it, with a rough cost.
pub const AI_MODELS: [(&str, &str, &str); 3] = [
    ("claude-opus-5-5", "Opus 5.5", "The best writing. About $0.10 per application."),
    ("claude-sonnet-5-5", "Sonnet 5.5", "Good writing at half the price. About $0.05 per application."),
    ("claude-haiku-5-5", "Haiku 5.5", "The cheapest, with simpler writing. Under $0.01 per application."),
];

/// The AI chats the free route offers: id, name, and where a new chat starts. "other" is any
/// other one. Free Copilot is not named: it takes far shorter messages than our prompts.
pub const CHATS: [(&str, &str, &str); 4] = [
    ("claude", "Claude", "https://claude.ai/new"),
    ("chatgpt", "ChatGPT", "https://chatgpt.com/"),
    ("gemini", "Gemini", "https://gemini.google.com/app"),
    ("other", "Another", ""),
];

/// The chat chosen for the free route, or Claude.
pub fn chat() -> &'static str {
    let saved = load();
    let id = saved.get("chat").and_then(Value::as_str).unwrap_or("");
    CHATS.iter().find(|(c, ..)| *c == id).unwrap_or(&CHATS[0]).0
}

pub fn chats_json() -> Value {
    CHATS.iter().map(|(id, name, url)| json!({"id": id, "name": name, "site": url.trim_start_matches("https://").split('/').next()})).collect()
}

pub const DEFAULT_MODEL: &str = "claude-opus-5-5";

pub fn load() -> Map<String, Value> {
    std::fs::read_to_string(paths::data_root().join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn offered(model: &str) -> bool {
    AI_MODELS.iter().any(|(id, ..)| *id == model)
}

/// The chosen model, or the default when none is saved or it is no longer offered.
pub fn ai_model() -> String {
    load()
        .get("ai_model")
        .and_then(Value::as_str)
        .filter(|m| offered(m))
        .unwrap_or(DEFAULT_MODEL)
        .to_string()
}

/// The CV template chosen in setup (an id from compose::TEMPLATES).
pub fn template() -> String {
    load().get("template").and_then(Value::as_str).unwrap_or("classic").to_string()
}

/// Store one setting, keeping the others.
pub fn save(key: &str, value: Value) -> Result<()> {
    let mut all = load();
    all.insert(key.to_string(), value);
    let root = paths::data_root();
    std::fs::create_dir_all(&root).map_err(io_err("Could not save your settings"))?;
    write_safely(&root.join("settings.json"), serde_json::to_string_pretty(&all).unwrap()).map_err(io_err("Could not save your settings"))
}

pub fn models_json() -> Value {
    AI_MODELS.iter().map(|(id, name, about)| json!({"id": id, "name": name, "about": about})).collect()
}
