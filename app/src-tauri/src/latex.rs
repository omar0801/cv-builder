//! LaTeX: escaping text, and typesetting a .tex file into a PDF.
//!
//! The engine is Tectonic, shipped with the app (the same output on every computer, nothing to
//! install). A TeX installation's pdflatex is used only when Tectonic is missing.
//! CVBUILDER_TEX_ENGINE=pdflatex or =tectonic forces one.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::paths;

pub fn latex_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '#' => out.push_str(r"\#"),
            '$' => out.push_str(r"\$"),
            '%' => out.push_str(r"\%"),
            '&' => out.push_str(r"\&"),
            '_' => out.push_str(r"\_"),
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '\\' => out.push_str(r"\textbackslash{}"),
            '<' => out.push_str(r"\textless{}"),
            '>' => out.push_str(r"\textgreater{}"),
            '|' => out.push_str(r"\textbar{}"),
            c => out.push(c),
        }
    }
    out
}

/// Quotes as TeX writes them. A straight double quote opens at the start of a word, else closes.
pub fn normalize_quotes(s: &str) -> String {
    let mut straight = String::with_capacity(s.len());
    let mut before = ' ';
    for c in s.chars() {
        match c {
            '"' if before.is_whitespace() || "([{/-\u{2013}\u{2014}".contains(before) => straight.push_str("``"),
            '"' => straight.push_str("''"),
            _ => straight.push(c),
        }
        before = c;
    }
    straight.replace('\u{201C}', "``").replace('\u{201D}', "''").replace('\u{2018}', "`").replace('\u{2019}', "'")
}

enum Engine {
    Tectonic(PathBuf),
    Pdflatex(PathBuf),
}

fn find_engine() -> Option<Engine> {
    let forced = std::env::var("CVBUILDER_TEX_ENGINE").unwrap_or_default().trim().to_lowercase();
    let bundled = paths::bundled_tectonic();
    let tectonic = bundled.clone().or_else(|| paths::which("tectonic"));
    let pdflatex = paths::which("pdflatex");
    match forced.as_str() {
        "pdflatex" => return pdflatex.map(Engine::Pdflatex),
        "tectonic" => return tectonic.map(Engine::Tectonic),
        _ => {}
    }
    if let Some(b) = bundled {
        return Some(Engine::Tectonic(b));
    }
    pdflatex.map(Engine::Pdflatex).or(tectonic.map(Engine::Tectonic))
}

