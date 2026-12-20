//! settings.json in the data folder. The API key is never here: it lives in the system keychain.

use serde_json::{Map, Value};

use crate::{io_err, paths, Result};

/// Model choices, best first, with a rough cost per application.
pub const AI_MODELS: [(&str, &str); 3] = [
    ("claude-opus-5-5", "Claude Opus 5.5 (best writing, about $0.10 per application)"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5 (about $0.05 per application)"),
    ("claude-haiku-5-5", "Claude Haiku 5.5 (cheapest, under $0.01 per application)"),
];

pub const DEFAULT_MODEL: &str = "claude-opus-5-5";

pub fn load() -> Map<String, Value> {
    std::fs::read_to_string(paths::data_root().join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// The chosen model, or the default when none is saved or it is no longer offered.
pub fn ai_model() -> String {
    load()
        .get("ai_model")
        .and_then(Value::as_str)
        .filter(|m| AI_MODELS.iter().any(|(id, _)| id == m))
        .unwrap_or(DEFAULT_MODEL)
        .to_string()
}

/// The CV template chosen in setup (an id from compose::TEMPLATES).
pub fn template() -> String {
    load().get("template").and_then(Value::as_str).unwrap_or("classic").to_string()
}

/// Store one setting, keeping the others (written to a .tmp file first, then moved into place).
pub fn save(key: &str, value: Value) -> Result<()> {
    let mut all = load();
    all.insert(key.to_string(), value);
    let root = paths::data_root();
    std::fs::create_dir_all(&root).map_err(io_err("Could not save your settings"))?;
    let tmp = root.join("settings.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&all).unwrap()).map_err(io_err("Could not save your settings"))?;
    std::fs::rename(&tmp, root.join("settings.json")).map_err(io_err("Could not save your settings"))
}

pub fn models_json() -> Value {
    Value::Object(AI_MODELS.iter().map(|(id, label)| (id.to_string(), Value::from(*label))).collect())
}
