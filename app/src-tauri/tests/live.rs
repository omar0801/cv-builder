//! Live checks against real services. They cost a little (Claude) and need the internet, so they
//! run only when asked:  cargo test --test live -- --ignored --nocapture --test-threads=1
//! Uses the saved API key. Data goes to CVB_DATA if set, else a temporary folder.
//! Needs CVB_ROOT for the sample CV, PDFium and Tectonic.

use std::time::Instant;

use serde_json::json;

use cv_builder::commands::handle;
use cv_builder::paths;

const JOB: &str = "Staff Nurse, Acute Medical Unit. Kestrel Valley Hospital (sample data).
We are looking for a registered nurse to join our busy 32-bed acute medical unit. You will assess and
monitor acutely unwell patients, give medicines safely including IV therapy, and keep accurate records
on our electronic patient record. You will support and mentor students and new starters, and help us
improve how we hand over care between shifts.
Essential: NMC registration. Experience of acute care. Medication administration and IV therapy.
Patient assessment and early warning scores (NEWS2). Clear communication with patients and families.
Desirable: mentoring or practice assessor experience. Experience of quality improvement. Phlebotomy
and cannulation.";

fn data_dir() -> (Option<tempfile::TempDir>, std::path::PathBuf) {
    match std::env::var_os("CVB_DATA") {
        Some(d) => (None, d.into()),
        None => {
            let t = tempfile::tempdir().unwrap();
            let p = t.path().to_path_buf();
            std::env::set_var("CVB_DATA", &p);
            (Some(t), p)
        }
    }
}

#[tokio::test]
#[ignore]
async fn claude_import_match_and_documents() {
    let root = paths::dev_root().expect("set CVB_ROOT");
    let (_keep, data) = data_dir();
    let status = handle("status", json!({})).await.unwrap();
    assert_eq!(status["has_key"], true, "no saved API key");
    println!("model: {}", status["model"]);

    // 1. Import: Claude reads the sample CV.
    let pdf = root.join("tests").join("fixtures").join("sample-cv-nurse.pdf");
    let read = handle("read_cv", json!({"path": pdf.to_string_lossy()})).await.unwrap();
    let t0 = Instant::now();
    let m = handle("import_with_key", json!({"text": read["text"]})).await.unwrap_or_else(|e| panic!("import: {e}"));
    println!("import: {:.0}s", t0.elapsed().as_secs_f32());
    assert_eq!(m["details"]["name"], "Priya Shah");
    let roles = m["experience"].as_array().unwrap();
    println!("  roles: {}", roles.iter().map(|r| format!("{} at {}", r["title"], r["organisation"])).collect::<Vec<_>>().join("; "));
    println!("  flags: {}", m["flags"]);
    assert!(roles.len() >= 2);
    assert!(roles.iter().all(|r| !r["id"].as_str().unwrap_or("").is_empty()), "every role gets an id");
    handle("save_material", json!({"material": m})).await.unwrap();

    // 2. Match: Claude tailors to the job.
    let t0 = Instant::now();
    let t = handle("tailor_with_key", json!({"company": "Kestrel Valley Hospital", "role": "Staff Nurse", "job_text": JOB}))
        .await
        .unwrap_or_else(|e| panic!("tailor: {e}"));
    println!("match: {:.0}s", t0.elapsed().as_secs_f32());
    for r in t["requirements"].as_array().unwrap() {
        println!("  [{}] {}  terms {}", r["status"], r["text"], r["terms"]);
    }
    println!("  skills: {}", t["skills"]);
    println!("  summary: {}", t["summary"]);
    println!("  notes: {}", t["notes"]);
    let letter = t["cover_letter"].as_str().unwrap();
    println!("  letter: {} words\n---\n{letter}\n---", letter.split_whitespace().count());
    assert!(!t["requirements"].as_array().unwrap().is_empty());
    for text in [letter, t["summary"].as_str().unwrap()] {
        assert!(!text.contains('\u{2014}') && !text.contains('\u{2013}'), "no long dashes");
    }
    let picked = t["selection"]["experience"].as_object().unwrap();
    assert_eq!(picked.len(), roles.len(), "every role stays on the CV");

    // 3. Documents from Claude's picks.
    let built = handle("build_documents", json!({"company": "Kestrel Valley Hospital", "role": "Staff Nurse",
        "job_text": JOB, "tailored": t})).await.unwrap_or_else(|e| panic!("build: {e}"));
    println!("documents: {}", built["folder"]);
    for c in built["ats"]["checks"].as_array().unwrap() {
        println!("  ats [{}] {} {}", if c["ok"] == true { "ok" } else { "NO" }, c["label"], c["detail"]);
    }
    let terms: Vec<String> = built["ats"]["terms"].as_array().unwrap().iter()
        .map(|x| format!("{}{}", x["term"].as_str().unwrap(), if x["found"] == true { "" } else { " (missing)" })).collect();
    println!("  terms: {}", terms.join(", "));
    assert!(built["ats"]["checks"].as_array().unwrap().iter().all(|c| c["ok"] == true));
    assert!(data.join("jobs").exists());
}

#[tokio::test]
#[ignore]
async fn job_links() {
    let ok = handle("fetch_job", json!({"url": "https://en.wikipedia.org/wiki/Nursing"})).await.unwrap_or_else(|e| panic!("{e}"));
    let text = ok["text"].as_str().unwrap();
    println!("readable page: {} characters, starts {:?}", text.chars().count(), text.chars().take(60).collect::<String>());
    assert!(text.contains("nurs"));
    for (url, expect) in [("https://example.com/", "does not let"), ("https://httpbin.org/status/403", "refused"),
                          ("https://httpbin.org/status/404", "(404)"), ("ftp://example.com/", "must start with"),
                          ("https://no-such-host.invalid/", "no internet")] {
        let err = handle("fetch_job", json!({"url": url})).await.unwrap_err().0;
        println!("{url}\n  -> {err}");
        assert!(err.contains(expect), "{url}: {err}");
        assert!(err.ends_with("paste it into the box."), "every message says what to do");
    }
}

