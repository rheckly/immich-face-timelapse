//! Jobs hub for Smart Albums (decisions 144 and 145, contract `api: 1`,
//! template `api()` in Smart's `jobs.py`).
//!
//! Face-Timelapse has no recurring jobs, only one work at a time (a
//! timelapse, or a video made again from a folder). So `jobs` stays empty and
//! the running work is the one entry of `queue.items`. Every finished work is
//! a run of the job [`JOB_KEY`] in `job-runs/JJJJ-MM-TT.jsonl` next to
//! `config.toml` (one file per local start day, [`RUNS_DAYS`] days; an old
//! `job-runs.jsonl` is moved into them once and stays as `.bak`).
//!
//! Routes on the app port, never on the share port, with
//! `Authorization: Bearer <SMART_HUB_API_KEY>` like `/api/internal/shares`
//! (404 without the variable, 401 for a missing or wrong key):
//! - `GET /api/internal/jobs`: state from memory only, nothing is measured
//! - `GET /api/internal/jobs/runs?job=&n=&since=` or `?job=&day=JJJJ-MM-TT`:
//!   runs, newest first (`day` not with `since` or `n`: 400)
//! - `GET /api/internal/jobs/days?job=`: days with runs, errors and duration
//! - `POST /api/internal/queue/{id}/cancel`: 202, 404 or 409
//! - `GET /api/internal/protocol?n=&since=`: the protocol as German
//!   sentences plus the run ends, newest first (see [`crate::web::protocol`])
//!
//! The Jobs box of the admin page (`hp-jobs.js`) reads the same answers
//! without the key under `/api/jobs`, `/api/jobs/runs` and `/api/jobs/days`.

use crate::web::shares::{configured_key, key_refusal};
use crate::web::{AppState, JobStatus, Progress};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, SecondsFormat};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// Version of the contract.
pub const API: u32 = 1;
/// Short code of the brand in the hub.
pub const BRAND: &str = "timelapse";
/// Runs kept in memory (status and protocol).
pub const RUNS_KEEP: usize = 300;
/// Longest line in `summary`, `errors` and `details`.
const LINE_MAX: usize = 300;
/// Key of the runs of the timelapse job (no entry in `jobs`).
pub const JOB_KEY: &str = "render";
/// Trigger of every run: works are started by hand (as Smart writes it).
const TRIGGER: &str = "von Hand";

/// Kind of a work in `queue.items`.
pub const KIND_TIMELAPSE: &str = "timelapse";
pub const KIND_VIDEO: &str = "video";

/// The work that holds the job slot (or held it last), for `queue.items`
/// and its run. Set when a work starts.
#[derive(Clone, Debug, PartialEq)]
pub struct RunStart {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub started: DateTime<Local>,
    /// User name in the app; `None` when the login is off.
    pub by: Option<String>,
}

impl RunStart {
    /// A work starting now, by the one who acts in this request.
    pub fn now(kind: &'static str, title: &str) -> Self {
        let started = Local::now();
        let who = crate::web::protocol::actor().who;
        Self {
            id: format!("ft-{}", started.timestamp_millis()),
            kind,
            title: clip(title),
            started,
            by: Some(who).filter(|w| !w.is_empty()),
        }
    }
}

fn stamp(t: DateTime<Local>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, false)
}

fn clip(s: &str) -> String {
    s.chars().take(LINE_MAX).collect()
}

/// A text for the log without secrets: words with a path or an IPv4
/// address become `…`.
pub fn scrub(text: &str) -> String {
    let words: Vec<&str> = text
        .split_whitespace()
        .map(|w| {
            if w.contains('/') || w.contains('\\') || looks_like_ip(w) {
                "…"
            } else {
                w
            }
        })
        .collect();
    clip(&words.join(" "))
}

fn looks_like_ip(word: &str) -> bool {
    word.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .any(|part| {
            let nums: Vec<&str> = part.split('.').collect();
            nums.len() == 4
                && nums.iter().all(|n| {
                    !n.is_empty() && n.len() <= 3 && n.parse::<u16>().is_ok_and(|v| v < 256)
                })
        })
}

// ---------------------------------------------------------------------------
// Run log
// ---------------------------------------------------------------------------

/// Day files kept in `job-runs/`, today included.
pub const RUNS_DAYS: i64 = 90;
/// Highest `n` of `runs` without `since` (also the default).
const RUNS_MAX_N: usize = 100;
/// Highest `n` of `runs` with `since` (also the default).
const RUNS_MAX_SINCE: usize = 1000;

/// The runs in `job-runs/JJJJ-MM-TT.jsonl` (one file per local start day,
/// [`RUNS_DAYS`] days) and the last [`RUNS_KEEP`] of them in memory (oldest
/// first) for the status and the protocol.
pub struct RunLog {
    dir: PathBuf,
    old: PathBuf,
    runs: Mutex<Vec<Value>>,
    pruned: Mutex<Option<NaiveDate>>,
    /// Fixed "today" for tests.
    fixed_today: Option<NaiveDate>,
}

impl RunLog {
    /// Opens the run log in `dir` (the folder of `config.toml`): moves an
    /// old `job-runs.jsonl` into day files once (it stays as `.bak`), drops
    /// day files older than [`RUNS_DAYS`] and loads the newest runs.
    pub fn open(dir: impl Into<PathBuf>) -> Self {
        Self::open_at(dir, None)
    }

    fn open_at(dir: impl Into<PathBuf>, fixed_today: Option<NaiveDate>) -> Self {
        let base: PathBuf = dir.into();
        let log = Self {
            dir: base.join("job-runs"),
            old: base.join("job-runs.jsonl"),
            runs: Mutex::new(vec![]),
            pruned: Mutex::new(None),
            fixed_today,
        };
        log.migrate();
        log.prune();
        let mut runs = vec![];
        for d in log.days_on_disk().into_iter().rev() {
            runs.extend(read_lines(&log.day_path(d)));
        }
        if runs.len() > RUNS_KEEP {
            runs.drain(..runs.len() - RUNS_KEEP);
        }
        *log.runs.lock().unwrap_or_else(|e| e.into_inner()) = runs;
        log
    }

    fn today(&self) -> NaiveDate {
        self.fixed_today
            .unwrap_or_else(|| Local::now().date_naive())
    }

    /// Oldest day still kept.
    fn first_day(&self) -> NaiveDate {
        self.today() - chrono::Duration::days(RUNS_DAYS - 1)
    }

