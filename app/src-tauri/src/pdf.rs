//! Reading and drawing PDFs with PDFium, the PDF engine inside Chrome.
//!
//! The library ships beside the app (see paths::pdfium_dir) and is loaded once, on first use.

use std::io::Cursor;
use std::path::Path;
use std::sync::OnceLock;

use pdfium_render::prelude::*;

use crate::{paths, user, Result};

fn pdfium() -> Result<&'static Pdfium> {
    static PDFIUM: OnceLock<Option<Pdfium>> = OnceLock::new();
    PDFIUM
        .get_or_init(|| {
            let dir = paths::pdfium_dir()?;
            match Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&dir)) {
                Ok(bindings) => Some(Pdfium::new(bindings)),
                Err(e) => {
                    eprintln!("could not load PDFium from {}: {e}", dir.display());
                    None
                }
            }
        })
        .as_ref()
        .map_or_else(|| user("CV Builder could not load its PDF reader. Reinstall the app."), Ok)
}

fn open<'a>(p: &'a Pdfium, path: &Path) -> Result<PdfDocument<'a>> {
    p.load_pdf_from_file(path, None).or_else(|e| {
        eprintln!("could not open {}: {e}", path.display());
        user("This PDF could not be opened. If it has a password, save a copy without one.")
    })
}

/// All the text a machine reads from a PDF, page after page, and the number of pages.
pub fn text(path: &Path) -> Result<(String, usize)> {
    let pages = pages_text(path)?;
    let n = pages.len();
    Ok((pages.join("\n"), n))
}

/// The text of each page.
pub fn pages_text(path: &Path) -> Result<Vec<String>> {
    let p = pdfium()?;
    let doc = open(p, path)?;
    let mut pages = Vec::new();
    for page in doc.pages().iter() {
        let t = page.text().map(|t| t.all()).unwrap_or_default();
        pages.push(t.replace("\r\n", "\n").replace('\r', "\n"));
    }
    Ok(pages)
}

/// The clickable links of a PDF: the words each one sits on, and its address.
pub fn links(path: &Path) -> Result<Vec<(String, String)>> {
    let p = pdfium()?;
    let doc = open(p, path)?;
    let mut out = Vec::new();
    for page in doc.pages().iter() {
        let words = page.text().ok();
        for link in page.links().iter() {
            let Some(uri) = link.action().and_then(|a| a.as_uri_action().and_then(|u| u.uri().ok())) else { continue };
            let label = match (&words, link.rect()) {
                (Some(w), Ok(r)) => w.inside_rect(r),
                _ => String::new(),
            };
            out.push((label, uri));
        }
    }
    Ok(out)
}

/// PNG images of the first pages, `width` pixels wide.
pub fn render_pages(path: &Path, width: i32, max_pages: usize) -> Result<Vec<Vec<u8>>> {
    let p = pdfium()?;
    let doc = open(p, path)?;
    let config = PdfRenderConfig::new().set_target_width(width);
    let mut out = Vec::new();
    for page in doc.pages().iter().take(max_pages) {
        let image = page
            .render_with_config(&config)
            .and_then(|bitmap| bitmap.as_image())
            .or_else(|e| {
                eprintln!("could not draw a page of {}: {e}", path.display());
                user("A page of this PDF could not be shown.")
            })?;
        let mut png = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .or_else(|e| user(format!("A page of this PDF could not be shown. {e}")))?;
        out.push(png);
    }
    Ok(out)
}
