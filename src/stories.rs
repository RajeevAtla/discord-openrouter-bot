//! Manual entries and automatic stories backed by live Discord references.
use crate::learning::Store;
use reqwest::Client;
use serde_json::{json, Value};

const LIMIT: usize = 5;
pub const MAX: usize = 180;

pub fn clean(raw: &str) -> Option<String> {
    let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = text.to_ascii_lowercase();
    if crate::privacy::sensitive(&text)
        || !(8..=MAX).contains(&text.encode_utf16().count())
        || text.contains(['@', '<', '>', '`'])
        || lower.contains("http")
        || lower.contains("discord.gg")
        || text
            .split(|c: char| !c.is_ascii_digit())
            .any(|s| s.len() >= 7)
    {
        return None;
    }
    Some(text)
}
pub fn own_message(event: &Value) -> Option<&str> {
    let user = event["member"]["user"]["id"].as_str()?;
    let data = &event["data"];
    let id = data["target_id"].as_str()?;
    let message = &data["resolved"]["messages"][id];
    if message["author"]["id"] != user
        || message["author"]["bot"] == true
        || message["id"] != id
        || message["channel_id"] != event["channel_id"]
        || message["message_snapshots"].is_array()
    {
        return None;
    }
    message["content"].as_str().filter(|s| !s.trim().is_empty())
}
fn button(id: &str, label: &str, style: u8) -> Value {
    json!({"type":2,"custom_id":format!("story:{id}"),"label":label,"style":style})
}
pub fn modal(id: &str, initial: &str) -> Value {
    let mut value = String::new();
    for c in initial.chars() {
        if value.encode_utf16().count() + c.len_utf16() > MAX {
            break;
        }
        value.push(c)
    }
    json!({"type":9,"data":{"custom_id":format!("story:{id}"),"title":"Save a story for public roasts",
    "components":[{"type":18,"label":"Only your own harmless story, no names",
    "description":"Submit saves this for public roasts. OpenRouter providers may retain and use your text.",
    "component":{"type":4,"style":2,"custom_id":"story","value":value,"min_length":8,"max_length":MAX,"required":true,"placeholder":"I spent three hours choosing a keyboard instead of studying."}}]}})
}
pub fn notice(text: &str) -> Value {
    json!({"content":text,"allowed_mentions":{"parse":[]},"components":[{"type":1,"components":[button("list","My anecdotes",2)]}]})
}
pub fn list(state: &Value, key: &str) -> Value {
    let mut rows = Vec::new();
    let mut fields = Vec::new();
    if let Some(items) = state["stories"][key].as_array() {
        for (i, item) in items.iter().take(LIMIT).enumerate() {
            let Some(id) = item["id"].as_str() else {
                continue;
            };
            let n = i + 1;
            fields.push(json!({"name":format!("Story {n}"),"value":item["text"]}));
            rows.push(json!({"type":1,"components":[button(&format!("edit:{id}:{i}"),&format!("Edit {n}"),2),button(&format!("delete:{id}"),&format!("Delete {n}"),4)]}));
        }
    }
    if fields.len() < LIMIT {
        rows.push(json!({"type":1,"components":[button("new","Add a story",1)]}));
    }
    let mut result = json!({"components":rows,"allowed_mentions":{"parse":[]}});
    if !fields.is_empty() {
        result["embeds"] = json!([{"fields":fields}])
    }
    let mut links = Vec::new();
    let guild = std::env::var("DISCORD_GUILD_ID").unwrap_or_default();
    if let Some(items) = state["mentions"][key].as_array() {
        for pair in items {
            let (Some(channel), Some(id)) = (pair[0].as_str(), pair[1].as_str()) else {
                continue;
            };
            if id.parse::<u64>().unwrap_or_default() <= crate::mentions::minimum() {
                continue;
            }
            let n = links.len() + 1;
            links.push(format!(
                "[Auto {n}](https://discord.com/channels/{guild}/{channel}/{id})"
            ));
            let row = (n - 1).min(result["components"].as_array().unwrap().len() - 1);
            result["components"][row]["components"]
                .as_array_mut()
                .unwrap()
                .push(button(
                    &format!("remove:{id}"),
                    &format!("Remove auto {n}"),
                    4,
                ));
        }
    }
    result["components"][0]["components"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type":2,"style":2,"custom_id":"menu","label":"Privacy and preferences"}));
    result["content"]=json!(format!("**My anecdotes** • {} manual · {} automatic\nManual entries work server-wide. Automatic entries use recent messages in their original channel for up to 48 hours. OpenRouter providers may retain and use selected text. Removing an entry stops future use by the bot.\n{}",fields.len(),links.len(),links.join(" · ")));
    result
}
pub enum Action {
    List,
    Save { previous: String, text: String },
    Delete(String),
    Remove(String),
}
fn update(state: &mut Value, key: &str, action: &Action) -> Result<(), &'static str> {
    if let Action::Remove(id) = action {
        let Some(rows) = state["mentions"][key].as_array_mut() else {
            return Err("This entry has expired.");
        };
        let Some(pos) = rows.iter().position(|v| v[1] == *id) else {
            return Err("This entry has expired.");
        };
        rows.remove(pos);
        let removed = &mut state["removed"][key];
        if !removed.is_array() {
            *removed = json!([])
        }
        let ids = removed.as_array_mut().unwrap();
        ids.retain(|v| {
            v.as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or_default()
                > crate::mentions::minimum()
        });
        ids.push(json!(id));
        return Ok(());
    }
    let items = &mut state["stories"][key];
    if items.is_null() {
        *items = json!([])
    }
    let items = items.as_array_mut().ok_or("Invalid storage format.")?;
    let stale = "That story has already changed. Reopen My anecdotes.";
    match action {
        Action::List | Action::Remove(_) => (),
        Action::Delete(id) => {
            let index = items.iter().position(|s| s["id"] == *id).ok_or(stale)?;
            items.remove(index);
        }
        Action::Save { previous, text } => {
            let text =
                clean(text).ok_or("Invalid story. Remove links, mentions and private details.")?;
            if items.iter().any(|s| s["text"] == text) {
                return Err("You already saved that story.");
            }
            let item = json!({"id":format!("{:016x}",rand::random::<u64>()),"text":text,
                "updated":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()});
            if previous == "new" {
                if items.len() >= LIMIT {
                    return Err("All five slots are full. Delete one story first.");
                }
                items.push(item);
            } else {
                let old = items
                    .iter_mut()
                    .find(|s| s["id"] == *previous)
                    .ok_or(stale)?;
                *old = item;
            }
        }
    }
    Ok(())
}
pub async fn manage(http: &Client, user: &str, action: Action) -> Option<Value> {
    let store = Store::new()?;
    let key = store.key("user", user);
    for _ in 0..3 {
        let (mut shared, version) = store.read(http).await?;
        let (shard, mut personal, revision) =
            crate::learning::profile(http, &store, user, &shared).await?;
        let viewing = matches!(action, Action::List);
        let (dest, state, tag) = if matches!(action, Action::Remove(_)) {
            (&store, &mut shared, version)
        } else {
            (&shard, &mut personal, revision)
        };
        if !viewing {
            if let Err(detail) = update(state, &key, &action) {
                return Some(notice(detail));
            }
            if !dest.write(http, state, tag).await? {
                continue;
            }
        }
        personal["mentions"][&key] = shared["mentions"][&key].clone();
        let mut result = list(&personal, &key);
        if viewing {
            return Some(result);
        }
        {
            let verb = if matches!(action, Action::Delete(_) | Action::Remove(_)) {
                "Deleted."
            } else {
                "Saved."
            };
            result["content"] = json!(format!("{} {}", verb, result["content"].as_str()?));
            return Some(result);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_entries_can_be_removed_by_owner() {
        let mut s = json!({"mentions":{"a":[["1","9000000000000000000"]]}});
        let action = Action::Remove("9000000000000000000".into());
        assert!(update(&mut s, "b", &action).is_err());
        update(&mut s, "a", &action).unwrap();
        assert_eq!(s["mentions"]["a"], json!([]));
        assert_eq!(s["removed"]["a"], json!(["9000000000000000000"]));
    }
    #[test]
    fn scope_and_versions() {
        let mut s = json!({});
        let add = Action::Save {
            previous: "new".into(),
            text: "I researched keyboards instead of studying".into(),
        };
        update(&mut s, "a", &add).unwrap();
        assert!(update(&mut s, "a", &add).is_err());
        let id = s["stories"]["a"][0]["id"].as_str().unwrap().to_owned();
        let delete = Action::Delete(id.clone());
        assert!(update(&mut s, "b", &delete).is_err());
        assert!(!list(&s, "b").to_string().contains("keyboards"));
        update(
            &mut s,
            "a",
            &Action::Save {
                previous: id,
                text: "I studied my keyboard instead".into(),
            },
        )
        .unwrap();
        assert!(update(&mut s, "a", &delete).is_err());
        let current = s["stories"]["a"][0]["id"].as_str().unwrap().to_owned();
        update(&mut s, "a", &Action::Delete(current)).unwrap();
        assert!(!s.to_string().contains("keyboard"));
    }
    #[test]
    fn own_text_only() {
        let mut e = json!({"member":{"user":{"id":"1"}},"channel_id":"3","data":{"target_id":"2","resolved":{"messages":{"2":{"id":"2","channel_id":"3","author":{"id":"1"},"content":"I was late again"}}}}});
        assert_eq!(own_message(&e), Some("I was late again"));
        e["member"]["user"]["id"] = json!("4");
        assert!(own_message(&e).is_none());
        for text in [
            "hello @everyone",
            "https://example.com",
            "my number 1234567890",
        ] {
            assert!(clean(text).is_none())
        }
    }
}
