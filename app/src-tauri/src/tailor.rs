//! Match a job ad to the user's material: what Claude picks, and why.
//!
//! Claude sees the material as a numbered library (E1, E1.2, P1 ...) and the job ad, and returns
//! the ad's requirements with evidence, the achievements to show for each role, projects and
//! volunteering worth including, skills (only from the library), a summary and a cover letter.
//! Everything it returns is checked against the library here, so nothing invented reaches a CV.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::ai::{self, clean};
use crate::{char_len, reply, take_chars, user, Result};

const PREFIX: [(&str, &str, &str); 3] =
    [("experience", "E", "ROLES"), ("projects", "P", "PROJECTS"), ("volunteering", "V", "VOLUNTEERING")];

pub const SYSTEM_PROMPT: &str = "You help a job seeker tailor their CV and cover letter to one job ad, in any role or industry.

You receive their material as a numbered library: roles (E1, E2 ...), projects (P1 ...) and volunteering (V1 ...), each with numbered achievements (E1.1, E1.2 ...), plus education (D1 ...), skills (K1 ...), certifications (C1 ...), languages (L1 ...), awards (A1 ...), publications (B1 ...) and interests (I1 ...). Any of these may be missing. Return:

1. requirements: the 5 to 10 things the ad asks for most, in the ad's order of importance. For each: text (a short phrase, under 10 words), terms (up to 3 keywords an applicant tracking system would search for: the names of tools, skills, qualifications or job titles, one or two words each, spelled exactly as in the ad, such as \"NMC\", \"Excel\", \"phonics\" or \"forklift licence\"; never general words such as communication or teamwork, and empty when the requirement has no such keyword), status (\"met\" when the library clearly shows it, \"partial\" when it shows something close, \"missing\" when nothing does), evidence (ids of achievements, education, skills, certifications, languages, awards, publications or interests that show it, empty when missing).
2. experience: one entry per role in the library, in the library's order. For each, id and achievements: the ids of the 2 to 5 achievements that best fit this job, strongest first. Older or less relevant roles get fewer. Every role keeps at least one.
3. projects and volunteering: only items that help for this job, with their best achievements. Empty lists are fine.
4. skills: up to 15 skills copied exactly from the library's skills list (the text, not the id), most relevant first.
5. summary: 2 to 3 sentences, 35 to 70 words, CV style without \"I\" (for example \"Staff nurse with ...\"). It may only state facts in the library.
6. cover_letter: the body of the letter, 3 or 4 short paragraphs, 180 to 300 words, separated by a blank line. No greeting and no sign-off (the template adds \"Dear Hiring Manager,\" and \"Kind regards\"). Name the company and the role, and connect specific requirements to specific achievements. End with one short closing paragraph.
7. notes: one or two sentences for the job seeker about the biggest gap, and how to address it honestly. Empty if there is no real gap.
8. section_order: the CV's sections in the order that serves this person for this job, using these names: summary, experience, education, skills, projects, volunteering, certifications, languages, awards, publications, interests. That is the usual order, and right for most people with some years of work. Put education right after summary for someone with little or no paid work, or newly qualified for this job. Put certifications or skills right after summary when the ad turns on a licence, registration or named skill they have. Put publications higher for academic posts. Keep summary first and interests last.

Rules:
- Use only facts in the library. Never invent employers, dates, qualifications, skills, numbers or results. Do not claim a missing requirement; the cover letter may say the person is keen to learn it.
- Use only ids that are in the library.
- With few or no roles, build the summary and letter on education, volunteering, projects and interests, as seriously as on paid work. Never apologise for missing experience.
- Use the words of the person's own field, not business or technology jargon.
- Match the spelling of the ad (British or American English).
- Write plainly and specifically. Avoid cliches such as \"I am writing to express my interest\", \"passionate\", \"dynamic\", \"leverage\" and \"synergy\".
- Never use em dashes or en dashes. Use commas, full stops, colons or brackets instead.";

pub const CHAT_FORMAT: &str = r#"Reply with only a JSON object in a ```json code block, with exactly these keys:
{"requirements": [{"text": "", "terms": [""], "status": "met", "evidence": ["E1.2"]}],
 "experience": [{"id": "E1", "achievements": ["E1.2", "E1.1"]}],
 "projects": [], "volunteering": [], "skills": [""],
 "summary": "", "cover_letter": "", "notes": "", "section_order": ["summary", "experience"]}
Use \n\n inside cover_letter to separate paragraphs."#;

#[derive(Serialize, Deserialize, schemars::JsonSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Met,
    Partial,
    Missing,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema, Clone)]
