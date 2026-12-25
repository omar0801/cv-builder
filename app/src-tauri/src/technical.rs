//! The Technical template: Omar Barouni's own CV, kept as it was. It uses the commands of the
//! resume class it was made with (resume.cls by Trey Hunner, free to copy with its notice), so it
//! is laid out apart from the other templates. Only two things differ from the original: words are
//! never split across lines, and what a machine reads is checked (the underscore in an email).

use chrono::NaiveDate;
use regex::Regex;
use serde_json::Value;

use crate::compose::{address, chosen, esc, heading, rich, s, site_name, strs};

/// Latin Modern is Computer Modern, the original's type, with a text layer. As there, bold over 12pt has its own cut.
const FONTS: &str = r"\usepackage{iftex}
\ifXeTeX
  \usepackage{fontspec}
  \setmainfont{lmroman10}[Extension=.otf, UprightFont=*-regular, ItalicFont=*-italic, BoldItalicFont=*-bolditalic, BoldFont=*-bold,
    BoldFeatures={SizeFeatures={{Size=-11.5, Font=lmroman10-bold.otf}, {Size=11.5-, Font=lmroman12-bold.otf}}}]
\else
  \usepackage[T1]{fontenc}
  \usepackage[utf8]{inputenc}
  \usepackage{lmodern}
  \input{glyphtounicode}\pdfgentounicode=1
\fi
\hyphenpenalty=10000 \emergencystretch=3em % words are never split across lines
";

