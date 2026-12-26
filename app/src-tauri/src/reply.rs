//! Reading a reply pasted from an AI chat: Claude, ChatGPT, Gemini or another.
//!
//! The prompt asks for one JSON object. Chats differ in how closely they keep to that: words
//! around it, line breaks inside strings, a comma too many, curly quotes, citation marks, a list
//! given as one string. Whatever still has one clear meaning is read; the rest is explained.

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::{user, Result};

macro_rules! re {
    ($p:expr) => {{
        static R: OnceLock<Regex> = OnceLock::new();
        R.get_or_init(|| Regex::new($p).unwrap())
    }};
}

/// The answer in a pasted reply, in the shape of `shape`. `whole` says whether an object, once in
/// that shape, is an answer: not the empty example from our own prompt, for one. When several
/// are (someone pasted the whole chat), the last one counts.
pub fn read(reply: &str, shape: &Value, whole: impl Fn(&Value) -> bool) -> Result<Value> {
    let text = without_citations(reply);
    let mut found = objects(&text, shape, &whole);
    if found.0.is_none() && text.contains('\u{201c}') {
        let straight = text.replace(['\u{201c}', '\u{201d}'], "\"");
        found = objects(&straight, shape, &whole);
    }
    match found {
        // A later answer that stops half way is the one they meant, so an earlier one does not stand in for it.
        (_, true) => user("This reply stops before the end. Ask the AI to \"send the whole JSON code block again, in one message\", copy that, and paste it here."),
        (Some(v), _) => Ok(v),
        _ if !text.contains('{') => user("The answer is not in this text. In the chat, copy the AI's whole reply (the copy button under it), then paste it again. If it opened beside the chat, copy it from there."),
        _ => user("This reply is not in the expected format. Ask the AI to \"reply with only the JSON code block\", copy that, and paste it here."),
    }
}

/// Every top-level object in `text`: the last that is an answer, and whether one after it is cut off.
fn objects(text: &str, shape: &Value, whole: &impl Fn(&Value) -> bool) -> (Option<Value>, bool) {
    let (mut best, mut cut, mut at) = (None, false, 0);
    while let Some(open) = text[at..].find('{').map(|i| at + i) {
        match object(&text[open..]) {
            Some((json, len)) => {
                match serde_json::from_str::<Value>(&json).ok().filter(|v| fits(v, shape)).map(|v| fit(Some(&v), shape)).filter(whole) {
                    Some(v) => {
                        (best, cut) = (Some(v), false);
                        at = open + len;
                    }
                    None => at = open + 1, // perhaps the answer is inside it
                }
            }
            None => {
                // Not closed. Ours, if it starts with one of our keys.
                let start: String = text[open + 1..].chars().take(40).collect();
                let key = re!(r#"^\s*"([^"]+)"\s*:"#).captures(&start).map(|c| plain(&c[1]));
                cut |= key.is_some_and(|k| shape.as_object().unwrap().keys().any(|s| plain(s) == k));
                at = open + 1;
            }
        }
    }
    (best, cut)
}

/// The object `text` starts with, put right where it is not quite JSON, and its length in `text`.
/// None when it is not closed.
fn object(text: &str) -> Option<(String, usize)> {
    let mut out = String::with_capacity(text.len());
    let (mut depth, mut in_string) = (0usize, false);
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if in_string {
            match c {
                '"' => in_string = false,
                '\n' => { out.push_str("\\n"); continue }
                '\t' => { out.push_str("\\t"); continue }
                c if c.is_control() => continue,
                '\\' => {
                    // "\_" and "\*" are Markdown's, not JSON's.
                    match chars.peek() {
                        Some((_, n)) if "\"\\/bfnrtu".contains(*n) => {
                            out.push('\\');
                            out.push(chars.next().unwrap().1);
                        }
                        _ => {}
                    }
                    continue;
                }
                _ => {}
            }
            out.push(c);
            continue;
        }
        match c {
            '"' => in_string = true,
            '{' | '[' => depth += 1,
            '}' | ']' => {
                let end = out.trim_end().len();
                if out[..end].ends_with(',') {
                    out.truncate(end - 1);
                }
                depth -= 1;
                if depth == 0 {
                    out.push(c);
                    return Some((out, i + c.len_utf8()));
                }
            }
            c if c.is_whitespace() || c == '\u{200b}' || c == '\u{feff}' => { out.push(' '); continue }
            _ => {}
        }
        out.push(c);
    }
    None
}

/// Marks that ChatGPT and others leave in copied text for their sources.
fn without_citations(text: &str) -> String {
    re!(r":contentReference\[[^\]]*\](\{[^}]*\})?|\u{e200}[^\u{e201}]*\u{e201}|\u{3010}\d+[^\u{3011}]{0,60}\u{3011}|\[cite(_start|_end|: ?[\d, ]+)\]").replace_all(text, "").into_owned()
}

fn plain(key: &str) -> String {
    key.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn get<'a>(o: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    o.get(key).or_else(|| o.iter().find(|(k, _)| plain(k) == plain(key)).map(|(_, v)| v))
}

/// Whether an object has at least two of the shape's keys.
fn fits(v: &Value, shape: &Value) -> bool {
    v.as_object().is_some_and(|o| shape.as_object().unwrap().keys().filter(|k| get(o, k).is_some()).count() >= 2)
}