pub struct Requirement {
    pub text: String,
    #[serde(default)]
    pub terms: Vec<String>,
    pub status: Status,
    #[serde(default)]
    pub evidence: Vec<String>,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema, Clone)]
pub struct Pick {
    /// Item id, e.g. E1
    pub id: String,
    /// Achievement ids, strongest first, e.g. E1.2
    #[serde(default)]
    pub achievements: Vec<String>,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema, Clone)]
pub struct Tailored {
    pub requirements: Vec<Requirement>,
    pub experience: Vec<Pick>,
    #[serde(default)]
    pub projects: Vec<Pick>,
    #[serde(default)]
    pub volunteering: Vec<Pick>,
    #[serde(default)]
    pub skills: Vec<String>,
    pub summary: String,
    pub cover_letter: String,
    #[serde(default)]
    pub notes: String,
    /// Every section name once, first to last
    #[serde(default)]
    pub section_order: Vec<String>,
}

/// Where an id points: section, entry id (None for list items), achievement or list index.
#[derive(Clone, Debug, PartialEq)]
pub struct Ref {
    pub section: String,
    pub entry: Option<String>,
    pub index: Option<usize>,
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn dates(e: &Value) -> String {
    match (s(e, "start"), s(e, "end")) {
        ("", "") => String::new(),
        (a, "") | ("", a) => format!(" ({a})"),
        (a, b) => format!(" ({a} to {b})"),
    }
}

fn org(e: &Value) -> String {
    match s(e, "organisation") {
        "" => String::new(),
        o => format!(", {o}"),
    }
}

/// The material as numbered text, and a map from each id to what it points at.
pub fn library(m: &Value) -> (String, HashMap<String, Ref>) {
    let mut lines: Vec<String> = Vec::new();
    let mut ids = HashMap::new();
    let r = |section: &str, entry: Option<&str>, index: Option<usize>| Ref {
        section: section.into(),
        entry: entry.map(String::from),
        index,
    };
    for (sec, p, head) in PREFIX {
        if list(m, sec).is_empty() {
            continue;
        }
        lines.push(head.into());
        for (n, e) in list(m, sec).iter().enumerate() {
            let key = format!("{p}{}", n + 1);
            ids.insert(key.clone(), r(sec, Some(s(e, "id")), None));
            lines.push(format!("{key} {}{}{}", s(e, "title"), org(e), dates(e)));
            for (k, a) in list(e, "achievements").iter().enumerate() {
                ids.insert(format!("{key}.{}", k + 1), r(sec, Some(s(e, "id")), Some(k)));
                lines.push(format!("  {key}.{} {}", k + 1, a.as_str().unwrap_or("")));
            }
        }
        lines.push(String::new());
    }
    if !list(m, "education").is_empty() {
        lines.push("EDUCATION".into());
        for (n, e) in list(m, "education").iter().enumerate() {
            ids.insert(format!("D{}", n + 1), r("education", Some(s(e, "id")), None));
            let ach: Vec<&str> = list(e, "achievements").iter().filter_map(Value::as_str).collect();
            let extra = if ach.is_empty() { String::new() } else { format!(": {}", ach.join("; ")) };
            lines.push(format!("D{} {}{}{}{extra}", n + 1, s(e, "title"), org(e), dates(e)));
        }
        lines.push(String::new());
    }
    for (key, head, p) in [("skills", "SKILLS", "K"), ("certifications", "CERTIFICATIONS", "C"), ("languages", "LANGUAGES", "L"),
                           ("awards", "AWARDS", "A"), ("publications", "PUBLICATIONS", "B"), ("interests", "INTERESTS", "I")] {
        if list(m, key).is_empty() {
            continue;
        }
        lines.push(head.into());
        for (n, item) in list(m, key).iter().enumerate() {
            ids.insert(format!("{p}{}", n + 1), r(key, None, Some(n)));
            lines.push(format!("{p}{} {}", n + 1, item.as_str().unwrap_or("")));
        }
        lines.push(String::new());
    }
    let lines: Vec<String> = lines.iter().map(|l| crate::compose::unmarked(l)).collect();
    (lines.join("\n").trim().to_string(), ids)
}

pub fn user_message(company: &str, role: &str, job_text: &str, m: &Value) -> String {
    let (lib, _) = library(m);
    format!(
        "<library>\n{lib}\n</library>\n\n<job company=\"{company}\" role=\"{role}\">\n{job_text}\n</job>\n\n\
         Tailor the CV and cover letter to this job."
    )
}

/// Turn Claude's ids into a selection over the material, dropping anything not in it.
pub fn resolve(out: &Tailored, m: &Value) -> Value {
    let (_, ids) = library(m);
    let mut sel: Map<String, Value> = PREFIX.iter().map(|(sec, _, _)| (sec.to_string(), json!({}))).collect();
    for (sec, picks) in [("experience", &out.experience), ("projects", &out.projects), ("volunteering", &out.volunteering)] {
        let chosen = sel[sec].as_object_mut().unwrap();
        for p in picks {
            let Some(r) = ids.get(p.id.trim()) else { continue };
            let Some(entry) = r.entry.as_deref() else { continue };
            if r.section != sec || chosen.contains_key(entry) {
                continue;
            }
            let mut order: Vec<usize> = Vec::new();
            for a in &p.achievements {
                if let Some(Ref { entry: Some(e), index: Some(i), .. }) = ids.get(a.trim()) {
                    if e == entry && !order.contains(i) {
                        order.push(*i);
                    }
                }
            }
            chosen.insert(entry.to_string(), json!(order));
        }
    }
    // Every role stays on the CV: a role Claude skipped keeps its first achievement.
    let exp = sel.get_mut("experience").unwrap().as_object_mut().unwrap();
    for e in list(m, "experience") {
        let id = s(e, "id").to_string();
        let has = !list(e, "achievements").is_empty();
        let empty_pick = exp.get(&id).and_then(Value::as_array).is_none_or(|a| a.is_empty());
        if empty_pick {
            exp.insert(id, if has { json!([0]) } else { json!([]) });
        }
    }
    let known: HashMap<String, &str> =
        list(m, "skills").iter().filter_map(Value::as_str).map(|k| (k.to_lowercase(), k)).collect();
    let mut skills: Vec<&str> = Vec::new();
    for sk in &out.skills {
        if let Some(k) = known.get(&sk.trim().to_lowercase()) {
            if !skills.contains(k) {
                skills.push(k);
            }
        }
    }
    let reqs: Vec<Value> = out
        .requirements
        .iter()
        .map(|r| {
            let ev: Vec<Value> = r
                .evidence
                .iter()
                .filter_map(|x| ids.get(x.trim()))
                .map(|rf| json!({"section": rf.section, "entry": rf.entry, "index": rf.index}))
                .collect();
            // A requirement marked met with nothing to show for it is not believed.
            let status = if !ev.is_empty() || r.status == Status::Missing { r.status } else { Status::Missing };
            let terms: Vec<&str> = r.terms.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).take(3).collect();
            json!({"text": clean(&r.text), "terms": terms, "status": status, "evidence": ev})
        })
        .collect();
    json!({"requirements": reqs, "selection": sel, "skills": skills,
           "summary": clean(&out.summary), "cover_letter": clean(&out.cover_letter), "notes": clean(&out.notes),
           "section_order": if out.section_order.is_empty() { vec![] } else { crate::compose::section_order(&out.section_order) }})
}