    fn day_path(&self, d: NaiveDate) -> PathBuf {
        self.dir.join(format!("{}.jsonl", d.format("%Y-%m-%d")))
    }

    /// Days with a file, newest first.
    fn days_on_disk(&self) -> Vec<NaiveDate> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return vec![];
        };
        let mut days: Vec<NaiveDate> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                name.strip_suffix(".jsonl").and_then(|d| check_day(d).ok())
            })
            .collect();
        days.sort_unstable_by(|a, b| b.cmp(a));
        days
    }

    fn migrate(&self) {
        if !self.old.exists() {
            return;
        }
        let first = self.first_day();
        let mut by_day: std::collections::BTreeMap<NaiveDate, Vec<Value>> = Default::default();
        for r in read_lines(&self.old) {
            if let Some(d) = run_day(&r).filter(|d| *d >= first) {
                by_day.entry(d).or_default().push(r);
            }
        }
        let moved = std::fs::create_dir_all(&self.dir).and_then(|_| {
            for (d, runs) in &by_day {
                for r in runs {
                    append(&self.day_path(*d), r)?;
                }
            }
            std::fs::rename(&self.old, self.old.with_extension("jsonl.bak"))
        });
        if let Err(e) = moved {
            tracing::warn!("Jobs: old runs not moved: {}", e);
        }
    }

    /// Drops day files older than [`RUNS_DAYS`] (at most once a day).
    fn prune(&self) {
        let today = self.today();
        let mut pruned = self.pruned.lock().unwrap_or_else(|e| e.into_inner());
        if *pruned == Some(today) {
            return;
        }
        *pruned = Some(today);
        let first = self.first_day();
        for d in self.days_on_disk().into_iter().filter(|d| *d < first) {
            if let Err(e) = std::fs::remove_file(self.day_path(d)) {
                tracing::warn!("Jobs: old runs not deleted: {}", e);
            }
        }
    }

    /// Adds a run to the file of its start day. Errors while writing stop
    /// nothing.
    pub fn add(&self, run: Value) {
        let day = run_day(&run).unwrap_or_else(|| self.today());
        let mut runs = self.runs.lock().unwrap_or_else(|e| e.into_inner());
        runs.push(run.clone());
        if runs.len() > RUNS_KEEP {
            let cut = runs.len() - RUNS_KEEP;
            runs.drain(..cut);
        }
        self.prune();
        let written =
            std::fs::create_dir_all(&self.dir).and_then(|_| append(&self.day_path(day), &run));
        if let Err(e) = written {
            tracing::warn!("Jobs: run log not written: {}", e);
        }
    }

    /// The newest run of `job`.
    pub fn last(&self, job: &str) -> Option<Value> {
        let runs = self.runs.lock().unwrap_or_else(|e| e.into_inner());
        runs.iter().rev().find(|r| r["job"] == job).cloned()
    }

    /// The runs in memory, oldest first.
    pub fn all(&self) -> Vec<Value> {
        self.runs.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// `{runs: [...]}`, newest first, at most `n`, only of `job` when it is
    /// not empty and only those that started strictly after `since`.
    pub fn history(&self, job: &str, n: usize, since: Option<DateTime<FixedOffset>>) -> Value {
        let mut first = self.first_day();
        if let Some(t) = since {
            // One day back for zones and the change of day
            let day = t.with_timezone(&Local).date_naive() - chrono::Duration::days(1);
            first = first.max(day);
        }
        let mut out: Vec<Value> = vec![];
        for d in self.days_on_disk() {
            if d < first || out.len() >= n {
                break;
            }
            let mut day: Vec<Value> = read_lines(&self.day_path(d))
                .into_iter()
                .filter(|r| job.is_empty() || r["job"] == job)
                .filter(|r| match since {
                    None => true,
                    Some(t) => run_time(r).is_some_and(|s| s > t),
                })
                .collect();
            newest_first(&mut day);
            let room = n - out.len();
            out.extend(day.into_iter().take(room));
        }
        json!({ "runs": out })
    }

    /// `{runs: [...]}`: all runs of `day`, newest first; none for a day
    /// outside [`RUNS_DAYS`].
    pub fn history_day(&self, job: &str, day: NaiveDate) -> Value {
        if day < self.first_day() || day > self.today() {
            return json!({ "runs": [] });
        }
        let mut runs: Vec<Value> = read_lines(&self.day_path(day))
            .into_iter()
            .filter(|r| job.is_empty() || r["job"] == job)
            .collect();
        newest_first(&mut runs);
        json!({ "runs": runs })
    }

    /// `{days: [{day, runs, errors, duration}]}`: days with runs within
    /// [`RUNS_DAYS`], newest first; `errors` counts runs that failed,
    /// `duration` is the sum of their seconds.
    pub fn days(&self, job: &str) -> Value {
        let first = self.first_day();
        let mut out = vec![];
        for d in self.days_on_disk() {
            if d < first {
                break;
            }
            let (mut runs, mut errors, mut secs) = (0, 0, 0.0);
            for r in read_lines(&self.day_path(d)) {
                if !job.is_empty() && r["job"] != job {
                    continue;
                }
                runs += 1;
                if !r["ok"].as_bool().unwrap_or(false) {
                    errors += 1;
                }
                secs += r["secs"].as_f64().unwrap_or(0.0);
            }
            if runs > 0 {
                out.push(json!({
                    "day": d.format("%Y-%m-%d").to_string(),
                    "runs": runs,
                    "errors": errors,
                    "duration": (secs * 10.0).round() / 10.0,
                }));
            }
        }
        json!({ "days": out })
    }
}

fn read_lines(path: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn append(path: &std::path::Path, run: &Value) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(f, "{}", run)
}

fn newest_first(runs: &mut [Value]) {
    runs.sort_by_key(|r| std::cmp::Reverse(run_time(r).map_or(0, |t| t.timestamp_millis())));
}

/// Start of a run.
fn run_time(r: &Value) -> Option<DateTime<FixedOffset>> {
    r["start"].as_str().and_then(parse_iso)
}

/// Local day of a run by its start (its end otherwise).
fn run_day(r: &Value) -> Option<NaiveDate> {
    ["start", "end"]
        .iter()
        .find_map(|k| r[*k].as_str().and_then(parse_iso))
        .map(|t| t.with_timezone(&Local).date_naive())
}

