//! Write the CV and cover letter as LaTeX from the user's material, then check the PDF like an ATS.
//!
//! The Classic template: one column, standard headings, no tables or text boxes, ligatures off
//! and a Unicode text layer, so applicant tracking systems read the words exactly as written.

use std::path::Path;

use chrono::NaiveDate;
use regex::Regex;
use serde_json::{json, Value};

use crate::latex::{latex_escape, normalize_quotes};
use crate::{pdf, Result};

const HEADINGS: [(&str, &str); 8] = [
    ("summary", "Summary"),
    ("experience", "Experience"),
    ("education", "Education"),
    ("skills", "Skills"),
    ("projects", "Projects"),
    ("volunteering", "Volunteering"),
    ("certifications", "Certifications"),
    ("languages", "Languages"),
];

fn heading(key: &str) -> &'static str {
    HEADINGS.iter().find(|(k, _)| *k == key).map(|(_, h)| *h).unwrap_or("")
}

/// One CV look. Every template is one column, with standard headings, no tables, icons or text
/// boxes, ligatures off and a Unicode text layer, so applicant tracking systems read it exactly.
/// `style` defines the commands the body uses:
///   \cvheader{name}{contact}  \cvsep  \cvsection{title}  \cventry{title}{organisation}{dates}{location}
///   \cvdetail{text} (a line under an entry, e.g. a degree's grade)
pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub blurb: &'static str,
    /// What it is based on, and that work's licence (shown in the app's credits).
    pub credit: &'static str,
    size: &'static str,
    margins: &'static str,
    /// Fonts under Tectonic (XeTeX); fontspec is loaded and ligatures are already off.
    fonts_xe: &'static str,
    /// Fonts under pdflatex, used only when Tectonic is missing.
    fonts_pdf: &'static str,
    style: &'static str,
}

