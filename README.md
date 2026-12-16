# Discord roast bot

Run `/roast user:@friend` in the configured server for a public one-liner. The bot adds the Discord mention locally with notifications disabled.

### Automatic anecdotes

The bot checks the configured server's readable channels for short first-person statements. No mention, command or approval is needed. An automatic entry points to the original Discord message. Only a roast in that same channel can use it. Open `/anecdotes` to see your source links and remove individual entries. Deleting the original also prevents future retrieval. Already posted roasts stay in Discord.

Each person can have three automatic entries from the last 48 hours and five manual stories. Manual stories work server-wide. Use **Add a story** or **Apps → Remember this** on your own message. Submitting the form immediately saves the text. Edit or delete it with `/anecdotes`.

If no applicable story exists the bot uses your selected **My running jokes** topics or the full list of fictional situations. When generating a personal roast, it sends one selected story to OpenRouter with zero-retention routing and data collection denied. Avoid sensitive details. This setup assumes server-specific permission from Discord and informed member consent.

The person mentioned can click **Landed** or **Missed**. The latest rating per roast influences how often each of three writing styles appears across this server. Read [how personalization works](docs/personalization.md).

## How it works

The Rust function at `/api/interactions` verifies Discord's signature and timestamp before responding. It acknowledges the command immediately and uses Vercel's background task support to edit the original reply. The bot needs no gateway connection.

Generation uses `nvidia/nemotron-3-ultra-550b-a55b:free` with zero price caps. Personal requests require zero-retention routing with data collection denied. If generation fails, the bot asks the user to retry. There is no paid fallback.

## Run checks

Use current stable Rust with rustfmt and Clippy.

```sh
node --test scheduler.test.js
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
```

## Deploy

1. For a new Discord application, replace the application ID in `src/lib.rs` and public verification key in `api/interactions.rs`. Both are public values.
2. Link the project with `vercel link`. Set OPENROUTER_API_KEY, DISCORD_GUILD_ID, DISCORD_BOT_TOKEN and a randomly generated CRON_SECRET in production. Connect a private Vercel Blob store with BLOB_READ_WRITE_TOKEN. Missing guild configuration blocks all invocations. Keep credentials out of source control. Enable Message Content Intent and grant View Channel and Read Message History for story detection.
3. Install the scheduler dependency with `bun install --frozen-lockfile`. Run `vercel deploy --prod`. See [scheduler setup](docs/personalization.md) to start the first batch. Save the production URL ending in `/api/interactions` as the Discord Interactions Endpoint URL. An unsigned POST should receive HTTP 401.
4. Register the global roast command and the two server-only anecdote commands with `pwsh -File register.ps1` or supply DISCORD_BOT_TOKEN and DISCORD_GUILD_ID locally to `cargo run --locked --bin register`.
5. Install with the applications.commands scope and run /roast in a test channel. Check that Discord displays a single public reply. Prompt and code changes need a redeploy only.

## Writing and privacy

Each situation should reveal a contradiction, giving the model room to invent a telling detail. Saved preferences use line numbers, so preserve topic order and append new scenarios only. Keep at most 25 entries under 100 characters each. Rebuild to include edits.
