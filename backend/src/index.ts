// Live Shells & Recall — Global Online Leaderboard Worker (Cloudflare Workers + D1 free tier).
// Endpoints:
//   POST /v1/scores
//   GET  /v1/scores?mode=endless&limit=50
//   POST /v1/players  (claim or change a nickname)
//   GET  /v1/daily

export interface Env {
  DB: D1Database;
  LEADERBOARD_SECRET?: string;
  MIN_GAME_VERSION?: string;
}

const VALID_MODES = new Set(["endless", "ascent", "gauntlet", "blitz", "daily"]);
const MAX_BODY_BYTES = 10_240;
const MAX_SCORE = 500_000_000;
const MAX_DEPTH = 10_000;
const MAX_COMBO = 50_000;
const MAX_DURATION_SECS = 86_400;
/** Lines one player may hold on a board. The game applies the same cap. */
const PLAYER_PLACES = 3;
const NAME_CHARS = 16;
const MAX_ADOPTED_RUNS = 60;
/** Length of the ids derived from a private key. Older ids (`p1`) repeat between machines. */
const UID_CHARS = 32;

interface ScoreSubmission {
  version: string;
  mode: string;
  challenge: string;
  profile_id: string;
  profile_key?: string;
  nickname: string;
  score: number;
  depth: number;
  best_combo: number;
  duration_secs: number;
  seed: string;
  shells: string[];
  sig: string;
}

interface NameClaim {
  version: string;
  key: string;
  nickname: string;
  legacy_id: string;
  runs: { mode: string; seed: string; score: number }[];
  sig: string;
}

function corsHeaders(): HeadersInit {
  return {
    "Access-Control-Allow-Origin": "*",
    "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
    "Access-Control-Allow-Headers": "Content-Type",
  };
}

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      ...corsHeaders(),
    },
  });
}

function sanitizeNickname(raw: string): string {
  const cleaned = raw
    .replace(/[^A-Za-z0-9 _-]/g, "")
    .trim()
    .slice(0, NAME_CHARS)
    .trim();
  return cleaned.length >= 2 ? cleaned : "Skater";
}

function isValidChallenge(raw: string): boolean {
  return raw.length <= 44 && /^[A-Z+]*$/.test(raw);
}

function isVersionAtLeast(version: string, minVersion: string): boolean {
  const parse = (v: string) => v.split(".").map((p) => Number.parseInt(p, 10) || 0);
  const a = parse(version);
  const b = parse(minVersion);
  for (let i = 0; i < 3; i++) {
    if ((a[i] ?? 0) !== (b[i] ?? 0)) return (a[i] ?? 0) > (b[i] ?? 0);
  }
  return true;
}

async function hmacSha256Hex(secret: string, message: string): Promise<string> {
  const enc = new TextEncoder();
  const key = await crypto.subtle.importKey(
    "raw",
    enc.encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const sig = await crypto.subtle.sign("HMAC", key, enc.encode(message));
  return [...new Uint8Array(sig)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

function timingSafeEqual(a: string, b: string): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) {
    diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  }
  return diff === 0;
}

/** Mirrors `online_boards::public_id`: the id behind a profile's private key. */
async function publicId(key: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(key));
  return [...new Uint8Array(digest)]
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("")
    .slice(0, UID_CHARS);
}

function cleanKey(raw: unknown): string {
  const key = String(raw ?? "");
  return /^[0-9a-f]{32}$/.test(key) ? key : "";
}

/**
 * Gives the player `wanted`, or with a number after it if another player holds that name, and
 * returns what they got. Names compare without case; `players.name_key` is unique.
 */
async function claimName(db: D1Database, profileId: string, wanted: string): Promise<string> {
  for (let n = 1; n <= 200; n++) {
    const suffix = n === 1 ? "" : String(n <= 100 ? n : Math.floor(1000 + Math.random() * 9000));
    const name = wanted.slice(0, NAME_CHARS - suffix.length).trimEnd() + suffix;
    const nameKey = name.toLowerCase();
    const owner = await db
      .prepare("SELECT profile_id FROM players WHERE name_key = ?")
      .bind(nameKey)
      .first<{ profile_id: string }>();
    if (owner && owner.profile_id !== profileId) continue;
    try {
      await db
        .prepare(
          `INSERT INTO players (profile_id, nickname, name_key) VALUES (?, ?, ?)
           ON CONFLICT(profile_id) DO UPDATE SET
             nickname = excluded.nickname, name_key = excluded.name_key, updated_at = unixepoch()`,
        )
        .bind(profileId, name, nameKey)
        .run();
      return name;
    } catch {
      // Somebody else took it between the look and the write.
    }
  }
  throw new Error("no free name");
}

