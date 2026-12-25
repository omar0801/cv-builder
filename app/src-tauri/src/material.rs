//! The user's material: everything they have done, from which each CV is picked.
//!
//! One JSON file, material.json, in the data folder: details, work experience with achievements,
//! education, optional projects and volunteering, and lists of skills, certifications,
//! languages, awards, publications and interests. Kept as JSON values so the page and this file agree on one shape.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::{io_err, paths, write_safely, Result};

pub const SECTIONS: [&str; 4] = ["experience", "education", "projects", "volunteering"];
pub const LISTS: [&str; 6] = ["skills", "certifications", "languages", "awards", "publications", "interests"];
pub const DETAIL_KEYS: [&str; 5] = ["name", "email", "phone", "location", "links"];

pub fn empty() -> Value {
    let mut m = Map::new();
    m.insert("version".into(), json!(1));
    m.insert(
        "details".into(),
        Value::Object(DETAIL_KEYS.iter().map(|k| (k.to_string(), if *k == "links" { json!([]) } else { json!("") })).collect()),
    );
    for k in SECTIONS.iter().chain(LISTS.iter()) {
        m.insert(k.to_string(), json!([]));
    }
    m.insert("skill_groups".into(), json!({})); // skill -> the group it is listed under, such as "Languages"
    m.insert("flags".into(), json!([]));
    Value::Object(m)
}

pub fn material_file(root: &Path) -> PathBuf {
    root.join("material.json")
}

/// Any value as trimmed text with runs of whitespace collapsed.
pub fn text(v: Option<&Value>) -> String {
    let raw = match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(true)) => "True".into(),
        _ => String::new(),
    };
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..8].to_string()
}

fn texts(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().map(|x| text(Some(x))).filter(|t| !t.is_empty()).collect())
        .unwrap_or_default()
}

/// A clean copy: known keys only, strings trimmed, empty items dropped, every item with an id.
pub fn normalise(data: &Value) -> Value {
    let mut out = empty();
    let Some(data) = data.as_object() else { return out };
    let o = out.as_object_mut().unwrap();
    let det = data.get("details").and_then(Value::as_object);
    let details = o["details"].as_object_mut().unwrap();
    for k in DETAIL_KEYS {
        let v = det.and_then(|d| d.get(k));
        details[k] = if k == "links" { json!(texts(v)) } else { json!(text(v)) };
    }
    details.insert("relocate".into(), json!(det.and_then(|d| d.get("relocate")).and_then(Value::as_bool).unwrap_or(false)));
    for sec in SECTIONS {
        let items = data.get(sec).and_then(Value::as_array).cloned().unwrap_or_default();
        let list = o[sec].as_array_mut().unwrap();
        for item in items {
            let Some(item) = item.as_object() else { continue };
            let mut clean = Map::new();
            for (k, v) in item {
                if k != "id" && k != "achievements" && !v.is_array() && !v.is_object() {
                    clean.insert(k.clone(), json!(text(Some(v))));
                }
            }
            let achievements = texts(item.get("achievements"));
            let has_content = !achievements.is_empty() || clean.values().any(|v| v.as_str().is_some_and(|s| !s.is_empty()));
            clean.insert("achievements".into(), json!(achievements));
            let id = text(item.get("id"));
            clean.insert("id".into(), json!(if id.is_empty() { new_id() } else { id }));
            if has_content {
                list.push(Value::Object(clean));
            }
        }
    }
    for lst in LISTS {
        let mut seen = std::collections::HashSet::new();
        let list = o[lst].as_array_mut().unwrap();
        for t in texts(data.get(lst)) {
            if seen.insert(t.to_lowercase()) {
                list.push(json!(t));
            }
        }
    }
    let groups: Map<String, Value> = data.get("skill_groups").and_then(Value::as_object).into_iter().flatten()
        .map(|(k, v)| (text(Some(&json!(k))), json!(text(Some(v)))))
        .filter(|(k, v)| v != "" && o["skills"].as_array().unwrap().iter().any(|x| x == k)).collect();
    o.insert("skill_groups".into(), Value::Object(groups));
    let flags = o["flags"].as_array_mut().unwrap();
    for f in data.get("flags").and_then(Value::as_array).into_iter().flatten() {
        let message = text(f.get("message"));
        if f.is_object() && !message.is_empty() {
            flags.push(json!({"where": text(f.get("where")), "message": message}));
        }
    }
    out
}

/// The saved material in `root`, or None when Setup has not been done or the file cannot be read (see `damaged_in`).
pub fn load_from(root: &Path) -> Option<Value> {
    let s = std::fs::read_to_string(material_file(root)).ok()?;
    serde_json::from_str::<Value>(&s).ok().filter(Value::is_object).map(|v| normalise(&v))
}

/// Whether there is a material file that cannot be read: damaged, empty, or held by another program.
/// It must not pass for a first start, whose Setup would then replace it.
pub fn damaged_in(root: &Path) -> bool {
    material_file(root).exists() && load_from(root).is_none()
}