/// A point in time in ISO form; without a zone it is local time.
fn parse_iso(s: &str) -> Option<DateTime<FixedOffset>> {
    let s = s.trim();
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Some(t);
    }
    for f in ["%Y-%m-%dT%H:%M%:z", "%Y-%m-%d %H:%M%:z"] {
        if let Ok(t) = DateTime::parse_from_str(s, f) {
            return Some(t);
        }
    }
    let naive = [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M",
    ]
    .iter()
    .find_map(|f| NaiveDateTime::parse_from_str(s, f).ok())
    .or_else(|| check_day(s).ok().and_then(|d| d.and_hms_opt(0, 0, 0)))?;
    naive
        .and_local_timezone(Local)
        .earliest()
        .map(|t| t.fixed_offset())
}

/// A day in the form `JJJJ-MM-TT`.
fn check_day(s: &str) -> Result<NaiveDate, String> {
    let s = s.trim();
    let b = s.as_bytes();
    let shape = b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        });
    shape
        .then(|| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .flatten()
        .ok_or_else(|| "day: Datum JJJJ-MM-TT".to_string())
}

static RUNS: OnceLock<RunLog> = OnceLock::new();

/// Opens the run log in `dir` (once, at the start of the server).
pub fn init(dir: &std::path::Path) {
    let _ = RUNS.set(RunLog::open(dir));
}

/// One run in the form of the contract (`last` plus `details`).
pub fn run_entry(
    start: &RunStart,
    end: DateTime<Local>,
    ok: bool,
    summary: &str,
    errors: &[String],
    details: &[String],
) -> Value {
    let secs = (end - start.started).num_milliseconds() as f64 / 1000.0;
    json!({
        "job": JOB_KEY,
        "id": start.id,
        "kind": start.kind,
        "start": stamp(start.started),
        "end": stamp(end),
        "secs": (secs.max(0.0) * 10.0).round() / 10.0,
        "ok": ok,
        "trigger": TRIGGER,
        "summary": scrub(summary),
        "errors": errors.iter().take(30).map(|e| scrub(e)).collect::<Vec<_>>(),
        "details": details.iter().take(LINE_MAX).map(|d| scrub(d)).collect::<Vec<_>>(),
    })
}

/// How a work ended.
pub enum Outcome<'a> {
    Done,
    Cancelled,
    Failed(&'a str),
}

/// Writes the run of the current work (see [`AppState::run`]) when it ends.
/// `p` is its last progress. Without [`init`] (tests) nothing is written.
pub fn finish(state: &AppState, p: &Progress, outcome: Outcome<'_>) {
    let Some(log) = RUNS.get() else { return };
    let Some(start) = state.run_start() else {
        return;
    };
    let (ok, summary, errors) = describe(&start, p, &outcome);
    let details = details(&start, p);
    log.add(run_entry(
        &start,
        Local::now(),
        ok,
        &summary,
        &errors,
        &details,
    ));
}

fn describe(start: &RunStart, p: &Progress, outcome: &Outcome<'_>) -> (bool, String, Vec<String>) {
    let what = if start.kind == KIND_VIDEO {
        "Video"
    } else {
        "Timelapse"
    };
    match outcome {
        Outcome::Done if p.awaiting_review => (
            true,
            format!(
                "{}: {} Fotos bereit zum Auswählen",
                start.title,
                p.skip_stats.kept()
            ),
            vec![],
        ),
        Outcome::Done => {
            let photos = if start.kind == KIND_VIDEO {
                p.total
            } else {
                p.skip_stats.kept()
            };
            let length = p
                .video_secs
                .map(|s| format!(", Video {} s", s.round()))
                .unwrap_or_default();
            (
                true,
                format!("{} {}: {} Fotos{}", what, start.title, photos, length),
                vec![],
            )
        }
        Outcome::Cancelled => (
            false,
            format!("{} {}: abgebrochen", what, start.title),
            vec![],
        ),
        Outcome::Failed(msg) => (
            false,
            format!("{} {}: Fehler", what, start.title),
            vec![msg.to_string()],
        ),
    }
}

fn details(start: &RunStart, p: &Progress) -> Vec<String> {
    let mut out = vec![format!("Werk: {}", start.title)];
    if let Some(by) = &start.by {
        out.push(format!("Gestartet von: {}", by));
    }
    if start.kind == KIND_TIMELAPSE {
        out.push(format!(
            "Fotos: {} behalten, {} übersprungen",
            p.skip_stats.kept(),
            p.skip_stats.total()
        ));
        if !p.album_names.is_empty() {
            out.push(format!("Alben: {}", p.album_names.join(", ")));
        }
    } else {
        out.push(format!("Bilder im Video: {}", p.total));
    }
    if let Some(ms) = p.video_millis {
        out.push(format!("Video erstellt in {:.1} s", ms as f64 / 1000.0));
    }
    out
}

// ---------------------------------------------------------------------------
// Answers
// ---------------------------------------------------------------------------

/// The answer of `GET /api/internal/jobs`. `last` is the newest run of
/// [`JOB_KEY`] from the run log.
pub fn report(p: &Progress, run: Option<&RunStart>, last: Option<&Value>) -> Value {
    json!({
        "api": API,
        "brand": BRAND,
        "instance": "app",
        "version": crate::web::VersionInfo::current().version,
        "jobs": [render_job(p, run, last)],
        "queue": queue(p, run),
    })
}

/// The one entry of `jobs`: Face-Timelapse has no recurring jobs, so its
/// work is reported as an outside job without a beat and without buttons.
/// Its status is `running` while a work runs, else that of the last run.
fn render_job(p: &Progress, run: Option<&RunStart>, last: Option<&Value>) -> Value {
    let active = run.filter(|_| p.status.is_active());
    let status = match (active, last) {
        (Some(_), _) => "running",
        (None, Some(l)) if l["ok"] == false => "error",
        _ => "ok",
    };
    let errors = last
        .and_then(|l| l.get("errors"))
        .cloned()
        .unwrap_or_else(|| json!([]));
    json!({
        "key": JOB_KEY,
        "name": "Timelapse/Video",
        "desc": "Timelapse und Video, von Hand gestartet",
        "kind": "extern",
        "every": null,
        "status": status,
        "running": active.is_some(),
        "started": active.map(|r| stamp(r.started)),
        "next": null,
        "last": last,
        "errors": errors,
        "actions": [],
    })
}

/// `queue`: the work that holds the job slot, if any. Face-Timelapse runs
/// one at a time and has no waiting list.
pub fn queue(p: &Progress, run: Option<&RunStart>) -> Value {
    let items: Vec<Value> = match run {
        Some(r) if p.status.is_active() => vec![item(p, r)],
        _ => vec![],
    };
    json!({ "max": 1, "waiting": 0, "items": items })
}

