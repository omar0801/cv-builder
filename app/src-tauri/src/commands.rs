//! The commands the window calls, by name, with JSON arguments and a JSON answer.

use std::path::{Path, PathBuf};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};

use crate::{ai, compose, cvread, io_err, jobs, latex, material, paths, pdf, settings, tailor, user, write_safely, Result, UserError};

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
        "status" => Ok(json!({"version": env!("CARGO_PKG_VERSION"), "has_material": material::load().is_some(), "material_damaged": material::damaged(), "has_key": !ai::get_api_key().is_empty(),
                              "model": settings::ai_model(), "models": settings::models_json(),
                              "chat": settings::chat(), "chats": settings::chats_json(),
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
        "save_model" => {
            let id = arg(args, "model");
            if !settings::offered(id) {
                return user("That model is not available.");
            }
            settings::save("ai_model", json!(id))?;
            Ok(json!({"model": id}))
        }
        "save_chat" => {
            let id = arg(args, "chat");
            if settings::CHATS.iter().all(|(c, ..)| *c != id) {
                return user("That AI is not available.");
            }
            settings::save("chat", json!(id))?;
            Ok(json!({"chat": id}))
        }
        "tailor_prompt" => {
            let m = saved_material()?;
            Ok(json!({"prompt": tailor::chat_prompt(arg(args, "company"), arg(args, "role"), arg(args, "job_text"), &m)?}))
        }
        "parse_tailor_reply" => {
            // The material the copied prompt held, when the window still has it: it may have changed since.
            let m = match args.get("material").filter(|m| m.is_object()) {
                Some(m) => material::normalise(m),
                None => saved_material()?,
            };
            tailor::parse_chat_reply(arg(args, "reply"), &m)
        }
        "build_documents" => build_documents(args),
        "list_applications" => Ok(Value::Array(jobs::list_applications())),
        "load_application" => load_application(args),
        "open_path" => open_path(args),
        "open_site" => open_site(args),
        "delete_application" => delete_application(args),
        "rename_application" => rename_application(args),
        other => user(format!("Unknown command: {other}")),
    }
}

fn saved_material() -> Result<Value> {
    material::load().map_or_else(
        || user(if material::damaged() { "Your saved material could not be read. Open My material and save it again." } else { "Set up your material first." }),
        Ok,
    )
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
        let mut dest = folder.join(name);
        // The copy from last time may be open in another program: this one gets a name of its own.
        if std::fs::write(&dest, &bytes).is_err() {
            dest = paths::free_name(&dest);
            std::fs::write(&dest, bytes).map_err(io_err("Could not keep a copy of your CV"))?;
        }
        dest
    } else {
        PathBuf::from(arg(args, "path"))
    };
    let text = cvread::read_cv(&path)?;
    let is_pdf = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let pages = if is_pdf { pages(Some(&path), 900) } else { vec![] };
    Ok(json!({"chars": text.chars().count(), "text": text, "pages": pages}))
}

/// A folder for the documents being made, gone when they are done or given up.
struct WorkDir(PathBuf);

