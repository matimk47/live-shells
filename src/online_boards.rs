//! Offline-first global online leaderboard client targeting Cloudflare Workers + D1.
//!
//! Uses zero extra Rust crates: signs submissions with pure-Rust HMAC-SHA256 and talks to
//! HTTPS endpoints on a background thread via `curl` (present on Linux, macOS, and Windows).
//! If `LIVE_SHELLS_API_URL` is unset or the host is offline, runs stay queued safely in
//! `live-shells/pending_scores.dat` and retry automatically.

use std::collections::HashMap;
use std::process::Command;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use bevy::prelude::*;

use crate::persistence::{LeaderboardEntry, load_pending_scores, save_pending_scores};

/// Client version sent with every submission for server-side compatibility gating.
pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Default global leaderboard endpoint so players connect out of the box with zero setup.
/// Set `LIVE_SHELLS_API_URL=""` to force offline-only mode, or point it at a self-hosted Worker.
pub const DEFAULT_API_URL: &str = "https://live-shells-leaderboards.liveshells.workers.dev";
/// Client-side anti-spam HMAC integrity tag matching the Worker's `LEADERBOARD_SECRET`.
/// Not a privileged Cloudflare credential; override anytime via `LIVE_SHELLS_API_SECRET`.
const DEFAULT_API_SECRET: &str = "074926eb6c1a81c2587f30372c7372addc165b279431d726c475bd05ce2e3efe";
const MAX_FETCH_LIMIT: usize = 50;
const CURL_TIMEOUT_SECS: &str = "6";
const RETRY_COOLDOWN_SECS: f32 = 30.0;
const MAX_PENDING_QUEUE: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardFetchStatus {
    Idle,
    Loading,
    Online(usize),
    Offline(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UploadOutcome {
    Accepted,
    /// Permanent client error (`4xx` other than `408`/`429`): skip without dropping so a later
    /// server update can still accept it.
    Rejected(u16),
    /// Network failure, timeout, rate limit, or `5xx`: pause until the retry cooldown expires.
    RetryLater,
}

enum WorkerResult {
    Fetched {
        mode: String,
        result: Result<Vec<LeaderboardEntry>, &'static str>,
    },
    Uploaded {
        outcome: UploadOutcome,
    },
    Claimed(Option<NameReply>),
}

/// A profile asking the board to know it by a nickname.
pub struct NameClaim {
    pub key: String,
    pub uid: String,
    pub nickname: String,
    /// The id its runs were sent under before profiles had one of their own.
    pub legacy_id: String,
    /// Those runs, as (mode, seed, score), so the board can hand them over.
    pub runs: Vec<(String, u64, u64)>,
}

/// The board's answer: `given` differs from `asked` when another player holds that name.
pub struct NameReply {
    pub uid: String,
    pub asked: String,
    pub given: String,
}

#[derive(Resource)]
pub struct LeaderboardService {
    api_url: Option<String>,
    hmac_secret: String,
    pub pending: Vec<LeaderboardEntry>,
    cache: HashMap<String, Vec<LeaderboardEntry>>,
    status: HashMap<String, BoardFetchStatus>,
    uploading: bool,
    uploading_index: Option<usize>,
    next_index: usize,
    claiming: bool,
    claimed: Option<Option<NameReply>>,
    retry_timer: f32,
    tx: Sender<WorkerResult>,
    rx: Mutex<Receiver<WorkerResult>>,
}

impl Default for LeaderboardService {
    fn default() -> Self {
        Self::new()
    }
}

impl LeaderboardService {
    pub fn new() -> Self {
        let api_url = match std::env::var("LIVE_SHELLS_API_URL") {
            Ok(v) => Some(v),
            Err(_) => option_env!("LIVE_SHELLS_API_URL")
                .map(ToOwned::to_owned)
                .or_else(|| Some(DEFAULT_API_URL.to_owned())),
        }
        .map(|u| u.trim().trim_end_matches('/').to_owned())
        .filter(|u| !u.is_empty());
        let hmac_secret = std::env::var("LIVE_SHELLS_API_SECRET")
            .ok()
            .or_else(|| option_env!("LIVE_SHELLS_API_SECRET").map(ToOwned::to_owned))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_API_SECRET.to_owned());
        let (tx, rx) = mpsc::channel();
        Self {
            api_url,
            hmac_secret,
            pending: load_pending_scores(),
            cache: HashMap::new(),
            status: HashMap::new(),
            uploading: false,
            uploading_index: None,
            next_index: 0,
            claiming: false,
            claimed: None,
            retry_timer: 1.5,
            tx,
            rx: Mutex::new(rx),
        }
    }

    /// The mode's board as last fetched. Runs with challenges are on it with the rest.
    /// With a `seed`, only runs of it count.
    pub fn cached(&self, mode: &str, seed: Option<u64>, limit: usize) -> Vec<LeaderboardEntry> {
        self.cache
            .get(mode)
            .map(|v| {
                v.iter()
                    .filter(|e| seed.is_none_or(|seed| e.seed == seed))
                    .take(limit)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn status_for(&self, mode: &str) -> BoardFetchStatus {
        if self.api_url.is_none() {
            return BoardFetchStatus::Offline("NOT CONFIGURED");
        }
        self.status
            .get(mode)
            .cloned()
            .unwrap_or(BoardFetchStatus::Idle)
    }

    /// Whether a name claim can be sent now.
    pub fn can_claim(&self) -> bool {
        self.api_url.is_some() && !self.claiming
    }

    pub fn claim_name(&mut self, claim: NameClaim) {
        let Some(base_url) = self.api_url.clone() else {
            return;
        };
        self.claiming = true;
        let secret = self.hmac_secret.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let payload = encode_claim_json(&claim, &secret);
            let reply = run_curl_post(&format!("{base_url}/v1/players"), &payload)
                .ok()
                .and_then(|body| json_str(&body, "nickname"))
                .map(|given| NameReply {
                    uid: claim.uid,
                    asked: claim.nickname,
                    given,
                });
            let _ = tx.send(WorkerResult::Claimed(reply));
        });
    }

    /// The answer to the last claim, once: `Some(None)` when it did not get through.
    pub fn take_claim_reply(&mut self) -> Option<Option<NameReply>> {
        self.claimed.take()
    }

    /// Puts runs queued under a device-only id under the profile's own.
    pub fn adopt_pending(&mut self, legacy_id: &str, uid: &str, key: &str) {
        let mut changed = false;
        for entry in &mut self.pending {
            if entry.profile_id == legacy_id && entry.profile_key.is_empty() {
                entry.profile_id = uid.to_owned();
                entry.profile_key = key.to_owned();
                changed = true;
            }
        }
        if changed {
            self.next_index = 0;
            save_pending_scores(&self.pending);
        }
    }

    /// Saves a run locally in `pending_scores.dat` and immediately tries uploading if configured.
    pub fn queue_submit(&mut self, entry: LeaderboardEntry) {
        self.pending.push(entry);
        if self.pending.len() > MAX_PENDING_QUEUE {
            let drop = self.pending.len() - MAX_PENDING_QUEUE;
            self.pending.drain(0..drop);
            self.next_index = self.next_index.saturating_sub(drop);
            if let Some(i) = self.uploading_index {
                self.uploading_index = i.checked_sub(drop);
            }
        }
        // Try the newest entry right away when earlier entries are waiting on cooldown.
        if !self.uploading && self.next_index >= self.pending.len().saturating_sub(1) {
            self.next_index = self.pending.len() - 1;
        }
        save_pending_scores(&self.pending);
        self.flush_pending();
    }

    /// Starts an async background upload of the next pending run if not already uploading.
    pub fn flush_pending(&mut self) {
        let Some(base_url) = self.api_url.clone() else {
            return;
        };
        if self.uploading || self.pending.is_empty() {
            return;
        }
        if self.next_index >= self.pending.len() {
            self.next_index = 0;
        }
        let index = self.next_index;
        let entry = self.pending[index].clone();
        let secret = self.hmac_secret.clone();
        let tx = self.tx.clone();
        self.uploading = true;
        self.uploading_index = Some(index);
        thread::spawn(move || {
            let payload = encode_submission_json(&entry, &secret);
            let url = format!("{base_url}/v1/scores");
            let outcome = run_curl_post_status(&url, &payload);
            let _ = tx.send(WorkerResult::Uploaded { outcome });
        });
    }

    /// Fetches the top scores for a mode on a background thread if not in flight.
    pub fn request_fetch(&mut self, mode: &str, seed: Option<u64>) {
        let Some(base_url) = self.api_url.clone() else {
            return;
        };
        let key = mode.to_owned();
        if matches!(self.status.get(&key), Some(BoardFetchStatus::Loading)) {
            return;
        }
        self.status.insert(key.clone(), BoardFetchStatus::Loading);
        let mut url = format!(
            "{base_url}/v1/scores?mode={}&limit={MAX_FETCH_LIMIT}",
            url_encode(mode)
        );
        if let Some(seed) = seed {
            url.push_str(&format!("&seed={seed}"));
        }
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = match run_curl_get(&url) {
                Ok(body) => parse_scores_json(&body),
                Err(msg) => Err(msg),
            };
            let _ = tx.send(WorkerResult::Fetched { mode: key, result });
        });
    }

    fn handle_upload(&mut self, outcome: UploadOutcome, persist: bool) -> bool {
        self.uploading = false;
        let Some(index) = self.uploading_index.take() else {
            return false;
        };
        match outcome {
            UploadOutcome::Accepted => {
                if index < self.pending.len() {
                    self.pending.remove(index);
                    if persist {
                        save_pending_scores(&self.pending);
                    }
                    if self.next_index >= self.pending.len() {
                        self.next_index = 0;
                    }
                    !self.pending.is_empty()
                } else {
                    false
                }
            }
            UploadOutcome::Rejected(code) => {
                warn!("leaderboard upload rejected (HTTP {code}); skipping run {index}");
                self.next_index = index + 1;
                if self.next_index < self.pending.len() {
                    true
                } else {
                    self.next_index = 0;
                    self.retry_timer = RETRY_COOLDOWN_SECS;
                    false
                }
            }
            UploadOutcome::RetryLater => {
                self.retry_timer = RETRY_COOLDOWN_SECS;
                false
            }
        }
    }

    fn poll(&mut self, dt: f32) {
        let mut continue_pass = false;
        let messages: Vec<WorkerResult> = self
            .rx
            .lock()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        for msg in messages {
            match msg {
                WorkerResult::Fetched { mode, result } => match result {
                    Ok(entries) => {
                        let n = entries.len();
                        self.cache.insert(mode.clone(), entries);
                        self.status.insert(mode, BoardFetchStatus::Online(n));
                    }
                    Err(err) => {
                        self.status.insert(mode, BoardFetchStatus::Offline(err));
                    }
                },
                WorkerResult::Claimed(reply) => {
                    self.claiming = false;
                    self.claimed = Some(reply);
                }
                WorkerResult::Uploaded { outcome } => {
                    continue_pass |= self.handle_upload(outcome, true);
                }
            }
        }
        if continue_pass && !self.pending.is_empty() {
            self.flush_pending();
        } else if !self.uploading && !self.pending.is_empty() && self.api_url.is_some() {
            self.retry_timer -= dt;
            if self.retry_timer <= 0.0 {
                self.retry_timer = RETRY_COOLDOWN_SECS;
                self.flush_pending();
            }
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<LeaderboardService>()
        .add_systems(Update, poll_service);
}

fn poll_service(time: Res<Time<Real>>, mut service: ResMut<LeaderboardService>) {
    service.poll(time.delta_secs());
}

/// `curl`, without the console window Windows would open for it: the game has none to share.
fn curl() -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn run_curl_get(url: &str) -> Result<String, &'static str> {
    let out = curl()
        .args(["-fsSL", "--max-time", CURL_TIMEOUT_SECS, url])
        .output()
        .map_err(|_| "CURL UNAVAILABLE")?;
    if !out.status.success() {
        return Err("OFFLINE");
    }
    String::from_utf8(out.stdout).map_err(|_| "BAD RESPONSE")
}

fn classify_http_status(code: u16) -> UploadOutcome {
    match code {
        200..=299 => UploadOutcome::Accepted,
        408 | 429 => UploadOutcome::RetryLater,
        400..=499 => UploadOutcome::Rejected(code),
        _ => UploadOutcome::RetryLater,
    }
}

fn run_curl_post_status(url: &str, json: &str) -> UploadOutcome {
    let Ok(out) = curl()
        .args([
            "-sSL",
            "--max-time",
            CURL_TIMEOUT_SECS,
            "-o",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
            "-w",
            "%{http_code}",
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "-d",
            json,
            url,
        ])
        .output()
    else {
        return UploadOutcome::RetryLater;
    };
    let code = String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<u16>()
        .unwrap_or(0);
    classify_http_status(code)
}

fn run_curl_post(url: &str, json: &str) -> Result<String, &'static str> {
    let out = curl()
        .args([
            "-fsSL",
            "--max-time",
            CURL_TIMEOUT_SECS,
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "-d",
            json,
            url,
        ])
        .output()
        .map_err(|_| "CURL UNAVAILABLE")?;
    if !out.status.success() {
        return Err("UPLOAD FAILED");
    }
    String::from_utf8(out.stdout).map_err(|_| "BAD RESPONSE")
}

