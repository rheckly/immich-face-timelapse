//! Protocol (as Puzzle, template Smart Albums): when, who, what.
//!
//! One JSON object per line in `protocol.jsonl` next to `config.toml`; the
//! last [`KEEP`] entries stay. An entry has a code (`what`) and values
//! (`vars`); the interface makes the text in its language (`log.<what>`).
//!
//! Who: role `admin` (the web interface, `who` = the signed-in name), `smart`
//! (Smart Albums through the shares API), `visitor` (a shared link) or
//! `system` (nothing set, e.g. a finished job). The role is set per request by
//! [`with_actor`] (a task-local, as the thread-local in Puzzle).

use chrono::{DateTime, FixedOffset, Local};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Entries kept.
pub const KEEP: usize = 2000;
/// Automatic saving: the same code, item and who within 10 minutes = one entry.
pub const MERGE_SECS: i64 = 10 * 60;

/// Who does something (role and name).
#[derive(Clone, Debug, PartialEq)]
pub struct Actor {
    pub role: &'static str,
    pub who: String,
}

impl Actor {
    pub fn new(role: &'static str, who: impl Into<String>) -> Self {
        let who: String = who.into();
        Self {
            role,
            who: who.chars().take(80).collect(),
        }
    }
    pub fn system() -> Self {
        Self::new("system", "")
    }
}

tokio::task_local! {
    static ACTOR: Actor;
}

/// Runs `f` with `actor` as the one who acts (for every entry inside).
pub async fn with_actor<F: Future>(actor: Actor, f: F) -> F::Output {
    ACTOR.scope(actor, f).await
}

/// The one who acts in the current request; `system` outside of one.
pub fn actor() -> Actor {
    ACTOR
        .try_with(|a| a.clone())
        .unwrap_or_else(|_| Actor::system())
}

/// One line of `protocol.jsonl`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub when: String,
    pub role: String,
    #[serde(default)]
    pub who: String,
    pub what: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vars: Option<Value>,
}

/// The protocol file and its last entries in memory.
pub struct Protocol {
    path: PathBuf,
    log: Mutex<Vec<Entry>>,
}

impl Protocol {
    /// Loads the last [`KEEP`] entries of `path`; bad lines are skipped.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut log: Vec<Entry> = text
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        if log.len() > KEEP {
            log.drain(..log.len() - KEEP);
        }
        Self {
            path,
            log: Mutex::new(log),
        }
    }

    /// Adds an entry (see [`log`]). Errors while writing stop nothing.
    pub fn add(
        &self,
        actor: &Actor,
        what: &str,
        item: &str,
        id: Option<&str>,
        vars: Option<Value>,
        merge: bool,
    ) {
        self.add_at(
            Local::now().fixed_offset(),
            actor,
            what,
            item,
            id,
            vars,
            merge,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn add_at(
        &self,
        now: DateTime<FixedOffset>,
        actor: &Actor,
        what: &str,
        item: &str,
        id: Option<&str>,
        vars: Option<Value>,
        merge: bool,
    ) {
        let item: String = item.chars().take(120).collect();
        let e = Entry {
            when: now.format("%Y-%m-%dT%H:%M:%S%:z").to_string(),
            role: actor.role.to_string(),
            who: actor.who.clone(),
            what: what.to_string(),
            item: (!item.is_empty()).then_some(item),
            id: id.map(str::to_string),
            vars: vars.filter(|v| v.as_object().is_none_or(|o| !o.is_empty())),
        };
        let mut log = self.log.lock().unwrap_or_else(|e| e.into_inner());
        let same = merge
            && log.last().is_some_and(|last| {
                last.what == e.what
                    && last.id == e.id
                    && last.role == e.role
                    && last.who == e.who
                    && DateTime::parse_from_rfc3339(&last.when)
                        .is_ok_and(|t| (now - t).num_seconds() < MERGE_SECS)
            });
        let rewrite = if same {
            *log.last_mut().expect("checked") = e.clone();
            true
        } else {
            log.push(e.clone());
            if log.len() > KEEP + 200 {
                let cut = log.len() - KEEP;
                log.drain(..cut);
                true
            } else {
                false
            }
        };
        let result = if rewrite {
            write_all(&self.path, &log)
        } else {
            append(&self.path, &e)
        };
        if let Err(err) = result {
            tracing::warn!("Protocol: {}", err);
        }
    }

    /// `{entries: [newest first], keep}` for `GET /api/protocol`.
    pub fn entries(&self) -> Value {
        let log = self.log.lock().unwrap_or_else(|e| e.into_inner());
        let entries: Vec<&Entry> = log.iter().rev().collect();
        serde_json::json!({ "entries": entries, "keep": KEEP })
    }
}

fn line(e: &Entry) -> String {
    serde_json::to_string(e).unwrap_or_default() + "\n"
}

fn append(path: &Path, e: &Entry) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    f.write_all(line(e).as_bytes())
}