fn item(p: &Progress, r: &RunStart) -> Value {
    let cancelling = p.status == JobStatus::Cancelling;
    let progress = (p.total > 0)
        .then(|| ((p.completed as f64 / p.total as f64).clamp(0.0, 1.0) * 1000.0).round() / 1000.0);
    json!({
        "id": r.id,
        "title": r.title,
        "kind": r.kind,
        "state": if cancelling { "cancelling" } else { "running" },
        "progress": progress,
        "started": stamp(r.started),
        "by": r.by,
        "actions": if cancelling { vec![] } else { vec!["cancel"] },
    })
}

// ---------------------------------------------------------------------------
// Routes
// ---------------------------------------------------------------------------

/// Routes for the app port: the hub routes with the key, and the same
/// answers for the Jobs box of the admin page (`/api/jobs`, login like
/// every other `/api` route).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/internal/jobs", get(internal_jobs))
        .route("/api/internal/jobs/runs", get(internal_runs))
        .route("/api/internal/jobs/days", get(internal_days))
        .route("/api/internal/queue/{id}/cancel", post(internal_cancel))
        .route("/api/internal/protocol", get(internal_protocol))
        .route("/api/jobs", get(session_jobs))
        .route("/api/jobs/runs", get(session_runs))
        .route("/api/jobs/days", get(session_days))
}

/// Entries in `GET /api/internal/protocol` (default and most).
const PROTOCOL_N: usize = 200;
const PROTOCOL_MAX: usize = 1000;

#[derive(Deserialize, Default)]
struct ProtocolQuery {
    n: Option<String>,
    since: Option<String>,
}

async fn internal_protocol(headers: HeaderMap, Query(q): Query<ProtocolQuery>) -> Response {
    let runs = RUNS.get().map(RunLog::all).unwrap_or_default();
    protocol_answer(
        &configured_key(),
        &headers,
        &q,
        &crate::web::protocol::snapshot(),
        &runs,
    )
}

fn protocol_answer(
    key: &str,
    headers: &HeaderMap,
    q: &ProtocolQuery,
    log: &[crate::web::protocol::Entry],
    runs: &[Value],
) -> Response {
    if let Some(refused) = key_refusal(key, headers) {
        return refused;
    }
    let bad = |msg: &str| (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response();
    let n = match q.n.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => PROTOCOL_N,
        Some(s) => match s.parse::<i64>() {
            Ok(v) => v.clamp(1, PROTOCOL_MAX as i64) as usize,
            Err(_) => return bad("n: number from 1 to 1000"),
        },
    };
    let since = match q.since.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(s) => match DateTime::parse_from_rfc3339(s) {
            Ok(t) => Some(t),
            Err(_) => return bad("since: ISO time with zone"),
        },
    };
    Json(json!({
        "api": API,
        "brand": BRAND,
        "instance": "app",
        "version": crate::web::VersionInfo::current().version,
        "entries": crate::web::protocol::hub_entries(log, runs, n, since),
    }))
    .into_response()
}

async fn internal_jobs(State(state): State<AppState>, headers: HeaderMap) -> Response {
    jobs_answer(&configured_key(), &state, &headers).await
}

async fn session_jobs(State(state): State<AppState>) -> Response {
    jobs_body(&state).await
}

async fn jobs_answer(key: &str, state: &AppState, headers: &HeaderMap) -> Response {
    if let Some(refused) = key_refusal(key, headers) {
        return refused;
    }
    jobs_body(state).await
}

async fn jobs_body(state: &AppState) -> Response {
    let p = state.progress.read().await.clone();
    let last = RUNS.get().and_then(|log| log.last(JOB_KEY));
    Json(report(&p, state.run_start().as_ref(), last.as_ref())).into_response()
}

#[derive(Deserialize, Default)]
struct RunsQuery {
    #[serde(default)]
    job: String,
    n: Option<String>,
    since: Option<String>,
    day: Option<String>,
}

/// What `runs` asks for.
#[derive(Debug, PartialEq)]
enum RunsAsk {
    /// All runs of one day.
    Day(NaiveDate),
    /// The newest `n`, only those after `since`.
    Newest(usize, Option<DateTime<FixedOffset>>),
}

/// Checks the query of `runs` (as `Jobs.runs_query` in Smart): `day` alone
/// (not with `since` or `n`), else `n` from 1 to 100 without `since` and
/// from 1 to 1000 with it (the highest is the default).
fn runs_query(q: &RunsQuery) -> Result<RunsAsk, String> {
    let given = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    if let Some(day) = given(&q.day) {
        if given(&q.since).is_some() {
            return Err("day und since nicht zusammen".into());
        }
        if given(&q.n).is_some() {
            return Err("day und n nicht zusammen".into());
        }
        return check_day(&day).map(RunsAsk::Day);
    }
    let since = match given(&q.since) {
        None => None,
        Some(s) => Some(parse_iso(&s).ok_or("since: Zeitpunkt im ISO-Format")?),
    };
    let top = if since.is_some() {
        RUNS_MAX_SINCE
    } else {
        RUNS_MAX_N
    };
    let n = match given(&q.n) {
        None => top,
        Some(s) => match s.parse::<i64>() {
            Ok(v) if (1..=top as i64).contains(&v) => v as usize,
            _ => return Err(format!("n: ganze Zahl von 1 bis {top}")),
        },
    };
    Ok(RunsAsk::Newest(n, since))
}

async fn internal_runs(headers: HeaderMap, Query(q): Query<RunsQuery>) -> Response {
    runs_answer(&configured_key(), &headers, &q)
}

async fn session_runs(Query(q): Query<RunsQuery>) -> Response {
    runs_body(RUNS.get(), &q)
}

fn runs_answer(key: &str, headers: &HeaderMap, q: &RunsQuery) -> Response {
    if let Some(refused) = key_refusal(key, headers) {
        return refused;
    }
    runs_body(RUNS.get(), q)
}

fn runs_body(log: Option<&RunLog>, q: &RunsQuery) -> Response {
    let ask = match runs_query(q) {
        Ok(a) => a,
        Err(msg) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response()
        }
    };
    let Some(log) = log else {
        return Json(json!({ "runs": [] })).into_response();
    };
    Json(match ask {
        RunsAsk::Day(d) => log.history_day(&q.job, d),
        RunsAsk::Newest(n, since) => log.history(&q.job, n, since),
    })
    .into_response()
}

#[derive(Deserialize, Default)]
struct DaysQuery {
    #[serde(default)]
    job: String,
}

