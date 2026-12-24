//! Reading an existing CV file (PDF, Word .docx or text) as plain text for Claude to sort.

use std::io::Read;
use std::path::Path;

use quick_xml::events::Event;
use regex::Regex;

use crate::{pdf, take_chars, user, Result};

pub const MAX_IMPORT_CHARS: usize = 40_000; // a longer CV is cut before it goes to Claude
pub const MIN_IMPORT_CHARS: usize = 200; // less than this means the file had no readable text

const MAX_LINKS: usize = 40;

/// The addresses behind clickable words ("LinkedIn"), which the text alone does not show, as lines
/// for Claude. Ones already written out in the text are left out.
fn links_note(text: &str, links: &[(String, String)]) -> String {
    let lower = text.to_lowercase();
    let start = Regex::new(r"(?i)^(https?://(www\.)?|mailto:|tel:)").unwrap();
    let mut seen: Vec<String> = Vec::new();
    let mut lines = Vec::new();
    for (label, uri) in links {
        let uri = uri.trim();
        if !start.is_match(uri) || uri.chars().any(char::is_whitespace) {
            continue; // a place in the file itself, or not an address
        }
        let mut address = start.replace(uri, "").trim_end_matches('/').to_string();
        if uri.to_lowercase().starts_with("mailto:") {
            address = address.split('?').next().unwrap_or("").to_string();
        }
        let key = address.to_lowercase();
        if key.is_empty() || lower.contains(&key) || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
        lines.push(if label.is_empty() { address } else { format!("{}: {address}", take_chars(&label, 80)) });
        if lines.len() == MAX_LINKS {
            break;
        }
    }
    if lines.is_empty() { String::new() } else { format!("\n\nClickable links in this file:\n{}", lines.join("\n")) }
}

/// Where the links of a Word file go: (the part's name, the link's id, the address).
fn docx_targets(zip: &mut zip::ZipArchive<std::fs::File>) -> Vec<(String, String, String)> {
    let parts: Vec<String> = zip.file_names().filter(|n| n.starts_with("word/_rels/") && n.ends_with(".rels")).map(String::from).collect();
    let mut out = Vec::new();
    for part in parts {
        let mut xml = String::new();
        if zip.by_name(&part).ok().and_then(|mut f| f.read_to_string(&mut xml).ok()).is_none() {
            continue;
        }
        let mut reader = quick_xml::Reader::from_str(&xml);
        while let Ok(event) = reader.read_event() {
            let e = match event {
                Event::Eof => break,
                Event::Empty(e) | Event::Start(e) => e,
                _ => continue,
            };
            let get = |k: &str| e.try_get_attribute(k).ok().flatten().and_then(|a| a.unescape_value().ok()).unwrap_or_default().into_owned();
            if get("Type").ends_with("/hyperlink") {
                out.push((part.clone(), get("Id"), get("Target")));
            }
        }
    }
    out
}

/// The text of a Word file, and its clickable links as (words, address).
fn docx_text(path: &Path) -> Result<(String, Vec<(String, String)>)> {
    const BROKEN: &str = "This Word file could not be opened. Save it again as .docx or PDF and retry.";
    let read = (|| -> Option<_> {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
        let mut s = String::new();
        zip.by_name("word/document.xml").ok()?.read_to_string(&mut s).ok()?;
        let targets = docx_targets(&mut zip);
        Some((s, targets))
    })();
    let Some((xml, targets)) = read else { return user(BROKEN) };
    let mut labels: Vec<(String, String)> = Vec::new(); // a link's id and its words
    let mut link: Option<(String, usize)> = None; // the link being read, and where its words start
    let mut reader = quick_xml::Reader::from_str(&xml);
    let mut lines = Vec::new();
    let mut paras: Vec<String> = Vec::new(); // a stack: text boxes can hold paragraphs inside a paragraph
    let mut in_text = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"w:p" => paras.push(String::new()),
                b"w:t" => in_text = true,
                b"w:hyperlink" => {
                    let id = e.try_get_attribute("r:id").ok().flatten().and_then(|a| a.unescape_value().ok()).unwrap_or_default().into_owned();
                    link = Some((id, paras.last().map_or(0, String::len)));
                }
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
                b"w:hyperlink" => {
                    if let (Some((id, from)), Some(p)) = (link.take(), paras.last()) {
                        labels.push((id, p.get(from..).unwrap_or("").to_string()));
                    }
                }
                b"w:p" => lines.push(paras.pop().unwrap_or_default()),
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(_) => return user(BROKEN),
            _ => {}
        }
    }
    let links = targets
        .into_iter()
        .map(|(part, id, to)| {
            let body = part == "word/_rels/document.xml.rels"; // headers and footers number their links again from 1
            let words = labels.iter().find(|(i, _)| body && *i == id).map(|(_, w)| w.clone()).unwrap_or_default();
            (words, to)
        })
        .collect();
    Ok((lines.join("\n"), links))
}

/// Plain text of a CV file, with the addresses of its clickable links at the end. The error says what to do instead.
pub fn read_cv(path: &Path) -> Result<String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let (text, links) = match ext.as_str() {
        "pdf" => (pdf::text(path)?.0, pdf::links(path).unwrap_or_default()),
        "docx" => docx_text(path)?,
        "txt" | "md" => {
            (String::from_utf8_lossy(&std::fs::read(path).or_else(|_| user("This file could not be opened."))?).into_owned(), vec![])
        }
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
    let note = links_note(text, &links);
    Ok(take_chars(text, MAX_IMPORT_CHARS) + &note)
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
    fn reads_the_address_behind_a_clickable_word() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("linked.docx");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("word/document.xml", o).unwrap();
        write!(z, r#"<w:document xmlns:w="w" xmlns:r="r"><w:body><w:p><w:r><w:t>Priya Shah | </w:t></w:r><w:hyperlink r:id="rId4"><w:r><w:t>LinkedIn</w:t></w:r></w:hyperlink></w:p><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:body></w:document>"#, LONG.repeat(20)).unwrap();
        let rel = |id: &str, to: &str| format!(r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{to}" TargetMode="External"/>"#);
        z.start_file("word/_rels/document.xml.rels", o).unwrap();
        write!(z, r#"<Relationships>{}<Relationship Id="rId1" Type="x/styles" Target="styles.xml"/></Relationships>"#, rel("rId4", "https://www.linkedin.com/in/priya-shah/")).unwrap();
        z.start_file("word/_rels/header1.xml.rels", o).unwrap();
        write!(z, "<Relationships>{}</Relationships>", rel("rId4", "https://priyashah.example.com")).unwrap();
        z.finish().unwrap();
        let text = read_cv(&path).unwrap();
        assert!(text.starts_with("Priya Shah | LinkedIn\n"), "{text}");
        let note = text.split("Clickable links in this file:\n").nth(1).unwrap();
        let mut lines: Vec<&str> = note.lines().collect();
        lines.sort();
        assert_eq!(lines, ["LinkedIn: linkedin.com/in/priya-shah", "priyashah.example.com"]);
    }

    #[test]
    fn links_already_in_the_text_or_inside_the_file_are_left_out() {
        let l = |a: &str, b: &str| (a.to_string(), b.to_string());
        let links = [l("", "https://github.com/priya"), l("Top", "#top"), l("Email", "mailto:priya@example.com?subject=Hi"), l("Email", "mailto:priya@example.com")];
        assert_eq!(links_note("See GitHub.com/priya", &links), "\n\nClickable links in this file:\nEmail: priya@example.com");
        assert_eq!(links_note("Plain", &[]), "");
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
