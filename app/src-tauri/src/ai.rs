//! Claude: the API key, reading a job ad from a link, and reading a CV into the material.
//!
//! Two routes everywhere: one Claude API request with the user's own key (structured output,
//! so the answer always has the right shape), or a prompt the user pastes into any AI chat,
//! whose JSON reply they paste back.

use std::time::Duration;

use anthropic::types::beta::messages::{
    BetaEffortLevel, BetaFallbacksParam, BetaMessageParam, BetaOutputConfig, BetaStopReason, MessageCreateParams,
};
use anthropic::types::beta::AnthropicBeta;
use anthropic::types::messages::OutputError;
use anthropic::{ApiErrorKind, CallError};
use regex::Regex;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{char_len, reply, user, Result, UserError};

pub const MAX_JOB_CHARS: usize = 60_000; // longer job pages are cut
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300); // thinking on a long ad can take a while

// ---- API key: in the system keychain (Windows Credential Manager, macOS Keychain) ----
// The same entry the earlier versions wrote, so a key saved there still works.

// On Windows the entry's target is "CVBuilder", as the earlier versions wrote it. On macOS a
// target names a keychain (User, System and so on), so the entry is made without one. Other
// systems have no keychain backend built in: there the key comes from ANTHROPIC_API_KEY.
#[cfg(windows)]
fn system_entry() -> Option<keyring::Entry> {
    keyring::Entry::new_with_target("CVBuilder", "CVBuilder", "anthropic_api_key").ok()
}