async fn internal_days(headers: HeaderMap, Query(q): Query<DaysQuery>) -> Response {
    days_answer(&configured_key(), &headers, &q)
}

async fn session_days(Query(q): Query<DaysQuery>) -> Response {
    days_body(RUNS.get(), &q)
}

fn days_answer(key: &str, headers: &HeaderMap, q: &DaysQuery) -> Response {
    if let Some(refused) = key_refusal(key, headers) {
        return refused;
    }
    days_body(RUNS.get(), q)
}

fn days_body(log: Option<&RunLog>, q: &DaysQuery) -> Response {
    match log {
        Some(log) => Json(log.days(&q.job)).into_response(),
        None => Json(json!({ "days": [] })).into_response(),
    }
}

/// What the cancel route does with the current state.
#[derive(Debug, PartialEq)]
pub enum CancelCheck {
    /// No work with this id holds the job slot.
    Unknown,
    /// Already cancelling: nothing more to do.
    Already,
    Cancel,
}

pub fn cancel_check(id: &str, p: &Progress, run: Option<&RunStart>) -> CancelCheck {
    match run {
        Some(r) if r.id == id && p.status.is_active() => {
            if p.status == JobStatus::Cancelling {
                CancelCheck::Already
            } else {
                CancelCheck::Cancel
            }
        }
        _ => CancelCheck::Unknown,
    }
}

async fn internal_cancel(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    cancel_answer(&configured_key(), &state, &id, &headers).await
}

