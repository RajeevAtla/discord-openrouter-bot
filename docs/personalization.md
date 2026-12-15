# Personalizing /roast

## Live behavior

Any member of the configured server can open **My running jokes** on a new roast. The private menu changes only that member's choices. The bot samples one of their chosen fictional situations next time they are roasted. Without choices, or during a storage outage, it samples the full list. Public jokes may reveal the selected theme. OpenRouter receives the writing instructions and a prewritten situation. Vercel processes Discord interaction payloads, including the bot message on a button click.

The target rates a roast with **Landed** or **Missed**. The bot selects between a revealing detail, comic timing and a double standard. Each style starts with one virtual hit and one virtual miss. Its sampling weight is the square of its smoothed hit rate plus 0.04. The floor keeps every style in rotation. Only the most recent 60 rated roasts count. A new rating for the same roast replaces the previous one. This changes prompt selection without training a model.

A private Vercel Blob stores topic indices under secret-derived user hashes and votes under secret-derived message hashes. Each vote contains a style index and a yes/no value. No chat text, generated jokes or raw Discord IDs are stored there. Project administrators can access this store. **Forget my choices** removes the current topic entry. Discord retains public messages separately. Rotating the Blob token changes the hashes, so clear the previous state during a rotation. The store uses conditional writes to avoid overwriting concurrent changes.

## Future option for custom anecdotes

For a future opt-in flow, let the tagged person approve a public roast and submit a short anecdote through a Discord modal. Check that the submitter is the target and bind the request to the original server and channel. Explain who will see the result and where the text goes before submission. If they decline or the request expires, stop. Keep the anecdote in memory for that response only.

## Why history and vectors are poor fits

The [Discord Developer Policy, rules 16, 20 and 21](https://discord.com/developers/docs/policies-and-agreements/developer-policy) prohibits profiling users and mining or scraping Discord data. It also requires Discord’s express permission to train AI on API message content. Generating one reply is inference, but scanning someone’s posts to infer habits still raises the profiling issue even if nothing is saved. Server admin approval or user opt-in does not override these restrictions.

| Approach | Work before generation | Practical limits |
| --- | --- | --- |
| Target submits an anecdote | No history lookup or embedding call | Waiting for the person is the main added delay. The interaction supplies the text. |
| Read recent channel history | One REST request per page of up to 100 messages | A busy channel may yield no relevant posts and expose unrelated conversations. Guild search can return HTTP 202 while indexing. |
| Store per-user vectors | Ingest and embed messages ahead of time, then embed the query and search at request time | Retrieval can be quick, but needs ongoing updates, access checks and deletion across source records, vectors and backups. A generic roast request also gives semantic search little to match. |

**Permissions.** The recommended interaction flow needs neither channel history access nor the privileged message content intent. For ordinary guild text channels, [Discord’s history endpoint](https://docs.discord.com/developers/resources/message#get-channel-messages) requires `VIEW_CHANNEL` and returns no history without `READ_MESSAGE_HISTORY`. Reading ordinary users’ message bodies generally also requires enabling `MESSAGE_CONTENT` in the Developer Portal and obtaining approval for verified apps. HTTP access is subject to intent restrictions too. A [message context command](https://docs.discord.com/developers/events/gateway#message-content-intent) can receive the selected message under an exception, but selecting someone else’s post does not authorize sharing it externally.

**Latency.** [Discord requires an initial response within three seconds](https://docs.discord.com/developers/interactions/receiving-and-responding#followup-messages). Open the modal as the target’s button response, then defer the separate modal submission immediately before calling the model. Interaction tokens last 15 minutes. Set a shorter model timeout within the Vercel function limit. Measure acknowledgement and generation times separately at the median and 95th percentile. These are architectural estimates, not measured timings.

## Privacy checks before launch

- Publish a privacy policy in the Developer Portal and make it accessible from the bot. Describe public output, recipients, retention and how to request correction or deletion. Delete unnecessary data promptly. See [Discord Developer Terms, API data and service providers](https://support-dev.discord.com/hc/en-us/articles/8562894815383-Discord-Developer-Terms-of-Service).
- Verify a permitted sharing basis for OpenRouter and downstream providers. Discord requires written restrictions for service providers. If relying on express user direction, it must concern that user’s own data and be demonstrable. A friend invoking the command cannot supply that direction for the target.
- Check [OpenRouter’s data handling](https://openrouter.ai/docs/guides/privacy/data-collection) and the actual free endpoint’s training and retention settings. Require no training and zero data retention for this feature. If a compatible free route is unavailable or sharing terms are unresolved, skip external personalization.
- Send only the approved incident. Keep names, IDs, links, third-party details and sensitive topics out of prompts. Add the target locally with pings disabled. Exclude request bodies, prompts, tokens and replies from logs and error trackers. Remind users that the public reply can remain in Discord after the bot discards its input.