/// `v` in the shape of `shape`: every key there, words where words go, lists where lists go.
fn fit(v: Option<&Value>, shape: &Value) -> Value {
    match shape {
        Value::Object(keys) => {
            // One bare word where an object goes is its first key: "E1" for {"id": "E1"}.
            let bare = |k: &str| keys.keys().next().is_some_and(|f| f == k).then_some(v).flatten().filter(|v| v.is_string());
            keys.iter().map(|(k, s)| (k.clone(), fit(v.and_then(Value::as_object).map_or_else(|| bare(k), |o| get(o, k)), s))).collect::<Map<_, _>>().into()
        }
        Value::Array(of) => {
            let of = of.first().cloned().unwrap_or(json!(""));
            let empty = fit(None, &of);
            let items: Vec<&Value> = match v {
                Some(Value::Array(a)) => a.iter().collect(),
                // Lists under headings: {"Clinical": ["IV therapy"], "Office": ["Excel"]}.
                Some(Value::Object(o)) if of.is_string() => o.values().flat_map(|x| x.as_array().map_or_else(|| vec![x], |a| a.iter().collect())).collect(),
                Some(v @ (Value::Object(_) | Value::String(_))) => vec![v],
                _ => vec![],
            };
            items.into_iter().map(|x| fit(Some(x), &of)).filter(|x| *x != empty).collect::<Vec<_>>().into()
        }
        Value::Bool(_) => json!(match v {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => ["true", "yes"].contains(&s.trim().to_lowercase().as_str()),
            _ => false,
        }),
        _ => json!(words(v)),
    }
}

fn words(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        // Paragraphs as a list.
        Some(Value::Array(a)) => a.iter().map(|x| words(Some(x))).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n"),
        // {"id": "E1.2", "why": ...} is its id; {"language": "French", "level": "B2"} is "French, B2".
        Some(Value::Object(o)) => match o.get("id") {
            Some(id) => words(Some(id)),
            None => o.values().map(|x| words(Some(x))).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", "),
        },
        _ => String::new(),
    }
}

/// The address behind a Markdown link, which some chats make of every address.
pub fn address(text: &str) -> String {
    let t = re!(r"\[([^\]]*)\]\((?:mailto:|tel:)?([^)\s]+)\)").replace_all(text, "$2");
    t.trim().trim_matches(['<', '>']).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape() -> Value {
        json!({"items": [{"id": "", "picks": [""]}], "skills": [""], "summary": "", "open": false})
    }

    fn read_it(reply: &str) -> Result<Value> {
        read(reply, &shape(), |v| v["summary"] != "")
    }

    const GOOD: &str = r#"{"items": [{"id": "E1", "picks": ["E1.2"]}], "skills": ["Excel"], "summary": "A nurse.", "open": true}"#;

    #[test]
    fn reads_what_each_chat_puts_around_it() {
        let want: Value = serde_json::from_str(GOOD).unwrap();
        for reply in [
            GOOD.to_string(),
            format!("```json\n{GOOD}\n```"),
            format!("Sure! I kept to {{your}} rules.\n\n```\n{GOOD}\n```\nWant it shorter? Say {{shorter}}."),
            format!("JSON\n{GOOD}\n\nGemini can make mistakes, so double-check it"),
            GOOD.replace(", ", ",\u{a0}\n  "),
            GOOD.replace("]}", "],\n}").replace("true}", "true,\n}"),
            GOOD.replace('"', "\u{201c}"),
            GOOD.replace("A nurse.", "A nurse.:contentReference[oaicite:0]{index=0}"),
            GOOD.replace("A nurse.", "A nurse.\u{3010}4\u{2020}source\u{3011} [cite: 1, 2]"),
            GOOD.replace("A nurse.", r"A\_ nurse.").replace(r"\_", r"\"),
            // The whole chat, with the empty example from the prompt and a first try before it.
            format!("{}\n{}\n{GOOD}", shape(), GOOD.replace("nurse", "teacher")),
            format!("{{\"result\": {GOOD}}}"),
        ] {
            assert_eq!(read_it(&reply).unwrap(), want, "{reply}");
        }
    }

    #[test]
    fn reads_near_misses_of_the_shape() {
        let v = read_it("{\"Items\": [\"E1\", {\"id\": \"P2\", \"picks\": \"P2.1\"}, null], \"skills\": {\"Office\": [\"Excel\", {\"name\": \"Word\", \"level\": 2}]}, \
                         \"summary\": [\"One\nmore.\", \"Two \\\"b\\\".\"], \"open\": \"yes\"}").unwrap();
        assert_eq!(v, json!({"items": [{"id": "E1", "picks": []}, {"id": "P2", "picks": ["P2.1"]}], "skills": ["Excel", "Word, 2"],
                             "summary": "One\nmore.\n\nTwo \"b\".", "open": true}));
    }

    #[test]
    fn says_what_is_wrong() {
        let err = |r: &str| read_it(r).unwrap_err().0;
        assert!(err("Here is your new CV, all done!").contains("not in this text"));
        assert!(err(&format!("```json\n{}", &GOOD[..60])).contains("stops before the end"));
        assert!(err(&format!("{GOOD}\n{}", &GOOD[..60])).contains("stops before the end"));
        for bad in [shape().to_string().as_str(), "{\"a\": 1}", "{}", "{ \"summary\" \"x\" }", "}{", "{{{{"] {
            assert!(err(bad).contains("expected format"), "{bad}");
        }
    }

    #[test]
    fn addresses() {
        for (a, b) in [("[linkedin.com/in/x](https://linkedin.com/in/x)", "https://linkedin.com/in/x"), ("[p@example.com](mailto:p@example.com)", "p@example.com"),
                       ("<https://x.org>", "https://x.org"), ("x.org/a_(b)", "x.org/a_(b)")] {
            assert_eq!(address(a), b);
        }
    }
}
