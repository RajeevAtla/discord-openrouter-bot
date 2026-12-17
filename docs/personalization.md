# Automatic anecdotes

## Scheduler setup

The daily Vercel cron invokes /api/schedule around 15:00 UTC. It batches delayed messages for 30-second UTC slots through 17:00 UTC the following day, using an idempotency key per slot. The queue consumer calls the production Rust endpoint with CRON_SECRET. Set this to a random secret and enable Vercel system environment variables. On initial deployment, send an authenticated GET to /api/schedule with a bearer token matching CRON_SECRET. Adding ?test=1 queues about 90 seconds of checks. Verify the scheduled and expected counts agree and inspect /api/tick logs. Scheduling is best effort. Vercel quotas, retries, Discord rate limits, search indexing and downtime can delay or skip a refresh.

The private queue carries timestamps only. The 30-second job looks back two minutes to tolerate indexing delays, checking up to 75 results. Empty checks skip Blob access. A daily reconciliation scans the past 48 hours in batches of up to 75 results. Each batch saves its cursor with the index. Each pending batch queues its successor after ten seconds, up to 100 batches per run. The watchdog resumes incomplete scans. Both use conditional writes. Keep the daily schedule active to replenish the queue. Removing the cron stops replenishment but already scheduled jobs can run until the batch ends.

## Per-user storage and deletion

Vercel Blob stores up to three channel and message ID pairs per hashed author. The detector ignores bots, webhooks, forwarded messages, questions, links, mentions of other people and some sensitive terms. This heuristic can still misclassify messages. Before using an automatic entry the bot fetches the current source, verifies the author and original channel and checks the filters again. The active window is 48 hours. Removing an entry records its message ID under that user's hash to prevent re-import. Successful reconciliations prune expired removal records. Searches can still process messages from excluded channels or opted-out members before filtering. Remove the bot’s channel access to prevent reading a channel entirely.

Manual entries store text, a random revision ID and update time. Submit saves immediately. They remain until edited or deleted and can appear across the server. Removing an entry cannot retract past replies or cancel generation in progress. Admins with private store access can read saved information. Individual profiles use conditional writes and a stable HMAC secret (ROAST_ID_KEY). Keep the old Blob token until legacy profiles have migrated on access. Inactive profiles can become unreachable if you rotate early. Keep the identity key stable across deployments.

The selected anecdote goes to OpenRouter with `data_collection: allow` and no `zdr` flag. Providers may retain and use the text under their own policies. Account settings still apply. No paid fallback is allowed. No background model calls run during indexing. Discord mentions are added locally with notifications disabled.

## Feedback

The target rates a roast with **Landed** or **Missed**. The bot selects between a revealing detail, comic timing and a double standard. Each style starts with one virtual hit and one virtual miss. Its sampling weight is the square of its smoothed hit rate plus 0.04. The floor keeps every style in rotation. Only the most recent 60 rated roasts count. A new rating for the same roast replaces the previous one. This changes prompt selection without training a model.

## Operations

The daily job records the last fully queued window in private Blob storage. A second cron around 16:00 UTC checks coverage and retries missing work. Failed slots retry up to three times after their first send. The runtime cache records the latest completed slot and suppresses recent duplicates on a best-effort basis. A cache eviction can cause a stale warning. The watchdog runs daily, so recovery can take until the next day.

Use PowerShell 7 and run `./status.ps1 -Watch` with the production cron secret. This polls the protected /api/health endpoint and warns locally about stale checks or low coverage. For an immediate repair, send an authenticated GET to /api/schedule?repair=1. A synthetic provider check at /api/interactions?probe=1 consumes free model quota. Check usage in Vercel regularly. At 2,880 scheduled checks per day, queue and cache operations accumulate even on quiet servers. Each accepted roast usually writes twice to Blob for admission and completion, plus any profile, rating and index writes.

The latest 60 generation records include pseudonymous targets, fingerprints, model, timing and delivery status. Model counters accumulate separately. The bot varies prompt versions and styles using feedback and avoids recent sources and similar phrasing when possible. No monitoring alerts leave the project automatically.
