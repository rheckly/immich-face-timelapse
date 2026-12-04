//! Jobs hub for Smart Albums (decisions 144 and 145, contract `api: 1`,
//! template `api()` in Smart's `jobs.py`).
//!
//! Face-Timelapse has no recurring jobs, only one work at a time (a
//! timelapse, or a video made again from a folder). So `jobs` stays empty and
//! the running work is the one entry of `queue.items`. Every finished work is
//! a run of the job [`JOB_KEY`] in `job-runs.jsonl` next to `config.toml`
//! (the last [`RUNS_KEEP`]).
//!
//! Routes on the app port, never on the share port, with
//! `Authorization: Bearer <SMART_HUB_API_KEY>` like `/api/internal/shares`
//! (404 without the variable, 401 for a missing or wrong key):
//! - `GET /api/internal/jobs`: state from memory only, nothing is measured
//! - `GET /api/internal/jobs/runs?job=&n=`: runs, newest first
//! - `POST /api/internal/queue/{id}/cancel`: 202, 404 or 409
//! - `GET /api/internal/protocol?n=&since=`: the protocol as German
//!   sentences plus the run ends, newest first (see [`crate::web::protocol`])

use crate::web::shares::{configured_key, key_refusal};
use crate::web::{AppState, JobStatus, Progress};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Local, SecondsFormat};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// Version of the contract.
pub const API: u32 = 1;
/// Short code of the brand in the hub.
pub const BRAND: &str = "timelapse";
/// Runs kept in `job-runs.jsonl`.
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

/// `job-runs.jsonl` and its runs in memory (oldest first).
pub struct RunLog {
    path: PathBuf,
    runs: Mutex<Vec<Value>>,
}

impl RunLog {
    /// Loads the last [`RUNS_KEEP`] runs of `path`; bad lines are skipped.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut runs: Vec<Value> = text
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        if runs.len() > RUNS_KEEP {
            runs.drain(..runs.len() - RUNS_KEEP);
        }
        Self {
            path,
            runs: Mutex::new(runs),
        }
    }

    /// Adds a run. The file is appended to, and written anew once it would
    /// hold more than [`RUNS_KEEP`] runs. Errors while writing stop nothing.
    pub fn add(&self, run: Value) {
        let mut runs = self.runs.lock().unwrap_or_else(|e| e.into_inner());
        runs.push(run.clone());
        let written = if runs.len() > RUNS_KEEP {
            let cut = runs.len() - RUNS_KEEP;
            runs.drain(..cut);
            rewrite(&self.path, &runs)
        } else {
            append(&self.path, &run)
        };
        if let Err(e) = written {
            tracing::warn!("Jobs: run log not written: {}", e);
        }
    }

    /// The newest run of `job`.
    pub fn last(&self, job: &str) -> Option<Value> {
        let runs = self.runs.lock().unwrap_or_else(|e| e.into_inner());
        runs.iter().rev().find(|r| r["job"] == job).cloned()
    }

    /// All runs, oldest first.
    pub fn all(&self) -> Vec<Value> {
        self.runs.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// `{runs: [...]}`, newest first, only of `job` when it is not empty.
    pub fn history(&self, job: &str, n: usize) -> Value {
        let runs = self.runs.lock().unwrap_or_else(|e| e.into_inner());
        let list: Vec<&Value> = runs
            .iter()
            .rev()
            .filter(|r| job.is_empty() || r["job"] == job)
            .take(n)
            .collect();
        json!({ "runs": list })
    }
}

fn append(path: &std::path::Path, run: &Value) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(f, "{}", run)
}

fn rewrite(path: &std::path::Path, runs: &[Value]) -> std::io::Result<()> {
    let tmp = path.with_extension("jsonl.tmp");
    let text: String = runs.iter().map(|r| format!("{}\n", r)).collect();
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

static RUNS: OnceLock<RunLog> = OnceLock::new();

/// Opens `job-runs.jsonl` in `dir` (once, at the start of the server).
pub fn init(dir: &std::path::Path) {
    let _ = RUNS.set(RunLog::open(dir.join("job-runs.jsonl")));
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

/// Routes for the app port.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/internal/jobs", get(internal_jobs))
        .route("/api/internal/jobs/runs", get(internal_runs))
        .route("/api/internal/queue/{id}/cancel", post(internal_cancel))
        .route("/api/internal/protocol", get(internal_protocol))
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

async fn jobs_answer(key: &str, state: &AppState, headers: &HeaderMap) -> Response {
    if let Some(refused) = key_refusal(key, headers) {
        return refused;
    }
    let p = state.progress.read().await.clone();
    let last = RUNS.get().and_then(|log| log.last(JOB_KEY));
    Json(report(&p, state.run_start().as_ref(), last.as_ref())).into_response()
}

#[derive(Deserialize)]
struct RunsQuery {
    #[serde(default)]
    job: String,
    n: Option<String>,
}

/// `n` from 1 to 300 (default 100); `None` when it is no number.
fn runs_n(n: Option<&str>) -> Option<usize> {
    match n.map(str::trim).filter(|s| !s.is_empty()) {
        None => Some(100),
        Some(s) => s
            .parse::<i64>()
            .ok()
            .map(|v| v.clamp(1, RUNS_KEEP as i64) as usize),
    }
}

async fn internal_runs(headers: HeaderMap, Query(q): Query<RunsQuery>) -> Response {
    runs_answer(&configured_key(), &headers, &q)
}

fn runs_answer(key: &str, headers: &HeaderMap, q: &RunsQuery) -> Response {
    if let Some(refused) = key_refusal(key, headers) {
        return refused;
    }
    let Some(n) = runs_n(q.n.as_deref()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "n: number from 1 to 300" })),
        )
            .into_response();
    };
    match RUNS.get() {
        Some(log) => Json(log.history(&q.job, n)).into_response(),
        None => Json(json!({ "runs": [] })).into_response(),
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
        dir.join("job-runs.jsonl")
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

    #[test]
    fn run_log_keeps_300_newest_first_and_survives_a_restart() {
        let path = tmp("keep");
        let log = RunLog::open(&path);
        for i in 0..310 {
            log.add(json!({ "job": JOB_KEY, "n": i }));
        }
        let all = log.history("", 300);
        assert_eq!(all["runs"].as_array().unwrap().len(), 300);
        assert_eq!(all["runs"][0]["n"], 309);
        assert_eq!(log.history("other", 10)["runs"], json!([]));
        assert_eq!(log.history(JOB_KEY, 2)["runs"].as_array().unwrap().len(), 2);
        let again = RunLog::open(&path);
        let runs = again.history("", 300);
        assert_eq!(runs["runs"].as_array().unwrap().len(), 300);
        assert_eq!(runs["runs"][299]["n"], 10);
        let lines = std::fs::read_to_string(&path).unwrap().lines().count();
        assert_eq!(lines, 300);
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
        let q = RunsQuery {
            job: String::new(),
            n: None,
        };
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
        let bad = RunsQuery {
            job: String::new(),
            n: Some("x".into()),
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

    #[test]
    fn n_is_clamped_and_checked() {
        assert_eq!(runs_n(None), Some(100));
        assert_eq!(runs_n(Some("")), Some(100));
        assert_eq!(runs_n(Some("0")), Some(1));
        assert_eq!(runs_n(Some("999")), Some(300));
        assert_eq!(runs_n(Some("5")), Some(5));
        assert_eq!(runs_n(Some("abc")), None);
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
