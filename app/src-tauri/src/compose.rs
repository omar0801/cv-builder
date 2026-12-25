//! Write the CV and cover letter as LaTeX from the user's material, then check the PDF like an ATS.
//!
//! The Classic template: one column, standard headings, no tables or text boxes, ligatures off
//! and a Unicode text layer, so applicant tracking systems read the words exactly as written.

use std::path::Path;

use chrono::NaiveDate;
use regex::Regex;
use serde_json::{json, Value};

use crate::latex::{latex_escape, normalize_quotes};
use crate::{pdf, technical, Result};

/// Every section a CV can have, in the usual order.
const HEADINGS: [(&str, &str); 11] = [
    ("summary", "Summary"),
    ("experience", "Experience"),
    ("education", "Education"),
    ("skills", "Skills"),
    ("projects", "Projects"),
    ("volunteering", "Volunteering"),
    ("certifications", "Certifications"),
    ("languages", "Languages"),
    ("awards", "Awards"),
    ("publications", "Publications"),
    ("interests", "Interests"),
];

pub(crate) fn heading(key: &str) -> &'static str {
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
    /// The style's \cventry puts the organisation in bold above the title. Projects are then
    /// passed with title and organisation swapped, so the project's own name leads.
    org_first: bool,
    /// Laid out by technical.rs; the fields above, from `size` on, are then not used.
    pub own: bool,
}

