# Live Shells & Recall — Global Leaderboards (Cloudflare Workers + D1)

Free-tier edge leaderboard backend using **Cloudflare Workers + D1** (SQLite at the edge, HTTPS out of the box, no idle spin-down).

## Free Deploy Steps

1. Install Wrangler and log in:
   ```bash
   npx wrangler login
   ```
2. Create the D1 database and copy the returned `database_id` into `wrangler.toml`:
   ```bash
   npx wrangler d1 create live-shells-scores
   ```
3. Apply the schema:
   ```bash
   npx wrangler d1 execute live-shells-scores --remote --file=schema.sql
   ```
4. Set your signing secret and deploy:
   ```bash
   npx wrangler secret put LEADERBOARD_SECRET
   npx wrangler deploy
   ```

## Connecting the Game Client

Set these environment variables when running (or at compile time):

```bash
export LIVE_SHELLS_API_URL="https://live-shells-leaderboards.<your-subdomain>.workers.dev"
export LIVE_SHELLS_API_SECRET="<same secret set above>"
```

When unset or offline, the game gracefully stores runs locally in `live-shells/leaderboards.dat` and queues pending uploads in `live-shells/pending_scores.dat` for automatic retry once reachable.

## Endpoints

- `POST /v1/scores` — Submit a signed run (validates version, bounds, nickname, and HMAC-SHA256).
- `GET /v1/scores?mode=<mode>&challenge=<key>&limit=50` — Fetch top global entries.
- `GET /v1/daily` — Fetch today's UTC date, deterministic seed, and entry count.
