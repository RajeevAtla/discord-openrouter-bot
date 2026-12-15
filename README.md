# Discord roast bot

Run `/roast user:@friend` for a public one-liner. The bot adds the Discord mention locally with notifications disabled. It picks a fictional habit from [situations.txt](situations.txt). It does not read chat history or send names, IDs or messages to the model.

## How it works

The Rust function at `/api/interactions` verifies Discord's signature and timestamp before responding. It acknowledges the command immediately and uses Vercel's background task support to edit the original reply. The bot needs no gateway connection.

Generation uses `nvidia/nemotron-3-ultra-550b-a55b:free` with zero price caps. If the model is unavailable, returns no usable text or takes over 40 seconds, the bot asks people to retry. There is no paid fallback. Free request limits apply. Use Discord's command permissions to restrict access in busy servers.

## Run checks

Use current stable Rust with rustfmt and Clippy.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
```

## Deploy

1. For a new Discord application, replace the application ID in `src/lib.rs` and public verification key in `api/interactions.rs`. Both are public values.
2. Link the project with `vercel link`. Add the production secret with `vercel env add OPENROUTER_API_KEY production`. Keep credentials out of source control.
3. Run `vercel deploy --prod`. Save the production URL ending in `/api/interactions` as the Discord Interactions Endpoint URL. An unsigned POST should receive HTTP 401.
4. Register the global command once with `pwsh -File register.ps1` or supply DISCORD_BOT_TOKEN locally to `cargo run --locked --bin register`. Registration removes the old global /ask command if present. The deployed function does not need a bot token.
5. Install with the applications.commands scope and run /roast in a test channel. Check that Discord displays a single public reply. Prompt and code changes need a redeploy only.

## Writing and privacy

Edit [prompt.txt](prompt.txt) and [situations.txt](situations.txt) together. Each situation should reveal a contradiction, giving the model room to invent a telling detail. Rebuild to include edits. See [personalization options](docs/personalization.md) for the tradeoffs of using real anecdotes.
