CREATE TABLE IF NOT EXISTS scores (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    mode TEXT NOT NULL,
    challenge TEXT NOT NULL DEFAULT '',
    profile_id TEXT NOT NULL,
    nickname TEXT NOT NULL,
    score INTEGER NOT NULL,
    depth INTEGER NOT NULL,
    best_combo INTEGER NOT NULL,
    duration_secs INTEGER NOT NULL,
    seed TEXT NOT NULL,
    shells TEXT NOT NULL DEFAULT '',
    game_version TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE INDEX IF NOT EXISTS idx_scores_rank
    ON scores (mode, challenge, score DESC, duration_secs ASC, created_at ASC);

CREATE INDEX IF NOT EXISTS idx_scores_daily
    ON scores (mode, seed, score DESC);

-- One row per player: the name they go by now. Running this file again adds what is missing.
CREATE TABLE IF NOT EXISTS players (
    profile_id TEXT PRIMARY KEY,
    nickname TEXT NOT NULL,
    name_key TEXT NOT NULL UNIQUE,
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE INDEX IF NOT EXISTS idx_scores_board
    ON scores (mode, score DESC);
