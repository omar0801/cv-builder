//! The commands the window calls, by name, with JSON arguments and a JSON answer.

use std::path::{Path, PathBuf};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};

use crate::{ai, compose, cvread, io_err, jobs, latex, material, paths, pdf, settings, tailor, user, Result, UserError};

fn arg<'a>(args: &'a Value, k: &str) -> &'a str {
    args.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Run one command. Slow file and PDF work runs on a blocking thread so the window stays responsive.
pub async fn handle(cmd: &str, args: Value) -> Result<Value> {
    match cmd {
        "import_with_key" => Ok(material::normalise(&ai::import_cv(arg(&args, "text"), &settings::ai_model()).await?)),
        "fetch_job" => Ok(json!({"text": ai::fetch_job_text(arg(&args, "url")).await?})),
        "tailor_with_key" => {
            let m = saved_material()?;
            tailor::tailor(arg(&args, "company"), arg(&args, "role"), arg(&args, "job_text"), &m, &settings::ai_model()).await
        }
        _ => {
            let cmd = cmd.to_string();
            tokio::task::spawn_blocking(move || handle_sync(&cmd, &args)).await.unwrap_or_else(|e| {
                eprintln!("command panicked: {e}");
                user("Something went wrong. Try again, and if it keeps happening, restart the app.")
            })
        }
    }
}

fn handle_sync(cmd: &str, args: &Value) -> Result<Value> {
    match cmd {
        "status" => Ok(json!({"has_material": material::load().is_some(), "has_key": !ai::get_api_key().is_empty(),
                              "model": settings::ai_model(), "models": settings::models_json(),
                              "template": compose::template(&settings::template()).id, "templates": compose::templates_json(),
                              "data_folder": paths::data_root().to_string_lossy()})),
        "read_cv" => read_cv(args),
        "import_prompt" => Ok(json!({"prompt": ai::import_chat_prompt(arg(args, "text"))})),
        "parse_import_reply" => Ok(material::normalise(&ai::parse_import_reply(arg(args, "reply"))?)),
        "load_material" => {
            let data = material::load();
            let counts = data.as_ref().map(material::counts);
            Ok(json!({"material": data, "counts": counts}))
        }
        "save_material" => {
            let data = material::save(args.get("material").unwrap_or(&Value::Null))?;
            Ok(json!({"counts": material::counts(&data), "material": data}))
        }
        "save_api_key" => {
            let key = arg(args, "key").trim();
            if !key.is_empty() && !key.starts_with("sk-ant-") {
                return user("That does not look like a Claude API key. It starts with sk-ant-.");
            }
            ai::save_api_key(key)?;
            Ok(json!({"has_key": !key.is_empty()}))
        }
        "save_template" => {
            let id = arg(args, "template");
            if compose::TEMPLATES.iter().all(|t| t.id != id) {
                return user("That template is not available.");
            }
            settings::save("template", json!(id))?;
            Ok(json!({"template": id}))
        }
        "tailor_prompt" => {
            let m = saved_material()?;
            Ok(json!({"prompt": tailor::chat_prompt(arg(args, "company"), arg(args, "role"), arg(args, "job_text"), &m)?}))
        }
        "parse_tailor_reply" => tailor::parse_chat_reply(arg(args, "reply"), &saved_material()?),
        "build_documents" => build_documents(args),
        "list_applications" => Ok(Value::Array(jobs::list_applications())),
        "load_application" => load_application(args),
        "open_path" => open_path(args),
        other => user(format!("Unknown command: {other}")),
    }
}

fn saved_material() -> Result<Value> {
    material::load().map_or_else(|| user("Set up your material first."), Ok)
}

/// Pages of a PDF as base64 PNGs, for showing in the window.
fn pages(pdf_path: Option<&Path>, width: i32) -> Vec<String> {
    match pdf_path {
        Some(p) if p.exists() => pdf::render_pages(p, width, 4).unwrap_or_default().iter().map(|png| B64.encode(png)).collect(),
        _ => vec![],
    }
}

/// Read a CV file: its text, and page images when it is a PDF. A file sent by the window is
/// kept in imports/ beside the material.
pub fn read_cv(args: &Value) -> Result<Value> {
    let path: PathBuf = if let Some(data) = args.get("data").and_then(Value::as_str) {
        // Only the file's own name: "../../x" cannot write outside imports/.
        let raw = arg(args, "name").replace('\\', "/");
        let name = raw.rsplit('/').next().filter(|n| !n.is_empty() && *n != ".." && *n != ".").unwrap_or("cv.pdf").to_string();
        let folder = paths::data_root().join("imports");
        std::fs::create_dir_all(&folder).map_err(io_err("Could not keep a copy of your CV"))?;
        let bytes = B64.decode(data).or_else(|_| user("The file did not arrive whole. Try again."))?;
        let dest = folder.join(name);
        std::fs::write(&dest, bytes).map_err(io_err("Could not keep a copy of your CV"))?;
        dest
    } else {
        PathBuf::from(arg(args, "path"))
    };
    let text = cvread::read_cv(&path)?;
    let is_pdf = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let pages = if is_pdf { pages(Some(&path), 900) } else { vec![] };
    Ok(json!({"chars": text.chars().count(), "text": text, "pages": pages}))
}

