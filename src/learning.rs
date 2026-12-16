use rand::seq::IndexedRandom;
use reqwest::Client;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::Duration;

pub const STYLES: [&str; 3] = [
    "Catch them in a tiny physical detail that gives the game away.",
    "Use the exact timing of two actions to reveal their real priorities.",
    "Notice the one weird exception to a rule they insist everyone follows.",
];
pub fn topics() -> impl Iterator<Item = &'static str> {
    include_str!("../situations.txt")
        .lines()
        .filter(|s| !s.is_empty())
}

pub fn menu() -> Value {
    let options: Vec<_> = topics()
        .enumerate()
        .map(|(i, s)| json!({"label":s,"value":i.to_string()}))
        .collect();
    json!({"content":"Pick 1–5 habits for your future public roasts. Only the prewritten situations go to OpenRouter. Your choices stay in private storage until you clear them.",
"components":[{"type":1,"components":[{"type":3,"custom_id":"topics","min_values":1,"max_values":5,"options":options,"placeholder":"Choose your running jokes"}]},
{"type":1,"components":[button("clear","Forget my choices"),button("story:list","My anecdotes")]}]})
}
fn button(id: &str, label: &str) -> Value {
    json!({"type":2,"style":2,"custom_id":id,"label":label})
}
pub fn controls(style: usize) -> Value {
    json!([{"type":1,"components":[button(&format!("hit:{style}"),"Landed"),button(&format!("miss:{style}"),"Missed"),button("menu","My running jokes")]}])
}

pub enum Change {
    Set(Vec<usize>),
    Clear,
    Vote(usize, bool),
}
pub fn parse(event: &Value) -> Option<Change> {
    let data = &event["data"];
    let id = data["custom_id"].as_str()?;
    match id {
        "topics" => {
            let ids = data["values"]
                .as_array()?
                .iter()
                .map(|v| {
                    v.as_str()?
                        .parse::<usize>()
                        .ok()
                        .filter(|i| *i < topics().count())
                })
                .collect::<Option<Vec<_>>>()?;
            (1..=5).contains(&ids.len()).then_some(Change::Set(ids))
        }
        "clear" => Some(Change::Clear),
        _ => {
            let user = event["member"]["user"]["id"].as_str()?;
            if !event["message"]["content"]
                .as_str()?
                .starts_with(&format!("<@{user}> "))
            {
                return None;
            }
            let (action, n) = id.split_once(':')?;
            let style = n.parse::<usize>().ok()?;
            (style < STYLES.len() && matches!(action, "hit" | "miss"))
                .then_some(Change::Vote(style, action == "hit"))
        }
    }
}
fn weights(state: &Value) -> [f64; 3] {
    let mut scores = [(1.0, 2.0); 3];
    if let Some(votes) = state["votes"].as_array() {
        for vote in votes {
            if let Some((hits, total)) = vote[1].as_u64().and_then(|i| scores.get_mut(i as usize)) {
                *total += 1.0;
                if vote[2] == true {
                    *hits += 1.0
                }
            }
        }
    }
    scores.map(|(hits, total)| (hits / total) * (hits / total) + 0.04)
}
fn apply(state: &mut Value, key: &str, change: &Change) -> &'static str {
    match change {
        Change::Clear => {
            if let Some(obj) = state["choices"].as_object_mut() {
                obj.remove(key);
            }
            "Cleared. Future roasts will use random situations."
        }
        Change::Set(ids) => {
            state["choices"][key] = json!(ids);
            "Saved for your next roast. Use My running jokes to change or clear these."
        }
        Change::Vote(style, hit) => {
            if !state["votes"].is_array() {
                state["votes"] = json!([]);
            }
            let votes = state["votes"].as_array_mut().unwrap();
            votes.retain(|v| v[0] != key);
            votes.push(json!([key, style, hit]));
            if votes.len() > 60 {
                votes.remove(0);
            }
            "Rating saved. Your latest vote for this roast counts."
        }
    }
}

