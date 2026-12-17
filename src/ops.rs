use crate::learning::Store;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub const OFFLINE: &str = "The safety checks are unavailable. Please try again shortly.";
pub struct Lease {
    store: Store,
    id: String,
    pub previous: String,
    pub history: Value,
}
fn admit(
    state: &mut Value,
    id: &str,
    caller: &str,
    target: &str,
    t: u64,
) -> Result<(), &'static str> {
    if !state["requests"].is_array() {
        state["requests"] = json!([])
    }
    let rows = state["requests"].as_array_mut().unwrap();
    let age = |r: &Value| t.saturating_sub(r["at"].as_u64().unwrap_or_default());
    rows.retain(|r| age(r) <= 300);
    if rows.iter().any(|r| r["id"] == id) {
        return Err("");
    }
    if rows.iter().any(|r| r["caller"] == caller && age(r) < 15) {
        return Err("Wait 15 seconds between roasts.");
    }
    if rows.iter().any(|r| r["target"] == target && age(r) < 30) {
        return Err("Give them a break. One roast per person every 30 seconds.");
    }
    if rows.iter().filter(|r| age(r) < 60).count() >= 10 {
        return Err("This server has reached ten roasts this minute.");
    }
    if rows
        .iter()
        .filter(|r| age(r) < 55 && r["done"] != true)
        .count()
        >= 3
    {
        return Err("Three roasts are already cooking. Try again shortly.");
    }
    rows.push(json!({"id":id,"at":t,"caller":caller,"target":target}));
    Ok(())
}
pub async fn reserve(
    http: &Client,
    id: &str,
    caller: &str,
    target: &str,
) -> Result<Lease, &'static str> {
    let store = Store::new().ok_or(OFFLINE)?.partition("operations");
    let id = store.key("request", id);
    let target = store.key("user", target);
    let caller = store.key("user", caller);
    for _ in 0..4 {
        let (mut data, tag) = store.read(http).await.ok_or(OFFLINE)?;
        admit(&mut data, &id, &caller, &target, now())?;
        if store.write(http, &data, tag).await.ok_or(OFFLINE)? {
            let previous = data["recent"]
                .as_array()
                .and_then(|rows| rows.iter().rev().find(|r| r["target"] == target))
                .and_then(|r| r["source"].as_str())
                .unwrap_or_default()
                .to_owned();
            return Ok(Lease {
                store,
                id,
                previous,
                history: data,
            });
        }
    }
    Err(OFFLINE)
}
pub struct Outcome<'a> {
    pub source: &'a str,
    pub model: &'a str,
    pub text: &'a str,
    pub ms: u64,
    pub tokens: u64,
    pub failures: &'a [&'static str],
    pub delivered: bool,
}
fn finger(store: &Store, text: &str) -> Value {
    let words = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| s.len() > 2)
        .take(40)
        .map(|s| store.key("word", &s.to_lowercase())[..12].to_owned())
        .collect::<Vec<_>>();
    json!(words)
}
fn similar(a: &Value, b: &Value) -> bool {
    let set = |v: &Value| {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect::<HashSet<_>>()
    };
    let (a, b) = (set(a), set(b));
    !a.is_empty() && a.intersection(&b).count() * 10 >= a.union(&b).count() * 7
}
impl Lease {
    pub fn repeated(&self, text: &str) -> bool {
        let f = finger(&self.store, text);
        self.history["recent"]
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .take(12)
            .any(|r| similar(&f, &r["finger"]))
    }
    pub fn cooling(&self, model: &str) -> bool {
        self.history["models"][model]["until"]
            .as_u64()
            .unwrap_or_default()
            > now()
    }
    pub async fn release(&self, http: &Client, out: Option<Outcome<'_>>) -> Option<()> {
        for _ in 0..4 {
            let (mut state, tag) = self.store.read(http).await?;
            let r = state["requests"]
                .as_array_mut()?
                .iter_mut()
                .find(|r| r["id"] == self.id)?;
            if r["done"] == true {
                return Some(());
            }
            r["done"] = json!(true);
            let target = r["target"].clone();
            if let Some(ref o) = out {
                for model in o.failures {
                    let m = &mut state["models"][*model];
                    inc(m, "failed", 1);
                    inc(m, "streak", 1);
                    if m["streak"].as_u64()? >= 2 {
                        m["until"] = json!(now() + 120)
                    }
                }
                let m = &mut state["models"][o.model];
                inc(m, "generated", 1);
                inc(m, "tokens", o.tokens);
                m["streak"] = json!(0);
                m["until"] = json!(0);
                if !state["recent"].is_array() {
                    state["recent"] = json!([])
                }
                let rows = state["recent"].as_array_mut()?;
                rows.push(json!({"at":now(),"target":target,"source":o.source,"finger":finger(&self.store,o.text),"model":o.model,"ms":o.ms,"delivered":o.delivered}));
                if rows.len() > 60 {
                    rows.remove(0);
                }
            }
            if self.store.write(http, &state, tag).await? {
                return Some(());
            }
        }
        None
    }
}
fn inc(m: &mut Value, key: &str, n: u64) {
    m[key] = json!(m[key].as_u64().unwrap_or_default() + n)
}
pub async fn report(http: &Client) -> Option<Value> {
    let store = Store::new()?;
    let (state, _) = store.partition("operations").read(http).await?;
    let (shared, _) = store.read(http).await?;
    let recent = state["recent"].as_array().cloned().unwrap_or_default();
    let mut times = recent
        .iter()
        .filter_map(|r| r["ms"].as_u64())
        .collect::<Vec<_>>();
    times.sort();
    let pct = |n: usize| {
        times
            .get((times.len() * n).div_ceil(100usize).saturating_sub(1))
            .copied()
    };
    let votes = shared["votes"].as_array().cloned().unwrap_or_default();
    let mut scores = json!({});
    for v in &votes {
        for i in [1, 3, 4] {
            if let Some(id) = v[i].as_u64() {
                let k = format!(
                    "{}-{id}",
                    match i {
                        1 => "style",
                        3 => "model",
                        _ => "variant",
                    }
                );
                inc(&mut scores[k], if v[2] == true { "hit" } else { "miss" }, 1);
            }
        }
    }
    let count = shared["mentions"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(Value::as_array)
        .map(Vec::len)
        .sum::<usize>();
    Some(
        json!({"models":state["models"],"roasts":recent.len(),"delivered":recent.iter().filter(|r|r["delivered"]==true).count(),"local":recent.iter().filter(|r|r["model"]=="local").count(),"median_ms":pct(50usize),"p95_ms":pct(95usize),"votes":votes.len(),"scores":scores,"references":count,"paused":shared["paused"]==true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits() {
        let mut state = json!({});
        admit(&mut state, "id", "a", "b", 0).unwrap();
        assert_eq!(admit(&mut state, "id", "a", "b", 300), Err(""));
        assert!(admit(&mut state, "id2", "a", "c", 14).is_err());
        assert!(admit(&mut state, "id2", "c", "b", 29).is_err());
        admit(&mut state, "x", "x", "x", 30).unwrap();
        admit(&mut state, "y", "y", "y", 30).unwrap();
        assert!(admit(&mut state, "z", "z", "z", 30).is_err());
        admit(&mut state, "z", "z", "z", 60).unwrap();
    }
    #[test]
    fn server_cap() {
        let mut s = json!({});
        for i in 0..10 {
            let n = i.to_string();
            admit(&mut s, &n, &n, &n, 0).unwrap();
            s["requests"][i]["done"] = json!(true)
        }
        assert!(admit(&mut s, "x", "x", "x", 59).is_err());
        assert!(admit(&mut s, "x", "x", "x", 60).is_ok());
    }
    #[test]
    fn near_duplicates() {
        assert!(similar(
            &json!(["a", "b", "c"]),
            &json!(["a", "b", "c", "d"])
        ));
        assert!(!similar(&json!(["a", "b", "c"]), &json!(["a", "x", "z"])));
    }
}
