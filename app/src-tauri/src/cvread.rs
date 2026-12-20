//! Reading an existing CV file (PDF, Word .docx or text) as plain text for Claude to sort.

use std::io::Read;
use std::path::Path;

use quick_xml::events::Event;
use regex::Regex;

use crate::{pdf, take_chars, user, Result};

pub const MAX_IMPORT_CHARS: usize = 40_000; // a longer CV is cut before it goes to Claude
pub const MIN_IMPORT_CHARS: usize = 200; // less than this means the file had no readable text

fn docx_text(path: &Path) -> Result<String> {
    const BROKEN: &str = "This Word file could not be opened. Save it again as .docx or PDF and retry.";
    let xml = (|| -> Option<String> {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
        let mut s = String::new();
        zip.by_name("word/document.xml").ok()?.read_to_string(&mut s).ok()?;
        Some(s)
    })();
    let Some(xml) = xml else { return user(BROKEN) };
    let mut reader = quick_xml::Reader::from_str(&xml);
    let mut lines = Vec::new();
    let mut paras: Vec<String> = Vec::new(); // a stack: text boxes can hold paragraphs inside a paragraph
    let mut in_text = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"w:p" => paras.push(String::new()),
                b"w:t" => in_text = true,
                _ => {}
            },
            Ok(Event::Empty(e)) => {
                if let Some(p) = paras.last_mut() {
                    match e.name().as_ref() {
                        b"w:tab" => p.push('\t'),
                        b"w:br" | b"w:cr" => p.push('\n'),
                        _ => {}
                    }
                }
                if e.name().as_ref() == b"w:p" {
                    lines.push(String::new());
                }
            }
            Ok(Event::Text(t)) if in_text => {
                if let (Some(p), Ok(s)) = (paras.last_mut(), t.unescape()) {
                    p.push_str(&s);
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"w:t" => in_text = false,
                b"w:p" => lines.push(paras.pop().unwrap_or_default()),
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(_) => return user(BROKEN),
            _ => {}
        }
    }
    Ok(lines.join("\n"))
}

/// Plain text of a CV file. The error says what to do instead.
pub fn read_cv(path: &Path) -> Result<String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let text = match ext.as_str() {
        "pdf" => pdf::text(path)?.0,
        "docx" => docx_text(path)?,
        "txt" | "md" => String::from_utf8_lossy(&std::fs::read(path).or_else(|_| user("This file could not be opened."))?).into_owned(),
        "doc" => return user("Old .doc files cannot be read. Open it in Word and save as .docx or PDF."),
        _ => return user("Use a PDF or Word (.docx) file."),
    };
    let text = Regex::new(r"[ \t]+").unwrap().replace_all(&text, " ");
    let text = Regex::new(r"\n\s*\n\s*\n+").unwrap().replace_all(&text, "\n\n");
    let text = text.trim();
    if crate::char_len(text) < MIN_IMPORT_CHARS {
        return user(
            "No text could be read from this file. If it is a scan or a picture, \
             export your CV as a PDF from Word or Google Docs instead.",
        );
    }
    Ok(take_chars(text, MAX_IMPORT_CHARS))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub const LONG: &str = "Staff Nurse at Northgate Hospital. ";

    pub fn docx(dir: &Path, paragraphs: &[&str]) -> std::path::PathBuf {
        let path = dir.join("cv.docx");
        let ns = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let body: String = paragraphs.iter().map(|p| format!("<w:p><w:r><w:t>{p}</w:t></w:r></w:p>")).collect();
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        z.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
        write!(z, r#"<w:document xmlns:w="{ns}"><w:body>{body}</w:body></w:document>"#).unwrap();
        z.finish().unwrap();
        path
    }

    #[test]
    fn reads_docx() {
        let dir = tempfile::tempdir().unwrap();
        let long = LONG.repeat(20);
        let text = read_cv(&docx(dir.path(), &["Priya Shah", &long, "Tea &amp; biscuits"])).unwrap();
        assert!(text.starts_with("Priya Shah\n"), "{text}");
        assert!(text.ends_with("Tea & biscuits"));
    }

    #[test]
    fn too_short_says_scan() {
        let dir = tempfile::tempdir().unwrap();
        let e = read_cv(&docx(dir.path(), &["Priya"])).unwrap_err();
        assert!(e.0.contains("scan"));
    }

    #[test]
    fn old_doc_other_types_and_broken_files() {
        let dir = tempfile::tempdir().unwrap();
        for (name, words) in [("cv.doc", ".docx or PDF"), ("cv.png", "PDF or Word"), ("cv.docx", "could not be opened")] {
            let p = dir.path().join(name);
            std::fs::write(&p, b"x").unwrap();
            assert!(read_cv(&p).unwrap_err().0.contains(words), "{name}");
        }
    }
}