#[cfg(target_os = "macos")]
fn system_entry() -> Option<keyring::Entry> {
    keyring::Entry::new("CVBuilder", "anthropic_api_key").ok()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_entry() -> Option<keyring::Entry> {
    None
}

/// Whether this system has a keychain the key can be saved in.
pub fn keychain_available() -> bool {
    key_entry().is_some()
}

/// With CVB_NO_KEY set the keychain is never touched, so a test copy cannot spend, replace or
/// remove the key of the person whose computer it runs on.
fn key_entry() -> Option<keyring::Entry> {
    if std::env::var_os("CVB_NO_KEY").is_some() {
        return None;
    }
    system_entry()
}

/// The saved key, else the ANTHROPIC_API_KEY environment variable, else "".
pub fn get_api_key() -> String {
    if let Some(key) = key_entry().and_then(|e| e.get_password().ok()).filter(|k| !k.is_empty()) {
        return key;
    }
    std::env::var("ANTHROPIC_API_KEY").unwrap_or_default().trim().to_string()
}

/// Store the key ("" removes it).
pub fn save_api_key(key: &str) -> Result<()> {
    let Some(entry) = key_entry() else {
        return user("Your key could not be stored on this computer. Use the free route instead.");
    };
    if key.is_empty() {
        let _ = entry.delete_credential(); // nothing stored is fine
        return Ok(());
    }
    entry.set_password(key).or_else(|e| user(format!("Could not save the API key: {e}")))
}

// ---- a job ad from a link ----

pub const MIN_JOB_CHARS: usize = 600; // less readable text than this means the page has no ad in it
const PASTE_HINT: &str = "Open the link in your browser, copy the job description and paste it into the box.";

/// The readable text of an HTML page: no scripts, styles or markup, one block per line.
pub fn html_to_text(html: &str) -> String {
    // Site menus, footers, sidebars and form controls are not the ad. Not <form> itself: older
    // sites (ASP.NET) put the whole page, ad included, inside one form.
    const SKIP: [&str; 13] =
        ["script", "style", "noscript", "svg", "head", "template", "nav", "footer", "aside", "button", "select", "textarea", "iframe"];
    const RAW: [&str; 2] = ["script", "style"]; // their content is not markup
    const BLOCK: [&str; 15] = ["p", "div", "li", "br", "h1", "h2", "h3", "h4", "h5", "h6", "tr", "section", "ul", "ol", "table"];
    // A page with a <main> region keeps the ad there: read only that, leaving the site's header out.
    let full_lower = html.to_ascii_lowercase();
    let html = match (full_lower.find("<main"), full_lower.rfind("</main>")) {
        (Some(a), Some(b)) if a < b => &html[a..b + "</main>".len()],
        _ => html,
    };
    let lower = html.to_ascii_lowercase();
    let mut parts = String::new();
    let mut skip = 0usize;
    let mut i = 0;
    while i < html.len() {
        let Some(lt) = html[i..].find('<').map(|n| n + i) else {
            if skip == 0 {
                parts.push_str(&html[i..]);
            }
            break;
        };
        if skip == 0 {
            parts.push_str(&html[i..lt]);
        }
        if lower[lt..].starts_with("<!--") {
            i = lower[lt..].find("-->").map_or(html.len(), |n| lt + n + 3);
            continue;
        }
        let Some(gt) = html[lt..].find('>').map(|n| n + lt) else { break };
        let inner = &lower[lt + 1..gt];
        let closing = inner.starts_with('/');
        let name: String = inner.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        let self_closing = inner.ends_with('/');
        i = gt + 1;
        if SKIP.contains(&name.as_str()) {
            if closing {
                skip = skip.saturating_sub(1);
            } else if !self_closing {
                if RAW.contains(&name.as_str()) {
                    // Jump past the matching end tag: scripts can hold "<" that is not a tag.
                    let end = format!("</{name}");
                    i = lower[i..].find(&end).map_or(html.len(), |n| i + n);
                }
                skip += 1;
            }
        } else if BLOCK.contains(&name.as_str()) {
            parts.push('\n');
        }
    }
    let decoded = html_escape::decode_html_entities(&parts);
    let space = Regex::new(r"[ \t\r\u{000C}\u{000B}\u{00A0}]+").unwrap();
    let mut out: Vec<String> = Vec::new();
    let mut blank = false;
    for line in decoded.split('\n') {
        let line = space.replace_all(line, " ").trim().to_string();
        if !line.is_empty() {
            out.push(line);
            blank = false;
        } else if !blank && !out.is_empty() {
            out.push(String::new());
            blank = true;
        }
    }
    out.join("\n").trim().to_string()
}

/// Download a job ad and return its readable text; the error says why not and what to do.
pub async fn fetch_job_text(url: &str) -> Result<String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return user(format!("The job link must start with http:// or https://. {PASTE_HINT}"));
    }
    let client = reqwest::Client::builder()
        // A full browser name: some job sites (Find a Job) never answer a short one.
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .timeout(Duration::from_secs(15))
        .build()
        .or_else(|e| user(format!("Could not download the job page. {e}")))?;
    let resp = match client.get(url).send().await {
        Ok(r) => r,
        Err(_) => return user(format!("Could not download the job page (no internet, or the site did not answer). {PASTE_HINT}")),
    };
    let status = resp.status().as_u16();
    if matches!(status, 401 | 403 | 429) {
        return user(format!(
            "The job site refused the download (error {status}): it blocks apps or needs you to sign in. {PASTE_HINT}"
        ));
    }
    if status >= 400 {
        return user(format!("The job site returned an error ({status}). {PASTE_HINT}"));
    }
    let html = resp
        .text()
        .await
        .or_else(|_| user(format!("Could not download the job page (no internet, or the site did not answer). {PASTE_HINT}")))?;
    let text = html_to_text(&html);
    if char_len(&text) < MIN_JOB_CHARS {
        return user(format!(
            "This site does not let the app read its ads. {PASTE_HINT}"
        ));
    }
    Ok(text)
}

// ---- shared by every request ----

/// Belt and braces for the no-dash rule, and tidy spaces.
pub fn clean(text: &str) -> String {
    let t = text.replace('\u{2014}', ", ").replace('\u{2013}', "-");
    let t = Regex::new(r" +,").unwrap().replace_all(&t, ",");
    let t = Regex::new(r"(\S) {2,}").unwrap().replace_all(&t, "$1 ");
    t.trim().to_string()
}

