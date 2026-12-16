use ed25519_dalek::{Signature, VerifyingKey};
use http_body_util::{BodyExt, Limited};
use reqwest::Client;
use roast::learning;
use roast::APP;
use serde_json::{json, Value};
use std::{
    sync::LazyLock,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use vercel_runtime::{run, service_fn, AppState, Error, Request, Response, ResponseBody};

const KEY: &str = "38a68aa928c600231c2b6da80a4a5d971afb1e8db4f58377884e12207c0b5adb";
const MODEL: &str = "nvidia/nemotron-3-ultra-550b-a55b:free";
static HTTP: LazyLock<Client> = LazyLock::new(Client::new);

#[tokio::main]
async fn main() -> Result<(), Error> {
    run(service_fn(handler)).await
}

fn valid(key: &VerifyingKey, time: &str, sig: &str, body: &[u8], now: u64) -> bool {
    if !time.bytes().all(|b| b.is_ascii_digit())
        || !time.parse::<u64>().is_ok_and(|t| t.abs_diff(now) <= 300)
    {
        return false;
    }
    let mut bytes = [0; 64];
    if hex::decode_to_slice(sig, &mut bytes).is_err() {
        return false;
    }
    key.verify_strict(
        &[time.as_bytes(), body].concat(),
        &Signature::from_bytes(&bytes),
    )
    .is_ok()
}

type Reply = Result<Response<ResponseBody>, Error>;
fn response(status: u16, data: Value) -> Reply {
    Ok(Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(data.into())?)
}

async fn handler(req: Request, state: AppState) -> Reply {
    if req.method() != "POST" {
        return response(405, Value::Null);
    }
    let (parts, body) = req.into_parts();
    let Ok(raw) = Limited::new(body, 256 * 1024).collect().await else {
        return response(413, Value::Null);
    };
    let raw = raw.to_bytes();
    let header = |name: &str| {
        parts
            .headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    };
    let mut key = [0; 32];
    hex::decode_to_slice(KEY, &mut key)?;
    if !valid(
        &VerifyingKey::from_bytes(&key)?,
        header("x-signature-timestamp"),
        header("x-signature-ed25519"),
        &raw,
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
    ) {
        return response(401, Value::Null);
    }
    let Ok(event) = serde_json::from_slice::<Value>(&raw) else {
        return response(400, Value::Null);
    };
    if event["type"] != 1 && !allowed(&event, std::env::var("DISCORD_GUILD_ID").ok().as_deref()) {
        return private(json!({"content":"This bot is only available in its home server."}));
    }
    if event["type"] == 3 {
        return component(&event, state);
    }
    dispatch(event, state, finish)
}

fn allowed(event: &Value, guild: Option<&str>) -> bool {
    guild.is_some_and(|id| {
        !id.is_empty() && event["guild_id"] == id && event["application_id"] == APP
    })
}
fn private(mut data: Value) -> Reply {
    data["flags"] = json!(64);
    response(200, json!({"type":4,"data":data}))
}
fn component(event: &Value, state: AppState) -> Reply {
    if event["data"]["custom_id"] == "menu" {
        return private(learning::menu());
    }
    let Some(change) = learning::parse(event) else {
        return private(json!({"content":"Only the person roasted can rate this one."}));
    };
    let key = if matches!(change, learning::Change::Vote(..)) {
        &event["message"]["id"]
    } else {
        &event["member"]["user"]["id"]
    };
    let (Some(id), Some(token)) = (key.as_str(), event["token"].as_str()) else {
        return response(400, Value::Null);
    };
    let (id, token) = (id.to_owned(), token.to_owned());
    state.wait_until(async move {
        let text = learning::save(&HTTP, &id, change)
            .await
            .unwrap_or("Couldn't save that. Please try again.");
        edit(&token, json!({"content":text,"components":[]})).await;
    });
    response(200, json!({"type":5,"data":{"flags":64}}))
}

fn dispatch<F: std::future::Future<Output = ()> + Send + 'static>(
    event: Value,
    state: AppState,
    job: impl FnOnce(String, String) -> F,
) -> Reply {
    if event["type"] == 1 {
        return response(200, json!({"type":1}));
    }
    let data = &event["data"];
    let options = &data["options"];
    let option = &options[0];
    let target = option["value"].as_str().unwrap_or_default();
    let token = event["token"].as_str().unwrap_or_default();
    if event["application_id"] != APP
        || event["type"] != 2
        || data["name"] != "roast"
        || options.as_array().is_none_or(|a| a.len() != 1)
        || option["type"] != 6
        || option["name"] != "user"
        || !(17..=20).contains(&target.len())
        || !target.bytes().all(|b| b.is_ascii_digit())
        || token.is_empty()
    {
        return response(
            200,
            json!({"type":4,"data":{"flags":64,"content":"Use /roast and select a friend."}}),
        );
    }
    state.wait_until(job(token.to_owned(), target.to_owned()));
    response(200, json!({"type":5}))
}

fn payload(topic: usize, style: usize) -> Option<Value> {
    let line = learning::topics().nth(topic)?;
    let prompt = format!(
        "{}\n{}",
        include_str!("../prompt.txt"),
        learning::STYLES.get(style)?
    );
    Some(json!({
        "model": MODEL,
        "max_tokens": 800,
        "reasoning": {"enabled": false},
        "provider": {"max_price": {"prompt": 0, "completion": 0, "request": 0}},
        "messages": [{"role":"system","content":prompt},{"role":"user","content":line}]
    }))
}

