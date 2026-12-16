# Personalizing /roast

## Live behavior

### Direct mentions

Vercel Cron calls the bearer-protected mention refresh daily at approximately 15:00 UTC. Discord filters server search by bot mention and the last 48 hours. The detector checks up to 100 results for short first-person statements and skips bots, webhooks, forwarded content and questions. No ordinary channel history is fetched. The private Blob index keeps only up to three channel and message ID pairs per hashed author, replaced on each successful run. References older than 48 hours are ignored even during an outage.

Opening /anecdotes with an available story slot also searches for that member's recent mentions. Cached references are a fallback when live search fails. Review fetches the source again, checks authorship and shows a private local preview. Approving a story is separate from mentioning the bot. Discarding the preview does not delete the source, which can still appear until it expires. Remove the mention or delete the original message to stop suggestions.

The bot randomly selects an approved story belonging to the person being roasted. Without a story, the bot uses the member's selected fictional situations from **My running jokes**. Without choices, or during a storage outage, it samples the full list of fictional situations. Vercel processes Discord interaction payloads, including a selected message or button context.

The target rates a roast with **Landed** or **Missed**. The bot selects between a revealing detail, comic timing and a double standard. Each style starts with one virtual hit and one virtual miss. Its sampling weight is the square of its smoothed hit rate plus 0.04. The floor keeps every style in rotation. Only the most recent 60 rated roasts count. A new rating for the same roast replaces the previous one. This changes prompt selection without training a model.

A private Vercel Blob stores topic indices and approved story text under secret-derived user hashes and votes under secret-derived message hashes. Each vote contains a style index and a yes/no value. Project administrators can access this store. **Forget my choices** removes the topic entry only. Discord retains public messages separately. Rotating the Blob token changes the hashes, so clear the previous state during a rotation. The store uses uncached reads and conditional writes.

## Approved anecdotes

Use **Apps → Remember this** on your own message to prefill a private form, or add a story directly with /anecdotes. Only the form submission requests an AI draft. Personal prompts require OpenRouter provider settings `zdr: true` and `data_collection: deny`. If no suitable route responds, a local draft uses a sentence from the submission. Manual edits go directly to preview. Draft previews live in ephemeral Discord responses. The bot saves only approved text, an update timestamp and a random revision ID. Revisions protect against stale edits and deletion buttons.

Use /anecdotes to see or remove each of your five entries. Saved stories remain until deleted or replaced, independently of the source message. Deletion cannot retract public replies or stop an in-flight generation. An approved story may be quoted verbatim in the local fallback. Only share your own harmless experiences.

## Why history and vectors are poor fits

The [Discord Developer Policy, rules 16, 20 and 21](https://discord.com/developers/docs/policies-and-agreements/developer-policy) prohibits profiling users and mining or scraping Discord data. It also requires Discord’s express permission to train AI on API message content. Generating one reply is inference, but scanning someone’s posts to infer habits still raises the profiling issue even if nothing is saved. Server admin approval or user opt-in does not override these restrictions.

| Approach | Work before generation | Practical limits |
| --- | --- | --- |
| Target submits an anecdote | No history lookup or embedding call | Waiting for the person is the main added delay. The interaction supplies the text. |
| Read recent channel history | One REST request per page of up to 100 messages | A busy channel may yield no relevant posts and expose unrelated conversations. Guild search can return HTTP 202 while indexing. |
| Store per-user vectors | Ingest and embed messages ahead of time, then embed the query and search at request time | Retrieval can be quick, but needs ongoing updates, access checks and deletion across source records, vectors and backups. A generic roast request also gives semantic search little to match. |

**Permissions.** Manual submissions work without privileged message access. [Discord server search](https://docs.discord.com/developers/resources/message#search-guild-messages) requires Read Message History and is subject to Message Content Intent restrictions. Only channels visible to the bot are eligible.

**Latency.** [Discord requires an initial response within three seconds](https://docs.discord.com/developers/interactions/receiving-and-responding#followup-messages). Open the modal as the target’s button response, then defer the separate modal submission immediately before calling the model. Interaction tokens last 15 minutes. Set a shorter model timeout within the Vercel function limit. Measure acknowledgement and generation times separately at the median and 95th percentile. These are architectural estimates, not measured timings.

## Privacy checks before launch

- Publish a privacy policy in the Developer Portal and make it accessible from the bot. Describe public output, recipients, retention and how to request correction or deletion. Delete unnecessary data promptly. See [Discord Developer Terms, API data and service providers](https://support-dev.discord.com/hc/en-us/articles/8562894815383-Discord-Developer-Terms-of-Service).
- Verify a permitted sharing basis for OpenRouter and downstream providers. Discord requires written restrictions for service providers. If relying on express user direction, it must concern that user’s own data and be demonstrable. A friend invoking the command cannot supply that direction for the target.
- Check [OpenRouter’s data handling](https://openrouter.ai/docs/guides/privacy/data-collection) and the actual free endpoint’s training and retention settings. Require no training and zero data retention for this feature. If a compatible free route is unavailable or sharing terms are unresolved, skip external personalization.
- Send only the approved incident. Keep names, IDs, links, third-party details and sensitive topics out of prompts. Add the target locally with pings disabled. Exclude request bodies, prompts, tokens and replies from logs and error trackers. Remind users that the public reply can remain in Discord after the bot discards its input.
