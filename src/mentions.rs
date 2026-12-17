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
    let first = words.iter().any(|s| {
        matches!(
            *s,
            "i" | "my" | "i'm" | "i've" | "i’d" | "i'd" | "i’ll" | "i'll"
        )
    });
    (first && score(&text) >= 3 && !text.ends_with('?')).then_some(text)
}
fn score(text: &str) -> usize {
    let lower = text.to_lowercase();
    let words = lower.split_whitespace().collect::<Vec<_>>();
    let contrast = words.iter().any(|w| {
        matches!(
            *w,
            "but"
                | "instead"
                | "then"
                | "because"
                | "still"
                | "yet"
                | "before"
                | "after"
                | "again"
                | "only"
        )
    });
    let event = words.iter().any(|w| {
        w.ends_with("ed")
            || matches!(
                *w,
                "forgot"
                    | "left"
                    | "lost"
                    | "spent"
                    | "broke"
                    | "bought"
                    | "went"
                    | "drove"
                    | "took"
                    | "made"
                    | "ate"
                    | "sent"
                    | "missed"
                    | "slept"
                    | "wrote"
                    | "won"
                    | "got"
                    | "said"
                    | "tried"
                    | "ran"
            )
    });
    let detail = words.iter().any(|w| {
        w.chars().any(|c| c.is_ascii_digit())
            || matches!(
                *w,
                "hours" | "minutes" | "seconds" | "twice" | "three" | "yesterday"
            )
    });
    usize::from(words.len() >= 5)
        + usize::from(words.len() >= 10)
        + 2 * usize::from(event)
        + 2 * usize::from(contrast)
        + usize::from(detail)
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
    for attempt in 0..3 {
        let r = req
            .try_clone()
            .ok_or("invalid request")?
            .send()
            .await
            .map_err(|_| "network".to_string())?;
        let retry = r
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok()?.parse::<f64>().ok());
        let status = r.status().as_u16();
        let body = r.json::<Value>().await.unwrap_or(Value::Null);
        if matches!(status, 429 | 202) && attempt < 2 {
            let secs = body["retry_after"]
                .as_f64()
                .or(retry)
                .unwrap_or(1.)
                .max(0.5);
            if secs > 5. {
                return Err(format!("Discord {status} deferred"));
            }
            tokio::time::sleep(Duration::from_secs_f64(secs + 0.05)).await;
            continue;
        }
        if status != 200 {
            return Err(format!(
                "Discord {status}/{}",
                body["code"].as_u64().unwrap_or_default()
            ));
        }
        return Ok(body);
    }
    Err("Discord retries exhausted".into())
}
async fn search(
    http: &Client,
    cursor: Option<u64>,
    incremental: bool,
) -> Result<(Vec<Value>, Option<u64>), String> {
    let guild = std::env::var("DISCORD_GUILD_ID").map_err(|_| "missing guild".to_string())?;
    let min = if incremental {
        since(120_000)
    } else {
        minimum()
    };
    let mut hits = Vec::new();
    let mut max = cursor;
    let mut more = None;
    for page in 0..3 {
        let mut req = request(http, &format!("guilds/{guild}/messages/search"))?.query(&[
            ("author_type", "user"),
            ("min_id", &min.to_string()),
            ("limit", "25"),
            ("sort_by", "timestamp"),
            ("sort_order", "desc"),
        ]);

        if let Some(n) = max {
            req = req.query(&[("max_id", n)])
        }
        let data = fetch(req).await?;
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
            if n <= min || max.is_some_and(|upper| n >= upper) {
                continue;
            }
            oldest = oldest.min(n);
            if let Some(text) = candidate(m) {
                hits.push(json!([user, channel, id, score(&text)]))
            }
        }
        if data["total_results"]
            .as_u64()
            .ok_or("missing search count")?
            <= groups.len() as u64
        {
            break;
        }
        if oldest == u64::MAX || max == Some(oldest) {
            return Err("incomplete search".into());
        }
        max = Some(oldest);
        if page == 2 && !incremental {
            more = max;
        }
    }
    hits.sort_by_key(|hit| std::cmp::Reverse(hit[3].as_u64().unwrap_or_default()));
    Ok((hits, more))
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
pub async fn refresh(http: &Client, incremental: bool) -> Result<bool, String> {
    if crate::privacy::excluded("", &Value::Null) {
        return Ok(false);
    }
    let store = Store::new().ok_or("storage")?;
    let cursor = if incremental {
        None
    } else {
        store.read(http).await.ok_or("read")?.0["scan"]
            .as_u64()
            .filter(|id| *id > minimum())
    };
    let (hits, more) =
        match tokio::time::timeout(Duration::from_secs(28), search(http, cursor, incremental))
            .await
            .map_err(|_| "search timeout")?
        {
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
        return Ok(false);
    }
    let mut index = json!({});
    let mut aliases = Vec::new();
    let count = hits.len();
    for hit in hits {
        let key = store.key("user", hit[0].as_str().ok_or("author")?);
        aliases.push((
            store.legacy("user", hit[0].as_str().ok_or("author")?),
            key.clone(),
        ));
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
        let before = state.clone();
        let cutoff = minimum();
        for (old, key) in &aliases {
            for field in ["mentions", "removed"] {
                if let Some(entries) = state[field].as_object_mut() {
                    if let Some(rows) = entries.remove(old) {
                        entries.entry(key.clone()).or_insert(rows);
                    }
                }
            }
        }
        if let Some(map) = state["removed"].as_object_mut() {
            map.retain(|_, v| {
                v.as_array_mut().is_some_and(|a| {
                    a.retain(|id| {
                        id.as_str()
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or_default()
                            > cutoff
                    });
                    !a.is_empty()
                })
            })
        }
        if !incremental {
            if state["scan"].as_u64().filter(|id| *id > cutoff) != cursor {
                return Err("scan advanced".into());
            }
            state["scan"] = json!(more);
        }
        let mut next = state["mentions"].clone();
        merge(&mut next, &index, cutoff);
        filter_removed(&mut next, &state["removed"], minimum());
        if let Some(users) = next.as_object_mut() {
            users.retain(|k, v| {
                state["blocked"][k] != true
                    && v.as_array_mut().is_some_and(|a| {
                        a.retain(|pair| {
                            pair[0]
                                .as_str()
                                .is_some_and(|ch| !crate::privacy::excluded(ch, &state))
                        });
                        !a.is_empty()
                    })
            })
        }
        state["mentions"] = next;
        eprintln!("index candidates={count} changed={}", state != before);
        if state == before {
            return Ok(more.is_some());
        }
        if store.write(http, &state, tag).await.ok_or("write")? {
            return Ok(more.is_some());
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
#[cfg(test)]
fn select(state: &Value, key: &str, channel: &str) -> Option<String> {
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
    fn rank_specific_over_generic() {
        assert!(score("I am going to sleep") < 3);
        assert!(
            score("I spent three hours shopping but forgot my wallet")
                > score("I lost my keys again")
        )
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