async fn generate(topic: usize, style: usize) -> Option<String> {
    let key = std::env::var("OPENROUTER_API_KEY").ok()?;
    let res = HTTP
        .post("https://openrouter.ai/api/v1/chat/completions")
        .bearer_auth(key.trim())
        .json(&payload(topic, style)?)
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        eprintln!("OpenRouter HTTP {}", res.status());
        return None;
    }
    let data: Value = res.json().await.ok()?;
    let choice = &data["choices"][0];
    let text = choice["message"]["content"].as_str()?.trim();
    (!text.is_empty() && choice["finish_reason"] == "stop").then(|| text.to_owned())
}

fn message(target: &str, joke: &str) -> Value {
    let mut content = format!("<@{target}> {joke}");
    let mut units = 0;
    if let Some((end, _)) = content.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > 2000
    }) {
        content.truncate(end);
    }
    json!({"content":content,"allowed_mentions":{"parse":[]}})
}

async fn finish(token: String, target: String) {
    let (topic, style) = learning::pick(&HTTP, &target).await;
    let joke = tokio::time::timeout(Duration::from_secs(38), generate(topic, style))
        .await
        .ok()
        .flatten();
    let body = if let Some(joke) = joke {
        let mut body = message(&target, &joke);
        body["components"] = learning::controls(style);
        body
    } else {
        eprintln!("No usable free response");
        json!({"content":"The roast machine took the night off. Try again later.","components":[{"type":1,"components":[{"type":2,"style":2,"custom_id":"menu","label":"My running jokes"}]}]})
    };
    edit(&token, body).await;
}

async fn edit(token: &str, body: Value) {
    let mut url =
        reqwest::Url::parse(&format!("https://discord.com/api/v10/webhooks/{APP}")).unwrap();
    url.path_segments_mut()
        .unwrap()
        .extend([token, "messages", "@original"]);
    for attempt in 0..2 {
        match HTTP
            .patch(url.clone())
            .timeout(Duration::from_secs(7))
            .json(&body)
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => return,
            Ok(r) if !r.status().is_server_error() => {
                eprintln!("Discord HTTP {}", r.status());
                return;
            }
            _ if attempt == 0 => tokio::time::sleep(Duration::from_millis(400)).await,
            _ => eprintln!("Discord edit failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    #[test]
    fn signed_raw_body() {
        let key = SigningKey::from_bytes(&[1; 32]);
        let sig = hex::encode(key.sign(b"500{}").to_bytes());
        let k = key.verifying_key();
        assert!(valid(&k, "500", &sig, b"{}", 500));
        assert!(!valid(&k, "500", &sig, b"{ }", 500));
        assert!(!valid(&k, "500", &sig, b"{}", 801));
    }
    #[test]
    fn free_only() {
        let p = payload(0, 0).unwrap();
        assert_eq!(p["model"], "nvidia/nemotron-3-ultra-550b-a55b:free");
        assert_eq!(p["max_tokens"], 800);
        assert_eq!(p["reasoning"], json!({"enabled": false}));
        assert_eq!(
            p["provider"]["max_price"],
            json!({"prompt":0,"completion":0,"request":0})
        );
        assert!(include_str!("../situations.txt")
            .lines()
            .any(|l| l == p["messages"][1]["content"]));
    }
    #[test]
    fn home_server_only() {
        let e = json!({"application_id":APP,"guild_id":"123"});
        assert!(allowed(&e, Some("123")));
        assert!(!allowed(&e, Some("456")));
        assert!(!allowed(&e, None));
        assert!(!allowed(&json!({"application_id":APP}), Some("123")));
    }
    #[test]
    fn safe_output() {
        let m = message(APP, &"🔥".repeat(1001));
        assert!(m["content"].as_str().unwrap().encode_utf16().count() <= 2000);
        assert_eq!(m["allowed_mentions"]["parse"], json!([]));
    }
    fn state() -> AppState {
        #[cfg(unix)]
        let log = vercel_runtime::LogContext::new(None, None, None);
        #[cfg(not(unix))]
        let log = vercel_runtime::LogContext::new();
        AppState::new(log)
    }
    async fn body(r: Reply) -> Value {
        serde_json::from_slice(&r.unwrap().into_body().collect().await.unwrap().to_bytes()).unwrap()
    }
    #[tokio::test]
    async fn ack_before_completion() {
        let (release, gate) = tokio::sync::oneshot::channel();
        let (done, result) = tokio::sync::oneshot::channel();
        let event = json!({"application_id":APP,"type":2,"token":"fake","data":{"name":"roast","options":[{"type":6,"name":"user","value":APP}]}});
        let ack = dispatch(event, state(), move |token, id| async move {
            gate.await.unwrap();
            done.send((token, id)).unwrap();
        });
        assert_eq!(body(ack).await, json!({"type":5}));
        release.send(()).unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), result)
                .await
                .unwrap()
                .unwrap(),
            ("fake".into(), APP.into())
        );
    }
    #[tokio::test]
    async fn no_work_for_ping_or_invalid() {
        for (event, kind) in [(json!({"type":1}), 1), (json!({"type":2}), 4)] {
            let ack = dispatch(event, state(), |_, _| -> std::future::Ready<()> {
                panic!()
            });
            assert_eq!(body(ack).await["type"], kind);
        }
    }
}