fn check(job_text: &str, m: &Value) -> Result<String> {
    let job_text = job_text.trim();
    if char_len(job_text) < 200 {
        return user("Paste the full job ad first: it needs the duties and requirements, not just the title.");
    }
    if ["experience", "projects", "volunteering", "education"].iter().all(|k| list(m, k).is_empty()) {
        return user("Your material is empty. Add your work, education, volunteering or projects in My material first.");
    }
    Ok(take_chars(job_text, ai::MAX_JOB_CHARS))
}

pub async fn tailor(company: &str, role: &str, job_text: &str, m: &Value, model: &str) -> Result<Value> {
    let job_text = check(job_text, m)?;
    let out: Tailored = ai::ask(
        model,
        SYSTEM_PROMPT,
        user_message(company, role, &job_text, m),
        "Claude's answer was cut off. Try again, or shorten the job ad.",
    )
    .await?;
    Ok(resolve(&out, m))
}

pub fn chat_prompt(company: &str, role: &str, job_text: &str, m: &Value) -> Result<String> {
    let job_text = check(job_text, m)?;
    Ok(format!("{SYSTEM_PROMPT}\n\n{CHAT_FORMAT}\n\n{}\n\n{}", user_message(company, role, &job_text, m), ai::CHAT_END))
}

pub fn parse_chat_reply(reply: &str, m: &Value) -> Result<Value> {
    let picks = json!([{"id": "", "achievements": [""]}]);
    let shape = json!({"requirements": [{"text": "", "terms": [""], "status": "", "evidence": [""]}],
        "experience": picks, "projects": picks, "volunteering": picks, "skills": [""],
        "summary": "", "cover_letter": "", "notes": "", "section_order": [""]});
    let mut v = reply::read(reply, &shape, |v| v["summary"] != "" && v["cover_letter"] != "")?;
    let (_, ids) = library(m);
    for r in v["requirements"].as_array_mut().unwrap() {
        r["status"] = json!(status(s(r, "status")));
        tidy_ids(&mut r["evidence"]);
    }
    for sec in ["experience", "projects", "volunteering"] {
        for p in v[sec].as_array_mut().unwrap() {
            p["id"] = json!(id(s(p, "id")));
            tidy_ids(&mut p["achievements"]);
        }
    }
    // A skill given by its id, not its words.
    for sk in v["skills"].as_array_mut().unwrap() {
        if let Some(Ref { section, index: Some(i), .. }) = ids.get(&id(sk.as_str().unwrap_or(""))) {
            if section == "skills" {
                *sk = m["skills"][*i].clone();
            }
        }
    }
    // Bold and other marks the AI put in of its own accord.
    for k in ["summary", "cover_letter", "notes"] {
        v[k] = json!(crate::compose::unmarked(s(&v, k)));
    }
    let out: Tailored = serde_json::from_value(v).expect("the shape above");
    Ok(resolve(&out, m))
}

