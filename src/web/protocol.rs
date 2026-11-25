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
}