// Mirrors `sim::modes::daily_seed(year, month, day)` using BigInt 64-bit wrapping math.
function dailySeed(year: number, month: number, day: number): string {
  const mask = (1n << 64n) - 1n;
  const packed = BigInt(year * 10_000 + month * 100 + day);
  let z = (packed + 0xd6e8feb86659fd93n) & mask;
  z = ((z ^ (z >> 30n)) * 0xbf58476d1ce4e5b9n) & mask;
  z = ((z ^ (z >> 27n)) * 0x94d049bb133111ebn) & mask;
  z = z ^ (z >> 31n);
  return (z === 0n ? 1n : z).toString();
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: corsHeaders() });
    }

    const url = new URL(request.url);

    if (request.method === "GET" && url.pathname === "/v1/daily") {
      const now = new Date();
      const year = now.getUTCFullYear();
      const month = now.getUTCMonth() + 1;
      const day = now.getUTCDate();
      const date = `${year}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
      const seed = dailySeed(year, month, day);
      const countRow = await env.DB.prepare(
        "SELECT COUNT(*) AS cnt FROM scores WHERE mode = 'daily' AND seed = ?",
      )
        .bind(seed)
        .first<{ cnt: number }>();
      return json({ date, seed, entries: countRow?.cnt ?? 0 });
    }

    if (request.method === "GET" && url.pathname === "/v1/scores") {
      const mode = (url.searchParams.get("mode") ?? "endless").trim().toLowerCase();
      if (!VALID_MODES.has(mode)) {
        return json({ error: "invalid mode" }, 400);
      }
      const rawLimit = Number.parseInt(url.searchParams.get("limit") ?? "50", 10);
      const limit = Math.min(Math.max(Number.isFinite(rawLimit) ? rawLimit : 50, 1), 50);

      // The Daily is asked for a day at a time, by that day's seed.
      const seed = url.searchParams.get("seed");
      if (seed !== null && !/^[0-9]{1,20}$/.test(seed)) {
        return json({ error: "invalid seed" }, 400);
      }

      // One board per mode, challenge runs included. A player's current name is shown, and
      // only their best few runs. Old rows have no unique id, so id and name tell them apart.
      const { results } = await env.DB.prepare(
        `WITH ranked AS (
           SELECT s.mode, s.challenge, s.profile_id, COALESCE(p.nickname, s.nickname) AS nickname,
                  s.score, s.depth, s.best_combo, s.duration_secs, s.seed, s.created_at,
                  ROW_NUMBER() OVER (
                    PARTITION BY CASE WHEN length(s.profile_id) = ${UID_CHARS} THEN s.profile_id
                                 ELSE s.profile_id || ':' || lower(s.nickname) END
                    ORDER BY s.score DESC, s.duration_secs ASC, s.created_at ASC
                  ) AS place
           FROM scores s LEFT JOIN players p ON p.profile_id = s.profile_id
           WHERE s.mode = ?1 AND (?2 IS NULL OR s.seed = ?2)
         )
         SELECT mode, challenge, profile_id, nickname, score, depth, best_combo, duration_secs, seed
         FROM ranked
         WHERE place <= ?3
         ORDER BY score DESC, duration_secs ASC, created_at ASC
         LIMIT ?4`,
      )
        .bind(mode, seed, PLAYER_PLACES, limit)
        .all();
      return json({ entries: results ?? [] });
    }

    if (request.method === "POST" && url.pathname === "/v1/players") {
      const rawBody = await request.text();
      if (rawBody.length > MAX_BODY_BYTES) {
        return json({ error: "payload too large" }, 413);
      }
      let data: NameClaim;
      try {
        data = JSON.parse(rawBody) as NameClaim;
      } catch {
        return json({ error: "invalid json" }, 400);
      }
      const key = cleanKey(data.key);
      if (!key) {
        return json({ error: "invalid key" }, 400);
      }
      const secret = env.LEADERBOARD_SECRET ?? "dev-public-key";
      const expected = await hmacSha256Hex(secret, `${data.version}|${key}|${data.nickname}`);
      if (!timingSafeEqual(expected, String(data.sig ?? "").toLowerCase())) {
        return json({ error: "invalid signature" }, 403);
      }
      const profileId = await publicId(key);
      const nickname = await claimName(env.DB, profileId, sanitizeNickname(String(data.nickname)));

      // Runs sent before the player had an id of their own move to it, one at a time.
      const legacyId = String(data.legacy_id ?? "");
      if (/^p[0-9]{1,6}$/.test(legacyId) && Array.isArray(data.runs) && data.runs.length > 0) {
        const move = env.DB.prepare(
          "UPDATE scores SET profile_id = ? WHERE profile_id = ? AND mode = ? AND seed = ? AND score = ?",
        );
        await env.DB.batch(
          data.runs
            .slice(0, MAX_ADOPTED_RUNS)
            .map((run) =>
              move.bind(
                profileId,
                legacyId,
                String(run.mode),
                String(run.seed),
                Math.trunc(Number(run.score)) || 0,
              ),
            ),
        );
      }
      return json({ nickname });
    }

    if (request.method === "POST" && url.pathname === "/v1/scores") {
      const rawBody = await request.text();
      if (rawBody.length > MAX_BODY_BYTES) {
        return json({ error: "payload too large" }, 413);
      }
      let data: ScoreSubmission;
      try {
        data = JSON.parse(rawBody) as ScoreSubmission;
      } catch {
        return json({ error: "invalid json" }, 400);
      }

      const minVer = env.MIN_GAME_VERSION ?? "0.1.0";
      if (typeof data.version !== "string" || !isVersionAtLeast(data.version, minVer)) {
        return json({ error: "client version outdated" }, 426);
      }
      if (!VALID_MODES.has(data.mode)) {
        return json({ error: "invalid mode" }, 400);
      }
      const challenge = typeof data.challenge === "string" ? data.challenge : "";
      if (!isValidChallenge(challenge)) {
        return json({ error: "invalid challenge" }, 400);
      }
      const nickname = sanitizeNickname(String(data.nickname ?? ""));
      const profileId = String(data.profile_id ?? "").slice(0, 48).replace(/[^a-zA-Z0-9_-]/g, "");
      const score = Math.trunc(Number(data.score));
      const depth = Math.trunc(Number(data.depth));
      const bestCombo = Math.trunc(Number(data.best_combo));
      const durationSecs = Math.trunc(Number(data.duration_secs));
      const seed = String(data.seed ?? "0").replace(/[^0-9]/g, "").slice(0, 24) || "0";

      if (
        !profileId ||
        !Number.isFinite(score) ||
        score < 0 ||
        score > MAX_SCORE ||
        depth < 0 ||
        depth > MAX_DEPTH ||
        bestCombo < 0 ||
        bestCombo > MAX_COMBO ||
        durationSecs < 0 ||
        durationSecs > MAX_DURATION_SECS
      ) {
        return json({ error: "score out of bounds" }, 400);
      }

      // A unique id may only be used by the holder of its key.
      const key = cleanKey(data.profile_key);
      if (profileId.length === UID_CHARS && (!key || (await publicId(key)) !== profileId)) {
        return json({ error: "wrong key for this player" }, 403);
      }

      const secret = env.LEADERBOARD_SECRET ?? "dev-public-key";
      const canonical = `${data.version}|${data.mode}|${challenge}|${profileId}|${nickname}|${score}|${depth}|${bestCombo}|${durationSecs}|${seed}`;
      const expectedSig = await hmacSha256Hex(secret, canonical);
      const gotSig = String(data.sig ?? "").toLowerCase();
      if (!timingSafeEqual(expectedSig, gotSig)) {
        return json({ error: "invalid signature" }, 403);
      }

      const shells = Array.isArray(data.shells)
        ? data.shells
            .slice(0, 7)
            .map((s) => String(s).replace(/[^a-z0-9_]/g, ""))
            .filter(Boolean)
            .join(",")
        : "";

      // A player's first run takes their name; only /v1/players changes it after that.
      if (key) {
        const known = await env.DB.prepare("SELECT 1 FROM players WHERE profile_id = ?")
          .bind(profileId)
          .first();
        if (!known) await claimName(env.DB, profileId, nickname);
      }

      await env.DB.prepare(
        `INSERT INTO scores (mode, challenge, profile_id, nickname, score, depth, best_combo, duration_secs, seed, shells, game_version)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
        .bind(
          data.mode,
          challenge,
          profileId,
          nickname,
          score,
          depth,
          bestCombo,
          durationSecs,
          seed,
          shells,
          data.version,
        )
        .run();

      const rankRow = await env.DB.prepare(
        "SELECT COUNT(*) + 1 AS rank FROM scores WHERE mode = ? AND score > ?",
      )
        .bind(data.mode, score)
        .first<{ rank: number }>();

      return json({ ok: true, rank: rankRow?.rank ?? 1 }, 201);
    }

    return json({ error: "not found" }, 404);
  },
};