fn url_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn json_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_ascii_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Canonical string signed with HMAC-SHA256 on both client and Cloudflare Worker.
pub fn signing_payload(entry: &LeaderboardEntry, version: &str) -> String {
    format!(
        "{version}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        entry.mode,
        entry.challenge,
        entry.profile_id,
        entry.nickname,
        entry.score,
        entry.depth,
        entry.best_combo,
        entry.duration_secs,
        entry.seed
    )
}

pub fn encode_submission_json(entry: &LeaderboardEntry, secret: &str) -> String {
    let sig = hmac_sha256_hex(
        secret.as_bytes(),
        signing_payload(entry, GAME_VERSION).as_bytes(),
    );
    let shells: Vec<String> = entry
        .shells
        .iter()
        .map(|s| format!("\"{}\"", json_escape(s)))
        .collect();
    // Runs queued by an older version have no key.
    let key = if entry.profile_key.is_empty() {
        String::new()
    } else {
        format!("\"profile_key\":\"{}\",", json_escape(&entry.profile_key))
    };
    format!(
        "{{{key}\"version\":\"{}\",\"mode\":\"{}\",\"challenge\":\"{}\",\"profile_id\":\"{}\",\"nickname\":\"{}\",\"score\":{},\"depth\":{},\"best_combo\":{},\"duration_secs\":{},\"seed\":\"{}\",\"shells\":[{}],\"sig\":\"{}\"}}",
        json_escape(GAME_VERSION),
        json_escape(&entry.mode),
        json_escape(&entry.challenge),
        json_escape(&entry.profile_id),
        json_escape(&entry.nickname),
        entry.score,
        entry.depth,
        entry.best_combo,
        entry.duration_secs,
        entry.seed,
        shells.join(","),
        sig
    )
}