fn write_all(path: &Path, log: &[Entry]) -> std::io::Result<()> {
    let tmp = path.with_extension("jsonl.tmp");
    let text: String = log.iter().map(line).collect();
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

static GLOBAL: OnceLock<Protocol> = OnceLock::new();

/// Opens `protocol.jsonl` in `dir` (once, at the start of the server).
pub fn init(dir: &Path) {
    let _ = GLOBAL.set(Protocol::open(dir.join("protocol.jsonl")));
}

/// Entry by the one who acts now. Without [`init`] (tests) nothing happens.
pub fn log(what: &str, item: &str) {
    log_with(what, item, None, None, false);
}

/// Entry with an id (for merging), values and merge (see [`MERGE_SECS`]).
pub fn log_with(what: &str, item: &str, id: Option<&str>, vars: Option<Value>, merge: bool) {
    if let Some(p) = GLOBAL.get() {
        p.add(&actor(), what, item, id, vars, merge);
    }
}

/// All entries, oldest first (for `GET /api/internal/protocol`).
pub fn snapshot() -> Vec<Entry> {
    GLOBAL
        .get()
        .map(|p| p.log.lock().unwrap_or_else(|e| e.into_inner()).clone())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Protocol for the Smart hub (contract api 1, "Protokoll lesen")
// ---------------------------------------------------------------------------

/// German sentence and action key of a code, as the interface shows it
/// (`log.<what>` in texts.de.js), plus the level. Unknown codes stay as they
/// are. Values that may hold a typed name or an address (failed sign-ins)
/// are left out on purpose.
fn hub_text(what: &str, vars: Option<&Value>) -> (String, &'static str, &'static str) {
    let n = vars
        .and_then(|v| v.get("n"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let (text, key, level) = match what {
        "runStart" => ("Face-Timelapse gestartet".to_string(), "job", "info"),
        "runCancel" => ("Face-Timelapse abgebrochen".to_string(), "job", "info"),
        "videoMake" => ("Video erstellt".to_string(), "create", "info"),
        "folderDelete" => ("Face-Timelapse gelöscht".to_string(), "delete", "info"),
        "folderDeleteAll" => (format!("{n} Face-Timelapses gelöscht"), "delete", "info"),
        "titleImageAdd" => (
            "Bild für Vorspann/Abspann hochgeladen".to_string(),
            "upload",
            "info",
        ),
        "musicAdd" => ("Musik hochgeladen".to_string(), "upload", "info"),
        "settingsEdit" => ("Einstellungen geändert".to_string(), "settings", "info"),
        "standardSet" => (
            "Standard für neue Face-Timelapses geändert".to_string(),
            "settings",
            "info",
        ),
        "standardReset" => (
            "Standard auf Werkseinstellung zurückgesetzt".to_string(),
            "settings",
            "info",
        ),
        "linkNew" => ("Link erstellt".to_string(), "share", "info"),
        "linkEdit" => ("Link geändert".to_string(), "share", "info"),
        "linkDelete" => ("Link gelöscht".to_string(), "delete", "info"),
        "linkView" => ("Link aufgerufen".to_string(), "view", "info"),
        "likeOn" => ("Like gesetzt".to_string(), "like", "info"),
        "likeOff" => ("Like zurückgenommen".to_string(), "like", "info"),
        "linkUnlock" => ("Link mit Passwort geöffnet".to_string(), "view", "info"),
        "linkPwWrong" => ("Falsches Passwort für Link".to_string(), "view", "warn"),
        "login" => ("Angemeldet".to_string(), "login", "info"),
        "loginFail" => ("Anmeldung fehlgeschlagen".to_string(), "login", "warn"),
        "loginFailBlock" => ("Anmeldung gesperrt".to_string(), "login", "warn"),
        "logout" => ("Abgemeldet".to_string(), "login", "info"),
        other => (other.to_string(), "", "info"),
    };
    (text, key, level)
}

/// `who` in the hub: the name in the app, else `Smart Albums`, `Gast` or
/// `System`.
fn hub_who(e: &Entry) -> String {
    match e.role.as_str() {
        "smart" => "Smart Albums".to_string(),
        "visitor" => "Gast".to_string(),
        _ if !e.who.trim().is_empty() => e.who.clone(),
        _ => "System".to_string(),
    }
}

/// One protocol entry for the hub. The item (a timelapse, link title, file
/// name in the app) is scrubbed of paths and addresses; ids (link codes) and
/// values never go out.
pub fn hub_entry(e: &Entry) -> Value {
    let (text, key, level) = hub_text(&e.what, e.vars.as_ref());
    let item = e
        .item
        .as_deref()
        .map(crate::web::jobs::scrub)
        .filter(|s| !s.is_empty());
    let what = match &item {
        Some(i) => format!("{text}: {i}"),
        None => text,
    };
    let mut v = serde_json::json!({
        "when": e.when,
        "who": hub_who(e),
        "what": what,
        "level": level,
    });
    if !key.is_empty() {
        v["key"] = key.into();
    }
    if e.what == "runStart" {
        if let Some(i) = item {
            v["person"] = i.into();
        }
    }
    v
}

/// The end of a run from `job-runs.jsonl` for the hub (done or failed;
/// cancelled runs are already in the protocol as `runCancel`).
pub fn hub_run(run: &Value) -> Option<Value> {
    let ok = run["ok"].as_bool()?;
    let summary = run["summary"].as_str().unwrap_or_default();
    let errors: Vec<&str> = run["errors"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if !ok && errors.is_empty() {
        return None;
    }
    let what = if ok {
        format!("Fertig: {summary}")
    } else {
        format!("{summary} – {}", errors[0])
    };
    Some(serde_json::json!({
        "when": run["end"].as_str()?,
        "who": "System",
        "what": what,
        "level": if ok { "info" } else { "error" },
        "key": "job",
    }))
}

/// Entries for the hub, newest first: the protocol and the run ends, only
/// those strictly after `since`, at most `n`.
pub fn hub_entries(
    log: &[Entry],
    runs: &[Value],
    n: usize,
    since: Option<DateTime<FixedOffset>>,
) -> Vec<Value> {
    let mut all: Vec<(DateTime<FixedOffset>, Value)> = log
        .iter()
        .map(hub_entry)
        .chain(runs.iter().filter_map(hub_run))
        .filter_map(|v| {
            let t = DateTime::parse_from_rfc3339(v["when"].as_str()?).ok()?;
            Some((t, v))
        })
        .filter(|(t, _)| since.is_none_or(|s| *t > s))
        .collect();
    // Stable: at the same second the later line stays first
    all.reverse();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter().take(n).map(|(_, v)| v).collect()
}

/// `GET /api/protocol` (behind the login like every API).
pub async fn get_protocol() -> axum::Json<Value> {
    axum::Json(
        GLOBAL
            .get()
            .map(Protocol::entries)
            .unwrap_or_else(|| serde_json::json!({ "entries": [], "keep": KEEP })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(min: u32) -> DateTime<FixedOffset> {
        FixedOffset::east_opt(3600)
            .unwrap()
            .with_ymd_and_hms(2026, 11, 25, 10, min, 0)
            .unwrap()
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ft-protocol-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("protocol.jsonl")
    }

    #[test]
    fn writes_and_loads_again() {
        let path = tmp("load");
        let p = Protocol::open(&path);
        let roger = Actor::new("admin", "Roger");
        p.add_at(at(0), &roger, "runStart", "Anna", None, None, false);
        p.add_at(
            at(1),
            &Actor::system(),
            "runDone",
            "Anna",
            None,
            Some(serde_json::json!({})),
            false,
        );
        let again = Protocol::open(&path);
        let v = again.entries();
        assert_eq!(v["keep"], KEEP);
        let list = v["entries"].as_array().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["what"], "runDone"); // newest first
        assert_eq!(list[0]["role"], "system");
        assert!(list[0].get("vars").is_none()); // empty values are left out
        assert_eq!(list[1]["who"], "Roger");
        assert_eq!(list[1]["when"], "2026-11-25T10:00:00+01:00");
    }

    #[test]
    fn merges_within_ten_minutes() {
        let path = tmp("merge");
        let p = Protocol::open(&path);
        let roger = Actor::new("admin", "Roger");
        p.add_at(at(0), &roger, "settingsEdit", "", Some("cfg"), None, true);
        p.add_at(at(5), &roger, "settingsEdit", "", Some("cfg"), None, true);
        assert_eq!(p.entries()["entries"].as_array().unwrap().len(), 1);
        // Another one, or later than 10 minutes: a new entry
        p.add_at(
            at(6),
            &Actor::new("admin", "Anna"),
            "settingsEdit",
            "",
            Some("cfg"),
            None,
            true,
        );
        p.add_at(
            at(20),
            &Actor::new("admin", "Anna"),
            "settingsEdit",
            "",
            Some("cfg"),
            None,
            true,
        );
        let list = p.entries()["entries"].as_array().unwrap().clone();
        assert_eq!(list.len(), 3);
        assert_eq!(list[2]["when"], "2026-11-25T10:05:00+01:00");
        // The file holds the same as memory
        assert_eq!(
            Protocol::open(&path).entries()["entries"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
    }

    #[test]
    fn keeps_the_last_entries() {
        let path = tmp("keep");
        let p = Protocol::open(&path);
        for i in 0..(KEEP + 201) {
            p.add_at(
                at(0),
                &Actor::system(),
                "x",
                &i.to_string(),
                None,
                None,
                false,
            );
        }
        let v = p.entries();
        let list = v["entries"].as_array().unwrap();
        assert_eq!(list.len(), KEEP);
        assert_eq!(list[0]["item"], (KEEP + 200).to_string());
        assert_eq!(
            Protocol::open(&path).entries()["entries"]
                .as_array()
                .unwrap()
                .len(),
            KEEP
        );
    }

    #[test]
    fn cuts_long_names_and_items() {
        let a = Actor::new("admin", "x".repeat(100));
        assert_eq!(a.who.chars().count(), 80);
        let p = Protocol::open(tmp("cut"));
        p.add_at(at(0), &a, "x", &"y".repeat(200), None, None, false);
        assert_eq!(
            p.entries()["entries"][0]["item"].as_str().unwrap().len(),
            120
        );
    }

    #[tokio::test]
    async fn actor_per_request() {
        assert_eq!(actor(), Actor::system());
        let a = with_actor(Actor::new("visitor", ""), async { actor() }).await;
        assert_eq!(a.role, "visitor");
    }

    fn entry(when: &str, role: &str, who: &str, what: &str, item: Option<&str>) -> Entry {
        Entry {
            when: when.into(),
            role: role.into(),
            who: who.into(),
            what: what.into(),
            item: item.map(str::to_string),
            id: Some("SeCrEtToKeN123".into()),
            vars: None,
        }
    }

    #[test]
    fn hub_entry_is_a_german_sentence_without_secrets() {
        let e = entry(
            "2026-12-04T10:00:00+01:00",
            "admin",
            "Roger",
            "runStart",
            Some("Anna"),
        );
        let v = hub_entry(&e);
        assert_eq!(v["what"], "Face-Timelapse gestartet: Anna");
        assert_eq!(v["who"], "Roger");
        assert_eq!(v["key"], "job");
        assert_eq!(v["level"], "info");
        assert_eq!(v["person"], "Anna");
        // Guests, Smart and the system get fixed names; link codes stay inside
        let guest = hub_entry(&entry(
            "2026-12-04T10:00:00+01:00",
            "visitor",
            "",
            "likeOn",
            Some("Ferien"),
        ));
        assert_eq!(guest["who"], "Gast");
        assert_eq!(guest["what"], "Like gesetzt: Ferien");
        let smart = hub_entry(&entry(
            "2026-12-04T10:00:00+01:00",
            "smart",
            "Smart Albums",
            "runCancel",
            None,
        ));
        assert_eq!(smart["who"], "Smart Albums");
        assert_eq!(smart["what"], "Face-Timelapse abgebrochen");
        let sys = hub_entry(&entry("2026-12-04T10:00:00+01:00", "system", "", "x", None));
        assert_eq!(sys["who"], "System");
        // A failed sign-in names neither the typed name nor the address
        let mut fail = entry("2026-12-04T10:00:00+01:00", "system", "", "loginFail", None);
        fail.vars = Some(serde_json::json!({ "user": "max@example.org", "ip": "203.0.113.9" }));
        let v = hub_entry(&fail);
        assert_eq!(v["what"], "Anmeldung fehlgeschlagen");
        assert_eq!(v["level"], "warn");
        let text = serde_json::to_string(&[v, hub_entry(&e), guest]).unwrap();
        for secret in ["SeCrEtToKeN123", "max@example.org", "203.0.113"] {
            assert!(!text.contains(secret), "{secret} went out");
        }
        // Paths and addresses in an item are scrubbed
        let odd = hub_entry(&entry(
            "2026-12-04T10:00:00+01:00",
            "admin",
            "R",
            "musicAdd",
            Some("a /srv/x.mp3 10.0.0.1"),
        ));
        assert_eq!(odd["what"], "Musik hochgeladen: a … …");
        let all = hub_entry(&Entry {
            vars: Some(serde_json::json!({ "n": 3 })),
            ..entry(
                "2026-12-04T10:00:00+01:00",
                "admin",
                "R",
                "folderDeleteAll",
                None,
            )
        });
        assert_eq!(all["what"], "3 Face-Timelapses gelöscht");
    }

    #[test]
    fn hub_runs_give_done_and_failed_but_not_cancelled() {
        let done = serde_json::json!({"end": "2026-12-04T10:05:00+01:00", "ok": true,
            "summary": "Timelapse Anna: 120 Fotos, Video 30 s", "errors": []});
        let v = hub_run(&done).unwrap();
        assert_eq!(v["what"], "Fertig: Timelapse Anna: 120 Fotos, Video 30 s");
        assert_eq!(
            (v["who"].as_str(), v["level"].as_str(), v["key"].as_str()),
            (Some("System"), Some("info"), Some("job"))
        );
        let failed = serde_json::json!({"end": "2026-12-04T10:05:00+01:00", "ok": false,
            "summary": "Timelapse Anna: Fehler", "errors": ["Immich nicht erreichbar"]});
        let v = hub_run(&failed).unwrap();
        assert_eq!(
            v["what"],
            "Timelapse Anna: Fehler – Immich nicht erreichbar"
        );
        assert_eq!(v["level"], "error");
        let cancelled = serde_json::json!({"end": "2026-12-04T10:05:00+01:00", "ok": false,
            "summary": "Timelapse Anna: abgebrochen", "errors": []});
        assert!(hub_run(&cancelled).is_none());
    }

    #[test]
    fn hub_entries_newest_first_with_since_and_n() {
        let log = vec![
            entry(
                "2026-12-04T10:00:00+01:00",
                "admin",
                "R",
                "runStart",
                Some("Anna"),
            ),
            entry(
                "2026-12-04T10:10:00+01:00",
                "admin",
                "R",
                "linkNew",
                Some("Ferien"),
            ),
            entry("kaputt", "admin", "R", "login", None),
        ];
        let runs = vec![
            serde_json::json!({"end": "2026-12-04T09:05:00Z", "ok": true,
            "summary": "Timelapse Anna: 3 Fotos", "errors": []}),
        ];
        let all = hub_entries(&log, &runs, 200, None);
        let whats: Vec<&str> = all.iter().map(|v| v["what"].as_str().unwrap()).collect();
        assert_eq!(
            whats,
            [
                "Link erstellt: Ferien",
                "Fertig: Timelapse Anna: 3 Fotos",
                "Face-Timelapse gestartet: Anna"
            ]
        );
        assert_eq!(hub_entries(&log, &runs, 1, None).len(), 1);
        // since is strict, also across time zones (09:05Z = 10:05+01:00)
        let since = DateTime::parse_from_rfc3339("2026-12-04T09:05:00Z").unwrap();
        let after = hub_entries(&log, &runs, 200, Some(since));
        assert_eq!(after.len(), 1);
        assert_eq!(after[0]["what"], "Link erstellt: Ferien");
    }
}
