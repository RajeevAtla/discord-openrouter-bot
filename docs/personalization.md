# Automatic anecdotes

## Scheduler setup

The daily Vercel cron invokes /api/schedule around 15:00 UTC. It batches delayed messages for 30-second UTC slots through 17:00 UTC the following day, using an idempotency key per slot. The queue consumer calls the production Rust endpoint with CRON_SECRET. Set this to a random secret and enable Vercel system environment variables. On initial deployment, send an authenticated GET to /api/schedule with a bearer token matching CRON_SECRET. Adding ?test=1 queues about 90 seconds of checks. Verify the scheduled and expected counts agree and inspect /api/tick logs. Scheduling is best effort. Vercel quotas, retries, Discord rate limits, search indexing and downtime can delay or skip a refresh.

The private queue carries timestamps only. The 30-second job looks back two minutes to tolerate indexing delays, checking up to 100 results. Empty checks skip Blob access. A daily reconciliation checks up to 1,000 messages over 48 hours. Both use conditional writes. Keep the daily schedule active to replenish the queue. Removing the cron stops replenishment but already scheduled jobs can run until the batch ends.

## Per-user storage and deletion

Vercel Blob stores up to three channel and message ID pairs per hashed author. The detector ignores bots, webhooks, forwarded messages, questions, links, mentions of other people and some sensitive terms. This heuristic can still misclassify messages. Before using an automatic entry the bot fetches the current source, verifies the author and original channel and checks the filters again. The active window is 48 hours. Removing an entry records its message ID under that user's hash to prevent re-import. Older exclusions are pruned on that user's next removal.

Manual entries store text, a random revision ID and update time. Submit saves immediately. They remain until edited or deleted and can appear across the server. Removing an entry cannot retract past replies or cancel generation in progress. Admins with private store access can read saved information. Changing the Blob token changes the hashes, so clean up old data when rotating it.

The selected anecdote goes to OpenRouter with `data_collection: allow` and no `zdr` flag. Providers may retain and use the text under their own policies. Account settings still apply. No paid fallback is allowed. No background model calls run during indexing. Discord mentions are added locally with notifications disabled.

## Feedback

The target rates a roast with **Landed** or **Missed**. The bot selects between a revealing detail, comic timing and a double standard. Each style starts with one virtual hit and one virtual miss. Its sampling weight is the square of its smoothed hit rate plus 0.04. The floor keeps every style in rotation. Only the most recent 60 rated roasts count. A new rating for the same roast replaces the previous one. This changes prompt selection without training a model.
