use crate::{ops::Lease, stories};
use reqwest::Client;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
pub const MODELS: [&str; 3] = [
    "nvidia/nemotron-3-ultra-550b-a55b:free",
    "google/gemma-4-31b-it:free",
    "z-ai/glm-5.3:free",
];
const LOCAL:[&str;16]=[
"you ask if everyone’s free and then go missing during the one part that requires you",
"you type ‘hear me out’ and suddenly everyone's got somewhere to be",
"you send a screenshot with the important part cropped out and ask what we think",
"you say ‘long story short’ with 4 minutes left on the voice note",
"you put your phone on do not disturb and check every six seconds to see who tried",
"you say ‘i know a shortcut’ and the driver quietly turns the volume up on the directions",
"you could get a standing ovation and still ask the one guy tying his shoe what his problem was",
"you take a practice selfie before the candid one",
"you send ‘guess what’ and wait for us to do half the storytelling",
"you bring a charger everywhere except the room where your phone is dying",
"you’re the reason a group of four people needs a second group chat to pick a restaurant",
"you leave a game to cool off and spend the next hour watching someone else play it wrong",
"you set a reminder to drink water and somehow the reminder gets snoozed before you do",
"you say you’re easy to shop for and send a link with the wrong size already selected",
"you’d win an argument in the shower and still go back in because you forgot a point",
"you ask for a second opinion only after the first one was correct"
];
pub struct Roast {
    pub text: String,
    pub model: usize,
    pub tokens: u64,
    pub failures: Vec<&'static str>,
}
impl Roast {
    pub fn local(lease: &Lease, failures: Vec<&'static str>) -> Self {
        let offset = rand::random_range(0..LOCAL.len());
        let text = LOCAL
            .iter()
            .cycle()
            .skip(offset)
            .take(LOCAL.len())
            .find(|s| !lease.repeated(s))
            .unwrap_or(&LOCAL[offset]);
        Self {
            text: text.to_string(),
            model: MODELS.len(),
            tokens: 0,
            failures,
        }
    }
    pub fn name(&self) -> &'static str {
        MODELS.get(self.model).copied().unwrap_or("local")
    }
}
fn validate(data: &Value, story: Option<&str>) -> Option<String> {
    let choice = &data["choices"][0];
    if choice["finish_reason"] != "stop" {
        return None;
    }
    let raw = choice["message"]["content"].as_str()?.trim();
    let text = stories::clean(raw)?;
    let lower = text.to_lowercase();
    if !(5..=35).contains(&text.split_whitespace().count())
        || raw.contains('\n')
        || [
            "as an ai",
            "i cannot",
            "here's a roast",
            "i can't help",
            "i’m sorry",
            "i'm sorry",
        ]
        .iter()
        .any(|bad| lower.contains(bad))
    {
        return None;
    }
    if let Some(input) = story {
        let input = input.to_lowercase();
        if lower.contains(&input)
            || input
                .split_whitespace()
                .collect::<Vec<_>>()
                .windows(6)
                .any(|words| lower.contains(&words.join(" ")))
        {
            return None;
        }
    }
    Some(text)
}
fn retryable(code: u16) -> bool {
    matches!(code, 408 | 429 | 500..=599)
}
pub async fn generate(
    http: &Client,
    body: Value,
    story: Option<&str>,
    lease: Option<&Lease>,
) -> Option<Roast> {
    let key = std::env::var("OPENROUTER_API_KEY").ok()?;
    run(
        http,
        body,
        story,
        lease,
        &key,
        "https://openrouter.ai/api/v1/chat/completions",
    )
    .await
}
async fn run(
    http: &Client,
    mut body: Value,
    story: Option<&str>,
    lease: Option<&Lease>,
    key: &str,
    endpoint: &str,
) -> Option<Roast> {
    let mut failed = Vec::new();
    let start = Instant::now();
    for (i, model) in MODELS.into_iter().enumerate() {
        if lease.is_some_and(|l| l.cooling(model)) {
            continue;
        }
        body["model"] = json!(model);
        let attempt = Instant::now();
        let res = http
            .post(endpoint)
            .bearer_auth(key.trim())
            .json(&body)
            .timeout(Duration::from_secs(if i == 0 { 10 } else { 6 }))
            .send()
            .await;
        let code = res.as_ref().map(|r| r.status().as_u16()).unwrap_or(0);
        eprintln!(
            "generation model={i} status={code} ms={}",
            attempt.elapsed().as_millis()
        );
        if let Ok(r) = res {
            if code == 200 {
                if let Ok(data) = r.json::<Value>().await {
                    if let Some(text) =
                        validate(&data, story).filter(|s| !lease.is_some_and(|l| l.repeated(s)))
                    {
                        let tokens = data["usage"]["total_tokens"].as_u64().unwrap_or_default();
                        eprintln!(
                            "generated model={i} tokens={tokens} ms={}",
                            start.elapsed().as_millis()
                        );
                        return Some(Roast {
                            text,
                            model: i,
                            tokens,
                            failures: failed,
                        });
                    }
                    eprintln!("generation rejected model={i} reason=invalid_empty_or_duplicate")
                }
            }
        }
        failed.push(model);
        if matches!(code, 401..=403) {
            break;
        }
        if (retryable(code) || code == 0) && i + 1 < MODELS.len() {
            tokio::time::sleep(Duration::from_millis(
                (200 << i) + rand::random_range(0..100u64),
            ))
            .await;
        }
    }
    lease.map(|l| Roast::local(l, failed))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn output() {
        assert!(MODELS.iter().all(|m| m.ends_with(":free")));
        let mut d = json!({"choices":[{"finish_reason":"stop","message":{"content":"you left your keys at the gym again"}}]});
        assert!(validate(&d, None).is_some());
        assert!(validate(&d, Some("left your keys at the gym")).is_none());
        d["choices"][0]["finish_reason"] = json!("length");
        assert!(validate(&d, None).is_none());
        assert!(retryable(503) && retryable(429) && !retryable(404))
    }
    #[tokio::test]
    async fn failed_providers_fall_through() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", server.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            for code in [404, 429, 200] {
                let (mut socket, _) = server.accept().unwrap();
                let mut bytes = [0; 4096];
                let _ = socket.read(&mut bytes).unwrap();
                let payload=json!({"choices":[{"finish_reason":"stop","message":{"content":"you set alarms to remind you to snooze"}}]}).to_string();
                write!(socket,"HTTP/1.1 {code} test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",payload.len()).unwrap();
            }
        });
        let result = run(
            &Client::builder().no_proxy().build().unwrap(),
            json!({}),
            None,
            None,
            "test",
            &endpoint,
        )
        .await
        .unwrap();
        assert_eq!(result.model, 2);
        assert_eq!(result.failures, MODELS[..2]);
        handle.join().unwrap()
    }
}