/// One structured-output request. `T` is the answer's shape; every API failure becomes a plain message.
/// `cut_off` is what to say when the answer did not fit.
pub async fn ask<T: DeserializeOwned + schemars::JsonSchema>(
    model: &str,
    system: &str,
    message: String,
    cut_off: &str,
) -> Result<T> {
    let key = get_api_key();
    if key.is_empty() {
        return user("No Claude API key yet. Add your key, or use the free route through an AI chat.");
    }
    let client = anthropic::ClientBuilder::from_env()
        .api_key(key)
        .timeout(REQUEST_TIMEOUT)
        .build()
        .or_else(|e| user(format!("Could not set up the Claude connection. {e}")))?;
    let params = MessageCreateParams::new(model.to_string(), [BetaMessageParam::user(message)], 16_000)
        .system(system.to_string())
        .output_config(BetaOutputConfig::new().effort(BetaEffortLevel::Medium))
        // If a safety classifier declines, the API answers with a fallback model instead.
        .fallbacks(BetaFallbacksParam::Default)
        .add_beta(AnthropicBeta::ServerSideFallback2026_07_01);
    let reply = client.beta().messages().parse::<T>(params).await.map_err(call_error)?;
    match reply.parsed_output {
        Ok(out) => Ok(out),
        Err(OutputError::Refusal(_)) => user("Claude declined this request. Try again, or edit the text you gave it."),
        Err(OutputError::Stopped { reason: BetaStopReason::MaxTokens, .. }) => user(cut_off),
        Err(e) => {
            eprintln!("unreadable answer: {e}");
            user("Claude's answer could not be read. Try again.")
        }
    }
}

fn call_error(e: CallError) -> UserError {
    eprintln!("Claude call failed: {e}");
    let msg = match &e {
        CallError::Api(api) => {
            let detail = api.message().unwrap_or("").to_string();
            match api.kind() {
                ApiErrorKind::Authentication => "Claude rejected the API key. Check it and save it again.".into(),
                ApiErrorKind::PermissionDenied => "This API key is not allowed to use the model. Check your Claude Console account.".into(),
                ApiErrorKind::RateLimit => "Claude is busy with this key. Wait a minute and try again.".into(),
                _ if detail.to_lowercase().contains("credit balance") => {
                    "Your Claude account has no credits left. Add some under Billing in the Claude Console.".into()
                }
                ApiErrorKind::BadRequest => format!("Claude could not handle the request: {detail}"),
                _ => format!("Claude returned an error ({}). Try again in a moment.", api.status().as_u16()),
            }
        }
        CallError::Timeout(_) => "Claude took too long to answer. Try again.".into(),
        CallError::Connection(_) => "Could not reach Claude. Check your internet connection.".into(),
        _ => "Claude's answer could not be read. Try again.".into(),
    };
    UserError(msg)
}

// ---- reading an existing CV into the material ----

pub const IMPORT_PROMPT: &str = "You turn the text of a job seeker's existing CV into structured fields they will review.
Rules:
- Copy facts only from the CV text. Never invent, guess or improve anything: no new numbers, dates, employers, skills or achievements.
- Keep the person's own wording for achievements, lightly tidied (one achievement per item, no bullet symbols).
- Any role or industry: nurse, teacher, engineer, retail and so on.
- Dates as written, shortened to \"Mon YYYY\" or \"YYYY\" when clear; use \"now\" for current roles.
- When something is unreadable, cut off or ambiguous (a missing end date, garbled text, two possible employers), leave that field empty and add a flag saying what to check, in plain British English, under 15 words.
- The person's own profiles, website and portfolio go into details.links, without https:// or www. Look for them in the CV and in the \"Clickable links in this file\" list at its end, which gives the address behind words like \"LinkedIn\". Leave out links to employers, schools, certificates and single projects. An email address or phone number found only in that list goes into its own field.
- Set details.relocate to true only when the CV says the person is willing to relocate, and leave those words out of the location.
- Licences, registrations and professional memberships go into certifications; prizes and honours into awards; papers, books, articles and talks into publications; hobbies into interests. Exhibitions, performances and productions the person made are projects. Leave out references.";

