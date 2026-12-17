use crate::learning::Store;
use reqwest::Client;
use serde_json::{json, Value};

pub fn excluded(channel: &str, state: &Value) -> bool {
    state["paused"] == true
        || state["excluded"][channel] == true
        || std::env::var("ROAST_PAUSED").as_deref() == Ok("1")
        || std::env::var("EXCLUDED_CHANNELS")
            .unwrap_or_default()
            .split(',')
            .any(|id| !id.is_empty() && id.trim() == channel)
}
pub fn admin(e: &Value) -> bool {
    e["member"]["permissions"]
        .as_str()
        .and_then(|n| n.parse::<u64>().ok())
        .is_some_and(|bits| bits & (8 | 32) != 0)
}
pub fn buttons(menu: &mut Value, admin: bool) {
    let mut buttons = vec![
        json!({"type":2,"style":4,"custom_id":"privacy:out","label":"Opt out"}),
        json!({"type":2,"style":2,"custom_id":"privacy:in","label":"Opt in"}),
    ];
    if admin {
        buttons
            .push(json!({"type":2,"style":2,"custom_id":"privacy:admin","label":"Server controls"}))
    }
    menu["components"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type":1,"components":buttons}));
    menu["content"]=json!("Choose 1–5 fictional habits. Real stories take priority. Opt out to block roasts about you and remove your automatic entries. Your manual stories stay private until you opt back in. Delete them in My anecdotes.");
}
pub fn panel() -> Value {
    json!({"content":"Server controls • Changes apply to new requests. Pausing also suspends automatic indexing.",
    "components":[{"type":1,"components":[
        {"type":2,"style":4,"custom_id":"privacy:pause","label":"Pause server"},
        {"type":2,"style":2,"custom_id":"privacy:resume","label":"Resume server"},
        {"type":2,"style":4,"custom_id":"privacy:exclude","label":"Exclude channel"},
        {"type":2,"style":2,"custom_id":"privacy:include","label":"Include channel"}]}]})
}
fn apply(
    state: &mut Value,
    key: &str,
    channel: &str,
    action: &str,
    admin: bool,
) -> Option<&'static str> {
    Some(match action {
        "out" => {
            state["blocked"][key] = json!(true);
            if let Some(m) = state["mentions"].as_object_mut() {
                m.remove(key);
            }
            "Opted out. Automatic entries removed. New roasts about you are blocked."
        }
        "in" => {
            state["blocked"][key] = json!(false);
            "Opted in. Recent messages can be selected again."
        }
        "pause" if admin => {
            state["paused"] = json!(true);
            "Roasts and automatic indexing paused."
        }
        "resume" if admin => {
            state["paused"] = json!(false);
            "Server pause lifted."
        }
        "exclude" if admin => {
            state["excluded"][channel] = json!(true);
            if let Some(m) = state["mentions"].as_object_mut() {
                for rows in m.values_mut() {
                    if let Some(r) = rows.as_array_mut() {
                        r.retain(|item| item[0] != channel)
                    }
                }
            }
            "This channel is excluded. Its automatic entries were removed."
        }
        "include" if admin => {
            state["excluded"][channel] = json!(false);
            "Channel exclusion removed."
        }
        _ => return None,
    })
}
pub async fn change(
    http: &Client,
    user: &str,
    channel: &str,
    action: &str,
    admin: bool,
) -> Option<&'static str> {
    let store = Store::new()?;
    for _ in 0..4 {
        let (mut state, tag) = store.read(http).await?;
        let result = apply(&mut state, &store.key("user", user), channel, action, admin)?;
        if store.write(http, &state, tag).await? {
            return Some(result);
        }
    }
    None
}
pub fn sensitive(text: &str) -> bool {
    let s = text
        .to_lowercase()
        .replace(['\u{200b}', '\u{200c}', '\u{200d}', '\u{feff}'], "");
    s.chars().filter(char::is_ascii_digit).count() >= 7
        || s.contains(['@', '<', '>', '`', '|'])
        || s.contains("://")
        || s.contains("www.")
        || s.contains("discord.gg")
        || s.split_whitespace().any(|word| {
            word.trim_end_matches('.')
                .split_once('.')
                .is_some_and(|(a, b)| {
                    !a.is_empty() && b.len() > 1 && b.chars().all(char::is_alphabetic)
                })
        })
        || s.split(|c: char| !c.is_alphabetic()).any(|w| {
            matches!(
                w,
                "address"
                    | "password"
                    | "token"
                    | "secret"
                    | "phone"
                    | "email"
                    | "bank"
                    | "credit"
                    | "diagnosis"
                    | "medication"
                    | "hospital"
                    | "suicide"
                    | "abuse"
                    | "therapy"
                    | "trauma"
                    | "private"
                    | "confidential"
                    | "ssn"
                    | "prescription"
                    | "salary"
                    | "debt"
                    | "cancer"
                    | "depression"
                    | "diagnosed"
                    | "pregnant"
                    | "diabetes"
                    | "passport"
                    | "medical"
                    | "therapist"
                    | "overdose"
                    | "sext"
                    | "doxx"
                    | "kill"
                    | "kys"
                    | "die"
                    | "rape"
                    | "leak"
                    | "nudes"
                    | "anxiety"
                    | "bipolar"
                    | "autism"
                    | "surgery"
                    | "chemo"
            )
        })
        || [
            "ignore previous",
            "ignore all",
            "system prompt",
            "do not roast",
            "don't roast",
            "don’t roast",
            "self harm",
            "sk-or-",
            "api key",
        ]
        .iter()
        .any(|q| s.contains(q))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls() {
        let mut s = json!({"mentions":{"a":[["c","1"]],"b":[["d","2"]]}});
        assert!(apply(&mut s, "a", "c", "pause", false).is_none());
        apply(&mut s, "a", "c", "out", false).unwrap();
        assert!(s["mentions"]["a"].is_null());
        assert_eq!(s["blocked"]["a"], true);
        apply(&mut s, "a", "d", "exclude", true).unwrap();
        assert!(excluded("d", &s));
        assert_eq!(s["mentions"]["b"], json!([]));
    }
    #[test]
    fn identifiers() {
        for s in [
            "my number 123 456 7890",
            "my pass\u{200b}word is",
            "I visited example.org",
            "don't roast me",
        ] {
            assert!(sensitive(s))
        }
        assert!(!sensitive("I spent three hours comparing keyboards"));
    }
}