pub const TEMPLATES: [Template; 5] = [
    Template {
        id: "classic",
        name: "Classic",
        blurb: "Serif type, name and headings in capitals, a rule under each heading. Suits every role.",
        credit: "Based on resume.cls by Trey Hunner (MIT licence).",
        size: "10pt",
        margins: "top=1.5cm,bottom=1.5cm,left=1.8cm,right=1.8cm",
        fonts_xe: r"\setmainfont{texgyrepagella}[Extension=.otf, UprightFont=*-regular, BoldFont=*-bold, ItalicFont=*-italic, BoldItalicFont=*-bolditalic]",
        fonts_pdf: r"\usepackage{tgpagella}",
        style: r"\linespread{1.06}
\setlist[itemize]{leftmargin=1.1em, itemsep=1pt, topsep=2pt, parsep=0pt, label={\small\textbullet}}
\newcommand{\cvheader}[2]{\begin{center}{\LARGE\bfseries\MakeUppercase{#1}}\par\vspace{4pt}#2\end{center}}
\newcommand{\cvsep}{\quad\textbar\quad}
\newcommand{\cvsection}[1]{\par\vspace{9pt}{\bfseries\MakeUppercase{#1}}\par\vspace{2pt}\hrule height 0.5pt\vspace{5pt}}
\newcommand{\cventry}[4]{\par\vspace{4pt}\textbf{#1}\cvifempty{#2}{}{, #2}\hfill #3\par}
\newcommand{\cvdetail}[1]{\par #1}",
    },
    Template {
        id: "clean",
        name: "Clean",
        blurb: "Small capitals and tight spacing, so a lot fits on one page. Popular in tech and engineering.",
        credit: "Based on Jake's Resume by Jake Gutierrez (MIT licence).",
        size: "11pt",
        margins: "top=1.3cm,bottom=1.3cm,left=1.6cm,right=1.6cm",
        fonts_xe: r"\setmainfont{lmroman10}[Extension=.otf, UprightFont=*-regular, BoldFont=*-bold, ItalicFont=*-italic, BoldItalicFont=*-bolditalic, SmallCapsFont=lmromancaps10-regular.otf]",
        fonts_pdf: r"\usepackage{lmodern}",
        style: r"\AtBeginDocument{\raggedright}
\setlist[itemize]{leftmargin=1.3em, itemsep=0pt, topsep=1pt, parsep=0pt, label={\raisebox{1pt}{\tiny\textbullet}}}
\newcommand{\cvheader}[2]{\begin{center}{\Huge\scshape #1}\par\vspace{4pt}{\small #2}\end{center}\vspace{-6pt}}
\newcommand{\cvsep}{~\textbar~}
\newcommand{\cvsection}[1]{\par\vspace{7pt}{\large\scshape #1}\par\vspace{1pt}\hrule\vspace{4pt}}
\newcommand{\cventry}[4]{\par\vspace{3pt}\cvifempty{#2}{\textbf{#1}\hfill #3}{\textbf{#2}\hfill #4\par{\small\itshape #1}\hfill{\small\itshape #3}}\par}
\newcommand{\cvdetail}[1]{\par{\small #1}}",
    },
    Template {
        id: "banking",
        name: "Banking",
        blurb: "A large centred name and headings in blue with a rule. Formal, with a little colour.",
        credit: "Based on the banking style of moderncv by Xavier Danaux and the moderncv maintainers (LaTeX Project Public License 1.3c).",
        size: "11pt",
        margins: "top=1.6cm,bottom=1.6cm,left=2cm,right=2cm",
        fonts_xe: r"\IfFontExistsTF{XCharter-Roman.otf}{\setmainfont{XCharter}[Extension=.otf, UprightFont=*-Roman, BoldFont=*-Bold, ItalicFont=*-Italic, BoldItalicFont=*-BoldItalic]}{\setmainfont{texgyretermes}[Extension=.otf, UprightFont=*-regular, BoldFont=*-bold, ItalicFont=*-italic, BoldItalicFont=*-bolditalic]}",
        fonts_pdf: r"\usepackage{XCharter}",
        style: r"\definecolor{cvaccent}{HTML}{3873B3}
\setlist[itemize]{leftmargin=1.2em, itemsep=1pt, topsep=2pt, parsep=0pt, label={\color{cvaccent}\small\textbullet}}
\newcommand{\cvheader}[2]{\begin{center}{\fontsize{26}{30}\selectfont\bfseries #1}\par\vspace{6pt}{\small #2}\end{center}\vspace{2pt}}
\newcommand{\cvsep}{\enspace{\color{cvaccent}\textbullet}\enspace}
\newcommand{\cvsection}[1]{\par\vspace{10pt}{\color{cvaccent}\large\bfseries #1\enspace\leaders\hbox{\rule[0.3ex]{1pt}{0.8pt}}\hfill\null}\par\vspace{4pt}}
\newcommand{\cventry}[4]{\par\vspace{4pt}\textbf{#1}\cvifempty{#2}{}{, \textit{#2}}\cvifempty{#4}{}{, #4}\hfill #3\par}
\newcommand{\cvdetail}[1]{\par #1}",
    },
    Template {
        id: "modern",
        name: "Modern",
        blurb: "Clean sans-serif type with red headings. Fresh and confident, for creative and business roles.",
        credit: "Based on Awesome-CV by Claud D. Park (LaTeX Project Public License 1.3c), without its icons.",
        size: "10pt",
        margins: "top=1.2cm,bottom=1.4cm,left=1.6cm,right=1.6cm",
        fonts_xe: r"\IfFontExistsTF{SourceSansPro-Regular.otf}{\setmainfont{SourceSansPro}[Extension=.otf, UprightFont=*-Regular, BoldFont=*-Bold, ItalicFont=*-RegularIt, BoldItalicFont=*-BoldIt]}{\setmainfont{texgyreheros}[Extension=.otf, UprightFont=*-regular, BoldFont=*-bold, ItalicFont=*-italic, BoldItalicFont=*-bolditalic]}",
        fonts_pdf: r"\usepackage[default]{sourcesanspro}",
        style: r"\definecolor{cvaccent}{HTML}{DC3522}\definecolor{cvtext}{HTML}{333333}\definecolor{cvgray}{HTML}{5D5D5D}\definecolor{cvlight}{HTML}{999999}
\AtBeginDocument{\color{cvtext}}
\linespread{1.08}
\setlist[itemize]{leftmargin=1.2em, itemsep=1pt, topsep=2pt, parsep=0pt, label={\color{cvgray}\small\textbullet}}
\newcommand{\cvheader}[2]{\begin{center}{\fontsize{30}{34}\selectfont\bfseries #1}\par\vspace{7pt}{\small\color{cvgray}#2}\end{center}\vspace{2pt}}
\newcommand{\cvsep}{\enspace{\color{cvlight}\textbar}\enspace}
\newcommand{\cvsection}[1]{\par\vspace{10pt}{\fontsize{14}{16}\selectfont\bfseries\color{cvaccent}#1\enspace{\color{cvlight}\leaders\hbox{\rule[0.35ex]{1pt}{0.5pt}}\hfill\null}}\par\vspace{4pt}}
\newcommand{\cventry}[4]{\par\vspace{5pt}\cvifempty{#2}{\textbf{#1}\hfill{\small\itshape\color{cvgray}#3}}{\textbf{#2}\hfill{\small\itshape\color{cvaccent}#4}\par{\small\color{cvgray}#1}\hfill{\small\itshape\color{cvgray}#3}}\par}
\newcommand{\cvdetail}[1]{\par{\small\color{cvgray}#1}}",
    },
    Template {
        id: "formal",
        name: "Formal",
        blurb: "Garamond type, centred headings, employer and place on one line, role and dates on the next. For law, finance and academia.",
        credit: "Based on the CV layout taught by Harvard's Office of Career Services (a public guide, not a template file).",
        size: "11pt",
        margins: "top=1.8cm,bottom=1.8cm,left=2cm,right=2cm",
        fonts_xe: r"\IfFontExistsTF{EBGaramond-Regular.otf}{\setmainfont{EBGaramond}[Extension=.otf, UprightFont=*-Regular, BoldFont=*-Bold, ItalicFont=*-Italic, BoldItalicFont=*-BoldItalic]}{\setmainfont{texgyretermes}[Extension=.otf, UprightFont=*-regular, BoldFont=*-bold, ItalicFont=*-italic, BoldItalicFont=*-bolditalic]}",
        fonts_pdf: r"\usepackage{ebgaramond}",
        style: r"\setlist[itemize]{leftmargin=1.4em, itemsep=1pt, topsep=2pt, parsep=0pt, label={\small\textbullet}}
\newcommand{\cvheader}[2]{\begin{center}{\fontsize{20}{24}\selectfont\bfseries #1}\par\vspace{4pt}{\small #2}\end{center}}
\newcommand{\cvsep}{\enspace\textbullet\enspace}
\newcommand{\cvsection}[1]{\par\vspace{9pt}\centerline{\bfseries\MakeUppercase{#1}}\vspace{1pt}\hrule height 0.4pt\vspace{5pt}}
\newcommand{\cventry}[4]{\par\vspace{4pt}\cvifempty{#2}{\textbf{#1}\hfill #3}{\textbf{#2}\hfill #4\par\textit{#1}\hfill\textit{#3}}\par}
\newcommand{\cvdetail}[1]{\par #1}",
    },
];

/// The template with this id, else Classic.
pub fn template(id: &str) -> &'static Template {
    TEMPLATES.iter().find(|t| t.id == id).unwrap_or(&TEMPLATES[0])
}

pub fn templates_json() -> Value {
    Value::Array(TEMPLATES.iter().map(|t| json!({"id": t.id, "name": t.name, "blurb": t.blurb, "credit": t.credit})).collect())
}

fn preamble(t: &Template, letter: bool) -> String {
    // A letter is a size up with wider margins, in the same type and header as the CV.
    let (size, margins) = if letter {
        (if t.size == "10pt" { "11pt" } else { "12pt" }, "top=2.2cm,bottom=2cm,left=2.4cm,right=2.4cm")
    } else {
        (t.size, t.margins)
    };
    format!(
        r"\documentclass[{size},a4paper]{{article}}
\usepackage[{margins}]{{geometry}}
\usepackage{{iftex}}
\ifXeTeX
  \usepackage{{fontspec}}
  \defaultfontfeatures{{Ligatures={{TeX,NoCommon}}}}
  {fonts_xe}
\else
  \usepackage[T1]{{fontenc}}
  \usepackage[utf8]{{inputenc}}
  {fonts_pdf}
  \input{{glyphtounicode}}\pdfgentounicode=1
  \usepackage{{microtype}}\DisableLigatures{{encoding = *, family = *}}
\fi
\usepackage[hidelinks]{{hyperref}}
\usepackage{{enumitem}}
\usepackage{{xcolor}}
\pagestyle{{empty}}
\setlength{{\parindent}}{{0pt}}
\frenchspacing
\newcommand{{\cvifempty}}[3]{{\if\relax\detokenize{{#1}}\relax #2\else #3\fi}}
{style}
",
        fonts_xe = t.fonts_xe,
        fonts_pdf = t.fonts_pdf,
        style = t.style
    )
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn strs(v: &Value, k: &str) -> Vec<String> {
    v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default()
}

pub fn esc(text: &str) -> String {
    latex_escape(&normalize_quotes(&text.split_whitespace().collect::<Vec<_>>().join(" ")))
}

fn dates(e: &Value) -> String {
    let start = s(e, "start").trim();
    let mut end = s(e, "end").trim();
    if ["now", "present", "current"].contains(&end.to_lowercase().as_str()) {
        end = "Present";
    }
    match (start, end) {
        ("", e) | (e, "") => e.to_string(),
        (a, b) => format!("{a} to {b}"),
    }
}

pub fn contact_line(d: &Value) -> String {
    let mut bits: Vec<String> = ["location", "email", "phone"].iter().map(|k| s(d, k)).filter(|v| !v.is_empty()).map(esc).collect();
    bits.extend(strs(d, "links").iter().map(|x| esc(x)));
    bits.join(r"\cvsep{}")
}

fn header(d: &Value) -> String {
    format!(r"\cvheader{{{}}}{{{}}}", esc(s(d, "name")), contact_line(d))
}

/// Entries in material order; with picks, only picked entries and their picked achievements, in order.
fn entries(list: Option<&Value>, picks: Option<&Value>, inline: bool) -> Vec<String> {
    let mut out = Vec::new();
    for e in list.and_then(Value::as_array).into_iter().flatten() {
        let ach = strs(e, "achievements");
        let chosen: Vec<String> = match picks {
            Some(p) => match p.get(s(e, "id")).and_then(Value::as_array) {
                Some(order) => order.iter().filter_map(Value::as_u64).filter_map(|i| ach.get(i as usize).cloned()).collect(),
                None => continue,
            },
            None => ach,
        };
        out.push(format!(
            r"\cventry{{{}}}{{{}}}{{{}}}{{{}}}",
            esc(s(e, "title")),
            esc(s(e, "organisation")),
            esc(&dates(e)),
            esc(s(e, "location"))
        ));
        if !chosen.is_empty() && inline {
            out.push(format!(r"\cvdetail{{{}}}", esc(&chosen.join("; "))));
        } else if !chosen.is_empty() {
            let items: String = chosen.iter().map(|a| format!(r"\item {}", esc(a))).collect();
            out.push(format!(r"\begin{{itemize}}{items}\end{{itemize}}"));
        }
    }
    out
}

pub fn cv_tex(m: &Value, sel: &Value, summary: &str, skills: &[String], t: &Template) -> String {
    let mut body = vec![header(&m["details"])];
    let mut section = |key: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            body.push(format!(r"\cvsection{{{}}}", heading(key)));
            body.extend(lines);
        }
    };
    if !summary.trim().is_empty() {
        section("summary", vec![esc(summary)]);
    }
    let empty = json!({});
    section("experience", entries(m.get("experience"), Some(sel.get("experience").unwrap_or(&empty)), false));
    section("education", entries(m.get("education"), None, true));
    if !skills.is_empty() {
        section("skills", vec![skills.iter().map(|x| esc(x)).collect::<Vec<_>>().join(", ")]);
    }
    for sec in ["projects", "volunteering"] {
        section(sec, entries(m.get(sec), Some(sel.get(sec).unwrap_or(&empty)), false));
    }
    for key in ["certifications", "languages"] {
        let items = strs(m, key);
        if !items.is_empty() {
            section(key, vec![items.iter().map(|x| esc(x)).collect::<Vec<_>>().join(", ")]);
        }
    }
    format!("{}\\begin{{document}}\n{}\n\\end{{document}}\n", preamble(t, false), body.join("\n"))
}

pub fn letter_tex(m: &Value, body: &str, company: &str, today: NaiveDate, t: &Template) -> String {
    let d = &m["details"];
    let when = today.format("%-d %B %Y").to_string();
    let paras: Vec<String> = Regex::new(r"\n\s*\n").unwrap().split(body.trim()).filter(|p| !p.trim().is_empty()).map(esc).collect();
    let company_line = if company.trim().is_empty() { String::new() } else { format!("{}\n\n", esc(company)) };
    format!(
        "{}\\begin{{document}}\n{}\n\\setlength{{\\parskip}}{{0.9em}}\n\\vspace{{1em}}\n{when}\n\n\
         {company_line}Dear Hiring Manager,\n\n{}\n\nKind regards,\\\\\n{}\n\\end{{document}}\n",
        preamble(t, true),
        header(d),
        paras.join("\n\n"),
        esc(s(d, "name"))
    )
}

// ---- reading the PDF back, as an applicant tracking system would ----

fn is_ligature(c: char) -> bool {
    ('\u{FB00}'..='\u{FB06}').contains(&c)
}

/// Plain checks on the text a machine reads from the CV, and which of the ad's terms it contains.
pub fn ats_check(cv_pdf: &Path, m: &Value, requirements: &Value) -> Result<Value> {
    let (text, pages) = pdf::text(cv_pdf)?;
    Ok(ats_from_text(&text, pages, m, requirements))
}

pub fn ats_from_text(text: &str, pages: usize, m: &Value, requirements: &Value) -> Value {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let low = flat.to_lowercase();
    let d = &m["details"];
    let name = s(d, "name");
    let email = s(d, "email");
    let mut checks = Vec::new();
    let mut add = |ok: bool, label: String, detail: String| checks.push(json!({"ok": ok, "label": label, "detail": detail}));

    let first = text.trim().lines().next().unwrap_or("").trim();
    let name_ok = !name.is_empty() && first.to_lowercase() == name.to_lowercase();
    let first_short: String = first.chars().take(40).collect();
    add(
        name_ok,
        "Your name is the first line".into(),
        if first.to_lowercase() == name.to_lowercase() { String::new() } else { format!("A machine reads the first line as \u{201C}{first_short}\u{201D}.") },
    );
    add(
        email.is_empty() || low.contains(&email.to_lowercase()),
        "Email can be read".into(),
        if email.is_empty() { "Add your email in My material.".into() } else { String::new() },
    );
    let found: Vec<&str> = HEADINGS
        .iter()
        .map(|(_, h)| *h)
        .filter(|h| text.lines().any(|l| l.trim().eq_ignore_ascii_case(h))) // headings print in capitals
        .collect();
    add(found.len() >= 3, "Standard section headings".into(), found.join(", "));
    let joined = text.chars().any(is_ligature);
    add(
        !joined,
        "Text copies out letter for letter".into(),
        if joined { "Some letter pairs are joined and may be misread.".into() } else { String::new() },
    );
    add(
        pages <= 2,
        format!("{pages} page{}", if pages == 1 { "" } else { "s" }),
        if pages <= 2 { String::new() } else { "Most employers expect one or two pages.".into() },
    );

    let mut terms = Vec::new();
    for r in requirements.as_array().into_iter().flatten() {
        for t in strs(r, "terms") {
            // Whole words, allowing endings: "mentor" matches "mentored" and "mentoring".
            let needle = t.to_lowercase();
            let hit = !needle.is_empty()
                && low.match_indices(&needle).any(|(i, _)| {
                    low[..i].chars().next_back().is_none_or(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
                });
            terms.push(json!({"term": t, "found": hit, "status": s(r, "status")}));
        }
    }
    json!({"checks": checks, "terms": terms, "pages": pages, "words": flat.split(' ').filter(|w| !w.is_empty()).count()})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tailor::tests::sample;

    #[test]
    fn cv_has_picked_items_in_order_and_escapes() {
        let mut m = sample();
        m["experience"][0]["achievements"][0] = json!("Cut costs by 50% & more");
        let sel = json!({"experience": {"r1": [2, 0]}, "projects": {}});
        let tex = cv_tex(&m, &sel, "Nurse_1", &["IV therapy".into()], template("classic"));
        assert!(tex.find("Cut missed checks").unwrap() < tex.find(r"Cut costs by 50\% \& more").unwrap());
        assert!(!tex.contains("Mentored 6 students"));
        assert!(!tex.contains("Healthcare Assistant")); // not in the selection
        assert!(!tex.contains("Ward newsletter"));
        assert!(tex.contains(r"Nurse\_1"));
        assert!(tex.contains("2021 to Present"));
        assert!(tex.contains("NoCommon")); // ligatures off for ATS
        assert!(tex.contains(r"\cventry{Staff Nurse}{Northgate}{2021 to Present}{}"));
        assert!(tex.contains(r"\cvsection{Certifications}"));
    }

    #[test]
    fn letter() {
        let tex = letter_tex(&sample(), "One.\n\nTwo & three.", "Kestrel", NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(), template("modern"));
        assert!(tex.contains("20 December 2026"));
        assert!(tex.contains("One.\n\nTwo \\& three."));
        assert!(tex.contains("Dear Hiring Manager,"));
        assert!(tex.contains("Kestrel\n\nDear"));
        assert!(tex.contains(r"\cvheader{Priya Shah}"));
        assert!(tex.contains("DC3522")); // the letter uses the CV template's style
        assert_eq!(template("nope").id, "classic");
    }

    #[test]
    fn ats_reads_text() {
        let text = "Priya Shah\nLeeds | priya@example.com\nSUMMARY\nNurse\nEXPERIENCE\nMentored students\nEducation\nBSc\nSkills\nIV therapy";
        let out = ats_from_text(text, 1, &sample(), &json!([{"terms": ["mentor", "cannulation", "entor"], "status": "partial"}]));
        assert!(out["checks"].as_array().unwrap().iter().all(|c| c["ok"] == true), "{}", out["checks"]);
        let found: Vec<bool> = out["terms"].as_array().unwrap().iter().map(|t| t["found"].as_bool().unwrap()).collect();
        assert_eq!(found, [true, false, false]); // "entor" is inside a word, so it does not count
    }
}