/// "met", "partial" or "missing", from what a chat called it ("Partially met", "not met", "yes").
fn status(text: &str) -> &'static str {
    let t = text.to_lowercase();
    if t.contains("part") {
        "partial"
    } else if t.contains("met") && !t.contains("not") && !t.contains("unmet") || t == "yes" {
        "met"
    } else {
        "missing"
    }
}

/// The id at the start of what a chat wrote for it: "E1.2" from "[e1.2] Led rounds".
fn id(text: &str) -> String {
    let t: String = text.trim_start_matches(|c: char| !c.is_alphanumeric()).chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '.').collect();
    let t = t.trim_end_matches('.').to_uppercase();
    let mut c = t.chars();
    if c.next().is_some_and(|c| c.is_ascii_alphabetic()) && c.next().is_some_and(|c| c.is_ascii_digit()) { t } else { text.trim().to_string() }
}

fn tidy_ids(list: &mut Value) {
    // Several in one string: "E1.2, C1".
    let ids: Vec<String> = list.as_array().into_iter().flatten().filter_map(Value::as_str)
        .flat_map(|t| if t.split([',', ';']).all(|x| x.trim().len() <= 7) { t.split([',', ';']).map(id).collect() } else { vec![id(t)] }).collect();
    *list = json!(ids);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::material;

    pub fn sample() -> Value {
        material::normalise(&json!({
            "details": {"name": "Priya Shah", "email": "priya@example.com", "location": "Leeds"},
            "experience": [{"id": "r1", "title": "Staff Nurse", "organisation": "Northgate", "start": "2021", "end": "now",
                            "achievements": ["Led rounds", "Mentored 6 students", "Cut missed checks by a third"]},
                           {"id": "r2", "title": "Healthcare Assistant", "organisation": "Meadowbank", "achievements": ["Personal care"]}],
            "education": [{"id": "d1", "title": "BSc Nursing", "organisation": "Leeds", "achievements": ["2:1"]}],
            "projects": [{"id": "p1", "title": "Ward newsletter", "achievements": ["Wrote it monthly"]}],
            "skills": ["IV therapy", "SystmOne"], "certifications": ["NMC registered nurse"],
        }))
    }

    fn reply() -> Tailored {
        serde_json::from_value(json!({
            "requirements": [{"text": "NMC", "terms": ["NMC"], "status": "met", "evidence": ["C1"]},
                             {"text": "Cannulation", "terms": ["cannulation"], "status": "met", "evidence": []}],
            "experience": [{"id": "E1", "achievements": ["E1.3", "E1.1", "E2.1", "E9.9"]}],
            "projects": [{"id": "P1", "achievements": ["P1.1"]}], "volunteering": [{"id": "E1", "achievements": []}],
            "skills": ["systmone", "Juggling"], "summary": "Nurse.", "cover_letter": "Para one.\n\nPara two.", "notes": ""}))
        .unwrap()
    }

    const JOB: &str = "Staff nurse wanted for an acute ward. ";

    #[test]
    fn works_without_any_paid_work() {
        let m = material::normalise(&json!({"details": {"name": "Sam Reed"}, "education": [{"title": "GCSEs"}],
            "volunteering": [{"title": "Food bank helper", "achievements": ["Packed parcels"]}], "interests": ["Football"], "awards": ["Pupil of the year"]}));
        assert!(check(&JOB.repeat(10), &m).is_ok());
        let (text, ids) = library(&m);
        assert!(text.contains("A1 Pupil of the year") && text.contains("I1 Football") && ids["I1"].section == "interests");
        let out: Tailored = serde_json::from_value(json!({"requirements": [], "experience": [], "summary": "", "cover_letter": "",
            "section_order": ["summary", "education"]})).unwrap();
        assert_eq!(resolve(&out, &m)["section_order"][1], "education");
        assert!(check(&JOB.repeat(10), &material::empty()).is_err());
    }

    #[test]
    fn library_numbers_everything() {
        let (text, ids) = library(&sample());
        assert!(text.contains("E1 Staff Nurse, Northgate (2021 to now)"));
        assert!(text.contains("  E1.2 Mentored 6 students"));
        assert!(text.contains("D1 BSc Nursing"));
        assert!(text.contains("C1 NMC registered nurse"));
        assert_eq!(ids["E2.1"], Ref { section: "experience".into(), entry: Some("r2".into()), index: Some(0) });
        assert_eq!(ids["K2"], Ref { section: "skills".into(), entry: None, index: Some(1) });
    }

    #[test]
    fn resolve_keeps_only_real_things() {
        let out = resolve(&reply(), &sample());
        let sel = &out["selection"];
        assert_eq!(sel["experience"]["r1"], json!([2, 0])); // other roles' and unknown ids dropped
        assert_eq!(sel["experience"]["r2"], json!([0])); // a skipped role stays, with its first achievement
        assert_eq!(sel["projects"], json!({"p1": [0]}));
        assert_eq!(sel["volunteering"], json!({})); // an id from the wrong section is ignored
        assert_eq!(out["skills"], json!(["SystmOne"])); // library spelling; invented skill dropped
        assert_eq!(out["requirements"][0]["evidence"], json!([{"section": "certifications", "entry": null, "index": 0}]));
        assert_eq!(out["requirements"][1]["status"], "missing"); // "met" with no evidence is not believed
    }

    #[test]
    fn short_job_and_empty_material_refused() {
        assert!(chat_prompt("Co", "Role", "too short", &sample()).is_err());
        assert!(chat_prompt("Co", "Role", &JOB.repeat(10), &material::empty()).is_err());
    }

    #[test]
    fn chat_round_trip() {
        let prompt = chat_prompt("Kestrel", "Nurse", &JOB.repeat(10), &sample()).unwrap();
        assert!(prompt.contains("Never use em dashes"));
        assert!(prompt.contains("<job company=\"Kestrel\" role=\"Nurse\">"));
        let reply = format!("```json\n{}\n```", serde_json::to_string(&reply()).unwrap());
        assert_eq!(parse_chat_reply(&reply, &sample()).unwrap()["skills"], json!(["SystmOne"]));
        assert!(parse_chat_reply("no json", &sample()).is_err());
        // The whole chat pasted, before there is a reply: our own example is not an answer.
        assert!(parse_chat_reply(&prompt, &sample()).unwrap_err().0.contains("expected format"));
        assert!(ai::parse_import_reply(&ai::import_chat_prompt("CV")).unwrap_err().0.contains("expected format"));
    }

    #[test]
    fn other_ais_loose_replies_still_match() {
        let v = json!({"requirements": [{"text": "NMC", "terms": "NMC", "status": "Fully met", "evidence": "C1, [E1.1]"},
                                        {"text": "Mentoring", "terms": null, "status": "Partially met", "evidence": ["E1.2 Mentored 6 students, on the ward"]},
                                        {"text": "Cannulation", "status": "Not met", "evidence": ["E1.1"]}],
            "experience": [{"id": "e1", "achievements": [{"id": "E1.3", "reason": "numbers"}, "(E1.1)"]}, "E2"],
            "projects": null, "skills": ["K2", "IV therapy"], "summary": "**Nurse** on a ward.",
            "coverLetter": ["Para one.", "Para two."]});
        let out = parse_chat_reply(&v.to_string(), &sample()).unwrap();
        assert_eq!(out["selection"]["experience"], json!({"r1": [2, 0], "r2": [0]}));
        assert_eq!(out["skills"], json!(["SystmOne", "IV therapy"]));
        assert_eq!((&out["summary"], &out["cover_letter"]), (&json!("Nurse on a ward."), &json!("Para one.\n\nPara two.")));
        let st: Vec<_> = out["requirements"].as_array().unwrap().iter().map(|r| r["status"].as_str().unwrap()).collect();
        assert_eq!(st, ["met", "partial", "missing"]);
        assert_eq!(out["requirements"][0]["evidence"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn schema_has_every_field() {
        let schema = serde_json::to_value(schemars::schema_for!(Tailored)).unwrap();
        for k in ["requirements", "experience", "skills", "summary", "cover_letter", "notes"] {
            assert!(schema["properties"].get(k).is_some(), "{k}");
        }
    }
}
