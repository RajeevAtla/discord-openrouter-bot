//! Detect first-person stories in the configured server. Never persist the message body.
use crate::{learning::Store, stories, APP};
use reqwest::Client;
use serde_json::{json, Value};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const AGE: u64 = 48 * 3600 * 1000;
fn minimum() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    now.saturating_sub(1420070400000 + AGE) << 22
}
fn snowflake(v: &Value) -> Option<&str> {
    v.as_str()
        .filter(|s| (17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
}
fn candidate(m: &Value) -> Option<String> {
    if m["author"]["bot"] == true
        || !m["webhook_id"].is_null()
        || !m["message_snapshots"].is_null()
        || !matches!(m["type"].as_u64(), Some(0 | 19))
        || m["mention_everyone"] == true
    {
        return None;
    }
    let raw = m["content"].as_str()?;
    let mention = format!("<@{APP}>");
    let legacy = format!("<@!{APP}>");
    let input = raw.replace(&mention, " ").replace(&legacy, " ");
    let text = stories::clean(
        input.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | '-')),
    )?;
    let lower = text.to_lowercase();
    let words: Vec<_> = lower
        .split(|c: char| !c.is_alphabetic() && c != '\'')
        .filter(|s| !s.is_empty())
        .collect();
    let first = words.iter().any(|s| {
        matches!(
            *s,
            "i" | "my" | "i'm" | "i've" | "i’d" | "i'd" | "i’ll" | "i'll"
        )
    });
    (first && words.len() >= 4 && !text.ends_with('?')).then_some(text)
}
fn request(http: &Client, path: &str) -> Result<reqwest::RequestBuilder, String> {
    let token = std::env::var("DISCORD_BOT_TOKEN").map_err(|_| "missing token".to_string())?;
    Ok(http
        .get(format!("https://discord.com/api/v10/{path}"))
        .header(
            "User-Agent",
            "DiscordBot (https://github.com/RajeevAtla/discord-openrouter-bot, 1.0)",
        )
        .header("Authorization", format!("Bot {}", token.trim()))
        .timeout(Duration::from_secs(6)))
}
async fn fetch(req: reqwest::RequestBuilder) -> Result<Value, String> {
    let r = req.send().await.map_err(|_| "network".to_string())?;
    let status = r.status().as_u16();
    let body = r.json::<Value>().await.unwrap_or(Value::Null);
    if status != 200 {
        return Err(format!(
            "Discord {status}/{}",
            body["code"].as_u64().unwrap_or_default()
        ));
    }
    Ok(body)
}
async fn search(http: &Client, author: Option<&str>) -> Result<Vec<Value>, String> {
    let guild = std::env::var("DISCORD_GUILD_ID").map_err(|_| "missing guild".to_string())?;
    let min = minimum();
    let mut hits = Vec::new();
    let mut max = None;
    // Keep the daily scan bounded. On-demand searches filter by author at Discord.
    for _ in 0..if author.is_some() { 4 } else { 40 } {
        let mut req = request(http, &format!("guilds/{guild}/messages/search"))?.query(&[
            ("author_type", "user"),
            ("min_id", &min.to_string()),
            ("limit", "25"),
            ("sort_by", "timestamp"),
            ("sort_order", "desc"),
        ]);
        if let Some(id) = author {
            req = req.query(&[("author_id", id)])
        }
        if let Some(n) = max {
            req = req.query(&[("max_id", n)])
        }
        let data = match fetch(req).await {
            Ok(page) => page,
            Err(e) if max.is_some() && e.starts_with("Discord 429/") => break,
            Err(e) => return Err(e),
        };
        let groups = data["messages"].as_array().ok_or("invalid results")?;
        let mut oldest = u64::MAX;
        for m in groups.iter().filter_map(Value::as_array).flatten() {
            if m["hit"] == false || m.get("guild_id").is_some_and(|g| g != &guild) {
                continue;
            }
            let (Some(id), Some(channel), Some(user)) = (
                snowflake(&m["id"]),
                snowflake(&m["channel_id"]),
                snowflake(&m["author"]["id"]),
            ) else {
                continue;
            };
            let Ok(n) = id.parse::<u64>() else { continue };
            if n <= min || max.is_some_and(|upper| n >= upper) || author.is_some_and(|a| a != user)
            {
                continue;
            }
            oldest = oldest.min(n);
            if candidate(m).is_some() {
                hits.push(json!([user, channel, id]))
            }
        }
        if (author.is_some() && hits.len() >= 3)
            || oldest == u64::MAX
            || max == Some(oldest)
            || data["total_results"].as_u64().unwrap_or_default() <= groups.len() as u64
        {
            break;
        }
        max = Some(oldest);
    }
    Ok(hits)
}
pub async fn refresh(http: &Client) -> Result<(), String> {
    let hits = match search(http, None).await {
        Err(err) if err == "Discord 403/50001" => {
            let guild = std::env::var("DISCORD_GUILD_ID").map_err(|_| "missing guild")?;
            let app = fetch(request(http, "oauth2/applications/@me")?).await?;
            if app["id"] != APP {
                return Err("Wrong bot token".into());
            }
            if fetch(request(http, &format!("guilds/{guild}"))?)
                .await
                .is_err()
            {
                return Err("Bot cannot access the configured server".into());
            }
            if app["flags"]
                .as_u64()
                .is_some_and(|f| f & ((1 << 18) | (1 << 19)) == 0)
            {
                return Err("Enable Message Content Intent in the bot settings".into());
            }
            return Err("Discord 403/50001: check Read Message History".into());
        }
        other => other?,
    };
    let store = Store::new().ok_or("storage")?;
    let mut index = json!({});
    for hit in hits {
        let key = store.key("user", hit[0].as_str().ok_or("author")?);
        let items = index
            .as_object_mut()
            .unwrap()
            .entry(key)
            .or_insert(json!([]))
            .as_array_mut()
            .unwrap();
        if items.len() < 3 {
            items.push(json!([hit[1], hit[2]]))
        }
    }
    for _ in 0..3 {
        let (mut state, tag) = store.read(http).await.ok_or("read")?;
        if state["mentions"] == index {
            return Ok(());
        }
        state["mentions"] = index.clone();
        if store.write(http, &state, tag).await.ok_or("write")? {
            return Ok(());
        }
    }
    Err("busy".into())
}
pub async fn suggest(http: &Client, user: &str, menu: &mut Value) {
    let Some(rows) = menu["components"].as_array_mut() else {
        return;
    };
    let Some(buttons) = rows.last_mut().and_then(|r| r["components"].as_array_mut()) else {
        return;
    };
    if buttons
        .first()
        .is_none_or(|b| b["custom_id"] != "story:new")
    {
        return;
    }
    let mut items = Vec::new();
    let mut unavailable = false;
    match search(http, Some(user)).await {
        Ok(hits) => {
            for h in hits {
                items.push(json!([h[1], h[2]]))
            }
        }
        Err(err) => {
            unavailable = true;
            eprintln!("Mention lookup: {err}");
            if let Some(store) = Store::new() {
                if let Some((state, _)) = store.read(http).await {
                    if let Some(saved) = state["mentions"][store.key("user", user)].as_array() {
                        items = saved.clone()
                    }
                }
            }
        }
    }
    for pair in items.iter().take(3) {
        let (Some(channel), Some(id)) = (snowflake(&pair[0]), snowflake(&pair[1])) else {
            continue;
        };
        if id.parse::<u64>().unwrap_or_default() <= minimum() {
            continue;
        }
        buttons.push(json!({"type":2,"style":1,"label":format!("Review story {}",buttons.len()),"custom_id":format!("mention:{channel}:{id}")}));
    }
    if buttons.len() > 1 {
        menu["content"]=json!(format!("{}\nI found possible stories in your recent messages. Review privately, newest first. Nothing is saved as a story without approval.",menu["content"].as_str().unwrap_or_default()));
    } else if unavailable {
        menu["content"] = json!(format!(
            "{}\nStory search is unavailable. Use Apps → Remember this on your own message.",
            menu["content"].as_str().unwrap_or_default()
        ));
    }
}
pub async fn review(http: &Client, user: &str, reference: &str) -> Option<Value> {
    let (channel, id) = reference.split_once(':')?;
    if !channel.bytes().all(|c| c.is_ascii_digit()) || id.parse::<u64>().ok()? <= minimum() {
        return None;
    }
    let m = fetch(request(http, &format!("channels/{channel}/messages/{id}")).ok()?)
        .await
        .ok()?;
    if m["id"] != id || m["channel_id"] != channel || m["author"]["id"] != user {
        return None;
    }
    Some(stories::preview(&candidate(&m)?, "new", false))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn personal_stories_with_or_without_mentions() {
        let mut m = json!({"type":0,"content":"I left my keys at home"});
        assert_eq!(candidate(&m).as_deref(), Some("I left my keys at home"));
        m["content"] = json!(format!("<@{APP}> I left my keys at home"));
        assert_eq!(candidate(&m).as_deref(), Some("I left my keys at home"));
        m["author"] = json!({"bot":true});
        assert!(candidate(&m).is_none());
        for line in [
            "how are you",
            "I need some help?",
            "my friend <@123> left",
            "I left my keys at https://example.com",
        ] {
            assert!(candidate(&json!({"type":0,"content":format!("<@{APP}> {line}")})).is_none());
        }
    }
}
