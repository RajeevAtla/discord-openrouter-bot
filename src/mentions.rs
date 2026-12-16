//! Detect first-person stories in the configured server. Never persist the message body.
use crate::{learning::Store, stories, APP};
use reqwest::Client;
use serde_json::{json, Value};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const AGE: u64 = 48 * 3600 * 1000;
pub(crate) fn minimum() -> u64 {
    since(AGE)
}
fn since(age: u64) -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    now.saturating_sub(1420070400000 + age) << 22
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
    // Skip obvious private disclosures before indexing and again at retrieval.
    if words.iter().any(|w| {
        matches!(
            *w,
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
        )
    }) || lower.contains("don't roast")
        || lower.contains("do not roast")
    {
        return None;
    }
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
async fn search(
    http: &Client,
    author: Option<&str>,
    incremental: bool,
) -> Result<Vec<Value>, String> {
    let guild = std::env::var("DISCORD_GUILD_ID").map_err(|_| "missing guild".to_string())?;
    let min = if incremental {
        since(120_000)
    } else {
        minimum()
    };
    let mut hits = Vec::new();
    let mut max = None;
    // Keep the daily scan bounded. On-demand searches filter by author at Discord.
    for _ in 0..if author.is_some() || incremental {
        4
    } else {
        40
    } {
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
fn merge(index: &mut Value, recent: &Value, cutoff: u64) {
    if !index.is_object() {
        *index = json!({})
    }
    for (key, items) in recent.as_object().unwrap() {
        let mut refs = items.as_array().unwrap().clone();
        if let Some(old) = index[key].as_array() {
            refs.extend(old.iter().cloned())
        }
        let id = |v: &Value| {
            v[1].as_str()
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or_default()
        };
        refs.retain(|v| id(v) > cutoff);
        refs.sort_by_key(|v| std::cmp::Reverse(id(v)));
        refs.dedup_by_key(|v| id(v));
        refs.truncate(3);
        index[key] = Value::Array(refs);
    }
}
pub async fn refresh(http: &Client, incremental: bool) -> Result<(), String> {
    let hits = match search(http, None, incremental).await {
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
    if incremental && hits.is_empty() {
        return Ok(());
    }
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
        let mut next = index.clone();
        if incremental {
            next = state["mentions"].clone();
            merge(&mut next, &index, minimum());
        }
        filter_removed(&mut next, &state["removed"], minimum());
        if state["mentions"] == next {
            return Ok(());
        }
        state["mentions"] = next;
        if store.write(http, &state, tag).await.ok_or("write")? {
            return Ok(());
        }
    }
    Err("busy".into())
}
fn filter_removed(index: &mut Value, removed: &Value, cutoff: u64) {
    if let Some(map) = index.as_object_mut() {
        map.retain(|key, items| {
            let Some(rows) = items.as_array_mut() else {
                return false;
            };
            rows.retain(|v| {
                v[1].as_str()
                    .and_then(|n| n.parse::<u64>().ok())
                    .is_some_and(|n| n > cutoff)
                    && !removed[key]
                        .as_array()
                        .is_some_and(|ids| ids.contains(&v[1]))
            });
            !rows.is_empty()
        });
    }
}
pub fn select(state: &Value, key: &str, channel: &str) -> Option<String> {
    use rand::seq::IteratorRandom;
    state["mentions"][key]
        .as_array()?
        .iter()
        .filter(|v| v[0] == channel)
        .filter_map(|v| snowflake(&v[1]))
        .filter(|id| id.parse::<u64>().unwrap_or_default() > minimum())
        .choose(&mut rand::rng())
        .map(str::to_string)
}
pub async fn source(http: &Client, user: &str, channel: &str, id: &str) -> Option<String> {
    if !channel.bytes().all(|c| c.is_ascii_digit()) || id.parse::<u64>().ok()? <= minimum() {
        return None;
    }
    let m = fetch(request(http, &format!("channels/{channel}/messages/{id}")).ok()?)
        .await
        .ok()?;
    if m["id"] != id || m["channel_id"] != channel || m["author"]["id"] != user {
        return None;
    }
    candidate(&m)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removed_stories_stay_out_and_channels_are_isolated() {
        let id = "9000000000000000000";
        let mut index = json!({"a":[["c",id]],"b":[["d",id]]});
        filter_removed(&mut index, &json!({"a":[id]}), 0);
        let s = json!({"mentions":index});
        assert!(select(&s, "a", "c").is_none());
        assert!(select(&s, "b", "c").is_none());
        assert_eq!(select(&s, "b", "d").as_deref(), Some(id));
    }
    #[test]
    fn ticks_merge_per_author_without_duplicate_or_stale_entries() {
        let mut index = json!({"a":[["c","8"],["c","7"],["c","6"]],"b":[["d","9"]]});
        let recent = json!({"a":[["c","10"],["c","8"],["c","4"]]});
        for _ in 0..2 {
            merge(&mut index, &recent, 5)
        }
        assert_eq!(
            index,
            json!({"a":[["c","10"],["c","8"],["c","7"]],"b":[["d","9"]]})
        );
    }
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
            "I told you my password yesterday",
            "I went to the hospital",
            "I need some help?",
            "my friend <@123> left",
            "I left my keys at https://example.com",
        ] {
            assert!(candidate(&json!({"type":0,"content":format!("<@{APP}> {line}")})).is_none());
        }
    }
}