pub const TEMPLATES: [Template; 6] = [
    Template {
        id: "classic",
        org_first: false,
        own: false,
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
\newcommand{\cvsep}{\nobreak\quad\textbar\quad}
\newcommand{\cvsection}[1]{\par\vspace{9pt}{\bfseries\MakeUppercase{#1}}\par\nobreak\vspace{2pt}\hrule height 0.5pt\nobreak\vspace{5pt}}
\newcommand{\cventry}[4]{\par\vspace{4pt}\textbf{#1}\cvifempty{#2}{}{, #2}\hfill #3\par}
\newcommand{\cvdetail}[1]{\par\nobreak #1}",
    },
    Template {
        id: "clean",
        org_first: true,
        own: false,
        name: "Clean",
        blurb: "Small capitals and tight spacing, so a lot fits on one page. Good when you have plenty to show.",
        credit: "Based on Jake's Resume by Jake Gutierrez (MIT licence).",
        size: "11pt",
        margins: "top=1.3cm,bottom=1.3cm,left=1.6cm,right=1.6cm",
        fonts_xe: r"\setmainfont{lmroman10}[Extension=.otf, UprightFont=*-regular, BoldFont=*-bold, ItalicFont=*-italic, BoldItalicFont=*-bolditalic, SmallCapsFont=lmromancaps10-regular.otf]",
        fonts_pdf: r"\usepackage{lmodern}",
        style: r"\setlist[itemize]{leftmargin=1.3em, itemsep=0pt, topsep=1pt, parsep=0pt, label={\raisebox{1pt}{\tiny\textbullet}}}
\newcommand{\cvheader}[2]{\begin{center}{\Huge\scshape #1}\par\vspace{4pt}{\small #2}\end{center}\vspace{-6pt}}
\newcommand{\cvsep}{\nobreak\space\textbar\space}
\newcommand{\cvsection}[1]{\par\vspace{7pt}{\large\scshape #1}\par\nobreak\vspace{1pt}\hrule\nobreak\vspace{4pt}}
\newcommand{\cventry}[4]{\par\vspace{3pt}\cvifempty{#2}{\textbf{#1}\hfill #3}{\textbf{#2}\hfill #4\par\nobreak{\small\itshape #1}\hfill{\small\itshape #3}}\par}
\newcommand{\cvdetail}[1]{\par\nobreak{\small #1}}",
    },
    Template {
        id: "banking",
        org_first: false,
        own: false,
        name: "Centred",
        blurb: "A large centred name and headings in blue with a rule. Formal, with a little colour.",
        credit: "Based on the banking style of moderncv by Xavier Danaux and the moderncv maintainers (LaTeX Project Public License 1.3c).",
        size: "11pt",
        margins: "top=1.6cm,bottom=1.6cm,left=2cm,right=2cm",
        fonts_xe: r"\IfFontExistsTF{XCharter-Roman.otf}{\setmainfont{XCharter}[Extension=.otf, UprightFont=*-Roman, BoldFont=*-Bold, ItalicFont=*-Italic, BoldItalicFont=*-BoldItalic]}{\setmainfont{texgyretermes}[Extension=.otf, UprightFont=*-regular, BoldFont=*-bold, ItalicFont=*-italic, BoldItalicFont=*-bolditalic]}",
        fonts_pdf: r"\usepackage{XCharter}",
        style: r"\definecolor{cvaccent}{HTML}{3873B3}
\setlist[itemize]{leftmargin=1.2em, itemsep=1pt, topsep=2pt, parsep=0pt, label={\color{cvaccent}\small\textbullet}}
\newcommand{\cvheader}[2]{\begin{center}{\fontsize{26}{30}\selectfont\bfseries #1}\par\vspace{6pt}{\small #2}\end{center}\vspace{2pt}}
\newcommand{\cvsep}{\nobreak\hspace{0.5em}{\color{cvaccent}\textbullet}\hspace{0.5em}}
\newcommand{\cvsection}[1]{\par\vspace{10pt}{\color{cvaccent}\large\bfseries #1\enspace\leaders\hbox{\rule[0.3ex]{1pt}{0.8pt}}\hfill\null}\par\nobreak\vspace{4pt}}
\newcommand{\cventry}[4]{\par\vspace{4pt}\textbf{#1}\cvifempty{#2}{}{, \textit{#2}}\cvifempty{#4}{}{, #4}\hfill #3\par}
\newcommand{\cvdetail}[1]{\par\nobreak #1}",
    },
    Template {
        id: "modern",
        org_first: true,
        own: false,
        name: "Modern",
        blurb: "Clean sans-serif type with red headings. Fresh and confident, for creative and business roles.",
        credit: "Based on Awesome-CV by Claud D. Park (LaTeX Project Public License 1.3c), without its icons.",
        size: "10pt",
        margins: "top=1.2cm,bottom=1.4cm,left=1.6cm,right=1.6cm",
        // TeX Gyre Heros, not Source Sans Pro: Source Sans gives hyphens back as U+2011 (see ats_check).
        fonts_xe: r"\setmainfont{texgyreheros}[Extension=.otf, UprightFont=*-regular, BoldFont=*-bold, ItalicFont=*-italic, BoldItalicFont=*-bolditalic]",
        fonts_pdf: r"\usepackage[default]{sourcesanspro}",
        style: r"\definecolor{cvaccent}{HTML}{DC3522}\definecolor{cvtext}{HTML}{333333}\definecolor{cvgray}{HTML}{5D5D5D}\definecolor{cvlight}{HTML}{999999}
\AtBeginDocument{\color{cvtext}}
\linespread{1.08}
\setlist[itemize]{leftmargin=1.2em, itemsep=1pt, topsep=2pt, parsep=0pt, label={\color{cvgray}\small\textbullet}}
\newcommand{\cvheader}[2]{\begin{center}{\fontsize{30}{34}\selectfont\bfseries #1}\par\vspace{7pt}{\small\color{cvgray}#2}\end{center}\vspace{2pt}}
\newcommand{\cvsep}{\nobreak\hspace{0.5em}{\color{cvlight}\textbar}\hspace{0.5em}}
\newcommand{\cvsection}[1]{\par\vspace{10pt}{\fontsize{14}{16}\selectfont\bfseries\color{cvaccent}#1\enspace{\color{cvlight}\leaders\hbox{\rule[0.35ex]{1pt}{0.5pt}}\hfill\null}}\par\nobreak\vspace{4pt}}
\newcommand{\cventry}[4]{\par\vspace{5pt}\cvifempty{#2}{\textbf{#1}\hfill{\small\itshape\color{cvgray}#3}}{\textbf{#2}\hfill{\small\itshape\color{cvaccent}#4}\par\nobreak{\small\color{cvgray}#1}\hfill{\small\itshape\color{cvgray}#3}}\par}
\newcommand{\cvdetail}[1]{\par\nobreak{\small\color{cvgray}#1}}",
    },
    Template {
        id: "formal",
        org_first: true,
        own: false,
        name: "Formal",
        blurb: "Garamond type, centred headings, employer and place on one line, role and dates on the next. For law, finance and academia.",
        credit: "Based on the CV layout taught by Harvard's Office of Career Services (a public guide, not a template file).",
        size: "11pt",
        margins: "top=1.8cm,bottom=1.8cm,left=2cm,right=2cm",
        fonts_xe: r"\IfFontExistsTF{EBGaramond-Regular.otf}{\setmainfont{EBGaramond}[Extension=.otf, UprightFont=*-Regular, BoldFont=*-Bold, ItalicFont=*-Italic, BoldItalicFont=*-BoldItalic]}{\setmainfont{texgyretermes}[Extension=.otf, UprightFont=*-regular, BoldFont=*-bold, ItalicFont=*-italic, BoldItalicFont=*-bolditalic]}",
        fonts_pdf: r"\usepackage{ebgaramond}",
        style: r"\setlist[itemize]{leftmargin=1.4em, itemsep=1pt, topsep=2pt, parsep=0pt, label={\small\textbullet}}
\newcommand{\cvheader}[2]{\begin{center}{\fontsize{20}{24}\selectfont\bfseries #1}\par\vspace{4pt}{\small #2}\end{center}}
\newcommand{\cvsep}{\nobreak\hspace{0.5em}\textbullet\hspace{0.5em}}
\newcommand{\cvsection}[1]{\par\vspace{9pt}\centerline{\bfseries\MakeUppercase{#1}}\nobreak\vspace{1pt}\hrule height 0.4pt\nobreak\vspace{5pt}}
\newcommand{\cventry}[4]{\par\vspace{4pt}\cvifempty{#2}{\textbf{#1}\hfill #3}{\textbf{#2}\hfill #4\par\nobreak\textit{#1}\hfill\textit{#3}}\par}
\newcommand{\cvdetail}[1]{\par\nobreak #1}",
    },
    Template {
        id: "technical",
        own: true,
        org_first: false,
        name: "Technical",
        blurb: "Compact serif type, blue links and skills in rows, so the most fits on one page. For technical and academic work.",
        credit: "Omar Barouni's own CV, made with resume.cls by Trey Hunner (free to copy with its notice).",
        size: "",
        margins: "",
        fonts_xe: "",
        fonts_pdf: "",
        style: "",
    },
];

/// The template with this id, else Classic.
pub fn template(id: &str) -> &'static Template {
    TEMPLATES.iter().find(|t| t.id == id).unwrap_or(&TEMPLATES[0])
}

pub fn templates_json() -> Value {
    Value::Array(TEMPLATES.iter().map(|t| json!({"id": t.id, "name": t.name, "blurb": t.blurb, "credit": t.credit, "order": if t.own { section_order(&technical::ORDER.map(String::from)) } else { vec![] }})).collect())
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
\hyphenpenalty=10000 % words are never split across lines, nor pushed apart to fill one
% A heading, or a role's title, never ends a page without the words below it.
\makeatletter\@beginparpenalty=10000\makeatother \clubpenalty=10000 \widowpenalty=10000
\AtBeginDocument{{\raggedright\linepenalty=1000}} % fewer lines, where closing the spaces a little saves one
\newcommand{{\cvifempty}}[3]{{\if\relax\detokenize{{#1}}\relax #2\else #3\fi}}
{style}
",
        fonts_xe = t.fonts_xe,
        fonts_pdf = t.fonts_pdf,
        style = t.style
    )
}

pub(crate) fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

pub(crate) fn strs(v: &Value, k: &str) -> Vec<String> {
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
    // Each item is kept whole (\mbox), so a long line breaks between items, never inside one.
    let relocate = if d["relocate"] == true { "Open to relocation" } else { "" };
    let mut items = vec![(s(d, "location").to_string(), None), (relocate.into(), None), (s(d, "email").into(), address(s(d, "email"), false)), (s(d, "phone").into(), address(s(d, "phone"), true))];
    items.extend(strs(d, "links").into_iter().map(|x| (x.clone(), address(&x, false))));
    items.iter().filter(|(x, _)| !x.is_empty()).map(|(x, to)| {
        let shown = format!(r"\mbox{{{}}}", esc(x));
        to.as_ref().map_or(shown.clone(), |to| format!(r"\href{{{to}}}{{{shown}}}"))
    }).collect::<Vec<_>>().join(r"\cvsep{}")
}

/// A well known site's own name, which may stand for the address.
pub(crate) fn site_name(x: &str) -> Option<&'static str> {
    let low = x.to_lowercase();
    let host = low.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or("");
    [("linkedin.com", "LinkedIn"), ("github.com", "GitHub"), ("gitlab.com", "GitLab"), ("orcid.org", "ORCID")]
        .into_iter().find(|(h, _)| host == *h || host.ends_with(&format!(".{h}"))).map(|(_, n)| n)
}

/// Where a contact item goes when it is clicked, ready for \href; None when it is not an address.
pub(crate) fn address(x: &str, phone: bool) -> Option<String> {
    let x = x.trim();
    let uri = if phone {
        let number: String = x.replace("(0)", "").chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
        if number.len() < 5 { return None }
        format!("tel:{number}")
    } else if x.contains(char::is_whitespace) || !x.contains('.') {
        return None;
    } else if x.contains('@') && !x.contains('/') {
        format!("mailto:{x}")
    } else if Regex::new(r"(?i)^https?://").unwrap().is_match(x) {
        x.to_string()
    } else {
        format!("https://{x}")
    };
    let mut out = String::new();
    for b in uri.bytes() {
        match b {
            b'%' | b'#' | b'&' | b'_' => { out.push('\\'); out.push(b as char) }
            b if b.is_ascii_alphanumeric() || b"-.:/?@+=,;!*'()[]".contains(&b) => out.push(b as char),
            b => out.push_str(&format!(r"\%{b:02X}")),
        }
    }
    Some(out)
}

/// The marks a user may type in their material: **bold**, _italic_ and [words](https://address).
fn marks() -> &'static Regex {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\*\*(?P<b>[^\s*](?:.*?[^\s*])?)\*\*|\[(?P<w>[^\[\]]+)\]\((?P<to>https?://[^\s()]+)\)|(?P<pre>^|[\s(])_(?P<i>[^\s_](?:[^_]*[^\s_])?)_(?P<post>$|[\s.,;:)!?])").unwrap())
}

/// Text as LaTeX, with its marks set as bold, italics and links.
pub fn rich(text: &str) -> String {
    fn set(t: &str) -> String {
        let Some(c) = marks().captures(t) else { return latex_escape(t) };
        let all = c.get(0).unwrap();
        let mid = if let Some(b) = c.name("b") {
            format!(r"\textbf{{{}}}", set(b.as_str()))
        } else if let Some(i) = c.name("i") {
            format!(r"{}\textit{{{}}}{}", latex_escape(&c["pre"]), set(i.as_str()), latex_escape(&c["post"]))
        } else {
            match address(&c["to"], false) {
                Some(to) => format!(r"\href{{{to}}}{{\raisebox{{0pt}}[\height][0pt]{{\underline{{{}}}}}}}", set(&c["w"])),
                None => set(&c["w"]),
            }
        };
        format!("{}{mid}{}", latex_escape(&t[..all.start()]), set(&t[all.end()..]))
    }
    set(&normalize_quotes(&text.split_whitespace().collect::<Vec<_>>().join(" ")))
}

/// The words alone, without their marks.
pub fn unmarked(text: &str) -> String {
    let mut t = text.to_string();
    while marks().is_match(&t) {
        t = marks().replace(&t, "$pre$b$w$i$post").into_owned();
    }
    t
}

/// Running text. The last two words stay together, so that no line ends up with one short word on it.
fn para(text: &str) -> String {
    let t = rich(text);
    let words: Vec<&str> = t.split(' ').collect();
    match t.rfind(' ') {
        Some(at) if words.len() >= 8 && words[words.len() - 2..].concat().len() <= 30 => format!("{}~{}", &t[..at], &t[at + 1..]),
        _ => t,
    }
}

fn header(d: &Value) -> String {
    format!(r"\cvheader{{{}}}{{{}}}", esc(s(d, "name")), contact_line(d))
}

/// An entry's achievements to show, in order: all of them without picks; None when it is not picked.
pub(crate) fn chosen(e: &Value, picks: Option<&Value>) -> Option<Vec<String>> {
    let ach = strs(e, "achievements");
    let Some(p) = picks else { return Some(ach) };
    let order = p.get(s(e, "id"))?.as_array()?;
    Some(order.iter().filter_map(Value::as_u64).filter_map(|i| ach.get(i as usize).cloned()).collect())
}

/// Entries in material order; with picks, only picked entries and their picked achievements, in order.
fn entries(list: Option<&Value>, picks: Option<&Value>, inline: bool, swap: bool) -> Vec<String> {
    let mut out = Vec::new();
    for e in list.and_then(Value::as_array).into_iter().flatten() {
        let Some(chosen) = chosen(e, picks) else { continue };
        let (title, org) = (s(e, "title"), s(e, "organisation"));
        let (a, b) = if swap && !org.trim().is_empty() { (org, title) } else { (title, org) };
        out.push(format!(
            r"\cventry{{{}}}{{{}}}{{{}}}{{{}}}",
            rich(a),
            rich(b),
            esc(&dates(e)),
            esc(s(e, "location"))
        ));
        if !chosen.is_empty() && inline {
            // A detail that is only a label ("**Modules:**") runs into the next one.
            let joined = chosen.iter().fold(String::new(), |a, x| match a.trim_end_matches('*').chars().last() {
                None => x.clone(),
                Some(':') => format!("{a} {x}"),
                Some(_) => format!("{a}; {x}"),
            });
            out.push(format!(r"\cvdetail{{{}}}", para(&joined)));
        } else if !chosen.is_empty() {
            let items: String = chosen.iter().map(|a| format!(r"\item{{}} {}", para(a))).collect();
            out.push(format!(r"\begin{{itemize}}{items}\end{{itemize}}"));
        }
    }
    out
}

/// One item trim_lowest left out: a single achievement (`point`), or a whole project or
/// volunteering entry (`point` is None).
pub struct Trimmed {
    pub sec: String,
    pub id: String,
    pub title: String,
    /// The achievement's index in the entry and its text.
    pub point: Option<(u64, String)>,
}

impl Trimmed {
    /// Put the point back at the end of its entry's picks (where it was taken from), if the entry
    /// is still on the CV. False for whole entries and for points whose entry has gone.
    pub fn restore(&self, sel: &mut Value) -> bool {
        let Some((i, _)) = &self.point else { return false };
        match sel.get_mut(self.sec.as_str()).and_then(|x| x.get_mut(self.id.as_str())).and_then(Value::as_array_mut) {
            Some(list) => {
                list.push(json!(i));
                true
            }
            None => false,
        }
    }

    /// Take a restored point off again.
    pub fn undo(&self, sel: &mut Value) {
        if let Some(list) = sel.get_mut(self.sec.as_str()).and_then(|x| x.get_mut(self.id.as_str())).and_then(Value::as_array_mut) {
            list.pop();
        }
    }

    pub fn text(&self) -> String {
        match &self.point {
            Some((_, a)) => unmarked(&format!("{}: {a}", self.title)),
            None => unmarked(&self.title),
        }
    }
}

/// What fitting on one page left out, for the app: [{"kind", "text"}] with kind "achievement",
/// "project" or "volunteering". Achievements of an entry that later went whole are folded into it.
pub fn left_out_list(trimmed: &[Trimmed]) -> Value {
    let whole: Vec<(&str, &str)> = trimmed.iter().filter(|t| t.point.is_none()).map(|t| (t.sec.as_str(), t.id.as_str())).collect();
    Value::Array(
        trimmed
            .iter()
            .filter(|t| t.point.is_none() || !whole.contains(&(t.sec.as_str(), t.id.as_str())))
            .map(|t| {
                let kind = match (&t.point, t.sec.as_str()) {
                    (Some(_), _) => "achievement",
                    (None, "volunteering") => "volunteering",
                    (None, _) => "project",
                };
                json!({"kind": kind, "text": t.text()})
            })
            .collect(),
    )
}

/// Leave out one picked item to make the CV shorter, and say what it was. Claude lists each
/// entry's achievements strongest first, so an entry always loses its last pick. In order:
/// 1. entries with 3 or more picks lose one, the entry with the most first;
/// 2. whole projects and volunteering entries go, the one with the fewest picks first (Claude
///    found least in it for this job), then the later one;
/// 3. roles with 2 picks lose one.
/// So the CV keeps fewer projects with two or three points each, not many with one. Roles always
/// keep at least one achievement. On ties, projects and volunteering lose points before roles,
/// and later entries before earlier ones. Sections in `hide` are not on the CV, so they are left
/// alone. None when nothing more can go.
pub fn trim_lowest(sel: &mut Value, m: &Value, hide: &[String]) -> Option<Trimmed> {
    const ORDER: [&str; 3] = ["experience", "projects", "volunteering"];
    let info = |sec: &str, id: &str| -> Option<(usize, &Value)> {
        m.get(sec)?.as_array()?.iter().enumerate().find(|(_, e)| s(e, "id") == id)
    };
    // Every picked entry: (picks, section rank, position in material, section, id).
    let mut all: Vec<(usize, usize, usize, &str, String)> = Vec::new();
    for (rank, sec) in ORDER.iter().enumerate() {
        if hide.iter().any(|h| h == sec) {
            continue;
        }
        for (id, picks) in sel.get(*sec).and_then(Value::as_object).into_iter().flatten() {
            if let Some((pos, _)) = info(sec, id) {
                all.push((picks.as_array().map_or(0, Vec::len), rank, pos, sec, id.clone()));
            }
        }
    }
    let drop_pick = |sel: &mut Value, sec: &str, id: &str| -> Option<Trimmed> {
        let (_, e) = info(sec, id)?;
        let i = sel[sec][id].as_array_mut()?.pop()?.as_u64()?;
        let ach = strs(e, "achievements").get(i as usize).cloned().unwrap_or_default();
        Some(Trimmed { sec: sec.into(), id: id.into(), title: s(e, "title").into(), point: Some((i, ach)) })
    };
    // 1. Long entries lose their weakest point.
    if let Some(b) = all.iter().filter(|b| b.0 >= 3).max_by_key(|b| (b.0, b.1, b.2)) {
        return drop_pick(sel, b.3, &b.4);
    }
    // 2. Whole projects and volunteering entries: fewest picks first, then the later one.
    if let Some(b) = all.iter().filter(|b| b.1 > 0).min_by_key(|b| (b.0, std::cmp::Reverse(b.1), std::cmp::Reverse(b.2))) {
        let title = s(info(b.3, &b.4)?.1, "title").to_string();
        sel[b.3].as_object_mut()?.remove(&b.4);
        return Some(Trimmed { sec: b.3.into(), id: b.4.clone(), title, point: None });
    }
    // 3. Roles down to one point each.
    if let Some(b) = all.iter().filter(|b| b.0 >= 2).max_by_key(|b| (b.0, b.2)) {
        return drop_pick(sel, b.3, &b.4);
    }
    None
}

/// Sections a user may leave off a CV: all but Experience, whose roles are picked one by one.
pub fn can_hide(key: &str) -> bool {
    key != "experience" && HEADINGS.iter().any(|(k, _)| *k == key)
}

/// A full section order from the one asked for: unknown and repeated names go, and sections it
/// does not mention come after, in their usual order.
pub fn section_order(wanted: &[String]) -> Vec<&'static str> {
    let mut order: Vec<&'static str> = Vec::new();
    let asked = wanted.iter().filter_map(|w| HEADINGS.iter().map(|(k, _)| *k).find(|k| k == w));
    for k in asked.chain(HEADINGS.map(|(k, _)| k)) {
        if !order.contains(&k) {
            order.push(k);
        }
    }
    order
}

/// How a CV is laid out beyond its template.
#[derive(Default)]
pub struct CvOptions<'a> {
    /// Narrow margins and tighter lists, about what a hand-made one-page CV uses.
    pub compact: bool,
    /// Sections to leave off (see can_hide).
    pub hide: &'a [String],
    /// The sections' order (see section_order); empty for the usual one.
    pub order: &'a [String],
}

pub fn cv_tex(m: &Value, sel: &Value, summary: &str, skills: &[String], t: &Template) -> String {
    cv_tex_with(m, sel, summary, skills, t, &CvOptions::default())
}

pub fn cv_tex_with(m: &Value, sel: &Value, summary: &str, skills: &[String], t: &Template, o: &CvOptions) -> String {
    if t.own {
        let own = technical::ORDER.map(String::from);
        let shown: Vec<&'static str> = section_order(if o.order.is_empty() { &own } else { o.order }).into_iter().filter(|k| !(can_hide(k) && o.hide.iter().any(|h| h == k))).collect();
        return technical::cv(m, sel, summary, skills, &shown);
    }
    let mut body: Vec<String> = Vec::new();
    if o.compact {
        body.push(r"\newgeometry{top=1cm,bottom=1cm,left=1.3cm,right=1.3cm}\setlist[itemize]{itemsep=0pt,topsep=1pt,parsep=0pt}".into());
    }
    body.push(header(&m["details"]));
    let empty = json!({});
    let picked = |sec: &str, swap: bool| entries(m.get(sec), Some(sel.get(sec).unwrap_or(&empty)), false, swap);
    let joined = |items: &[String]| if items.is_empty() { vec![] } else { vec![para(&items.join(", "))] };
    for key in section_order(o.order) {
        if can_hide(key) && o.hide.iter().any(|h| h == key) {
            continue;
        }
        let lines = match key {
            "summary" if summary.trim().is_empty() => vec![],
            "summary" => vec![para(summary)],
            "experience" | "volunteering" => picked(key, false),
            "projects" => picked(key, t.org_first),
            "education" => entries(m.get(key), None, true, false),
            "skills" => joined(skills),
            // One to a line: titles are long and often hold commas.
            "awards" | "publications" => match strs(m, key) {
                items if items.is_empty() => vec![],
                items => vec![format!(r"\begin{{itemize}}{}\end{{itemize}}", items.iter().map(|x| format!(r"\item{{}} {}", para(x))).collect::<String>())],
            },
            _ => joined(&strs(m, key)),
        };
        if !lines.is_empty() {
            body.push(format!(r"\cvsection{{{}}}", heading(key)));
            body.extend(lines);
        }
    }
    format!("{}\\begin{{document}}\n{}\n\\end{{document}}\n", preamble(t, false), body.join("\n"))
}

pub fn letter_tex(m: &Value, body: &str, company: &str, today: NaiveDate, t: &Template) -> String {
    let d = &m["details"];
    if t.own {
        return technical::letter(d, body, today);
    }
    let when = today.format("%-d %B %Y").to_string();
    let paras: Vec<String> = Regex::new(r"\n\s*\n").unwrap().split(body.trim()).filter(|p| !p.trim().is_empty()).map(para).collect();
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
    // In the order a machine meets them; headings may print in capitals.
    let found: Vec<&str> =
        text.lines().map(|l| if l.trim().eq_ignore_ascii_case("Professional Experience") { "Experience" } else { l.trim() })
            .filter_map(|l| HEADINGS.iter().map(|(_, h)| *h).find(|h| l.eq_ignore_ascii_case(h))).collect();
    // The ones those systems look for, when there is something to put under them.
    let absent: Vec<&str> = [("experience", "Experience"), ("education", "Education"), ("skills", "Skills")]
        .into_iter().filter(|(k, h)| m[*k].as_array().is_some_and(|a| !a.is_empty()) && !found.contains(h)).map(|(_, h)| h).collect();
    add(
        found.len() >= 3 && absent.is_empty(),
        "Standard section headings".into(),
        if absent.is_empty() { found.join(", ") } else { format!("{}. Left off: {}.", found.join(", "), absent.join(", ")) },
    );
    let joined = text.chars().any(is_ligature);
    // Some fonts give a typed hyphen back as U+2010 or U+2011, which breaks links and keywords.
    let odd_hyphen = |c: char| c == '\u{2010}' || c == '\u{2011}';
    let hyphens = text.chars().any(odd_hyphen) && !m.to_string().chars().any(odd_hyphen);
    add(
        !joined && !hyphens,
        "Text copies out letter for letter".into(),
        if joined {
            "Some letter pairs are joined and may be misread.".into()
        } else if hyphens {
            "Hyphens come out as a different character, so links and hyphenated words may be misread.".into()
        } else {
            String::new()
        },
    );
    add(
        pages <= 2,
        format!("{pages} page{}", if pages == 1 { "" } else { "s" }),
        if pages <= 2 { String::new() } else { "Most employers expect one or two pages.".into() },
    );

    let mut terms = Vec::new();
    for r in requirements.as_array().into_iter().flatten() {
        for t in strs(r, "terms") {
            // Whole words, allowing only common endings ("mentor" matches "mentored" and "mentoring",
            // "Java" does not match "JavaScript", "C" not "clinical"), and a space, hyphen or slash
            // where the term has one, or none ("CI/CD", "CI CD", "test-bench").
            let parts: Vec<String> = t.to_lowercase().split(|c: char| c.is_whitespace() || c == '-' || c == '/')
                .filter(|p| !p.is_empty()).map(|p| regex::escape(p)).collect();
            let hit = !parts.is_empty()
                && regex::Regex::new(&format!(r"(?:^|[^a-z0-9]){}(?:s|es|d|ed|ing|er|ers)?(?:[^a-z0-9+#]|$)", parts.join(r"[\s\-/]?"))).is_ok_and(|re| re.is_match(&low));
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
    fn project_name_leads_in_every_template() {
        let mut m = sample();
        m["projects"][0]["organisation"] = json!("Kestrel Valley Hospital");
        let sel = json!({"experience": {}, "projects": {"p1": [0]}});
        for t in TEMPLATES.iter().filter(|t| !t.own) {
            let tex = cv_tex(&m, &sel, "", &[], t);
            // Org-first styles get the pair swapped, so either way the project's name is bold.
            let want = if t.org_first { r"\cventry{Kestrel Valley Hospital}{Ward newsletter}" } else { r"\cventry{Ward newsletter}{Kestrel Valley Hospital}" };
            assert!(tex.contains(want), "{}", t.id);
        }
        // Roles are never swapped.
        let tex = cv_tex(&m, &json!({"experience": {"r1": [0]}}), "", &[], template("clean"));
        assert!(tex.contains(r"\cventry{Staff Nurse}{Northgate}"));
    }

    #[test]
    fn sections_go_in_the_order_asked_for() {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(section_order(&[]), HEADINGS.map(|(k, _)| k));
        // Unknown and repeated names go; what is not mentioned comes after.
        let o = section_order(&v(&["summary", "education", "nonsense", "education", "skills"]));
        assert_eq!(o[..5], ["summary", "education", "skills", "experience", "projects"]);
        assert_eq!(o.len(), HEADINGS.len());

        let m = crate::material::normalise(&json!({"details": {"name": "Sam Reed"},
            "experience": [{"id": "e", "title": "Shop assistant", "achievements": ["Served customers"]}],
            "education": [{"title": "A levels", "organisation": "Park College"}],
            "publications": ["Poem, in Verse & Voice, 2025"], "awards": ["Duke of Edinburgh, Gold"], "interests": ["Football", "Baking"]}));
        let (order, hide) = (v(&["summary", "education", "interests", "experience"]), v(&["skills", "experience"]));
        let tex = cv_tex_with(&m, &json!({"experience": {"e": [0]}}), "Reliable.", &["Till".into()], template("classic"),
                              &CvOptions { compact: false, hide: &hide, order: &order });
        let at = |h: &str| tex.find(&format!(r"\cvsection{{{h}}}"));
        let seen: Vec<usize> = ["Summary", "Education", "Interests", "Experience", "Awards", "Publications"].map(|h| at(h).unwrap_or_else(|| panic!("no {h}"))).to_vec();
        assert!(at("Skills").is_none(), "hidden");
        assert!(seen.is_sorted(), "{seen:?}"); // Experience is there: it cannot be hidden
        assert!(tex.contains(r"\item{} Poem, in Verse \& Voice, 2025") && tex.contains("Football, Baking"));
    }

    #[test]
    fn contact_items_are_clickable() {
        let to = |x: &str| address(x, false);
        assert_eq!(address("+44 (0)7700 900123", true).as_deref(), Some("tel:+447700900123"));
        assert_eq!(to("p_s@example.com").as_deref(), Some(r"mailto:p\_s@example.com"));
        assert_eq!(to("linkedin.com/in/priya").as_deref(), Some("https://linkedin.com/in/priya"));
        assert_eq!(to("http://a.example/x%20y?a=1&b=2#c~{").as_deref(), Some(r"http://a.example/x\%20y?a=1\&b=2\#c\%7E\%7B"));
        assert_eq!(to("my portfolio"), None);
        let d = serde_json::json!({"location": "St. Ives", "phone": "ask me"});
        assert_eq!(contact_line(&d), r"\mbox{St. Ives}\cvsep{}\mbox{ask me}");
    }

    #[test]
    fn a_label_runs_into_the_next_detail() {
        let e = json!([{"title": "BSc", "achievements": ["2:1", "**Modules:**", "Maths, Physics", "Prize"]}]);
        assert_eq!(entries(Some(&e), None, true, false)[1], r"\cvdetail{2:1; \textbf{Modules:} Maths, Physics; Prize}");
    }

    #[test]
    fn technical_starts_in_its_own_order() {
        let t = template("technical");
        let at = |tex: &str, h: &str| tex.find(&format!(r"\begin{{rSection}}{{{h}}}")).unwrap();
        let sel = json!({"experience": {"r1": [0]}, "projects": {"p1": [0]}});
        let tex = cv_tex(&sample(), &sel, "Nurse.", &["SystmOne".to_string()], t);
        let places = ["Summary", "Education", "Skills", "Professional Experience", "Projects"].map(|h| at(&tex, h));
        assert!(places.is_sorted(), "{places:?}");
        // An order that was chosen still wins.
        let order = ["summary", "projects"].map(String::from);
        let tex = cv_tex_with(&sample(), &sel, "Nurse.", &[], t, &CvOptions { order: &order, ..Default::default() });
        assert!(at(&tex, "Projects") < at(&tex, "Professional Experience"));
        assert_eq!(templates_json()[5]["order"][1], "education");
        assert_eq!(templates_json()[0]["order"], json!([]));
    }

    #[test]
    fn marks_become_bold_italics_and_links() {
        for (typed, tex, words) in [
            ("cut effort by **90%** and _all of it (**1st**)_.", r"cut effort by \textbf{90\%} and \textit{all of it (\textbf{1st})}.", "cut effort by 90% and all of it (1st)."),
            ("Device with [Acme_1](https://acme.example/a_b)", r"Device with \href{https://acme.example/a\_b}{\raisebox{0pt}[\height][0pt]{\underline{Acme\_1}}}", "Device with Acme_1"),
            // Not marks: left just as typed.
            ("A** in maths, 2 ** 3 and snake_case_name [draft]", r"A** in maths, 2 ** 3 and snake\_case\_name [draft]", "A** in maths, 2 ** 3 and snake_case_name [draft]"),
        ] {
            assert_eq!(rich(typed), tex);
            assert_eq!(unmarked(typed), words);
        }
    }

    #[test]
    fn the_last_two_words_stay_together() {
        assert_eq!(para("one two three four five six seven eight"), "one two three four five six seven~eight");
        assert_eq!(para("Mentored six students"), "Mentored six students");
    }

    #[test]
    fn open_to_relocation_follows_the_town_when_ticked() {
        let d = serde_json::json!({"location": "Leeds", "email": "p@example.com", "relocate": true});
        assert_eq!(contact_line(&d), r"\mbox{Leeds}\cvsep{}\mbox{Open to relocation}\cvsep{}\href{mailto:p@example.com}{\mbox{p@example.com}}");
        assert!(!contact_line(&serde_json::json!({"location": "Leeds"})).contains("relocation"));
    }

    #[test]
    fn hides_optional_sections_and_compacts() {
        let m = sample();
        let sel = json!({"experience": {"r1": [0]}, "projects": {"p1": [0]}});
        let hide = vec!["certifications".to_string(), "projects".to_string(), "experience".to_string()];
        let tex = cv_tex_with(&m, &sel, "", &[], template("classic"), &CvOptions { compact: true, hide: &hide, order: &[] });
        assert!(!tex.contains(r"\cvsection{Certifications}"));
        assert!(!tex.contains("Ward newsletter"));
        assert!(tex.contains(r"\cvsection{Experience}")); // only optional sections can be hidden by the app
        assert!(tex.contains(r"\newgeometry"));
        assert!(!cv_tex(&m, &sel, "", &[], template("classic")).contains(r"\newgeometry"));
    }

    #[test]
    fn trims_long_entries_then_whole_projects_then_roles() {
        let m = json!({
            "experience": [{"id": "r1", "title": "Staff Nurse", "achievements": ["a0", "a1", "a2"]},
                           {"id": "r2", "title": "Assistant", "achievements": ["b0", "b1"]}],
            "projects": [{"id": "p1", "title": "Newsletter", "achievements": ["c0", "c1", "c2"]},
                         {"id": "p2", "title": "Rota app", "achievements": ["d0", "d1"]},
                         {"id": "p3", "title": "Garden", "achievements": ["e0", "e1"]}],
            "volunteering": []});
        let mut sel = json!({"experience": {"r1": [2, 0, 1], "r2": [0, 1]},
                             "projects": {"p1": [0, 2, 1], "p2": [0, 1], "p3": [1]}});
        let mut steps = Vec::new();
        let before = sel.clone();
        let mut trimmed = Vec::new();
        while let Some(what) = trim_lowest(&mut sel, &m, &[]) {
            steps.push(what.text());
            trimmed.push(what);
        }
        assert_eq!(steps, [
            // Entries with 3 points lose one, projects before roles.
            "Newsletter: c1", "Staff Nurse: a1",
            // Then whole projects, the one with the fewest points first, then the later one.
            "Garden", "Rota app", "Newsletter",
            // Last, roles down to one point, the later role first.
            "Assistant: b1", "Staff Nurse: a0",
        ]);
        assert_eq!(sel["experience"], json!({"r1": [2], "r2": [0]}));
        // Putting back in reverse order restores Claude's picks exactly, where entries remain.
        let mut back = sel.clone();
        for t in trimmed.iter().rev() {
            t.restore(&mut back);
        }
        assert_eq!(back["experience"], before["experience"]);
        assert!(!trimmed[0].restore(&mut sel)); // Newsletter is no longer on the CV
        // The list for the app folds Newsletter's dropped point into the whole project.
        let list = left_out_list(&trimmed);
        assert_eq!(list[0], json!({"kind": "achievement", "text": "Staff Nurse: a1"}));
        assert_eq!(list[1], json!({"kind": "project", "text": "Garden"}));
        assert_eq!(list.as_array().unwrap().len(), 6);
        // Hidden sections are never trimmed.
        let mut sel = json!({"experience": {"r1": [0, 1]}, "projects": {"p1": [0, 1, 2]}});
        let hide = vec!["projects".to_string()];
        assert_eq!(trim_lowest(&mut sel, &m, &hide).map(|t| t.text()).as_deref(), Some("Staff Nurse: a1"));
        assert!(trim_lowest(&mut sel, &m, &hide).is_none());
        assert_eq!(sel["projects"]["p1"], json!([0, 1, 2]));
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
        let text = "Priya Shah\nJavaScript, clinical audits, good notes, C++ and Go.";
        let out = ats_from_text(text, 1, &sample(), &json!([{"terms": ["Java", "C", "Go", "C++", "audit"]}]));
        let found: Vec<bool> = out["terms"].as_array().unwrap().iter().map(|t| t["found"].as_bool().unwrap()).collect();
        assert_eq!(found, [false, false, true, true, true]); // "C" is not "C++" either
        let text = "Priya Shah\nUsed CI CD and test-benches; Python/SQL";
        let out = ats_from_text(text, 1, &sample(), &json!([{"terms": ["CI/CD", "test benches", "testbenches", "SQL"]}]));
        let found: Vec<bool> = out["terms"].as_array().unwrap().iter().map(|t| t["found"].as_bool().unwrap()).collect();
        assert_eq!(found, [true, true, false, true]); // a term with no space does not match a split one
    }
}
