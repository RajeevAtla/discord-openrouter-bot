# Discord OpenRouter bot

Use `/roast user:@friend` for a public joke. The bot sends a random comedy topic to OpenRouter and adds the selected mention locally without pinging anyone. The bot uses only `openrouter/free` and sets zero price caps. Free capacity and rate limits vary.

## Setup

1. Install dependencies with `bun install`. Use Node 22 or newer for `node --test`.
2. For a fork, replace the Discord application ID and public key in bot.js with your own before deploying.
3. Deploy with the Vercel CLI. Set OPENROUTER_API_KEY in production environment variables and redeploy with `vercel --prod`.
4. In Discord Developer Portal → General Information, save your production URL followed by `/api/interactions` as the Interactions Endpoint URL.
5. Run `pwsh -File register.ps1` locally. Enter your Discord bot token at the masked prompt. This registers the global command without storing the token on Vercel.
6. Install the application on your server with the applications.commands scope. No privileged intents are needed.

Discord signs incoming requests. The function acknowledges commands immediately and edits the public response in the background. No persistent gateway connection is required.