pub fn encode_claim_json(claim: &NameClaim, secret: &str) -> String {
    let signed = format!("{GAME_VERSION}|{}|{}", claim.key, claim.nickname);
    let sig = hmac_sha256_hex(secret.as_bytes(), signed.as_bytes());
    let runs: Vec<String> = claim
        .runs
        .iter()
        .map(|(mode, seed, score)| {
            format!(
                "{{\"mode\":\"{}\",\"seed\":\"{seed}\",\"score\":{score}}}",
                json_escape(mode)
            )
        })
        .collect();
    format!(
        "{{\"version\":\"{GAME_VERSION}\",\"key\":\"{}\",\"nickname\":\"{}\",\"legacy_id\":\"{}\",\"runs\":[{}],\"sig\":\"{sig}\"}}",
        json_escape(&claim.key),
        json_escape(&claim.nickname),
        json_escape(&claim.legacy_id),
        runs.join(",")
    )
}

/// The string value of `"name"` in a flat JSON object.
fn json_str(obj: &str, name: &str) -> Option<String> {
    let key = format!("\"{name}\"");
    let after_key = obj.find(&key)? + key.len();
    let rest = obj[after_key..]
        .trim_start()
        .strip_prefix(':')?
        .trim_start();
    let quoted = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut esc = false;
    for ch in quoted.chars() {
        if esc {
            match ch {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                other => out.push(other),
            }
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

/// Minimal parser for `{"entries":[{...}, ...]}` returned by `GET /v1/scores`.
pub fn parse_scores_json(body: &str) -> Result<Vec<LeaderboardEntry>, &'static str> {
    let Some(start) = body.find('[') else {
        return Err("BAD RESPONSE");
    };
    let Some(end) = body.rfind(']') else {
        return Err("BAD RESPONSE");
    };
    if end < start {
        return Err("BAD RESPONSE");
    }
    let slice = &body[start + 1..end];
    let mut entries = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    let mut obj_start = None;

    for (i, ch) in slice.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => {
                if depth == 0 {
                    obj_start = Some(i + 1);
                }
                depth += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0
                    && let Some(s) = obj_start.take()
                    && let Some(entry) = parse_entry_object(&slice[s..i])
                {
                    entries.push(entry);
                }
            }
            _ => {}
        }
    }
    Ok(entries)
}