pub const IMPORT_CHAT_FORMAT: &str = r#"Reply with only a JSON object in a ```json code block, with exactly these keys:
{"details": {"name": "", "email": "", "phone": "", "location": "", "links": [], "relocate": false},
 "experience": [{"title": "", "organisation": "", "location": "", "start": "", "end": "", "achievements": []}],
 "education": [], "projects": [], "volunteering": [],
 "skills": [], "certifications": [], "languages": [], "awards": [], "publications": [], "interests": [],
 "flags": [{"where": "", "message": ""}]}
education, projects and volunteering use the same item shape as experience."#;

#[derive(Serialize, Deserialize, schemars::JsonSchema, Default)]
pub struct Details {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub links: Vec<String>,
    /// True only when the CV says the person is open to relocation
    #[serde(default)]
    pub relocate: bool,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
pub struct Entry {
    /// Job title, degree, or project or volunteering role
    pub title: String,
    /// Employer, school or organisation
    #[serde(default)]
    pub organisation: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub end: String,
    /// For education: grade, modules or awards
    #[serde(default)]
    pub achievements: Vec<String>,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
pub struct Flag {
    /// What it is about, e.g. 'Healthcare Assistant, end date'
    #[serde(rename = "where")]
    pub where_: String,
    pub message: String,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
pub struct ImportedCV {
    pub details: Details,
    #[serde(default)]
    pub experience: Vec<Entry>,
    #[serde(default)]
    pub education: Vec<Entry>,
    #[serde(default)]
    pub projects: Vec<Entry>,
    #[serde(default)]
    pub volunteering: Vec<Entry>,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub certifications: Vec<String>,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub awards: Vec<String>,
    #[serde(default)]
    pub publications: Vec<String>,
    #[serde(default)]
    pub interests: Vec<String>,
    #[serde(default)]
    pub flags: Vec<Flag>,
}

/// The last line of every chat prompt. After a long CV or ad some AIs forget the format, or chat about it instead.
pub const CHAT_END: &str = "Do this now, without asking anything first. Reply with only the JSON code block described above, complete and in the chat itself: no other words, no web search, no canvas and no file.";

fn cv_message(cv_text: &str) -> String {
    format!("<cv>\n{cv_text}\n</cv>\n\nRead this CV into the fields.")
}

/// Ask Claude to read CV text into material fields.
pub async fn import_cv(cv_text: &str, model: &str) -> Result<Value> {
    let out: ImportedCV = ask(
        model,
        IMPORT_PROMPT,
        cv_message(cv_text),
        "Your CV is too long to read in one go. Remove older roles and try again.",
    )
    .await?;
    Ok(serde_json::to_value(out).expect("plain data"))
}

/// A prompt to paste into any AI chat, for people without an API key.
pub fn import_chat_prompt(cv_text: &str) -> String {
    format!("{IMPORT_PROMPT}\n\n{IMPORT_CHAT_FORMAT}\n\n{}\n\n{CHAT_END}", cv_message(cv_text))
}

/// Read the JSON an AI chat sent back for import_chat_prompt().
pub fn parse_import_reply(reply: &str) -> Result<Value> {
    let entries = json!([{"title": "", "organisation": "", "location": "", "start": "", "end": "", "achievements": [""]}]);
    let shape = json!({"details": {"name": "", "email": "", "phone": "", "location": "", "links": [""], "relocate": false},
        "experience": entries, "education": entries, "projects": entries, "volunteering": entries,
        "skills": [""], "certifications": [""], "languages": [""], "awards": [""], "publications": [""], "interests": [""],
        "flags": [{"where": "", "message": ""}]});
    let mut out = reply::read(reply, &shape, |v| v["details"]["name"] != "" || ["experience", "education", "projects", "volunteering", "skills"].iter().any(|k| v[k] != json!([])))?;
    let d = &mut out["details"];
    d["email"] = json!(reply::address(d["email"].as_str().unwrap_or("")));
    for link in d["links"].as_array_mut().unwrap() {
        *link = json!(reply::address(link.as_str().unwrap_or("")));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_to_text_keeps_words_only() {
        let html = "<html><head><title>x</title><style>p{}</style></head><body><script>if (a<b) {}</script>\
                    <h1>Staff&nbsp;Nurse</h1><p>Acute   ward &amp; more</p><!-- hidden --><ul><li>NMC</li></ul></body></html>";
        assert_eq!(html_to_text(html), "Staff Nurse\n\nAcute ward & more\n\nNMC");
    }

    #[test]
    fn html_to_text_reads_main_and_skips_site_parts() {
        let html = "<body><header><a>Jobs</a><a>Advice</a></header><main><nav>Home &gt; Jobs</nav><h1>Staff Nurse</h1>\
                    <button>Apply</button><p>Acute ward</p><aside>Similar jobs</aside><form><select><option>Leeds</option></select></form>\
                    </main><footer>Privacy policy</footer></body>";
        assert_eq!(html_to_text(html), "Staff Nurse\n\nAcute ward");
        // A whole page inside one form (ASP.NET) still reads.
        assert_eq!(html_to_text("<body><form id=\"aspnetForm\"><h1>Staff Nurse</h1><p>Acute ward</p></form></body>"), "Staff Nurse\n\nAcute ward");
        // No <main>: the whole body, still without menus and footers.
        assert_eq!(html_to_text("<nav>Menu</nav><p>Staff Nurse</p><footer>x</footer>"), "Staff Nurse");
    }

    #[test]
    fn clean_removes_dashes_and_double_spaces() {
        assert_eq!(clean("Nurse \u{2014} ward  work \u{2013} day "), "Nurse, ward work - day");
    }

    #[test]
    fn parse_import_reply_reads_and_fills_defaults() {
        let reply = json!({"details": {"name": "Priya Shah"},
            "experience": [{"title": "Staff Nurse", "organisation": "NH", "start": "2021", "end": "now", "achievements": ["Led rounds"]}],
            "skills": ["IV therapy"], "flags": [{"where": "Staff Nurse, end date", "message": "Check it"}]});
        let out = parse_import_reply(&format!("Here you go:\n```json\n{reply}\n```")).unwrap();
        assert_eq!(out["experience"][0]["title"], "Staff Nurse");
        assert_eq!(out["education"], json!([]));
        assert_eq!(out["flags"][0]["where"], "Staff Nurse, end date");
        for bad in ["no json here", "```json\n{\"details\": 5, \"skills\": []}\n```"] {
            assert!(parse_import_reply(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn other_ais_loose_import_replies_still_read() {
        let out = parse_import_reply(r#"{"details": {"name": "Priya Shah", "email": "[p@example.com](mailto:p@example.com)", "links": "[linkedin.com/in/p](https://linkedin.com/in/p)", "phone": null},
            "experience": [{"title": "Staff Nurse", "organisation": null, "start": 2021, "achievements": "Led rounds"}],
            "skills": {"Clinical": ["IV therapy"]}, "languages": [{"language": "French", "level": "B2"}]}"#).unwrap();
        assert_eq!(out["details"]["email"], "p@example.com");
        assert_eq!(out["details"]["links"], json!(["https://linkedin.com/in/p"]));
        assert_eq!((&out["experience"][0]["start"], &out["experience"][0]["achievements"]), (&json!("2021"), &json!(["Led rounds"])));
        assert_eq!((&out["skills"], &out["languages"]), (&json!(["IV therapy"]), &json!(["French, B2"])));
    }

    #[test]
    fn import_prompt_holds_rules_and_cv() {
        let p = import_chat_prompt("MY CV TEXT");
        assert!(p.contains("Never invent"));
        assert!(p.contains("Clickable links in this file"));
        assert!(p.contains("<cv>\nMY CV TEXT\n</cv>"));
    }
}
