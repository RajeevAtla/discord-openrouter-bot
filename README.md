# Discord roast bot

Run `/roast user:@friend` in the configured server for a public one-liner. The bot adds the Discord mention locally with notifications disabled.

### Detect a story from ordinary messages

In the configured server, a message like “I drove to the gym and forgot my shoes” can appear in your private `/anecdotes` menu. Select **Review story** to see it. The bot checks again when you open the menu. Discord search indexing can take time. If you have five saved stories, delete one to make room.

The detector looks for short first-person statements from the past 48 hours in all channels the bot can read. You can edit, discard or approve each suggestion. Detection never sends unapproved chat text to an AI provider. The scheduled check runs once daily on Vercel. This configuration assumes server-specific Discord permission and member consent. Confirm both before deploying elsewhere.

### Tell your own story

1. Use `/anecdotes` → **Add a story**, or right-click your own text message and choose **Apps → Remember this**. The form accepts up to 180 characters. Check the prefilled excerpt before submitting. A dedicated channel is optional.
2. Remove names, private details and information about other people. Submitting requests a draft via OpenRouter and its provider. Review, edit or discard the private preview.
3. **Approve & save** lets the bot use your story in public roasts across the server, including direct quotations. Store up to five. Open `/anecdotes` to edit or delete entries. Deleting the source message does not remove an approved story.

Click **My running jokes** on any new roast to privately choose up to five [situations](situations.txt) for yourself. Saving replaces your previous choices. Use **Forget my choices** to return to random situations. Your selections influence public jokes, so choose only topics you are happy to share.

The person mentioned can click **Landed** or **Missed**. The latest rating per roast influences how often each of three writing styles appears across this server. Read [how personalization works](docs/personalization.md).

## How it works

The Rust function at `/api/interactions` verifies Discord's signature and timestamp before responding. It acknowledges the command immediately and uses Vercel's background task support to edit the original reply. The bot needs no gateway connection.

Generation uses `nvidia/nemotron-3-ultra-550b-a55b:free` with zero price caps. Personal requests require zero-retention routing with data collection denied. If unavailable, the bot extracts a sentence locally for review or combines an approved quotation with a local punchline. Generic roasts ask the user to retry on failure. There is no paid fallback.

## Run checks

Use current stable Rust with rustfmt and Clippy.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
```

## Deploy

1. For a new Discord application, replace the application ID in `src/lib.rs` and public verification key in `api/interactions.rs`. Both are public values.
2. Link the project with `vercel link`. Set OPENROUTER_API_KEY, DISCORD_GUILD_ID, DISCORD_BOT_TOKEN and a randomly generated CRON_SECRET in production. Connect a private Vercel Blob store with BLOB_READ_WRITE_TOKEN. Missing guild configuration blocks all invocations. Keep credentials out of source control. Enable Message Content Intent and grant View Channel and Read Message History for story detection.
3. Run `vercel deploy --prod`. Save the production URL ending in `/api/interactions` as the Discord Interactions Endpoint URL. An unsigned POST should receive HTTP 401.
4. Register the global roast command and the two server-only anecdote commands with `pwsh -File register.ps1` or supply DISCORD_BOT_TOKEN and DISCORD_GUILD_ID locally to `cargo run --locked --bin register`.
5. Install with the applications.commands scope and run /roast in a test channel. Check that Discord displays a single public reply. Prompt and code changes need a redeploy only.

## Writing and privacy

Each situation should reveal a contradiction, giving the model room to invent a telling detail. Saved preferences use line numbers, so preserve topic order and append new scenarios only. Keep at most 25 entries under 100 characters each. Rebuild to include edits.
