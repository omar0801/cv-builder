//! Every CV template, typeset for real with the sample material (Priya Shah, made up), must pass
//! the ATS check and fit on one page. Needs CVB_ROOT (for Tectonic and PDFium); skips without it.
//! With CVB_PREVIEWS=<folder> it also writes page pictures and index.html there, to compare them.

use serde_json::Value;

use cv_builder::{compose, demo, latex, paths, pdf, tailor};

#[test]
fn every_template_typesets_and_passes_ats() {
    if paths::dev_root().is_none() {
        eprintln!("CVB_ROOT is not set: skipping");
        return;
    }
    let m = demo::sample();
    let t = tailor::resolve(&demo::sample_reply(), &m);
    let skills: Vec<String> = t["skills"].as_array().unwrap().iter().filter_map(Value::as_str).map(String::from).collect();
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let previews = std::env::var_os("CVB_PREVIEWS").map(std::path::PathBuf::from);
    // CVB_THUMBS=<folder>: page pictures of each CV and letter for the app's template picker (app/ui/tpl/).
    let thumbs = std::env::var_os("CVB_THUMBS").map(std::path::PathBuf::from);
    let tmp = tempfile::tempdir().unwrap();
    let mut cards = String::new();
    for tpl in &compose::TEMPLATES {
        let dir = tmp.path().join(tpl.id);
        std::fs::create_dir_all(&dir).unwrap();
        let cv = dir.join("cv.tex");
        let letter = dir.join("letter.tex");
        std::fs::write(&cv, compose::cv_tex(&m, &t["selection"], t["summary"].as_str().unwrap(), &skills, tpl)).unwrap();
        std::fs::write(&letter, compose::letter_tex(&m, t["cover_letter"].as_str().unwrap(), "Kestrel Valley Hospital", today, tpl)).unwrap();
        let cv_pdf = latex::compile(&cv).unwrap_or_else(|e| panic!("{} CV: {e}", tpl.id));
        let letter_pdf = latex::compile(&letter).unwrap_or_else(|e| panic!("{} letter: {e}", tpl.id));
        let ats = compose::ats_check(&cv_pdf, &m, &t["requirements"]).unwrap();
        let failed: Vec<&Value> = ats["checks"].as_array().unwrap().iter().filter(|c| c["ok"] != true).collect();
        assert!(failed.is_empty(), "{} fails the ATS check: {failed:?}", tpl.id);
        assert_eq!(pdf::text(&letter_pdf).unwrap().1, 1, "{} letter fits on one page", tpl.id);
        println!("{}: ok, {} words read back", tpl.id, ats["words"]);
        if let Some(out) = &thumbs {
            std::fs::create_dir_all(out).unwrap();
            for (kind, p) in [("cv", &cv_pdf), ("letter", &letter_pdf)] {
                std::fs::write(out.join(format!("{}-{kind}.png", tpl.id)), &pdf::render_pages(p, 1100, 1).unwrap()[0]).unwrap();
            }
        }
        if let Some(out) = &previews {
            std::fs::create_dir_all(out).unwrap();
            let mut imgs = String::new();
            for (kind, p) in [("CV", &cv_pdf), ("Cover letter", &letter_pdf)] {
                let png = &pdf::render_pages(p, 1240, 1).unwrap()[0];
                let file = format!("{}-{}.png", tpl.id, if kind == "CV" { "cv" } else { "letter" });
                std::fs::write(out.join(&file), png).unwrap();
                imgs.push_str(&format!("<figure><a href=\"{file}\"><img src=\"{file}\" alt=\"{} {kind}\"></a><figcaption>{kind}</figcaption></figure>", tpl.name));
            }
            cards.push_str(&format!(
                "<section><header><h2>{}</h2><p>{}</p><p class=\"credit\">{}</p><p class=\"ats\">ATS check: all {} passed</p></header><div class=\"pages\">{imgs}</div></section>",
                tpl.name, tpl.blurb, tpl.credit, ats["checks"].as_array().unwrap().len()
            ));
        }
    }
    // A long contact line (sample data) wraps between items in every template, never inside one.
    let mut long = m.clone();
    long["details"]["location"] = serde_json::json!("Kestrel Valley, West Yorkshire, United Kingdom");
    long["details"]["links"] = serde_json::json!(["linkedin.com/in/priya-shah-example", "github.com/priya-shah-example"]);
    // Long words at many line ends: none may be split.
    let words = "implementation responsibilities demonstrating communication successfully multidisciplinary organisational delivery";
    long["experience"][0]["achievements"] = (0..8).map(|i| {
        let w: Vec<&str> = words.split(' ').cycle().skip(i).take(11 + i % 4).collect();
        format!("{} {}", "Led a ".repeat(i % 3 + 1).trim(), w.join(" "))
    }).collect::<Vec<_>>().into();
    let mut sel = t["selection"].clone();
    sel["experience"][long["experience"][0]["id"].as_str().unwrap()] = serde_json::json!([0, 1, 2, 3, 4, 5, 6, 7]);
    for tpl in &compose::TEMPLATES {
        let cv = tmp.path().join(format!("{}-long.tex", tpl.id));
        std::fs::write(&cv, compose::cv_tex(&long, &sel, t["summary"].as_str().unwrap(), &skills, tpl)).unwrap();
        let made = latex::compile(&cv).unwrap_or_else(|e| panic!("{} long contact: {e}", tpl.id));
        let text = pdf::text(&made).unwrap().0;
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        for a in long["experience"][0]["achievements"].as_array().unwrap() {
            assert!(flat.contains(a.as_str().unwrap()), "{}: a word is split across lines: {a}\n{text}", tpl.id);
        }
        let links: Vec<String> = pdf::links(&made).unwrap().into_iter().map(|(_, to)| to).collect();
        for to in ["mailto:priya.shah@example.com", "tel:07700900123", "https://linkedin.com/in/priya-shah-example", "https://github.com/priya-shah-example"] {
            assert!(links.iter().any(|l| l == to), "{}: {to} is not clickable: {links:?}", tpl.id);
        }
        for bit in ["Kestrel Valley, West Yorkshire, United Kingdom", "linkedin.com/in/priya-shah-example", "github.com/priya-shah-example", "priya.shah@example.com"] {
            if tpl.id == "technical" && bit.contains(".com/") {
                continue; // shown as LinkedIn and GitHub; its links are checked above
            }
            assert!(text.contains(bit), "{}: contact item split across lines or changed: {bit}", tpl.id);
        }
    }
    if let Some(out) = &previews {
        let html = format!(r#"<!doctype html><html lang="en"><meta charset="utf-8"><title>CV Builder templates</title>
<style>
body{{font:15px/1.5 "Segoe UI",system-ui,sans-serif;margin:0;background:#f6f8fa;color:#1b2430}}
main{{max-width:1500px;margin:0 auto;padding:32px}}
h1{{font-size:26px;margin:0 0 4px}} .lead{{color:#5b6675;margin:0 0 28px}}
section{{background:#fff;border:1px solid #e3e8ef;border-radius:12px;padding:24px;margin-bottom:28px;display:grid;grid-template-columns:280px 1fr;gap:28px}}
h2{{margin:0 0 6px;font-size:22px}} header p{{margin:0 0 10px}} .credit{{color:#5b6675;font-size:13px}} .ats{{color:#1a7f4b;font-weight:600;font-size:13px}}
.pages{{display:grid;grid-template-columns:1fr 1fr;gap:20px}} figure{{margin:0}} img{{width:100%;border:1px solid #d5dbe3;box-shadow:0 2px 10px rgba(0,0,0,.06);display:block}}
figcaption{{color:#5b6675;font-size:13px;margin-top:6px}}
</style><main><h1>CV templates</h1><p class="lead">The same sample CV (Priya Shah, made up) and cover letter in each template. Every one is a single column and passes the app's ATS check. Click a page to see it full size.</p>{cards}</main></html>"#);
        std::fs::write(out.join("index.html"), html).unwrap();
        println!("previews: {}", out.join("index.html").display());
    }
}

/// A CV of two pages turns the page between sections or points, never just after a heading. Made at
/// several lengths, so the turn falls in many places.
#[test]
fn no_heading_is_left_at_the_end_of_a_page() {
    if paths::dev_root().is_none() {
        eprintln!("CVB_ROOT is not set: skipping");
        return;
    }
    let m = demo::sample();
    let t = tailor::resolve(&demo::sample_reply(), &m);
    let skills: Vec<String> = t["skills"].as_array().unwrap().iter().filter_map(Value::as_str).map(String::from).collect();
    let order = ["summary", "publications", "experience", "education", "skills", "awards", "certifications", "languages", "interests"].map(String::from);
    let headings = order.each_ref().map(|k| k.to_string());
    let tmp = tempfile::tempdir().unwrap();
    let left: Vec<String> = std::thread::scope(|s| {
        let runs: Vec<_> = compose::TEMPLATES.iter().map(|tpl| {
            let (m, t, skills, order, headings, tmp) = (&m, &t, &skills, &order, &headings, &tmp);
            s.spawn(move || {
                let (mut left, mut turns) = (Vec::new(), 0);
                for n in [22, 25, 28, 31, 34, 37] {
                    let mut m = m.clone();
                    m["publications"] = (0..n).map(|i| format!("Article number {i}, a made-up journal")).collect::<Vec<_>>().into();
                    m["awards"] = serde_json::json!(["An award, 2020"]);
                    m["interests"] = serde_json::json!(["Fell walking"]);
                    let cv = tmp.path().join(format!("{}-{n}.tex", tpl.id));
                    let o = compose::CvOptions { order, ..Default::default() };
                    std::fs::write(&cv, compose::cv_tex_with(&m, &t["selection"], t["summary"].as_str().unwrap(), skills, tpl, &o)).unwrap();
                    let pages = pdf::pages_text(&latex::compile(&cv).unwrap_or_else(|e| panic!("{} with {n}: {e}", tpl.id))).unwrap();
                    for page in &pages[..pages.len() - 1] {
                        turns += 1;
                        let last = page.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("").to_lowercase();
                        let last: String = last.chars().filter(|c| c.is_alphabetic()).collect();
                        if headings.contains(&last) || last == "professionalexperience" {
                            left.push(format!("{} with {n}: {last}", tpl.id));
                        }
                    }
                }
                println!("{}: ok, {turns} page turns", tpl.id);
                assert!(turns > 0, "{}: no CV here has a second page", tpl.id);
                left
            })
        }).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(left.is_empty(), "headings left at the end of a page: {left:?}");
}
