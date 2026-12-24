//! The whole back end against the real engines: PDFium reads and draws the sample CV, Tectonic
//! typesets a CV and cover letter, the ATS check reads the result back.
//! Needs CVB_ROOT (the repository, for vendor/pdfium and vendor/tectonic). Skips without it.

use serde_json::{json, Value};

use cv_builder::{commands::handle, paths, pdf, tailor};

#[tokio::test]
async fn whole_application() {
    let Some(root) = paths::dev_root() else {
        eprintln!("CVB_ROOT is not set: skipping");
        return;
    };
    let data = tempfile::tempdir().unwrap();
    std::env::set_var("CVB_DATA", data.path());

    // Reading a CV: text and page pictures from the sample PDF.
    let sample = root.join("tests").join("fixtures").join("sample-cv-nurse.pdf");
    let (text, pages) = pdf::text(&sample).unwrap();
    assert!(text.contains("Northgate Hospital"), "{text}");
    assert_eq!(pages, 1);
    let pngs = pdf::render_pages(&sample, 300, 4).unwrap();
    assert!(pngs[0].starts_with(b"\x89PNG"));
    let read = handle("read_cv", json!({"path": sample.to_string_lossy()})).await.unwrap();
    assert_eq!(read["pages"].as_array().unwrap().len(), 1);

    // A link hidden behind a word is read too.
    let tex = data.path().join("linked.tex");
    let lines = "Staff Nurse at Northgate Hospital, Leeds.\\par ".repeat(10);
    std::fs::write(&tex, format!(r"\documentclass{{article}}\usepackage[hidelinks]{{hyperref}}\begin{{document}}Priya Shah, \href{{https://www.linkedin.com/in/priya-shah}}{{LinkedIn}}\par {lines}\end{{document}}")).unwrap();
    let linked = cv_builder::latex::compile(&tex).unwrap();
    let read = handle("read_cv", json!({"path": linked.to_string_lossy()})).await.unwrap();
    assert!(read["text"].as_str().unwrap().ends_with("Clickable links in this file:\nLinkedIn: linkedin.com/in/priya-shah"), "{read}");

    // Material, then a match from a chat reply, then the documents.
    let m = json!({"details": {"name": "Priya Shah", "email": "priya@example.com", "location": "Leeds"},
        "experience": [{"title": "Staff Nurse", "organisation": "Northgate Hospital", "start": "2021", "end": "now",
                        "achievements": ["Led medication rounds", "Mentored 6 student nurses", "Cut missed observations by a third"]}],
        "education": [{"title": "BSc Adult Nursing", "organisation": "University of Leeds", "achievements": ["2:1"]}],
        "skills": ["IV therapy", "Mentoring"], "certifications": ["NMC registered nurse"]});
    let saved = handle("save_material", json!({"material": m})).await.unwrap();
    assert_eq!(saved["counts"]["roles"], 1);
    let reply = json!({"requirements": [{"text": "Mentoring", "terms": ["mentor", "cannulation"], "status": "met", "evidence": ["E1.2"]}],
        "experience": [{"id": "E1", "achievements": ["E1.2", "E1.1"]}], "skills": ["Mentoring", "IV therapy"],
        "summary": "Staff nurse on an acute ward.", "cover_letter": "First paragraph.\n\nSecond & last.", "notes": ""});
    let t = handle("parse_tailor_reply", json!({"reply": format!("```json\n{reply}\n```")})).await.unwrap();
    assert_eq!(t["skills"], json!(["Mentoring", "IV therapy"]));

    // The template chosen in setup is used, unless one application asks for another.
    assert_eq!(handle("save_template", json!({"template": "modern"})).await.unwrap()["template"], "modern");
    assert_eq!(handle("status", json!({})).await.unwrap()["template"], "modern");
    let job = "Staff nurse wanted. ".repeat(20);
    let built = handle("build_documents", json!({"company": "Kestrel Valley Hospital", "role": "Staff Nurse",
        "job_text": job, "tailored": t})).await.unwrap_or_else(|e| panic!("{e}"));
    let folder = std::path::PathBuf::from(built["folder"].as_str().unwrap());
    assert!(folder.starts_with(data.path()));
    assert!(folder.join("Shah_Priya_CV.pdf").exists());
    assert!(folder.join("Shah_Priya_Cover_Letter.pdf").exists());
    assert!(!folder.join("Shah_Priya_CV.aux").exists(), "LaTeX leftovers are cleaned");
    let checks: Vec<&Value> = built["ats"]["checks"].as_array().unwrap().iter().collect();
    assert!(checks.iter().all(|c| c["ok"] == true), "{checks:?}");
    let found: Vec<bool> = built["ats"]["terms"].as_array().unwrap().iter().map(|x| x["found"].as_bool().unwrap()).collect();
    assert_eq!(found, [true, false]);
    assert_eq!(built["pages"]["cv"].as_array().unwrap().len(), 1);
    assert_eq!(built["pages"]["letter"].as_array().unwrap().len(), 1);

    // History: listed, and opens again with its pages.
    let apps = handle("list_applications", json!({})).await.unwrap();
    assert_eq!(apps[0]["company"], "Kestrel Valley Hospital");
    let rec = handle("load_application", json!({"folder": folder.to_string_lossy()})).await.unwrap();
    assert_eq!(rec["version"], 2);
    assert_eq!(rec["template"], "modern");
    let tex = std::fs::read_to_string(folder.join("Shah_Priya_CV.tex")).unwrap();
    assert!(tex.contains("DC3522"), "the CV was made with the saved template");
    assert_eq!(rec["pages"]["cv"].as_array().unwrap().len(), 1);

    // A second build for the same job gets its own folder.
    let again = handle("build_documents", json!({"company": "Kestrel Valley Hospital", "role": "Staff Nurse", "tailored": t, "template": "formal"})).await.unwrap();
    let again_rec = handle("load_application", json!({"folder": again["folder"]})).await.unwrap();
    assert_eq!(again_rec["template"], "formal");
    assert!(again["folder"].as_str().unwrap().ends_with("staff_nurse_1"));

    // A deleted PDF is named as missing, and making it again puts it back in the same folder.
    std::fs::remove_file(folder.join("Shah_Priya_CV.pdf")).unwrap();
    let rec = handle("load_application", json!({"folder": folder.to_string_lossy()})).await.unwrap();
    assert_eq!((&rec["missing"], &rec["files"]["cv"]), (&json!(["cv"]), &Value::Null));
    assert_eq!(rec["pages"]["letter"].as_array().unwrap().len(), 1);
    let remade = handle("build_documents", json!({"company": rec["company"], "role": rec["role"], "tailored": rec["tailored"], "folder": rec["folder"]})).await.unwrap();
    assert_eq!(remade["folder"], built["folder"]);
    assert!(folder.join("Shah_Priya_CV.pdf").exists());

    // The whole data folder moved: its applications open with the PDFs that moved with them.
    let elsewhere = tempfile::tempdir().unwrap();
    let moved = elsewhere.path().join("CVBuilder");
    std::fs::rename(data.path().join("jobs"), &moved).unwrap();
    let there = moved.join(folder.strip_prefix(data.path().join("jobs")).unwrap());
    let rec = handle("load_application", json!({"folder": there.to_string_lossy()})).await.unwrap();
    assert_eq!((rec["missing"].clone(), rec["pages"]["cv"].as_array().unwrap().len()), (json!([]), 1));
    assert!(rec["files"]["cv"].as_str().unwrap().starts_with(&*there.to_string_lossy()));
    std::fs::rename(&moved, data.path().join("jobs")).unwrap();

    // Files outside the data folder cannot be opened through the app.
    let outside = handle("open_path", json!({"path": sample.to_string_lossy()})).await.unwrap_err();
    assert!(outside.0.contains("Only files in your CV Builder folder"));
    assert!(handle("open_site", json!({"site": "https://example.com"})).await.is_err(), "only the named sites open");

    // The import path: an uploaded file keeps only its own name.
    let up = handle("read_cv", json!({"name": "../../evil/cv.pdf", "data": base64_of(&sample)})).await.unwrap();
    assert_eq!(up["pages"].as_array().unwrap().len(), 1);
    assert!(data.path().join("imports").join("cv.pdf").exists());
    let _ = tailor::SYSTEM_PROMPT;
}

fn base64_of(p: &std::path::Path) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(std::fs::read(p).unwrap())
}