pub(crate) struct Store {
    token: String,
    path: String,
    url: String,
}
impl Store {
    pub(crate) fn new() -> Option<Self> {
        let token = std::env::var("BLOB_READ_WRITE_TOKEN").ok()?;
        let store = token.split('_').nth(3)?.to_ascii_lowercase();
        if store.is_empty() || !store.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let guild = std::env::var("DISCORD_GUILD_ID").ok()?;
        let path = format!("roasts-{:x}.json", Sha256::digest(guild));
        let url = format!("https://{store}.private.blob.vercel-storage.com/{path}");
        Some(Self { token, path, url })
    }
    pub(crate) fn key(&self, kind: &str, id: &str) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("{}:{kind}:{id}", self.token))
        )
    }
    pub(crate) async fn read(&self, http: &Client) -> Option<(Value, Option<String>)> {
        let r = http
            .get(&self.url)
            // Private Blob's uncached read is needed immediately after edits or deletion.
            .query(&[("cache", "0")])
            .bearer_auth(&self.token)
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .ok()?;
        if r.status() == 404 {
            return Some((json!({}), None));
        }
        if !r.status().is_success() {
            eprintln!("Preferences read HTTP {}", r.status());
            return None;
        }
        let tag = r.headers().get("etag")?.to_str().ok()?.to_string();
        let value = r.json::<Value>().await.ok()?;
        value.is_object().then_some((value, Some(tag)))
    }
    pub(crate) async fn write(
        &self,
        http: &Client,
        state: &Value,
        tag: Option<String>,
    ) -> Option<bool> {
        let mut req = http
            .put("https://vercel.com/api/blob/")
            .query(&[("pathname", &self.path)])
            .bearer_auth(&self.token)
            .header("x-api-version", "13")
            .header("x-vercel-blob-access", "private")
            .header("x-add-random-suffix", "0")
            .header("x-content-type", "application/json")
            .header("x-allow-overwrite", if tag.is_some() { "1" } else { "0" });
        if let Some(tag) = tag {
            req = req.header("x-if-match", tag)
        }
        let r = req
            .timeout(Duration::from_secs(4))
            .body(state.to_string())
            .send()
            .await
            .ok()?;
        if r.status().is_success() {
            return Some(true);
        }
        eprintln!("Preferences write HTTP {}", r.status());
        matches!(r.status().as_u16(), 409 | 412 | 400).then_some(false)
    }
}
pub async fn save(http: &Client, id: &str, change: Change) -> Option<&'static str> {
    let store = Store::new()?;
    let key = store.key(
        if matches!(change, Change::Vote(..)) {
            "vote"
        } else {
            "user"
        },
        id,
    );
    for _ in 0..3 {
        let (mut state, tag) = store.read(http).await?;
        let text = apply(&mut state, &key, &change);
        if store.write(http, &state, tag).await? {
            return Some(text);
        }
    }
    None
}
pub async fn pick(http: &Client, target: &str, channel: &str) -> (usize, usize, Option<String>) {
    let state = async {
        let store = Store::new()?;
        let (state, _) = store.read(http).await?;
        Some((state, store.key("user", target)))
    }
    .await
    .unwrap_or_default();
    let automatic = if let Some(id) = crate::mentions::select(&state.0, &state.1, channel) {
        crate::mentions::source(http, target, channel, &id).await
    } else {
        None
    };
    let choices = state.0["choices"][&state.1].as_array();
    let mut rng = rand::rng();
    let topic = choices
        .and_then(|c| c.choose(&mut rng))
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .filter(|n| *n < topics().count())
        .unwrap_or_else(|| rand::random_range(0..topics().count()));
    let w = weights(&state.0);
    let style = *[0usize, 1, 2].choose_weighted(&mut rng, |i| w[*i]).unwrap();
    let story = state.0["stories"][&state.1]
        .as_array()
        .and_then(|items| items.choose(&mut rng))
        .and_then(|item| item["text"].as_str())
        .and_then(crate::stories::clean);
    (topic, style, automatic.or(story))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires an isolated private Blob namespace"]
    async fn storage_round_trip() {
        let http = Client::new();
        let store = Store::new().unwrap();
        assert_eq!(
            std::env::var("DISCORD_GUILD_ID").unwrap(),
            "integration-test"
        );
        let (_, etag) = store.read(&http).await.unwrap();
        let data = json!({"test":rand::random::<u32>()});
        assert_eq!(store.write(&http, &data, etag).await, Some(true));
        let (actual, tag) = store.read(&http).await.unwrap();
        assert_eq!(actual, data);
        assert_eq!(store.write(&http, &json!({}), tag).await, Some(true));
        assert_eq!(store.read(&http).await.unwrap().0, json!({}));
        use crate::stories::{manage, Action};
        let sample = "I studied my keyboard instead of studying math";
        let result = manage(
            &http,
            "test",
            Action::Save {
                previous: "new".into(),
                text: sample.into(),
            },
        )
        .await
        .unwrap();
        assert_eq!(result["embeds"][0]["fields"][0]["value"], sample);
        assert_eq!(
            pick(&http, "test", "channel").await.2.as_deref(),
            Some(sample)
        );
        assert_eq!(pick(&http, "other", "channel").await.2, None);
        let (state, _) = store.read(&http).await.unwrap();
        let id = state["stories"][store.key("user", "test")][0]["id"]
            .as_str()
            .unwrap();
        manage(&http, "test", Action::Delete(id.to_owned()))
            .await
            .unwrap();
        assert_eq!(pick(&http, "test", "channel").await.2, None);
        let (state, tag) = store.read(&http).await.unwrap();
        assert!(!state.to_string().contains(sample));
        assert_eq!(store.write(&http, &json!({}), tag).await, Some(true));
    }
    #[test]
    fn feedback_is_bounded_and_replaceable() {
        let mut s = json!({});
        apply(&mut s, "a", &Change::Vote(0, true));
        assert!(weights(&s)[0] > weights(&s)[1]);
        apply(&mut s, "a", &Change::Vote(0, false));
        assert!(weights(&s)[0] < weights(&s)[1]);
        assert_eq!(s["votes"].as_array().unwrap().len(), 1);
        for i in 0..80 {
            apply(&mut s, &i.to_string(), &Change::Vote(1, true));
        }
        assert_eq!(s["votes"].as_array().unwrap().len(), 60);
    }
    #[test]
    fn private_choices() {
        let mut s = json!({});
        apply(&mut s, "a", &Change::Set(vec![1, 2]));
        assert_eq!(s["choices"]["a"], json!([1, 2]));
        apply(&mut s, "a", &Change::Clear);
        assert!(s["choices"]["a"].is_null());
        assert!(topics().all(|s| s.chars().count() <= 100));
        assert!((5..=25).contains(&topics().count()));
    }
    #[test]
    fn only_target_votes() {
        let mut e = json!({"member":{"user":{"id":"1"}},"message":{"content":"<@2> hi"},"data":{"custom_id":"hit:1"}});
        assert!(parse(&e).is_none());
        e["member"]["user"]["id"] = json!("2");
        assert!(parse(&e).is_some());
    }
}
