//! Sample data for the dev server's ?demo=<step> previews: Priya Shah, a nurse (all made up).

use serde_json::{json, Value};

use crate::{commands, compose, latex, material, paths, pdf, tailor};

/// Priya Shah, a nurse (made up).
pub fn sample() -> Value {
    material::normalise(&json!({
        "details": {"name": "Priya Shah", "email": "priya.shah@example.com", "phone": "07700 900123", "location": "Leeds", "links": []},
        "experience": [
            {"title": "Staff Nurse", "organisation": "Northgate Hospital", "location": "Leeds", "start": "Mar 2021", "end": "now",
             "achievements": ["Led medication rounds for a 28-bed acute medical ward",
                              "Mentored 6 student nurses through their placements",
                              "Cut missed observations by a third with a new handover checklist"]},
            {"title": "Healthcare Assistant", "organisation": "Meadowbank Care Home", "location": "Bradford", "start": "2018", "end": "",
             "achievements": ["Personal care, observations and record keeping for 40 residents"]}
        ],
        "education": [{"title": "BSc Adult Nursing", "organisation": "University of Leeds", "location": "Leeds", "start": "2018", "end": "2021", "achievements": ["2:1"]}],
        "skills": ["Medication administration", "IV therapy", "Patient assessment", "SystmOne", "Mentoring"],
        "skill_groups": {"Medication administration": "Clinical", "IV therapy": "Clinical", "Patient assessment": "Clinical", "SystmOne": "On the ward", "Mentoring": "On the ward"},
        "certifications": ["NMC registered nurse"], "languages": ["Gujarati (fluent)"],
        "flags": [{"where": "Healthcare Assistant, end date", "message": "The end date was unreadable in your CV."}]
    }))
}

pub const SAMPLE_JOB: &str = "Staff Nurse, Acute Medical Unit. Kestrel Valley Hospital (sample data).

We are looking for a registered nurse to join our busy 32-bed acute medical unit. You will assess and
monitor acutely unwell patients, give medicines safely including IV therapy, and keep accurate records
on our electronic patient record. You will support and mentor students and new starters, and help us
improve how we hand over care between shifts.

Essential: NMC registration. Experience of acute care. Medication administration and IV therapy.
Patient assessment and early warning scores (NEWS2). Clear communication with patients and families.
Desirable: mentoring or practice assessor experience. Experience of quality improvement. Phlebotomy
and cannulation.";

/// Claude's answer for the sample job, as the app would receive it.
pub fn sample_reply() -> tailor::Tailored {
    serde_json::from_value(json!({
        "requirements": [
            {"text": "NMC registration", "terms": ["NMC"], "status": "met", "evidence": ["C1"]},
            {"text": "Acute care experience", "terms": ["acute"], "status": "met", "evidence": ["E1.1"]},
            {"text": "Medicines and IV therapy", "terms": ["IV therapy", "medication"], "status": "met", "evidence": ["E1.1"]},
            {"text": "Patient assessment and NEWS2", "terms": ["patient assessment", "NEWS2"], "status": "partial", "evidence": ["K3"]},
            {"text": "Mentoring students", "terms": ["mentor"], "status": "met", "evidence": ["E1.2"]},
            {"text": "Improving handovers", "terms": ["handover"], "status": "met", "evidence": ["E1.3"]},
            {"text": "Phlebotomy and cannulation", "terms": ["cannulation"], "status": "missing", "evidence": []}
        ],
        "experience": [{"id": "E1", "achievements": ["E1.1", "E1.3", "E1.2"]}, {"id": "E2", "achievements": ["E2.1"]}],
        "projects": [], "volunteering": [],
        "skills": ["IV therapy", "Medication administration", "Patient assessment", "Mentoring", "SystmOne"],
        "summary": "Staff nurse with three years on a 28-bed acute medical ward, giving medicines including IV therapy, mentoring student nurses and improving how care is handed over between shifts.",
        "cover_letter": "I would like to apply for the Staff Nurse post on your Acute Medical Unit at Kestrel Valley Hospital.\n\nFor three years I have worked on a 28-bed acute medical ward at Northgate Hospital, where I lead medication rounds, including IV therapy, for acutely unwell patients.\n\nYou mention improving handovers between shifts. I introduced a handover checklist on my ward that cut missed observations by a third, and I have mentored six student nurses through their placements.\n\nI have not yet been trained in cannulation and would welcome the chance to learn it with your team. I would be glad to talk about the role.",
        "notes": "The ad asks for cannulation, which is not in your material. If you have done it, add it; if not, the letter says you are keen to learn."
    }))
    .expect("sample reply")
}