/// Write and typeset the CV and cover letter for one application, check the CV, save the record.
fn build_documents(args: &Value) -> Result<Value> {
    let m = saved_material()?;
    let company = arg(args, "company").trim();
    let role = arg(args, "role").trim();
    let empty = json!({});
    let t = args.get("tailored").filter(|v| v.is_object()).unwrap_or(&empty);
    if company.is_empty() {
        return user("Add the company name first.");
    }
    let name = m["details"]["name"].as_str().unwrap_or("");
    if name.is_empty() {
        return user("Add your name in My material first: it goes at the top of the CV.");
    }
    let folder = match args.get("folder").and_then(Value::as_str).map(PathBuf::from) {
        Some(f) if f.is_dir() => f,
        _ => {
            let f = jobs::ensure_unique_folder(
                &paths::jobs_root().join(jobs::sanitize_name(company)).join(jobs::sanitize_name(if role.is_empty() { "general" } else { role })),
            );
            std::fs::create_dir_all(&f).map_err(io_err("Could not make the application's folder"))?;
            f
        }
    };
    let prefix = jobs::filename_prefix_from_name(name);
    let skills: Vec<String> = t.get("skills").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
    let tpl = compose::template(match arg(args, "template") {
        "" => settings::template(),
        id => id.to_string(),
    }.as_str());
    let cv_tex = folder.join(format!("{prefix}_CV.tex"));
    let tex = compose::cv_tex(&m, t.get("selection").unwrap_or(&empty), t.get("summary").and_then(Value::as_str).unwrap_or(""), &skills, tpl);
    std::fs::write(&cv_tex, tex).map_err(io_err("Could not write the CV"))?;
    let cv_pdf = latex::compile(&cv_tex).map_err(|e| UserError(format!("The CV could not be typeset: {e}")))?;
    let mut letter_pdf: Option<PathBuf> = None;
    let letter = t.get("cover_letter").and_then(Value::as_str).unwrap_or("");
    if !letter.trim().is_empty() {
        let letter_tex = folder.join(format!("{prefix}_Cover_Letter.tex"));
        let tex = compose::letter_tex(&m, letter, company, chrono::Local::now().date_naive(), tpl);
        std::fs::write(&letter_tex, tex).map_err(io_err("Could not write the cover letter"))?;
        letter_pdf = Some(latex::compile(&letter_tex).map_err(|e| UserError(format!("The cover letter could not be typeset: {e}")))?);
    }
    let ats = compose::ats_check(&cv_pdf, &m, t.get("requirements").unwrap_or(&json!([])))?;
    let job_text = arg(args, "job_text");
    if !job_text.is_empty() {
        std::fs::write(folder.join("job-description.txt"), format!("{}\n", job_text.trim())).map_err(io_err("Could not save the job ad"))?;
    }
    let created = match arg(args, "created") {
        "" => chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        c => c.to_string(),
    };
    let files = json!({"cv": cv_pdf.to_string_lossy(), "letter": letter_pdf.as_ref().map(|p| p.to_string_lossy())});
    let record = json!({"version": 2, "company": company, "role": role, "job_link": arg(args, "job_link"),
                        "job_description": job_text, "candidate_name": name, "created": created,
                        "tailored": t, "template": tpl.id, "files": files, "ats": ats});
    std::fs::write(folder.join(jobs::APPLICATION_FILE), serde_json::to_string_pretty(&record).unwrap())
        .map_err(io_err("Could not save the application"))?;
    Ok(json!({"folder": folder.to_string_lossy(), "files": files, "ats": ats, "created": created,
              "pages": {"cv": pages(Some(&cv_pdf), 1000), "letter": pages(letter_pdf.as_deref(), 1000)}}))
}

fn load_application(args: &Value) -> Result<Value> {
    let folder = PathBuf::from(arg(args, "folder"));
    let Some(mut rec) = std::fs::read_to_string(folder.join(jobs::APPLICATION_FILE)).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).filter(Value::is_object)
    else {
        return user("This application could not be opened. Its folder may have been moved.");
    };
    let file = |k: &str| rec.get("files").and_then(|f| f.get(k)).and_then(Value::as_str).map(PathBuf::from);
    let (cv, letter) = (file("cv"), file("letter"));
    rec["folder"] = json!(folder.to_string_lossy());
    rec["pages"] = json!({"cv": pages(cv.as_deref(), 1000), "letter": pages(letter.as_deref(), 1000)});
    Ok(rec)
}

fn open_path(args: &Value) -> Result<Value> {
    let p = Path::new(arg(args, "path"));
    let Ok(p) = p.canonicalize() else { return user("That file is no longer there.") };
    let root = paths::data_root().canonicalize().unwrap_or_else(|_| paths::data_root());
    if !p.starts_with(&root) {
        return user("Only files in your CV Builder folder can be opened.");
    }
    paths::open_path(&p);
    Ok(json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unknown_and_errors_are_plain() {
        assert_eq!(handle("nope", json!({})).await.unwrap_err().0, "Unknown command: nope");
        assert_eq!(
            handle("save_api_key", json!({"key": "hello"})).await.unwrap_err().0,
            "That does not look like a Claude API key. It starts with sk-ant-."
        );
        assert_eq!(handle("save_template", json!({"template": "fancy"})).await.unwrap_err().0, "That template is not available.");
    }
}