/// The class's own commands, with the section headings at normal size as the CV set them.
const CLASS: &str = r"\documentclass[10pt,a4paper]{article}
\usepackage{graphicx}
\usepackage[parfill]{parskip}
\usepackage{array}
\usepackage{ifthen}
\pagestyle{empty}
\usepackage[left=0.4in,top=0.2458in,right=0.4in,bottom=0.2in]{geometry}
\usepackage{xcolor}
\usepackage[colorlinks=true, urlcolor=color]{hyperref}
\definecolor{color}{HTML}{1A73E8}
\newcommand{\printaddress}[1]{\begingroup\centerline{#1}\endgroup\par\vspace{0.1cm}}
\newcommand{\printname}[1]{\begingroup\hfil{\MakeUppercase{\LARGE\bf #1}}\hfil\vspace{0.08cm}\break\endgroup}
\newenvironment{rSection}[1]{\medskip\fontsize{10}{11}\selectfont
  {\footnotesize\MakeUppercase{\bf \normalsize #1}}\vadjust{\nobreak}\smallskip\hrule\nobreak\vspace{-0.2pt}
  \begin{list}{}{\setlength{\leftmargin}{1em}}\item[]}{\end{list}}
\newenvironment{rItems}{\begin{list}{\raisebox{0.5ex}{\scalebox{0.5}{$\bullet$}}}{\leftmargin=0em}
  \itemsep -0.5em \vspace{-0.5em}}{\end{list}\vspace{0.15em}}
\newcommand{\rEntry}[4]{{\bf #1} \hfill {#2}\ifthenelse{\equal{#4}{}}{ }{}\ifthenelse{\equal{#3}{}}{}{ \\{\em #3} \hfill {\em #4}}\vadjust{\nobreak}\smallskip}
% A heading, or a role's title, never ends a page without the words below it.
\makeatletter\@beginparpenalty=10000\makeatother \clubpenalty=10000 \widowpenalty=10000
\newlength{\rlabel}\newlength{\rone}
\newcommand{\rwidest}[1]{\settowidth{\rone}{\textbf{#1}}\ifdim\rone>\rlabel\setlength{\rlabel}{\rone}\fi}
";

/// The original's sections, in its order. It is where a CV starts; the user may move them.
pub const ORDER: [&str; 5] = ["summary", "education", "skills", "experience", "projects"];

/// "Sep 2021" as the original wrote it: "Sep. 2021", with May, June and July in full.
fn month(date: &str) -> String {
    let Some((m, year)) = date.trim().split_once(' ') else { return date.trim().into() };
    const MONTHS: [(&str, &str); 12] = [("jan", "Jan."), ("feb", "Feb."), ("mar", "Mar."), ("apr", "Apr."), ("may", "May"), ("jun", "June"),
        ("jul", "July"), ("aug", "Aug."), ("sep", "Sep."), ("oct", "Oct."), ("nov", "Nov."), ("dec", "Dec.")];
    const FULL: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    let low = m.trim_end_matches('.').to_lowercase();
    match FULL.iter().position(|f| low.len() >= 3 && f.starts_with(&low)) {
        Some(i) => format!("{} {year}", MONTHS[i].1),
        None => date.trim().into(),
    }
}

fn dates(e: &Value) -> String {
    let mut end = month(s(e, "end"));
    if ["now", "present", "current"].contains(&end.to_lowercase().as_str()) {
        end = "Present".into();
    }
    [month(s(e, "start")), end].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" - ")
}

/// The name, then where, then how to get in touch.
fn head(d: &Value) -> String {
    let mut place = vec![esc(s(d, "location"))];
    if d["relocate"] == true {
        place.push("Open for relocation".into());
    }
    let phone = s(d, "phone");
    let mut reach = vec![match address(phone, true) {
        Some(to) => format!(r"\href{{{to}}}{{\textcolor{{black}}{{{}}}}}", esc(phone)),
        None => esc(phone),
    }];
    let email = s(d, "email");
    // The original drew the underscore as a short line, which a machine reads as a space. This is as short, and real.
    let shown = esc(email).replace(r"\_", r"\kern.06em\scalebox{0.4}[1]{\_}");
    reach.push(address(email, false).map_or(shown.clone(), |to| format!(r"\href{{{to}}}{{\mbox{{{shown}}}}}")));
    for x in strs(d, "links") {
        reach.push(match (address(&x, false), site_name(&x)) {
            (Some(to), Some(name)) => format!(r"\href{{{to}}}{{\underline{{{name}}}}}"),
            (Some(to), None) => format!(r"\href{{{to}}}{{{}}}", esc(&x)),
            (None, _) => esc(&x),
        });
    }
    let mut out = format!("\\printname{{{}}}\n", esc(s(d, "name")));
    for line in [place, reach] {
        let line: Vec<String> = line.into_iter().filter(|x| !x.is_empty() && x != r"\mbox{}").collect();
        if !line.is_empty() {
            // Too long for one line: smaller, never off the page.
            let line = line.join(" $|$ ");
            out.push_str(&format!("\\sbox0{{{line}}}\\printaddress{{\\ifdim\\wd0>\\linewidth\\resizebox{{\\linewidth}}{{!}}{{\\usebox0}}\\else {line}\\fi}}\n"));
        }
    }
    out
}

fn items(list: &[String]) -> String {
    if list.is_empty() {
        return String::new();
    }
    format!("\\begin{{rItems}}\n{}\\end{{rItems}}\n", list.iter().map(|x| format!("\\item {{}}{}\n", rich(x))).collect::<String>())
}

fn entries(list: &Value, picks: Option<&Value>) -> String {
    let mut out = String::new();
    for e in list.as_array().into_iter().flatten() {
        let Some(points) = chosen(e, picks) else { continue };
        let (mut org, mut place) = (s(e, "organisation"), s(e, "location"));
        if org.is_empty() {
            (org, place) = (place, "");
        }
        out.push_str(&format!("\\rEntry{{{}}}{{{}}}{{{}}}{{{}}}\n{}\n", rich(s(e, "title")), esc(&dates(e)), rich(org), esc(place), items(&points)));
        if points.is_empty() {
            out.push_str("\\par\\penalty0\\smallskip\n"); // the page may turn here
        }
    }
    out
}

/// The school in bold, the course in italics, then each detail on a line of its own. A detail that
/// starts in bold ("**Modules:**") has a little room above it.
fn education(list: &Value) -> String {
    let all: Vec<String> = list.as_array().into_iter().flatten().map(|e| {
        let (title, org) = (s(e, "title"), s(e, "organisation"));
        let (first, second) = if org.is_empty() { (title, "") } else { (org, title) };
        let mut out = format!("{{\\bf {}}} \\hfill {{{}}}", rich(first), esc(&dates(e)));
        if !second.is_empty() {
            out.push_str(&format!("\n\\\\\n\\textit{{{}}}", rich(second)));
            if !s(e, "location").is_empty() {
                out.push_str(&format!(" \\hfill \\textit{{{}}}", esc(s(e, "location"))));
            }
        }
        for a in strs(e, "achievements") {
            let gap = match (a.starts_with("**"), a.ends_with("**")) {
                (true, true) => "\n\\vspace{0.08cm}",
                (true, false) => "\n\\vspace{0.1cm}",
                _ => "",
            };
            out.push_str(&format!("{gap}\n\\\\\n{{}}{}", rich(&a)));
        }
        out
    }).collect();
    all.join("\n\n\\smallskip\n")
}

/// A row for each group ("Languages: Python, SQL"), in My material's order; without groups, one list.
fn skills(m: &Value, picked: &[String]) -> String {
    let mut rows: Vec<(String, Vec<String>)> = Vec::new();
    for x in strs(m, "skills").iter().filter(|x| picked.contains(x)) {
        let group = m["skill_groups"][x.as_str()].as_str().unwrap_or("").to_string();
        match rows.iter_mut().find(|(g, _)| *g == group) {
            Some((_, l)) => l.push(esc(x)),
            None => rows.push((group, vec![esc(x)])),
        }
    }
    if rows.iter().all(|(g, _)| g.is_empty()) {
        return if picked.is_empty() { String::new() } else { format!("{}\n", picked.iter().map(|x| esc(x)).collect::<Vec<_>>().join(", ")) };
    }
    rows.sort_by_key(|(g, _)| g.is_empty()); // skills in no group come last
    let rows: Vec<(String, String)> = rows.into_iter().map(|(g, l)| (if g.is_empty() { "Other".into() } else { esc(&g) }, l.join(", "))).collect();
    let widths: String = rows.iter().map(|(g, _)| format!("\\rwidest{{{g}:}}")).collect();
    let body: String = rows.iter().map(|(g, l)| format!("\\textbf{{{g}:}} & {l} \\\\[1ex]\n")).collect();
    format!("\\vspace{{0.1cm}}\n\n{widths}%\n\\begin{{tabular}}{{@{{}}l@{{\\hspace{{2ex}}}}>{{\\raggedright\\arraybackslash}}p{{\\dimexpr\\linewidth-\\rlabel-2ex\\relax}}@{{}}}}\n{body}\\end{{tabular}}\n\\vspace{{\\dimexpr-0.3cm-1ex\\relax}}\n")
}

/// The CV, with `order` the sections to show.
pub fn cv(m: &Value, sel: &Value, summary: &str, picked: &[String], order: &[&'static str]) -> String {
    let mut out = format!("{CLASS}{FONTS}\\begin{{document}}\n{}", head(&m["details"]));
    let none = serde_json::json!({});
    for key in order {
        let plain = |l: Vec<String>| l.iter().map(|x| rich(x)).collect::<Vec<_>>().join(", ");
        // What the original had inside the end of a section, and after it.
        let (body, inside, after) = match *key {
            "summary" => (rich(summary), "", ""),
            "education" => (education(&m[*key]), "", "\\vspace{-0.2cm}"),
            "skills" => (skills(m, picked), "", ""),
            "experience" => (entries(&m[*key], Some(sel.get(*key).unwrap_or(&none))), "\\vspace{-0.2cm}\n", ""),
            "projects" | "volunteering" => (entries(&m[*key], Some(sel.get(*key).unwrap_or(&none))), "\\vspace{-0.2cm}\n", ""),
            // The original had no section that is only a list: it starts clear of the heading's line, as a sentence does.
            "awards" | "publications" => (items(&strs(m, key)).replacen("\\begin{rItems}", "\\begin{rItems}\\vspace{0.5em}", 1), "\\vspace{-0.2cm}\n", ""),
            _ => (plain(strs(m, key)), "", ""),
        };
        if body.trim().is_empty() {
            continue;
        }
        let title = if *key == "experience" { "Professional Experience" } else { heading(key) };
        // No blank lines here: each would be a new paragraph, with its own space.
        let after = if after.is_empty() { String::new() } else { format!("{after}\n") };
        out.push_str(&format!("\\begin{{rSection}}{{{title}}}\n{}\n{inside}\\end{{rSection}}\n{after}", body.trim_end()));
    }
    out + "\\end{document}\n"
}

/// The letter: who and when at the right, then the words, with the page's number.
pub fn letter(d: &Value, body: &str, today: NaiveDate) -> String {
    // A UK mobile typed as one run is spaced to be read.
    let phone = Regex::new(r"^\+44(7\d{3})(\d{6})$").unwrap().replace(s(d, "phone"), "+44 $1 $2").to_string();
    let top: Vec<String> = [s(d, "name"), s(d, "location"), &phone, &today.format("%B %-d, %Y").to_string()]
        .iter().filter(|x| !x.is_empty()).map(|x| esc(x)).collect();
    let paras: Vec<String> = Regex::new(r"\n\s*\n").unwrap().split(body.trim()).filter(|p| !p.trim().is_empty()).map(rich).collect();
    format!(
        "\\documentclass[11pt,a4paper]{{letter}}\n\\usepackage[left=0.8in,top=0.8in,right=0.8in,bottom=0.8in]{{geometry}}\n\
         \\usepackage[colorlinks=true, urlcolor=blue]{{hyperref}}\n{FONTS}\\begin{{document}}\n\\setlength{{\\parskip}}{{1em}}\n\n\
         \\begin{{flushright}}\n{}\n\\end{{flushright}}\n\nDear Hiring Manager,\n\n{}\n\nKind regards,\\\\\n{}\n\n\\end{{document}}\n",
        top.join("\\\\\n"),
        paras.join("\n\n"),
        esc(s(d, "name"))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dates_are_written_as_the_original_did() {
        for (a, b, want) in [("Sep 2021", "June 2024", "Sep. 2021 - June 2024"), ("September 2024", "Dec 2024", "Sep. 2024 - Dec. 2024"),
                             ("2019", "now", "2019 - Present"), ("", "2018", "2018"), ("Spring 2020", "", "Spring 2020")] {
            assert_eq!(dates(&json!({"start": a, "end": b})), want);
        }
    }

    #[test]
    fn contact_is_two_lines_with_named_links() {
        let h = head(&json!({"name": "P", "location": "Leeds", "relocate": true, "phone": "07700 900123", "email": "", "links": ["uk.linkedin.com/in/p", "notgithub.com/p"]}));
        assert!(h.contains(r"\else Leeds $|$ Open for relocation\fi"), "{h}");
        assert!(h.contains(r"\href{tel:07700900123}{\textcolor{black}{07700 900123}} $|$ \href{https://uk.linkedin.com/in/p}{\underline{LinkedIn}} $|$ \href{https://notgithub.com/p}{notgithub.com/p}\fi"), "{h}");
    }

    #[test]
    fn skills_are_rows_when_grouped() {
        let m = json!({"skills": ["Teamwork", "Python", "Lathe", "SQL"], "skill_groups": {"Python": "Languages", "SQL": "Languages", "Lathe": "Tools"}});
        let all = strs(&m, "skills");
        let t = skills(&m, &all);
        let at = |x: &str| t.find(x).unwrap_or_else(|| panic!("{x} not in {t}"));
        assert!(at(r"\textbf{Languages:} & Python, SQL \\") < at(r"\textbf{Tools:} & Lathe \\") && at("& Lathe") < at(r"\textbf{Other:} & Teamwork \\"));
        assert_eq!(skills(&m, &all[..1]), "Teamwork\n");
    }
}