pub fn damaged() -> bool {
    damaged_in(&paths::data_root())
}

pub fn load() -> Option<Value> {
    load_from(&paths::data_root())
}

/// Save the material whole or not at all. A file that could not be read is kept beside it.
pub fn save_to(root: &Path, data: &Value) -> Result<Value> {
    let data = normalise(data);
    std::fs::create_dir_all(root).map_err(io_err("Could not create your CV Builder folder"))?;
    let file = material_file(root);
    if damaged_in(root) {
        std::fs::rename(&file, paths::free_name(&root.join("material-damaged.json"))).map_err(io_err("Could not keep the file that could not be read"))?;
    }
    let body = serde_json::to_string_pretty(&data).expect("material is JSON");
    write_safely(&file, body).map_err(io_err("Could not save your material"))?;
    Ok(data)
}

pub fn save(data: &Value) -> Result<Value> {
    save_to(&paths::data_root(), data)
}

fn arr<'a>(m: &'a Value, key: &str) -> &'a [Value] {
    m.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

pub fn counts(m: &Value) -> Value {
    let achievements: usize = SECTIONS.iter().flat_map(|s| arr(m, s)).map(|i| arr(i, "achievements").len()).sum();
    json!({"roles": arr(m, "experience").len(), "achievements": achievements,
           "skills": arr(m, "skills").len(), "flags": arr(m, "flags").len()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_and_gives_ids() {
        let m = normalise(&json!({
            "details": {"name": "  Priya   Shah ", "links": ["", "linkedin.com/in/x"]},
            "experience": [{"title": "Staff Nurse", "organisation": "NH", "achievements": ["a", " ", "b"]},
                           {"title": "", "organisation": "", "achievements": []}],
            "skills": ["IV", "iv", " SystmOne "], "flags": [{"where": "x", "message": ""}, {"message": "check"}],
            "unknown": 1,
        }));
        assert_eq!(m["details"]["name"], "Priya Shah");
        assert_eq!(m["details"]["links"], json!(["linkedin.com/in/x"]));
        assert_eq!(m["details"]["relocate"], false);
        assert_eq!(normalise(&json!({"details": {"relocate": true}}))["details"]["relocate"], true);
        assert_eq!(m["experience"].as_array().unwrap().len(), 1); // the empty entry is dropped
        assert_eq!(m["experience"][0]["achievements"], json!(["a", "b"]));
        assert_eq!(m["experience"][0]["id"].as_str().unwrap().len(), 8);
        assert_eq!(m["skills"], json!(["IV", "SystmOne"]));
        assert_eq!(m["flags"], json!([{"where": "", "message": "check"}]));
        assert!(m.get("unknown").is_none());
    }

    #[test]
    fn keeps_existing_ids_and_bad_input_is_empty() {
        let m = normalise(&json!({"experience": [{"id": "abc", "title": "Nurse"}]}));
        assert_eq!(m["experience"][0]["id"], "abc");
        assert_eq!(normalise(&Value::Null), empty());
    }

    #[test]
    fn counts_everything() {
        let m = normalise(&json!({"experience": [{"title": "A", "achievements": ["1", "2"]}],
                                  "projects": [{"title": "P", "achievements": ["3"]}], "skills": ["x"]}));
        assert_eq!(counts(&m), json!({"roles": 1, "achievements": 3, "skills": 1, "flags": 0}));
    }

    #[test]
    fn round_trip_and_corrupt_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_from(dir.path()).is_none());
        let saved = save_to(dir.path(), &json!({"details": {"name": "Priya"}, "skills": ["IV"]})).unwrap();
        assert_eq!(load_from(dir.path()).unwrap(), saved);
        assert!(!damaged_in(dir.path()));
        // Damaged, or emptied by a sync that went wrong: said, and kept when new material is saved.
        for (n, bad) in ["{not json", "", "null"].into_iter().enumerate() {
            std::fs::write(material_file(dir.path()), bad).unwrap();
            assert!(load_from(dir.path()).is_none() && damaged_in(dir.path()));
            save_to(dir.path(), &json!({"skills": ["IV"]})).unwrap();
            assert!(!damaged_in(dir.path()));
            let kept = if n == 0 { "material-damaged.json".into() } else { format!("material-damaged_{n}.json") };
            assert_eq!(std::fs::read_to_string(dir.path().join(kept)).unwrap(), bad);
        }
    }

    #[test]
    fn skill_groups_are_kept_only_for_skills_there_are() {
        let m = normalise(&json!({"skills": ["Python", "Lathe"], "skill_groups": {"Python": " Languages ", "Lathe": "", "SQL": "Languages"}}));
        assert_eq!(m["skill_groups"], json!({"Python": "Languages"}));
        assert_eq!(normalise(&json!({}))["skill_groups"], json!({}));
    }
}