impl WorkDir {
    fn new() -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("cvb-make-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).map_err(io_err("Could not make a temporary folder"))?;
        Ok(Self(dir))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Refuse early when a document is open in a program that would not let it be replaced.
fn check_free(path: &Path) -> Result<()> {
    if path.exists() && std::fs::OpenOptions::new().write(true).open(path).is_err() {
        return user(format!("Your documents were not changed: {} is locked, or open in another program. Unlock or close it, then make it again.", path.file_name().unwrap_or_default().to_string_lossy()));
    }
    Ok(())
}

/// Put finished files in the application's folder, each swapped in whole.
fn put_files(from: &[PathBuf], folder: &Path) -> Result<Vec<PathBuf>> {
    let to: Vec<PathBuf> = from.iter().map(|f| folder.join(f.file_name().unwrap_or_default())).collect();
    for t in &to {
        check_free(t)?;
    }
    for (f, t) in from.iter().zip(&to) {
        let body = std::fs::read(f).map_err(io_err("Could not read the finished document"))?;
        // Some programs allow writing to a file they hold, but not swapping it.
        write_safely(t, &body).or_else(|_| std::fs::write(t, &body))
            .map_err(io_err(&format!("Could not save {}", t.file_name().unwrap_or_default().to_string_lossy())))?;
    }
    Ok(to)
}

/// A failed typesetting in the user's words; what the engine said goes to the log.
fn not_made(what: &str, detail: &str) -> UserError {
    eprintln!("the {what} could not be typeset: {detail}");
    UserError(if detail == latex::NETWORK_MESSAGE {
        detail.into()
    } else {
        format!("The {what} could not be made. Your picks are still here. Try again, and if it keeps happening, reinstall CV Builder.")
    })
}

/// Write and typeset the CV and cover letter for one application, check the CV, save the record.
/// Everything is made aside and put in place at the end, so a failure leaves the last documents as they were.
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
        _ => jobs::ensure_unique_folder(
            &paths::jobs_root().join(jobs::sanitize_name(company)).join(jobs::sanitize_name(if role.is_empty() { "general" } else { role })),
        ),
    };
    let work = WorkDir::new()?;
    let prefix = jobs::filename_prefix_from_name(name);
    let skills: Vec<String> = t.get("skills").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
    let tpl = compose::template(match arg(args, "template") {
        "" => settings::template(),
        id => id.to_string(),
    }.as_str());
    let letter = t.get("cover_letter").and_then(Value::as_str).unwrap_or("");
    check_free(&folder.join(format!("{prefix}_CV.pdf")))?;
    if !letter.trim().is_empty() {
        check_free(&folder.join(format!("{prefix}_Cover_Letter.pdf")))?;
    }
    let cv_tex = work.0.join(format!("{prefix}_CV.tex"));
    // "Fit on one page": typeset, and while it runs over, leave out the weakest pick and go again.
    // The application keeps Claude's full selection; only this CV is shorter.
    let one_page = args.get("one_page").and_then(Value::as_bool).unwrap_or(false);
    let mut sel = t.get("selection").cloned().unwrap_or_else(|| json!({}));
    // First it tightens the margins and lists, as a hand-made one-page CV would; only then do picks go.
    let hide: Vec<String> = args.get("hide").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str)
        .filter(|k| compose::can_hide(k)).map(String::from).collect();
    let order: Vec<String> = args.get("order").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    let mut compact = false;
    let mut trimmed: Vec<compose::Trimmed> = Vec::new();
    let summary = t.get("summary").and_then(Value::as_str).unwrap_or("");
    let make = |sel: &Value, compact: bool| -> Result<(PathBuf, usize)> {
        let tex = compose::cv_tex_with(&m, sel, summary, &skills, tpl, &compose::CvOptions { compact, hide: &hide, order: &order });
        std::fs::write(&cv_tex, tex).map_err(io_err("Could not write the CV"))?;
        let pdf = latex::compile(&cv_tex).map_err(|e| not_made("CV", &e))?;
        let n = pdf::text(&pdf)?.1;
        Ok((pdf, n))
    };
    let mut cv_pdf = loop {
        let (pdf, n) = make(&sel, compact)?;
        if !one_page || n <= 1 {
            break pdf;
        }
        if !compact && !tpl.own {
            compact = true;
            continue;
        }
        match compose::trim_lowest(&mut sel, &m, &hide) {
            Some(what) => trimmed.push(what),
            None => break pdf,
        }
    };
    // Dropping a whole project can leave room: put single points back, strongest first, while
    // the CV still fits (at most 4 tries, each one a typesetting run).
    if one_page && !trimmed.is_empty() {
        let mut tries = 0;
        let mut on_disk_ok = true;
        for i in (0..trimmed.len()).rev() {
            if tries == 4 {
                break;
            }
            if !trimmed[i].restore(&mut sel) {
                continue;
            }
            tries += 1;
            let (pdf, n) = make(&sel, compact)?;
            if n <= 1 {
                cv_pdf = pdf;
                on_disk_ok = true;
                trimmed.remove(i);
            } else {
                trimmed[i].undo(&mut sel);
                on_disk_ok = false;
            }
        }
        if !on_disk_ok {
            cv_pdf = make(&sel, compact)?.0;
        }
    }
    let left_out = compose::left_out_list(&trimmed);
    let mut letter_pdf: Option<PathBuf> = None;
    if !letter.trim().is_empty() {
        let letter_tex = work.0.join(format!("{prefix}_Cover_Letter.tex"));
        let tex = compose::letter_tex(&m, letter, company, chrono::Local::now().date_naive(), tpl);
        std::fs::write(&letter_tex, tex).map_err(io_err("Could not write the cover letter"))?;
        letter_pdf = Some(latex::compile(&letter_tex).map_err(|e| not_made("cover letter", &e))?);
    }
    let ats = compose::ats_check(&cv_pdf, &m, t.get("requirements").unwrap_or(&json!([])))?;
    let pictures = json!({"cv": pages(Some(&cv_pdf), 1000), "letter": pages(letter_pdf.as_deref(), 1000)});
    std::fs::create_dir_all(&folder).map_err(io_err("Could not make the application's folder"))?;
    let mut made = vec![cv_pdf, cv_tex.clone()];
    if let Some(p) = letter_pdf {
        made.push(p.clone());
        made.push(p.with_extension("tex"));
    }
    let made = put_files(&made, &folder)?;
    let job_text = arg(args, "job_text");
    if !job_text.is_empty() {
        // A copy to read outside the app: the record below has the ad too, so this may fail.
        let _ = std::fs::write(folder.join("job-description.txt"), format!("{}\n", job_text.trim()));
    }
    let created = match arg(args, "created") {
        "" => chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        c => c.to_string(),
    };
    let files = json!({"cv": made[0].to_string_lossy(), "letter": made.get(2).map(|p| p.to_string_lossy())});
    let record = json!({"version": 2, "company": company, "role": role, "job_link": arg(args, "job_link"),
                        "job_description": job_text, "candidate_name": name, "created": created,
                        "tailored": t, "template": tpl.id, "one_page": one_page, "left_out": left_out, "hide": hide, "order": compose::section_order(&order), "compact": compact,
                        "files": files, "ats": ats});
    write_safely(&folder.join(jobs::APPLICATION_FILE), serde_json::to_string_pretty(&record).unwrap())
        .map_err(io_err("Could not save the application"))?;
    Ok(json!({"folder": folder.to_string_lossy(), "files": files, "ats": ats, "created": created, "left_out": left_out, "compact": compact,
              "missing": [], "pages": pictures}))
}

