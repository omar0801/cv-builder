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

/// What each document's file name ends with.
const DOCUMENTS: [(&str, &str); 2] = [("cv", "_CV.pdf"), ("letter", "_Cover_Letter.pdf")];

/// The newest file in `folder` whose name ends like this document's.
fn newest_document(folder: &Path, ending: &str) -> Option<PathBuf> {
    let ending = ending.to_lowercase();
    std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path())
        .filter(|p| p.is_file() && p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().ends_with(&ending)))
        .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

/// An application's record, when it can be read.
pub fn record(folder: &Path) -> Option<Value> {
    std::fs::read_to_string(folder.join(APPLICATION_FILE)).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).filter(Value::is_object)
}

/// Whether a folder holds an application: its record, or at least a CV the app made.
pub fn is_application(folder: &Path) -> bool {
    folder.join(APPLICATION_FILE).is_file() || newest_document(folder, DOCUMENTS[0].1).is_some()
}

/// Where an application's PDFs are now: {cv, letter}, null for one that is not there, and the
/// names of those that should be. The record holds full paths, from this computer or another and
/// before any move, so only each file's own name counts, inside the application's folder.
/// Records from before 2.0 name no files: there it is the newest that looks like one.
pub fn documents(folder: &Path, rec: Option<&Value>) -> (Value, Vec<&'static str>) {
    let recorded = rec.and_then(|r| r.get("files")).filter(|f| f.is_object());
    let mut files = json!({"cv": null, "letter": null});
    let mut missing = Vec::new();
    for (key, ending) in DOCUMENTS {
        let found = match recorded {
            Some(f) => {
                let Some(name) = f[key].as_str().and_then(|p| p.rsplit(['/', '\\']).next()).filter(|n| !n.is_empty()) else { continue };
                let path = folder.join(name);
                if !path.is_file() {
                    missing.push(key);
                    continue;
                }
                Some(path)
            }
            None => newest_document(folder, ending),
        };
        if let Some(p) = found {
            files[key] = json!(p.to_string_lossy());
        }
    }
    (files, missing)
}

/// The company and role a folder's own names give, for an application whose record is lost.
pub fn names_of(folder: &Path) -> (String, String) {
    let name = |p: Option<&Path>| p.and_then(Path::file_name).unwrap_or_default().to_string_lossy().replace('_', " ");
    (name(folder.parent()), name(Some(folder)))
}

/// Past applications, newest first: {folder, company, role, created}.
pub fn list_applications_in(root: &Path) -> Vec<Value> {
    let mut items: Vec<Value> = Vec::new();
    let dirs = |p: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(p).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
    };
    for company_dir in dirs(root) {
        for job in dirs(&company_dir).into_iter().filter(|d| is_application(d)) {
            let mtime = std::fs::metadata(&job)
                .and_then(|m| m.modified())
                .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%dT%H:%M:%S").to_string())
                .unwrap_or_default();
            let rec = record(&job);
            let field = |k: &str, default: String| {
                rec.as_ref().and_then(|r| r.get(k)).and_then(Value::as_str).map(String::from).unwrap_or(default)
            };
            let (company, role) = names_of(&job);
            items.push(json!({"folder": job.to_string_lossy(), "company": field("company", company),
                              "role": field("role", role), "created": field("created", mtime)}));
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
        // A record that cannot be read still lists its CV; a folder with neither is not an application.
        let lost = dir.path().join("green_shop").join("till_staff");
        std::fs::create_dir_all(&lost).unwrap();
        std::fs::write(lost.join(APPLICATION_FILE), "{half").unwrap();
        std::fs::create_dir_all(dir.path().join("notes").join("mine")).unwrap();
        let items = list_applications_in(dir.path());
        assert_eq!(items.len(), 3);
        assert_eq!((&items[0]["company"], &items[0]["role"]), (&json!("green shop"), &json!("till staff")));
        assert_eq!(items[1]["company"], "B");
        assert_eq!(items[2]["role"], "x");
    }

    #[test]
    fn finds_documents_in_the_applications_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (cv, letter) = (dir.path().join("Osei_Amara_CV.pdf"), dir.path().join("Osei_Amara_Cover_Letter.pdf"));
        std::fs::write(&cv, "x").unwrap();
        std::fs::write(&letter, "x").unwrap();
        let both = json!({"cv": cv.to_string_lossy(), "letter": letter.to_string_lossy()});
        // Moved, or from another computer: Windows and Mac paths that are not here.
        for was in ["C:\\Users\\a\\Documents\\CVBuilder\\jobs\\s\\t\\", "/Users/a/Documents/CVBuilder/jobs/s/t/", ""] {
            let rec = json!({"files": {"cv": format!("{was}Osei_Amara_CV.pdf"), "letter": format!("{was}Osei_Amara_Cover_Letter.pdf")}});
            assert_eq!(documents(dir.path(), Some(&rec)), (both.clone(), vec![]), "{was}");
        }
        // No files in the record (before 2.0), or no record.
        assert_eq!(documents(dir.path(), Some(&json!({"company": "S"}))), (both.clone(), vec![]));
        assert_eq!(documents(dir.path(), None), (both.clone(), vec![]));
        assert!(is_application(dir.path()));
        // A CV made without a letter is not missing one.
        let rec = json!({"files": {"cv": both["cv"], "letter": null}});
        assert_eq!(documents(dir.path(), Some(&rec)), (json!({"cv": both["cv"], "letter": null}), vec![]));
        // Deleted: said, and an older CV under another name does not stand in for it.
        std::fs::rename(&cv, dir.path().join("Old_Name_CV.pdf")).unwrap();
        assert_eq!(documents(dir.path(), Some(&json!({"files": both}))), (json!({"cv": null, "letter": both["letter"]}), vec!["cv"]));
    }
}