fn demo_docs(m: &Value, t: &Value) -> Value {
    let out = std::env::temp_dir().join("cvb-demo");
    let _ = std::fs::create_dir_all(&out);
    let (cv, letter) = (out.join("Shah_Priya_CV.tex"), out.join("Shah_Priya_Cover_Letter.tex"));
    let skills: Vec<String> = t["skills"].as_array().unwrap().iter().filter_map(Value::as_str).map(String::from).collect();
    let tpl = compose::template(&crate::settings::template());
    let _ = std::fs::write(&cv, compose::cv_tex(m, &t["selection"], t["summary"].as_str().unwrap_or(""), &skills, tpl));
    let _ = std::fs::write(&letter, compose::letter_tex(m, t["cover_letter"].as_str().unwrap_or(""), "Kestrel Valley Hospital", chrono::Local::now().date_naive(), tpl));
    let cv_pdf = latex::compile(&cv).unwrap_or_else(|_| cv.with_extension("pdf"));
    let letter_pdf = latex::compile(&letter).unwrap_or_else(|_| letter.with_extension("pdf"));
    let ats = compose::ats_check(&cv_pdf, m, &t["requirements"]).unwrap_or(json!(null));
    let png = |p: &std::path::Path| -> Vec<String> {
        use base64::Engine;
        pdf::render_pages(p, 1000, 4).unwrap_or_default().iter().map(|b| base64::engine::general_purpose::STANDARD.encode(b)).collect()
    };
    json!({"folder": out.to_string_lossy(), "files": {"cv": cv_pdf.to_string_lossy(), "letter": letter_pdf.to_string_lossy()},
           "ats": ats, "pages": {"cv": png(&cv_pdf), "letter": png(&letter_pdf)}})
}

/// The page state for one demo step.
pub fn demo_state(step: &str) -> Value {
    let step = if step.is_empty() { "review" } else { step };
    let m = sample();
    if ["job", "match", "docs", "history", "material"].contains(&step) {
        let mut a = json!({"step": if ["history", "material"].contains(&step) { "job" } else { step },
            "company": "Kestrel Valley Hospital", "role": "Staff Nurse", "link": "", "job": SAMPLE_JOB, "route": "key",
            "prompt": null, "reply": "", "t": null, "folder": null, "files": null, "pages": null, "ats": null,
            "tab": "cv", "created": null, "stale": false});
        if step == "match" || step == "docs" {
            a["t"] = tailor::resolve(&sample_reply(), &m);
        }
        if step == "docs" {
            let docs = demo_docs(&m, &a["t"]);
            for (k, v) in docs.as_object().unwrap() {
                a[k] = v.clone();
            }
        }
        let screen = match step { "history" => "history", "material" => "material", _ => "new" };
        return json!({"mode": "app", "screen": screen, "material": m, "A": a});
    }
    let mut state = json!({"step": step, "material": m, "counts": material::counts(&m)});
    if let Some(root) = paths::dev_root() {
        let pdf_path = root.join("tests").join("fixtures").join("sample-cv-nurse.pdf");
        if let Ok(mut file) = commands::read_cv(&json!({"path": pdf_path.to_string_lossy()})) {
            file["name"] = json!("sample-cv-nurse.pdf");
            state["file"] = file;
        }
    }
    if step == "import" || step == "import-chat" {
        state["step"] = json!("import");
        state["material"] = json!(null);
        state["route"] = json!(if step == "import-chat" { "chat" } else { "key" });
    }
    state
}