fn parse_entry_object(obj: &str) -> Option<LeaderboardEntry> {
    let str_field = |name: &str| json_str(obj, name);
    let num_field = |name: &str| -> Option<u64> {
        let key = format!("\"{name}\"");
        let after_key = obj.find(&key)? + key.len();
        let rest = obj[after_key..]
            .trim_start()
            .strip_prefix(':')?
            .trim_start();
        let rest = rest.strip_prefix('"').unwrap_or(rest);
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse().ok()
    };

    Some(LeaderboardEntry {
        mode: str_field("mode").unwrap_or_default(),
        challenge: str_field("challenge").unwrap_or_default(),
        profile_id: str_field("profile_id").unwrap_or_default(),
        profile_key: String::new(),
        nickname: str_field("nickname")?,
        score: num_field("score")?,
        depth: num_field("depth").unwrap_or(0) as u32,
        best_combo: num_field("best_combo").unwrap_or(1) as u32,
        duration_secs: num_field("duration_secs").unwrap_or(0) as u32,
        seed: num_field("seed").unwrap_or(0),
        shells: Vec::new(),
    })
}

/// Pure-Rust SHA-256 (FIPS 180-4) — zero external dependencies.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut digest = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        digest[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// The public id behind a profile's private key; the Worker derives it the same way.
pub fn public_id(key: &str) -> String {
    sha256(key.as_bytes())[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Pure-Rust HMAC-SHA256 returned as lowercase hex.
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha256(key);
        k[..32].copy_from_slice(&hashed);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Vec::with_capacity(64 + message.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(message);
    let inner_hash = sha256(&inner);

    let mut outer = Vec::with_capacity(96);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    let digest = sha256(&outer);

    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_sha256_matches_rfc_4231_vector_2() {
        let sig = hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            sig,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn json_submission_and_response_round_trip() {
        let entry = LeaderboardEntry {
            mode: "ascent".into(),
            challenge: "GP".into(),
            profile_id: "p1".into(),
            profile_key: String::new(),
            nickname: "Saltwalker".into(),
            score: 42_500,
            depth: 20,
            best_combo: 18,
            duration_secs: 412,
            seed: 987_654_321,
            shells: vec!["kinetic_standard".into(), "prism_shell".into()],
        };
        let encoded = encode_submission_json(&entry, "secret");
        assert!(encoded.contains("\"nickname\":\"Saltwalker\""));
        assert!(encoded.contains("\"score\":42500"));
        assert!(encoded.contains("\"sig\":\""));

        let response = format!("{{\"entries\":[{encoded}]}}");
        let parsed = parse_scores_json(&response).expect("parses");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].nickname, "Saltwalker");
        assert_eq!(parsed[0].score, 42_500);
        assert_eq!(parsed[0].depth, 20);
        assert_eq!(parsed[0].best_combo, 18);
        assert_eq!(parsed[0].duration_secs, 412);
        assert_eq!(parsed[0].seed, 987_654_321);
    }

    #[test]
    fn rejected_upload_skips_past_blocked_entry_without_dropping_it() {
        let entry = |seed| LeaderboardEntry {
            mode: "endless".into(),
            challenge: String::new(),
            profile_id: "p1".into(),
            profile_key: String::new(),
            nickname: "Skater".into(),
            score: 100,
            depth: 1,
            best_combo: 1,
            duration_secs: 10,
            seed,
            shells: vec![],
        };
        assert_eq!(classify_http_status(201), UploadOutcome::Accepted);
        assert_eq!(classify_http_status(400), UploadOutcome::Rejected(400));
        assert_eq!(classify_http_status(429), UploadOutcome::RetryLater);
        assert_eq!(classify_http_status(503), UploadOutcome::RetryLater);
        assert_eq!(classify_http_status(0), UploadOutcome::RetryLater);

        let mut service = LeaderboardService::new();
        service.pending = vec![entry(1), entry(2), entry(3)];
        service.next_index = 0;

        // First entry rejected (e.g. HTTP 400): advances to entry 2 and continues the pass.
        service.uploading = true;
        service.uploading_index = Some(0);
        assert!(service.handle_upload(UploadOutcome::Rejected(400), false));
        assert_eq!(service.pending.len(), 3);
        assert_eq!(service.next_index, 1);

        // Second entry accepted: removed, next_index now points at entry 3.
        service.uploading = true;
        service.uploading_index = Some(1);
        assert!(service.handle_upload(UploadOutcome::Accepted, false));
        assert_eq!(
            service.pending.iter().map(|e| e.seed).collect::<Vec<_>>(),
            vec![1, 3]
        );
        assert_eq!(service.next_index, 1);

        // Third entry hits transient failure: pauses without dropping or skipping.
        service.uploading = true;
        service.uploading_index = Some(1);
        assert!(!service.handle_upload(UploadOutcome::RetryLater, false));
        assert_eq!(service.pending.len(), 2);
        assert_eq!(service.retry_timer, RETRY_COOLDOWN_SECS);
    }
}
