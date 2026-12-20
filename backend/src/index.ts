// Live Shells & Recall — Global Online Leaderboard Worker (Cloudflare Workers + D1 free tier).
// Endpoints:
//   POST /v1/scores
//   GET  /v1/scores?mode=endless&challenge=&limit=50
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

interface ScoreSubmission {
  version: string;
  mode: string;
  challenge: string;
  profile_id: string;
  nickname: string;
  score: number;
  depth: number;
  best_combo: number;
  duration_secs: number;
  seed: string;
  shells: string[];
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
    .trim()
    .split("")
    .filter((c) => c >= " " && c <= "~" && c !== "|" && c !== ",")
    .join("")
    .slice(0, 16)
    .trim();
  return cleaned.length >= 2 ? cleaned : "Skater";
}

function isValidChallenge(raw: string): boolean {
  return raw.length <= 32 && /^[A-Z+]*$/.test(raw);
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
      const challenge = (url.searchParams.get("challenge") ?? "").trim().toUpperCase();
      if (!isValidChallenge(challenge)) {
        return json({ error: "invalid challenge" }, 400);
      }
      const rawLimit = Number.parseInt(url.searchParams.get("limit") ?? "50", 10);
      const limit = Math.min(Math.max(Number.isFinite(rawLimit) ? rawLimit : 50, 1), 50);

      const { results } = await env.DB.prepare(
        `SELECT mode, challenge, profile_id, nickname, score, depth, best_combo, duration_secs, seed
         FROM scores
         WHERE mode = ? AND challenge = ?
         ORDER BY score DESC, duration_secs ASC, created_at ASC
         LIMIT ?`,
      )
        .bind(mode, challenge, limit)
        .all();
      return json({ entries: results ?? [] });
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
        "SELECT COUNT(*) + 1 AS rank FROM scores WHERE mode = ? AND challenge = ? AND score > ?",
      )
        .bind(data.mode, challenge, score)
        .first<{ rank: number }>();

      return json({ ok: true, rank: rankRow?.rank ?? 1 }, 201);
    }

    return json({ error: "not found" }, 404);
  },
};
