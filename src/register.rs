use roast::APP;
use serde_json::{json, Value};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let token = std::env::var("DISCORD_BOT_TOKEN").map_err(|_| "Set DISCORD_BOT_TOKEN")?;
    let auth = format!("Bot {}", token.trim());
    let url = format!("https://discord.com/api/v10/applications/{APP}/commands");
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()?;
    let commands: Vec<Value> = http
        .get(&url)
        .header("Authorization", &auth)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let old = commands
        .iter()
        .find(|c| c["type"] == 1 && c["name"] == "ask")
        .and_then(|c| c["id"].as_str());
    // Discord upserts global commands by name and type.
    let saved: Value = http
        .post(&url)
        .header("Authorization", &auth)
        .json(&json!({
        "name":"roast","type":1,"description":"Give a friend a playful public roast",
        "options":[{"type":6,"name":"user","description":"Who gets roasted?","required":true}]
        }))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    if saved["name"] != "roast" {
        return Err("Unexpected registration response".into());
    }
    if let Some(id) = old {
        http.delete(format!("{url}/{id}"))
            .header("Authorization", &auth)
            .send()
            .await?
            .error_for_status()?;
    }
    println!("Registered /roast");
    Ok(())
}