/// Open an application: its record, with its PDFs as they are in its folder now ("missing" names
/// those that are gone). When the record itself cannot be read, what the folder still tells.
fn load_application(args: &Value) -> Result<Value> {
    let folder = PathBuf::from(arg(args, "folder"));
    if !jobs::is_application(&folder) {
        return user("This application is no longer in your CV Builder folder. It may have been moved, renamed or deleted. If you moved it, put it back and open it again. Your other applications are not affected.");
    }
    let found = jobs::record(&folder);
    let (files, missing) = jobs::documents(&folder, found.as_ref());
    let mut rec = found.unwrap_or_else(|| {
        let (company, role) = jobs::names_of(&folder);
        json!({"company": company, "role": role, "damaged": true})
    });
    let file = |k: &str| files[k].as_str().map(PathBuf::from);
    let (cv, letter) = (file("cv"), file("letter"));
    rec["folder"] = json!(folder.to_string_lossy());
    rec["pages"] = json!({"cv": pages(cv.as_deref(), 1000), "letter": pages(letter.as_deref(), 1000)});
    rec["files"] = files;
    rec["missing"] = json!(missing);
    Ok(rec)
}

/// An application folder named by the window, checked to be one of jobs/<company>/<role>/.
fn application_folder(args: &Value) -> Result<PathBuf> {
    let Ok(folder) = Path::new(arg(args, "folder")).canonicalize() else { return user("That application is no longer there.") };
    let root = paths::jobs_root().canonicalize().unwrap_or_else(|_| paths::jobs_root());
    let depth_ok = folder.parent().and_then(Path::parent).is_some_and(|p| p == root);
    if !depth_ok || !jobs::is_application(&folder) {
        return user("Only applications in your CV Builder folder can be changed.");
    }
    Ok(folder)
}

/// Delete an application's folder, and its company folder when that is left empty.
fn delete_application(args: &Value) -> Result<Value> {
    if !Path::new(arg(args, "folder")).exists() {
        return Ok(json!({})); // gone already, by hand
    }
    let folder = application_folder(args)?;
    remove_application(&folder)?;
    if let Some(company) = folder.parent() {
        // Finder and Explorer leave these behind; on their own they are not worth a folder.
        for junk in [".DS_Store", "desktop.ini", "Thumbs.db"] {
            let _ = std::fs::remove_file(company.join(junk));
        }
        let _ = std::fs::remove_dir(company); // fails, and stays, while other roles are in it
    }
    Ok(json!({}))
}

