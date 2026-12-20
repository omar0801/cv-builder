//! Application folders: jobs/<company>/<role>/ with the CV, the letter and application.json.

use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::{json, Value};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

use crate::paths;

pub const APPLICATION_FILE: &str = "application.json";

/// "é" becomes "e"; characters whose base is not ASCII stay as they are.
fn strip_accent(ch: char) -> String {
    let base: String = ch.to_string().nfkd().filter(|c| !is_combining_mark(*c)).collect();
    if !base.is_empty() && base.is_ascii() { base } else { ch.to_string() }
}

/// Free text as a safe folder or file name: accents stripped, lower case, spaces as "_",
/// characters Windows and macOS refuse removed. "untitled" when nothing is left.
pub fn sanitize_name(s: &str) -> String {
    let s: String = s.trim().nfc().map(strip_accent).collect::<String>().to_lowercase();
    let s = Regex::new(r"[^\w\s-]+").unwrap().replace_all(&s, "");
    let s = Regex::new(r"\s+").unwrap().replace_all(s.trim(), "_");
    let s = s.trim_matches(|c| c == '.' || c == '_').to_string();
    if s.is_empty() {
        return "untitled".into();
    }
    let stem = s.split('.').next().unwrap_or("");
    let reserved = ["con", "prn", "aux", "nul"].contains(&stem)
        || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.as_bytes()[3].is_ascii_digit() && stem.as_bytes()[3] != b'0');
    if reserved { format!("{s}_") } else { s }
}

/// `base` if free, else base_1, base_2 ...
pub fn ensure_unique_folder(base: &Path) -> PathBuf {
    if !base.exists() {
        return base.to_path_buf();
    }
    let name = base.file_name().unwrap_or_default().to_string_lossy().into_owned();
    (1..).map(|n| base.with_file_name(format!("{name}_{n}"))).find(|p| !p.exists()).unwrap()
}

/// Last_First (letters only) for file names, e.g. Shah_Priya.
pub fn filename_prefix_from_name(full_name: &str) -> String {
    let parts: Vec<&str> =
        Regex::new(r"[A-Za-z\u{C0}-\u{D6}\u{D8}-\u{F6}\u{F8}-\u{FF}]+").unwrap().find_iter(full_name).map(|m| m.as_str()).collect();
    let title = |w: &str| {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect::<String>()).unwrap_or_default()
    };
    match (parts.first(), parts.last()) {
        (Some(first), Some(last)) => format!("{}_{}", title(last), title(first)),
        _ => "Candidate".into(),
    }
}

/// Past applications, newest first: {folder, company, role, created}.
pub fn list_applications_in(root: &Path) -> Vec<Value> {
    let mut items: Vec<Value> = Vec::new();
    let dirs = |p: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(p).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
    };
    for company_dir in dirs(root) {
        for job in dirs(&company_dir) {
            let mtime = std::fs::metadata(&job)
                .and_then(|m| m.modified())
                .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%dT%H:%M:%S").to_string())
                .unwrap_or_default();
            let rec = std::fs::read_to_string(job.join(APPLICATION_FILE)).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
            let field = |k: &str, default: String| {
                rec.as_ref().and_then(|r| r.get(k)).and_then(Value::as_str).map(String::from).unwrap_or(default)
            };
            let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            items.push(json!({"folder": job.to_string_lossy(), "company": field("company", name(&company_dir)),
                              "role": field("role", name(&job)), "created": field("created", mtime)}));
        }
    }
    items.sort_by(|a, b| b["created"].as_str().cmp(&a["created"].as_str()));
    items
}

pub fn list_applications() -> Vec<Value> {
    list_applications_in(&paths::jobs_root())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitises_names() {
        assert_eq!(sanitize_name("  Kestrel Valley Hospital "), "kestrel_valley_hospital");
        assert_eq!(sanitize_name("Café / R&D: \"Nurse\"?"), "cafe_rd_nurse");
        assert_eq!(sanitize_name("..."), "untitled");
        assert_eq!(sanitize_name("CON"), "con_");
        assert_eq!(sanitize_name("COM1"), "com1_");
        assert_eq!(sanitize_name("com1.txt"), "com1txt"); // dots go, as in the earlier version
        assert_eq!(sanitize_name("日本"), "日本");
    }

    #[test]
    fn unique_folders_and_prefixes() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("nurse");
        assert_eq!(ensure_unique_folder(&base), base);
        std::fs::create_dir(&base).unwrap();
        assert_eq!(ensure_unique_folder(&base), dir.path().join("nurse_1"));
        assert_eq!(filename_prefix_from_name("priya SHAH"), "Shah_Priya");
        assert_eq!(filename_prefix_from_name("José María López"), "López_José");
        assert_eq!(filename_prefix_from_name(""), "Candidate");
    }

    #[test]
    fn lists_applications_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        for (c, r, created) in [("a", "x", "2026-01-01T00:00:00"), ("b", "y", "2026-06-01T00:00:00")] {
            let f = dir.path().join(c).join(r);
            std::fs::create_dir_all(&f).unwrap();
            std::fs::write(f.join(APPLICATION_FILE), json!({"company": c.to_uppercase(), "role": r, "created": created}).to_string()).unwrap();
        }
        let items = list_applications_in(dir.path());
        assert_eq!(items[0]["company"], "B");
        assert_eq!(items[1]["role"], "x");
    }
}
