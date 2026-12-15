# Discord roast bot

Run `/roast user:@friend` in the configured server for a public one-liner. The bot adds the Discord mention locally with notifications disabled. It does not fetch chat history or send names, IDs or chat messages to the model.

Click **My running jokes** on any new roast to privately choose up to five [situations](situations.txt) for yourself. Saving replaces your previous choices. Use **Forget my choices** to return to random situations. Your selections influence public jokes, so choose only topics you are happy to share.

The person mentioned can click **Landed** or **Missed**. The latest rating per roast influences how often each of three writing styles appears across this server. Read [how personalization works](docs/personalization.md).

## How it works

The Rust function at `/api/interactions` verifies Discord's signature and timestamp before responding. It acknowledges the command immediately and uses Vercel's background task support to edit the original reply. The bot needs no gateway connection.

Generation uses `nvidia/nemotron-3-ultra-550b-a55b:free` with zero price caps. If the model is unavailable, returns no usable text or takes over 38 seconds, the bot asks people to retry. There is no paid fallback. Free request limits apply. Use Discord's command permissions to restrict access in busy servers.

## Run checks

Use current stable Rust with rustfmt and Clippy.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
```

## Deploy

1. For a new Discord application, replace the application ID in `src/lib.rs` and public verification key in `api/interactions.rs`. Both are public values.
2. Link the project with `vercel link`. Set OPENROUTER_API_KEY and DISCORD_GUILD_ID in production. Connect a private Vercel Blob store with BLOB_READ_WRITE_TOKEN. Missing guild configuration blocks all invocations. Keep credentials out of source control.
3. Run `vercel deploy --prod`. Save the production URL ending in `/api/interactions` as the Discord Interactions Endpoint URL. An unsigned POST should receive HTTP 401.
4. Register the global command once with `pwsh -File register.ps1` or supply DISCORD_BOT_TOKEN locally to `cargo run --locked --bin register`. Registration removes the old global /ask command if present. The deployed function does not need a bot token.
5. Install with the applications.commands scope and run /roast in a test channel. Check that Discord displays a single public reply. Prompt and code changes need a redeploy only.

## Writing and privacy

Each situation should reveal a contradiction, giving the model room to invent a telling detail. Saved preferences use line numbers, so preserve topic order and append new scenarios only. Keep at most 25 entries under 100 characters each. Rebuild to include edits.
