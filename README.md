# Discord OpenRouter bot

Use `/ask prompt:your question` for a private, single-turn answer. Prompts go to OpenRouter and the selected provider. Avoid sensitive data. The bot uses only `openrouter/free` and sets zero price caps. Free capacity and rate limits vary.

## Setup

1. Install dependencies with `bun install`. Use Node 22 or newer for `node --test`.
2. For a fork, replace the Discord application ID and public key in bot.js with your own before deploying.
3. Deploy with the Vercel CLI. Set OPENROUTER_API_KEY in production environment variables and redeploy with `vercel --prod`.
4. In Discord Developer Portal → General Information, save your production URL followed by `/api/interactions` as the Interactions Endpoint URL.
5. Run `pwsh -File register.ps1` locally. Enter your Discord bot token at the masked prompt. This registers the global command without storing the token on Vercel.
6. Install the application on your server with the applications.commands scope. No privileged intents are needed.

Discord signs incoming requests. The function acknowledges commands immediately and edits the private response in the background. No persistent gateway connection is required.