async fn cancel_answer(key: &str, state: &AppState, id: &str, headers: &HeaderMap) -> Response {
    if let Some(refused) = key_refusal(key, headers) {
        return refused;
    }
    let p = state.progress.read().await.clone();
    let run = state.run_start();
    let accepted = (
        StatusCode::ACCEPTED,
        Json(json!({ "id": id, "state": "cancelling" })),
    );
    match cancel_check(id, &p, run.as_ref()) {
        CancelCheck::Unknown => {
            (StatusCode::NOT_FOUND, Json(json!({ "error": "not found" }))).into_response()
        }
        CancelCheck::Already => accepted.into_response(),
        CancelCheck::Cancel => {
            if !state.request_cancel().await {
                return (
                    StatusCode::CONFLICT,
                    Json(json!({ "error": "not cancellable" })),
                )
                    .into_response();
            }
            let title = run.map(|r| r.title).unwrap_or_default();
            crate::web::protocol::log("runCancel", &title);
            tracing::info!("Job cancelled by Smart Albums");
            accepted.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(kind: &'static str) -> RunStart {
        RunStart {
            id: "ft-1".into(),
            kind,
            title: "Anna".into(),
            started: Local::now() - chrono::Duration::seconds(42),
            by: Some("roger".into()),
        }
    }

    fn progress(status: JobStatus, completed: u32, total: u32) -> Progress {
        Progress {
            status,
            completed,
            total,
            ..Progress::default()
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ft-jobs-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn report_follows_the_contract() {
        let r = start(KIND_TIMELAPSE);
        let v = report(&progress(JobStatus::Running, 21, 50), Some(&r), None);
        assert_eq!(v["api"], 1);
        assert_eq!(v["brand"], "timelapse");
        assert_eq!(v["instance"], "app");
        assert!(v["version"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(v["jobs"].as_array().unwrap().len(), 1);
        assert_eq!(v["jobs"][0]["status"], "running");
        assert_eq!(v["queue"]["max"], 1);
        assert_eq!(v["queue"]["waiting"], 0);
        let item = &v["queue"]["items"][0];
        assert_eq!(item["id"], "ft-1");
        assert_eq!(item["title"], "Anna");
        assert_eq!(item["kind"], "timelapse");
        assert_eq!(item["state"], "running");
        assert_eq!(item["progress"], 0.42);
        assert_eq!(item["by"], "roger");
        assert_eq!(item["actions"], json!(["cancel"]));
        assert!(item["started"].as_str().unwrap().contains('T'));
    }

    #[test]
    fn render_job_shows_status_and_last_run() {
        let r = start(KIND_TIMELAPSE);
        let idle = progress(JobStatus::Idle, 0, 0);
        // Never run: ok, no last run
        let job = &report(&idle, None, None)["jobs"][0];
        assert_eq!(job["key"], "render");
        assert_eq!(job["name"], "Timelapse/Video");
        assert_eq!(job["kind"], "extern");
        assert_eq!(job["every"], Value::Null);
        assert_eq!(job["actions"], json!([]));
        assert_eq!(job["status"], "ok");
        assert_eq!(job["running"], false);
        assert_eq!(job["last"], Value::Null);
        assert_eq!(job["errors"], json!([]));
        // Last run failed: error, with its errors
        let failed = json!({ "job": "render", "ok": false, "errors": ["kaputt"] });
        let job = &report(&idle, Some(&r), Some(&failed))["jobs"][0];
        assert_eq!(job["status"], "error");
        assert_eq!(job["last"], failed);
        assert_eq!(job["errors"], json!(["kaputt"]));
        // Last run fine: ok
        let done = json!({ "job": "render", "ok": true, "errors": [] });
        assert_eq!(
            report(&idle, Some(&r), Some(&done))["jobs"][0]["status"],
            "ok"
        );
        // A work runs: running, whatever the last run was
        let running = progress(JobStatus::CompilingVideo, 1, 2);
        let job = &report(&running, Some(&r), Some(&failed))["jobs"][0];
        assert_eq!(job["status"], "running");
        assert_eq!(job["running"], true);
        assert!(job["started"].as_str().unwrap().contains('T'));
    }

    #[test]
    fn run_log_gives_the_newest_run_of_a_job() {
        let log = RunLog::open(tmp("last"));
        assert_eq!(log.last(JOB_KEY), None);
        log.add(json!({ "job": "render", "id": "a" }));
        log.add(json!({ "job": "other", "id": "b" }));
        log.add(json!({ "job": "render", "id": "c" }));
        assert_eq!(log.last(JOB_KEY).unwrap()["id"], "c");
    }

    #[test]
    fn queue_is_empty_without_an_active_work() {
        let r = start(KIND_TIMELAPSE);
        for status in [
            JobStatus::Idle,
            JobStatus::Completed,
            JobStatus::Cancelled,
            JobStatus::Error("x".into()),
        ] {
            let v = queue(&progress(status, 1, 2), Some(&r));
            assert_eq!(v["items"], json!([]));
        }
        assert_eq!(
            queue(&progress(JobStatus::Running, 1, 2), None)["items"],
            json!([])
        );
    }

    #[test]
    fn cancelling_work_has_no_cancel_button_and_no_progress_without_total() {
        let r = start(KIND_VIDEO);
        let v = queue(&progress(JobStatus::Cancelling, 0, 0), Some(&r));
        assert_eq!(v["items"][0]["state"], "cancelling");
        assert_eq!(v["items"][0]["actions"], json!([]));
        assert_eq!(v["items"][0]["progress"], Value::Null);
    }

    #[test]
    fn cancel_answers_by_state() {
        let r = start(KIND_TIMELAPSE);
        let running = progress(JobStatus::CompilingVideo, 1, 2);
        assert_eq!(
            cancel_check("ft-1", &running, Some(&r)),
            CancelCheck::Cancel
        );
        assert_eq!(
            cancel_check("ft-2", &running, Some(&r)),
            CancelCheck::Unknown
        );
        assert_eq!(cancel_check("ft-1", &running, None), CancelCheck::Unknown);
        let done = progress(JobStatus::Completed, 2, 2);
        assert_eq!(cancel_check("ft-1", &done, Some(&r)), CancelCheck::Unknown);
        let cancelling = progress(JobStatus::Cancelling, 1, 2);
        assert_eq!(
            cancel_check("ft-1", &cancelling, Some(&r)),
            CancelCheck::Already
        );
    }

    #[test]
    fn run_has_the_fields_of_last_and_no_secrets() {
        let r = start(KIND_TIMELAPSE);
        let v = run_entry(
            &r,
            Local::now(),
            false,
            "Timelapse Anna: Fehler",
            &["Cannot reach http://203.0.113.5:2283 at /srv/photos/x".into()],
            &["Werk: Anna".into()],
        );
        for k in [
            "start", "end", "secs", "ok", "trigger", "summary", "errors", "details",
        ] {
            assert!(v.get(k).is_some(), "missing {}", k);
        }
        assert_eq!(v["job"], JOB_KEY);
        assert_eq!(v["ok"], false);
        assert!(v["secs"].as_f64().unwrap() >= 41.0);
        let err = v["errors"][0].as_str().unwrap();
        assert!(!err.contains("203.0.113"), "{}", err);
        assert!(!err.contains("/srv"), "{}", err);
        assert_eq!(err, "Cannot reach … at …");
    }

    #[test]
    fn scrub_removes_ips_and_paths() {
        assert_eq!(
            scrub("ok 10.0.0.1 und C:\\x\\y fertig"),
            "ok … und … fertig"
        );
        assert_eq!(scrub("Version 1.0.31 bleibt"), "Version 1.0.31 bleibt");
        assert_eq!(scrub(&"x".repeat(500)).chars().count(), LINE_MAX);
    }

    #[test]
    fn summary_of_each_outcome() {
        let mut p = progress(JobStatus::Completed, 10, 10);
        p.skip_stats.set_kept(10);
        p.video_secs = Some(44.6);
        let r = start(KIND_TIMELAPSE);
        assert_eq!(
            describe(&r, &p, &Outcome::Done).1,
            "Timelapse Anna: 10 Fotos, Video 45 s"
        );
        assert!(!describe(&r, &p, &Outcome::Cancelled).0);
        let (ok, _, errors) = describe(&r, &p, &Outcome::Failed("kaputt"));
        assert!(!ok);
        assert_eq!(errors, vec!["kaputt".to_string()]);
        p.awaiting_review = true;
        assert!(describe(&r, &p, &Outcome::Done)
            .1
            .contains("bereit zum Auswählen"));
    }

    fn day(s: &str) -> NaiveDate {
        check_day(s).unwrap()
    }

    /// A run that starts at noon (UTC) of `d`, `secs` long.
    fn run_on(d: &str, hour: u32, ok: bool, secs: f64) -> Value {
        json!({
            "job": JOB_KEY,
            "id": format!("{d}-{hour}"),
            "start": format!("{d}T{hour:02}:00:00+00:00"),
            "ok": ok,
            "secs": secs,
        })
    }

    #[test]
    fn run_log_keeps_300_in_memory_and_writes_day_files() {
        let dir = tmp("keep");
        let today = day("2026-12-04");
        let log = RunLog::open_at(&dir, Some(today));
        for i in 0..310 {
            log.add(json!({ "job": JOB_KEY, "n": i, "start": "2026-12-04T12:00:00+00:00" }));
        }
        assert_eq!(log.all().len(), 300);
        assert_eq!(log.all()[0]["n"], 10);
        let file = dir.join("job-runs").join("2026-12-04.jsonl");
        assert_eq!(std::fs::read_to_string(&file).unwrap().lines().count(), 310);
        let again = RunLog::open_at(&dir, Some(today));
        assert_eq!(again.all().len(), 300);
        assert_eq!(again.last(JOB_KEY).unwrap()["n"], 309);
        // A run without start goes to today
        log.add(json!({ "job": JOB_KEY, "n": "x" }));
        assert_eq!(std::fs::read_to_string(&file).unwrap().lines().count(), 311);
    }

    #[test]
    fn old_run_file_is_moved_into_day_files_once() {
        let dir = tmp("migrate");
        let old = dir.join("job-runs.jsonl");
        let lines = [
            run_on("2026-12-03", 12, true, 1.0).to_string(),
            "kein json".to_string(),
            run_on("2026-12-04", 9, false, 2.0).to_string(),
            run_on("2026-12-04", 12, true, 3.0).to_string(),
            // Older than 90 days: dropped
            run_on("2026-09-01", 12, true, 4.0).to_string(),
        ];
        std::fs::write(&old, lines.join("\n") + "\n").unwrap();
        let log = RunLog::open_at(&dir, Some(day("2026-12-04")));
        assert!(!old.exists());
        assert!(dir.join("job-runs.jsonl.bak").exists());
        let runs = dir.join("job-runs");
        let count = |d: &str| {
            std::fs::read_to_string(runs.join(format!("{d}.jsonl")))
                .map(|t| t.lines().count())
                .unwrap_or(0)
        };
        assert_eq!(count("2026-12-03"), 1);
        assert_eq!(count("2026-12-04"), 2);
        assert_eq!(count("2026-09-01"), 0);
        assert_eq!(log.all().len(), 3);
        assert_eq!(log.last(JOB_KEY).unwrap()["id"], "2026-12-04-12");
        // Opened again: nothing is moved twice
        let again = RunLog::open_at(&dir, Some(day("2026-12-04")));
        assert_eq!(again.all().len(), 3);
        assert_eq!(count("2026-12-04"), 2);
    }

    #[test]
    fn day_files_older_than_90_days_are_dropped() {
        let dir = tmp("prune");
        let runs = dir.join("job-runs");
        std::fs::create_dir_all(&runs).unwrap();
        for d in ["2026-09-05", "2026-09-06", "2026-12-04"] {
            std::fs::write(
                runs.join(format!("{d}.jsonl")),
                format!("{}\n", run_on(d, 12, true, 1.0)),
            )
            .unwrap();
        }
        std::fs::write(runs.join("notes.txt"), "x").unwrap();
        // First kept day: 2026-12-04 minus 89 days = 2026-09-06
        let log = RunLog::open_at(&dir, Some(day("2026-12-04")));
        assert!(!runs.join("2026-09-05.jsonl").exists());
        assert!(runs.join("2026-09-06.jsonl").exists());
        assert!(runs.join("notes.txt").exists());
        assert_eq!(log.all().len(), 2);
    }

    #[test]
    fn history_by_n_since_and_day() {
        let dir = tmp("history");
        let log = RunLog::open_at(&dir, Some(day("2026-12-04")));
        log.add(run_on("2026-12-02", 12, true, 1.0));
        log.add(run_on("2026-12-04", 8, true, 1.0));
        log.add(run_on("2026-12-03", 12, false, 1.0));
        log.add(run_on("2026-12-04", 12, true, 1.0));
        log.add(json!({ "job": "other", "start": "2026-12-04T10:00:00+00:00" }));
        let ids = |v: Value| -> Vec<String> {
            v["runs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["id"].as_str().unwrap_or("-").to_string())
                .collect()
        };
        assert_eq!(
            ids(log.history(JOB_KEY, 100, None)),
            [
                "2026-12-04-12",
                "2026-12-04-8",
                "2026-12-03-12",
                "2026-12-02-12"
            ]
        );
        assert_eq!(
            log.history("", 100, None)["runs"].as_array().unwrap().len(),
            5
        );
        assert_eq!(
            ids(log.history(JOB_KEY, 3, None)),
            ["2026-12-04-12", "2026-12-04-8", "2026-12-03-12"]
        );
        let since = parse_iso("2026-12-03T12:00:00+00:00");
        assert_eq!(
            ids(log.history(JOB_KEY, 1000, since)),
            ["2026-12-04-12", "2026-12-04-8"]
        );
        assert_eq!(
            ids(log.history_day(JOB_KEY, day("2026-12-04"))),
            ["2026-12-04-12", "2026-12-04-8"]
        );
        assert_eq!(
            log.history_day(JOB_KEY, day("2026-12-01"))["runs"],
            json!([])
        );
        // Outside the 90 days or in the future: no runs
        assert_eq!(log.history_day("", day("2026-12-05"))["runs"], json!([]));
        assert_eq!(log.history_day("", day("2026-01-01"))["runs"], json!([]));
    }

    #[test]
    fn days_count_runs_errors_and_duration() {
        let dir = tmp("days");
        let log = RunLog::open_at(&dir, Some(day("2026-12-04")));
        log.add(run_on("2026-12-03", 12, false, 1.25));
        log.add(run_on("2026-12-04", 8, true, 2.0));
        log.add(run_on("2026-12-04", 12, false, 3.04));
        log.add(json!({ "job": "other", "start": "2026-12-02T10:00:00+00:00", "ok": true }));
        assert_eq!(
            log.days(JOB_KEY),
            json!({ "days": [
                { "day": "2026-12-04", "runs": 2, "errors": 1, "duration": 5.0 },
                { "day": "2026-12-03", "runs": 1, "errors": 1, "duration": 1.3 },
            ] })
        );
        assert_eq!(log.days("")["days"].as_array().unwrap().len(), 3);
        assert_eq!(log.days("nothing"), json!({ "days": [] }));
    }

    #[test]
    fn runs_query_follows_the_contract() {
        let q = |n: Option<&str>, since: Option<&str>, d: Option<&str>| RunsQuery {
            job: String::new(),
            n: n.map(String::from),
            since: since.map(String::from),
            day: d.map(String::from),
        };
        let err = |r: Result<RunsAsk, String>| r.unwrap_err();
        assert_eq!(
            runs_query(&q(None, None, None)),
            Ok(RunsAsk::Newest(100, None))
        );
        assert_eq!(
            runs_query(&q(Some(""), None, None)),
            Ok(RunsAsk::Newest(100, None))
        );
        assert_eq!(
            runs_query(&q(Some("5"), None, None)),
            Ok(RunsAsk::Newest(5, None))
        );
        for bad in ["0", "101", "abc", "2.5"] {
            assert_eq!(
                err(runs_query(&q(Some(bad), None, None))),
                "n: ganze Zahl von 1 bis 100"
            );
        }
        let t = parse_iso("2026-12-04T10:00:00Z");
        assert_eq!(
            runs_query(&q(None, Some("2026-12-04T10:00:00Z"), None)),
            Ok(RunsAsk::Newest(1000, t))
        );
        assert_eq!(
            runs_query(&q(Some("1000"), Some("2026-12-04T10:00:00Z"), None)),
            Ok(RunsAsk::Newest(1000, t))
        );
        assert_eq!(
            err(runs_query(&q(
                Some("1001"),
                Some("2026-12-04T10:00:00Z"),
                None
            ))),
            "n: ganze Zahl von 1 bis 1000"
        );
        assert_eq!(
            err(runs_query(&q(None, Some("gestern"), None))),
            "since: Zeitpunkt im ISO-Format"
        );
        // Without a zone: local time
        assert!(runs_query(&q(None, Some("2026-12-04T10:00"), None)).is_ok());
        assert!(runs_query(&q(None, Some("2026-12-04"), None)).is_ok());
        assert_eq!(
            runs_query(&q(None, None, Some("2026-12-04"))),
            Ok(RunsAsk::Day(day("2026-12-04")))
        );
        for bad in ["2026-13-01", "2026-02-30", "4.12.2026", "2026-1-04"] {
            assert_eq!(
                err(runs_query(&q(None, None, Some(bad)))),
                "day: Datum JJJJ-MM-TT"
            );
        }
        assert_eq!(
            err(runs_query(&q(None, Some("2026-12-04"), Some("2026-12-04")))),
            "day und since nicht zusammen"
        );
        assert_eq!(
            err(runs_query(&q(Some("5"), None, Some("2026-12-04")))),
            "day und n nicht zusammen"
        );
    }

    #[tokio::test]
    async fn runs_and_days_answers_read_the_log() {
        let dir = tmp("answers");
        let today = Local::now().date_naive();
        let log = RunLog::open_at(&dir, Some(today));
        let d = today.format("%Y-%m-%d").to_string();
        log.add(run_on(&d, 12, true, 1.0));
        let q = RunsQuery {
            day: Some(d.clone()),
            ..RunsQuery::default()
        };
        let v = body(runs_body(Some(&log), &q)).await;
        assert_eq!(v["runs"].as_array().unwrap().len(), 1);
        let bad = RunsQuery {
            day: Some(d.clone()),
            n: Some("5".into()),
            ..RunsQuery::default()
        };
        let res = runs_body(Some(&log), &bad);
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body(res).await["error"], "day und n nicht zusammen");
        let v = body(days_body(Some(&log), &DaysQuery::default())).await;
        assert_eq!(v["days"][0]["day"], d);
        assert_eq!(
            body(days_body(None, &DaysQuery::default())).await,
            json!({ "days": [] })
        );
    }

    fn bearer(key: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(
            axum::http::header::AUTHORIZATION,
            format!("Bearer {}", key).parse().unwrap(),
        );
        h
    }

    async fn body(res: Response) -> Value {
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    }

    #[tokio::test]
    async fn key_gates_every_route() {
        let state = AppState::new(crate::config::Config::default());
        let q = RunsQuery::default();
        let dq = DaysQuery::default();
        let none = HeaderMap::new();
        // Without the variable the routes do not exist
        assert_eq!(
            jobs_answer("", &state, &bearer("x")).await.status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            runs_answer("", &bearer("x"), &q).status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            days_answer("", &bearer("x"), &dq).status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            cancel_answer("", &state, "ft-1", &bearer("x"))
                .await
                .status(),
            StatusCode::NOT_FOUND
        );
        // Missing or wrong key
        for h in [&none, &bearer("wrong")] {
            assert_eq!(
                jobs_answer("k", &state, h).await.status(),
                StatusCode::UNAUTHORIZED
            );
            assert_eq!(runs_answer("k", h, &q).status(), StatusCode::UNAUTHORIZED);
            assert_eq!(days_answer("k", h, &dq).status(), StatusCode::UNAUTHORIZED);
            assert_eq!(
                cancel_answer("k", &state, "ft-1", h).await.status(),
                StatusCode::UNAUTHORIZED
            );
        }
        // Right key
        let res = jobs_answer("k", &state, &bearer("k")).await;
        assert_eq!(res.status(), StatusCode::OK);
        let v = body(res).await;
        assert_eq!(v["api"], 1);
        assert_eq!(v["queue"]["items"], json!([]));
        assert_eq!(v["jobs"][0]["key"], "render");
        let res = runs_answer("k", &bearer("k"), &q);
        assert_eq!(res.status(), StatusCode::OK);
        assert!(body(res).await["runs"].is_array());
        let res = days_answer("k", &bearer("k"), &dq);
        assert_eq!(res.status(), StatusCode::OK);
        assert!(body(res).await["days"].is_array());
        let bad = RunsQuery {
            n: Some("x".into()),
            ..RunsQuery::default()
        };
        assert_eq!(
            runs_answer("k", &bearer("k"), &bad).status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            cancel_answer("k", &state, "ft-1", &bearer("k"))
                .await
                .status(),
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn cancel_route_cancels_the_running_work() {
        let state = AppState::new(crate::config::Config::default());
        let r = start(KIND_TIMELAPSE);
        state.set_run_start(r.clone());
        *state.progress.write().await = progress(JobStatus::Running, 1, 4);
        // Running, but no token yet: not cancellable
        assert_eq!(
            cancel_answer("k", &state, "ft-1", &bearer("k"))
                .await
                .status(),
            StatusCode::CONFLICT
        );
        let (_, token) = state.create_cancel_token().await;
        let res = cancel_answer("k", &state, "ft-1", &bearer("k")).await;
        assert_eq!(res.status(), StatusCode::ACCEPTED);
        assert!(token.is_cancelled());
        assert_eq!(state.progress.read().await.status, JobStatus::Cancelling);
        // Again: already cancelling
        assert_eq!(
            cancel_answer("k", &state, "ft-1", &bearer("k"))
                .await
                .status(),
            StatusCode::ACCEPTED
        );
        let v = body(jobs_answer("k", &state, &bearer("k")).await).await;
        assert_eq!(v["queue"]["items"][0]["state"], "cancelling");
    }

    #[tokio::test]
    async fn protocol_route_follows_the_contract() {
        let none = HeaderMap::new();
        let q = ProtocolQuery::default();
        let log = vec![crate::web::protocol::Entry {
            when: "2026-12-04T10:00:00+01:00".into(),
            role: "smart".into(),
            who: "Smart Albums".into(),
            what: "runCancel".into(),
            item: Some("Anna".into()),
            id: None,
            vars: None,
        }];
        assert_eq!(
            protocol_answer("", &bearer("x"), &q, &log, &[]).status(),
            StatusCode::NOT_FOUND
        );
        for h in [&none, &bearer("wrong")] {
            assert_eq!(
                protocol_answer("k", h, &q, &log, &[]).status(),
                StatusCode::UNAUTHORIZED
            );
        }
        let res = protocol_answer("k", &bearer("k"), &q, &log, &[]);
        assert_eq!(res.status(), StatusCode::OK);
        let v = body(res).await;
        assert_eq!(v["api"], 1);
        assert_eq!(v["brand"], BRAND);
        assert_eq!(v["instance"], "app");
        assert!(v["version"].is_string());
        assert_eq!(v["entries"][0]["who"], "Smart Albums");
        assert_eq!(v["entries"][0]["what"], "Face-Timelapse abgebrochen: Anna");
        for (n, since) in [(Some("x"), None), (None, Some("gestern"))] {
            let bad = ProtocolQuery {
                n: n.map(str::to_string),
                since: since.map(str::to_string),
            };
            assert_eq!(
                protocol_answer("k", &bearer("k"), &bad, &log, &[]).status(),
                StatusCode::BAD_REQUEST
            );
        }
        let later = ProtocolQuery {
            n: Some("5000".into()),
            since: Some("2026-12-04T10:00:00+01:00".into()),
        };
        let v = body(protocol_answer("k", &bearer("k"), &later, &log, &[])).await;
        assert_eq!(v["entries"], json!([]));
    }
}