/// Remove an application's folder whole or not at all. It is renamed first: Windows refuses that
/// while one of its files is open, before anything is gone.
fn remove_application(folder: &Path) -> Result<()> {
    let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let aside = jobs::ensure_unique_folder(&folder.with_file_name(format!("{name}.deleting")));
    if std::fs::rename(folder, &aside).is_err() {
        return user("Could not delete the application. Close its CV and cover letter if they are open, and try again.");
    }
    if let Err(e) = std::fs::remove_dir_all(&aside) {
        let _ = std::fs::rename(&aside, folder);
        return Err(io_err("Could not delete the application")(e));
    }
    Ok(())
}

/// Change the company and role an application is listed under. Its folder and files keep their names.
fn rename_application(args: &Value) -> Result<Value> {
    let folder = application_folder(args)?;
    let (company, role) = (arg(args, "company").trim(), arg(args, "role").trim());
    if company.is_empty() {
        return user("Add the company name.");
    }
    let path = folder.join(jobs::APPLICATION_FILE);
    let mut rec = jobs::record(&folder).map_or_else(|| user("This application's record cannot be read, so it cannot be renamed. Match the job again to make a new one."), Ok)?;
    rec["company"] = json!(company);
    rec["role"] = json!(role);
    write_safely(&path, serde_json::to_string_pretty(&rec).unwrap())
        .map_err(io_err("Could not save the application"))?;
    Ok(json!({"company": company, "role": role}))
}

/// The sites the steps send people to, and no others.
fn open_site(args: &Value) -> Result<Value> {
    let url = match arg(args, "site") {
        "console" => "https://platform.claude.com/",
        site => match settings::CHATS.iter().find(|(id, _, url)| *id == site && !url.is_empty()) {
            Some((_, _, url)) => url,
            None => return user("That site cannot be opened from here."),
        },
    };
    paths::open_path(Path::new(url));
    Ok(json!({}))
}

fn open_path(args: &Value) -> Result<Value> {
    let p = Path::new(arg(args, "path"));
    if p == paths::data_root() {
        let _ = std::fs::create_dir_all(p); // before anything is saved there is no folder yet
    }
    let Ok(p) = p.canonicalize() else { return user("That is no longer there. It may have been moved, renamed or deleted.") };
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

    #[test]
    fn deletes_an_application_whole_or_not_at_all() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("nurse");
        std::fs::create_dir(&folder).unwrap();
        for f in ["application.json", "cv.pdf"] {
            std::fs::write(folder.join(f), "x").unwrap();
        }
        #[cfg(windows)]
        {
            // As a PDF reader holds a file: others may read it, not delete it.
            use std::os::windows::fs::OpenOptionsExt;
            let open = std::fs::OpenOptions::new().read(true).share_mode(1).open(folder.join("cv.pdf")).unwrap();
            assert!(remove_application(&folder).unwrap_err().0.contains("Close its CV"));
            assert!(folder.join("application.json").is_file() && folder.join("cv.pdf").is_file());
            drop(open);
        }
        remove_application(&folder).unwrap();
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn unknown_and_errors_are_plain() {
        assert_eq!(handle("nope", json!({})).await.unwrap_err().0, "Unknown command: nope");
        assert_eq!(
            handle("save_api_key", json!({"key": "hello"})).await.unwrap_err().0,
            "That does not look like a Claude API key. It starts with sk-ant-."
        );
        assert_eq!(handle("save_template", json!({"template": "fancy"})).await.unwrap_err().0, "That template is not available.");
        assert_eq!(handle("save_model", json!({"model": "claude-other"})).await.unwrap_err().0, "That model is not available.");
        assert_eq!(handle("save_chat", json!({"chat": "nope"})).await.unwrap_err().0, "That AI is not available.");
        for site in ["other", "https://example.com"] {
            assert!(handle("open_site", json!({"site": site})).await.is_err());
        }
        // Deleting or renaming refuses anything outside jobs/<company>/<role>/.
        let outside = std::env::temp_dir().to_string_lossy().into_owned();
        for cmd in ["delete_application", "rename_application"] {
            let err = handle(cmd, json!({"folder": outside, "company": "x"})).await.unwrap_err().0;
            assert_eq!(err, "Only applications in your CV Builder folder can be changed.");
        }
    }
}
