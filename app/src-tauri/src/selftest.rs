//! `cv-builder --self-test`: checks a built app can do its job on this machine, without a
//! window. Release builds run it after packaging, so a missing engine or library fails the
//! build instead of reaching users. It uses the made-up sample material (Priya Shah) only.

use serde_json::Value;

use crate::{ai, compose, demo, latex, paths, pdf, tailor};

/// One line per check; Err names the first check that failed.
pub fn run() -> Result<String, String> {
    let mut log = vec![format!("CV Builder {} self-test", env!("CARGO_PKG_VERSION"))];
    let tectonic = paths::bundled_tectonic().ok_or("The bundled Tectonic engine is missing.")?;
    log.push(format!("ok  Tectonic: {}", tectonic.display()));
    let pdfium = paths::pdfium_dir().ok_or("The bundled PDFium library is missing.")?;
    log.push(format!("ok  PDFium: {}", pdfium.display()));
    log.push(format!("ok  System keychain: {}", if ai::keychain_available() { "available" } else { "not available (the key comes from ANTHROPIC_API_KEY)" }));

    let dir = std::env::temp_dir().join(format!("cvb-self-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make a temporary folder: {e}"))?;
    let result = typeset(&dir, &mut log);
    let _ = std::fs::remove_dir_all(&dir);
    result?;
    log.push("All checks passed.".into());
    Ok(log.join("\n"))
}

fn typeset(dir: &std::path::Path, log: &mut Vec<String>) -> Result<(), String> {
    let m = demo::sample();
    let t = tailor::resolve(&demo::sample_reply(), &m);
    let skills: Vec<String> = t["skills"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    let tpl = compose::template("classic");
    let cv = dir.join("cv.tex");
    let letter = dir.join("letter.tex");
    std::fs::write(&cv, compose::cv_tex(&m, &t["selection"], t["summary"].as_str().unwrap_or(""), &skills, tpl)).map_err(|e| e.to_string())?;
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    std::fs::write(&letter, compose::letter_tex(&m, t["cover_letter"].as_str().unwrap_or(""), "Kestrel Valley Hospital", today, tpl))
        .map_err(|e| e.to_string())?;
    let cv_pdf = latex::compile(&cv).map_err(|e| format!("The sample CV did not typeset: {e}"))?;
    latex::compile(&letter).map_err(|e| format!("The sample cover letter did not typeset: {e}"))?;
    log.push("ok  Typeset a sample CV and cover letter".into());
    let ats = compose::ats_check(&cv_pdf, &m, &t["requirements"]).map_err(|e| format!("Reading the sample CV back failed: {}", e.0))?;
    if let Some(bad) = ats["checks"].as_array().into_iter().flatten().find(|c| c["ok"] != true) {
        return Err(format!("The sample CV failed the ATS check: {}", bad["label"]));
    }
    let pages = pdf::render_pages(&cv_pdf, 400, 1).map_err(|e| format!("Drawing the preview failed: {}", e.0))?;
    if pages.is_empty() {
        return Err("Drawing the preview gave no page.".into());
    }
    log.push("ok  ATS check and preview".into());
    Ok(())
}
