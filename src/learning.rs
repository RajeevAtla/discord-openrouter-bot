use hmac::{Hmac, Mac};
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
pub fn controls(style: usize, model: usize, variant: usize) -> Value {
    let suffix = format!(":{style}:{model}:{variant}");
    json!([{"type":1,"components":[button(&format!("hit{suffix}"),"Landed"),button(&format!("miss{suffix}"),"Missed"),button("menu","My running jokes")]}])
}

pub enum Change {
    Set(Vec<usize>),
    Clear,
    Vote(usize, bool),
    Rating(usize, bool, usize, usize),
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
            let mut fields = n.split(':');
            let style = fields.next()?.parse::<usize>().ok()?;
            if let Some(m) = fields.next() {
                let model = m.parse::<usize>().ok()?;
                let variant = fields.next()?.parse::<usize>().ok()?;
                return (style < 3
                    && model <= 3
                    && variant <= 1
                    && matches!(action, "hit" | "miss"))
                .then_some(Change::Rating(style, action == "hit", model, variant));
            }
            (style < STYLES.len() && matches!(action, "hit" | "miss"))
                .then_some(Change::Vote(style, action == "hit"))
        }
    }
}
fn weights(state: &Value) -> [f64; 3] {
    let mut scores = [(1.0, 2.0); 3];
    if let Some(votes) = state["votes"].as_array() {
        for vote in votes {
            if vote[3] == 3 {
                continue;
            }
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
        Change::Vote(style, hit) | Change::Rating(style, hit, ..) => {
            if !state["votes"].is_array() {
                state["votes"] = json!([]);
            }
            let votes = state["votes"].as_array_mut().unwrap();
            votes.retain(|v| v[0] != key);
            votes.push(match change {
                Change::Rating(_, _, m, v) => json!([key, style, hit, m, v]),
                _ => json!([key, style, hit]),
            });
            if votes.len() > 60 {
                votes.remove(0);
            }
            "Rating saved. Your latest vote for this roast counts."
        }
    }
}

pub(crate) struct Store {
    token: String,
    identity: String,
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
        let path = format!("roasts-{:x}.json", Sha256::digest(&guild));
        let url = format!("https://{store}.private.blob.vercel-storage.com/{path}");
        let identity = std::env::var("ROAST_ID_KEY")
            .ok()
            .filter(|v| v.len() >= 32)
            .or_else(|| (guild == "integration-test").then(|| "test-only".to_owned()))?;
        Some(Self {
            token,
            path,
            url,
            identity,
        })
    }
    pub(crate) fn key(&self, kind: &str, id: &str) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(self.identity.as_bytes())
            .expect("HMAC accepts any key size");
        mac.update(format!("{kind}:{id}").as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }
    pub(crate) fn partition(&self, name: &str) -> Self {
        let path = format!("{}-{name}.json", self.path.trim_end_matches(".json"));
        let url = self.url.replace(&self.path, &path);
        Self {
            token: self.token.clone(),
            identity: self.identity.clone(),
            path,
            url,
        }
    }
    pub(crate) fn legacy(&self, kind: &str, id: &str) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("{}:{kind}:{id}", self.token))
        )
    }
    pub(crate) async fn read(&self, http: &Client) -> Option<(Value, Option<String>)> {
        let start = std::time::Instant::now();
        let r = http
            .get(&self.url)
            // Private Blob's uncached read is needed immediately after edits or deletion.
            .query(&[("cache", "0")])
            .bearer_auth(&self.token)
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .ok()?;
        eprintln!(
            "blob_read status={} ms={}",
            r.status().as_u16(),
            start.elapsed().as_millis()
        );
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
        let start = std::time::Instant::now();
        let r = req
            .timeout(Duration::from_secs(4))
            .body(state.to_string())
            .send()
            .await
            .ok()?;
        eprintln!(
            "blob_write status={} ms={}",
            r.status().as_u16(),
            start.elapsed().as_millis()
        );
        if r.status().is_success() {
            return Some(true);
        }
        eprintln!("Preferences write HTTP {}", r.status());
        if matches!(r.status().as_u16(), 409 | 412 | 400) {
            tokio::time::sleep(Duration::from_millis(rand::random_range(40..160u64))).await;
            Some(false)
        } else {
            None
        }
    }
}
// Account records migrate lazily. Copy before deleting legacy fields; a failed CAS is safe to retry.
pub(crate) async fn profile(
    http: &Client,
    store: &Store,
    user: &str,
    shared: &Value,
) -> Option<(Store, Value, Option<String>)> {
    let key = store.key("user", user);
    let old = store.legacy("user", user);
    let shard = store.partition(&format!("profile-{key}"));
    let (mut data, mut tag) = shard.read(http).await?;
    if ["stories", "choices"]
        .iter()
        .any(|k| !shared[*k][&old].is_null())
    {
        if tag.is_none() {
            for field in ["choices", "stories"] {
                if !shared[field][&old].is_null() {
                    data[field][&key] = shared[field][&old].clone()
                }
            }
            shard.write(http, &data, None).await?;
            (data, tag) = shard.read(http).await?;
            tag.as_ref()?;
        }
        for _ in 0..3 {
            let (mut latest, version) = store.read(http).await?;
            for field in ["choices", "stories"] {
                if let Some(map) = latest[field].as_object_mut() {
                    map.remove(&old);
                }
            }
            if store.write(http, &latest, version).await? {
                break;
            }
        }
    }
    Some((shard, data, tag))
}
pub async fn save(http: &Client, id: &str, change: Change) -> Option<&'static str> {
    let store = Store::new()?;
    let key = store.key(
        if matches!(change, Change::Vote(..) | Change::Rating(..)) {
            "vote"
        } else {
            "user"
        },
        id,
    );
    for _ in 0..3 {
        let (shared, version) = store.read(http).await?;
        let (dest, mut state, tag) = if matches!(change, Change::Vote(..) | Change::Rating(..)) {
            (None, shared, version)
        } else {
            let (s, data, t) = profile(http, &store, id, &shared).await?;
            (Some(s), data, t)
        };
        let text = apply(&mut state, &key, &change);
        if dest
            .as_ref()
            .unwrap_or(&store)
            .write(http, &state, tag)
            .await?
        {
            return Some(text);
        }
    }
    None
}
pub struct Selection {
    pub topic: usize,
    pub style: usize,
    pub story: Option<String>,
    pub source: String,
    pub variant: usize,
}
pub async fn pick(http: &Client, target: &str, channel: &str, previous: &str) -> Option<Selection> {
    let store = Store::new()?;
    let key = store.key("user", target);
    let (shared, _) = store.read(http).await?;
    if shared["blocked"][&key] == true || crate::privacy::excluded(channel, &shared) {
        return None;
    }
    let (_, data, _) = profile(http, &store, target, &shared).await?;
    let mut candidates = Vec::new();
    if let Some(rows) = shared["mentions"][&key].as_array() {
        for row in rows {
            if row[0] == channel {
                candidates.push((row[1].as_str()?.to_string(), None));
            }
        }
    }
    if let Some(rows) = data["stories"][&key].as_array() {
        for row in rows {
            if let Some(text) = row["text"].as_str().and_then(crate::stories::clean) {
                candidates.push((row["id"].as_str()?.to_owned(), Some(text)))
            }
        }
    }
    use rand::seq::SliceRandom;
    candidates.shuffle(&mut rand::rng());
    candidates.sort_by_key(|(id, _)| store.key("source", id) == previous);
    let mut story = None;
    let mut source = String::new();
    for (id, manual) in candidates {
        story = if manual.is_some() {
            manual
        } else {
            crate::mentions::source(http, target, channel, &id).await
        };
        if story.is_some() {
            source = store.key("source", &id);
            break;
        }
    }
    let mut rng = rand::rng();
    let topic = data["choices"][&key]
        .as_array()
        .and_then(|c| c.choose(&mut rng))
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .filter(|n| *n < topics().count())
        .unwrap_or_else(|| rand::random_range(0..topics().count()));
    let w = weights(&shared);
    let style = *[0usize, 1, 2].choose_weighted(&mut rng, |i| w[*i]).unwrap();
    let mut variants = [(1., 2.); 2];
    for vote in shared["votes"].as_array().into_iter().flatten() {
        if vote[3] == 3 {
            continue;
        }
        if let Some((hit, n)) = vote[4].as_u64().and_then(|v| variants.get_mut(v as usize)) {
            *n += 1.;
            if vote[2] == true {
                *hit += 1.
            }
        }
    }
    let variant = *[0usize, 1]
        .choose_weighted(&mut rng, |i| variants[*i].0 / variants[*i].1 + 0.05)
        .unwrap();
    Some(Selection {
        variant,
        topic,
        style,
        story,
        source,
    })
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
        let a = json!({"writer":1});
        let b = json!({"writer":2});
        let (left, right) = tokio::join!(
            store.write(&http, &a, tag.clone()),
            store.write(&http, &b, tag)
        );
        assert!(matches!(
            (left, right),
            (Some(true), Some(false)) | (Some(false), Some(true))
        ));
        let (winner, tag) = store.read(&http).await.unwrap();
        assert_eq!(winner, if left == Some(true) { a } else { b });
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
            pick(&http, "test", "channel", "")
                .await
                .unwrap()
                .story
                .as_deref(),
            Some(sample)
        );
        assert_eq!(
            pick(&http, "other", "channel", "").await.unwrap().story,
            None
        );
        let (state, _) = store.read(&http).await.unwrap();
        let (_, state, _) = profile(&http, &store, "test", &state).await.unwrap();
        let id = state["stories"][store.key("user", "test")][0]["id"]
            .as_str()
            .unwrap();
        manage(&http, "test", Action::Delete(id.to_owned()))
            .await
            .unwrap();
        assert_eq!(
            pick(&http, "test", "channel", "").await.unwrap().story,
            None
        );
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