/// Run a program in `dir`, giving up after `limit`. Returns (finished in time, exit ok, output).
fn run(cmd: &mut Command, limit: Duration) -> std::io::Result<(bool, bool, String)> {
    let out_file = tempfile_path();
    let out = std::fs::File::create(&out_file)?;
    let err = out.try_clone()?;
    let mut child = paths::no_window(cmd.stdin(Stdio::null()).stdout(out).stderr(err)).spawn()?;
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break Some(s);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let text = std::fs::read(&out_file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let _ = std::fs::remove_file(&out_file);
    Ok((status.is_some(), status.is_some_and(|s| s.success()), text))
}

fn tempfile_path() -> PathBuf {
    std::env::temp_dir().join(format!("cvb-tex-{}.txt", uuid::Uuid::new_v4().simple()))
}

pub fn first_tex_error_line(log: &str) -> Option<String> {
    log.lines().map(str::trim).find(|l| l.starts_with('!') || (l.contains(" Error") && l.contains('!'))).map(String::from)
}

fn clean_junk(tex: &Path, keep_log: bool) {
    let mut exts = vec!["aux", "out", "toc", "fls", "synctex.gz"];
    if !keep_log {
        exts.push("log");
    }
    for ext in exts {
        let _ = std::fs::remove_file(tex.with_extension(ext));
    }
}

pub const NETWORK_MESSAGE: &str = "Making the first PDF needs the internet, to fetch what it is set with. Connect, then try again. After that it works offline.";

/// Whether the engine failed because it could not fetch something. The templates only use files
/// Tectonic has, so one that is "not found" is a download that did not arrive.
fn not_fetched(said: &str) -> bool {
    let low = said.to_lowercase();
    ["failed to download", "error sending request", "dns error", "could not resolve", "connection refused", "timed out"].iter().any(|k| low.contains(k))
        || (low.contains("file `") && low.contains("' not found"))
}

/// Typeset `tex` into a PDF beside it. Returns the PDF's path, or the first error to show.
/// A download that fails once is tried again: connections drop for a moment.
pub fn compile(tex: &Path) -> std::result::Result<PathBuf, String> {
    let started = std::time::Instant::now();
    match compile_once(tex) {
        Err(e) if e == NETWORK_MESSAGE && started.elapsed() < Duration::from_secs(300) => {
            std::thread::sleep(Duration::from_secs(2));
            compile_once(tex)
        }
        done => done,
    }
}

fn compile_once(tex: &Path) -> std::result::Result<PathBuf, String> {
    let dir = tex.parent().unwrap_or(Path::new("."));
    let name = tex.file_name().unwrap_or_default();
    let pdf = tex.with_extension("pdf");
    let log = tex.with_extension("log");
    let _ = std::fs::remove_file(&pdf); // never show last time's PDF after a failed build
    let Some(engine) = find_engine() else {
        return Err("No LaTeX engine was found. Reinstall CV Builder, or install a TeX distribution (MiKTeX, MacTeX or TeX Live).".into());
    };
    let result = match &engine {
        // Tectonic downloads the LaTeX files it needs on its first run (about 40 MB), so allow longer.
        Engine::Tectonic(exe) => run(
            Command::new(exe).current_dir(dir).arg("--keep-logs").arg("--outdir").arg(dir).arg(name),
            Duration::from_secs(600),
        ),
        // pdflatex: two passes. MiKTeX can sit on an "install package?" prompt, so time out.
        Engine::Pdflatex(exe) => {
            let mut last = Ok((true, true, String::new()));
            for _ in 0..2 {
                last = run(
                    Command::new(exe).current_dir(dir).args(["-interaction=nonstopmode", "-file-line-error"]).arg(name),
                    Duration::from_secs(120),
                );
                if !matches!(last, Ok((true, true, _))) {
                    break;
                }
            }
            last
        }
    };
    let (in_time, ok, output) = match result {
        Ok(r) => r,
        Err(e) => return Err(format!("Could not run the LaTeX engine: {e}")),
    };
    if in_time && ok && pdf.exists() {
        clean_junk(tex, false);
        return Ok(pdf);
    }
    clean_junk(tex, true);
    if !in_time {
        return Err(match engine {
            Engine::Tectonic(_) => NETWORK_MESSAGE.into(),
            Engine::Pdflatex(_) => "pdflatex timed out. If you use MiKTeX, it may be waiting to install a missing package: allow automatic package installation in the MiKTeX Console, then try again.".into(),
        });
    }
    if let Some(line) = std::fs::read_to_string(&log).ok().as_deref().and_then(first_tex_error_line) {
        if matches!(engine, Engine::Tectonic(_)) && not_fetched(&line) {
            eprintln!("a file could not be fetched: {line}");
            return Err(NETWORK_MESSAGE.into());
        }
        return Err(line);
    }
    if not_fetched(&output) {
        return Err(NETWORK_MESSAGE.into());
    }
    Err(output
        .lines()
        .map(str::trim)
        .find(|l| l.to_lowercase().starts_with("error"))
        .unwrap_or("The LaTeX engine failed")
        .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_specials() {
        assert_eq!(latex_escape(r"50% & #1_a {x} ~^\ <|>"),
            r"50\% \& \#1\_a \{x\} \textasciitilde{}\textasciicircum{}\textbackslash{} \textless{}\textbar{}\textgreater{}");
        assert_eq!(normalize_quotes("\u{201C}hi\u{201D} it\u{2019}s"), "``hi'' it's");
        assert_eq!(normalize_quotes("\"Reading aloud\" (\"a talk\")"), "``Reading aloud'' (``a talk'')");
    }

    #[test]
    fn a_missing_file_is_a_failed_download() {
        assert!(not_fetched("! LaTeX Error: File `size11.clo' not found."));
        assert!(not_fetched("error: failed to download the bundle"));
        assert!(!not_fetched("! Undefined control sequence."));
    }

    #[test]
    fn finds_first_error() {
        assert_eq!(first_tex_error_line("ok\n! Undefined control sequence.\n! other"), Some("! Undefined control sequence.".into()));
        assert_eq!(first_tex_error_line("fine"), None);
    }
}
