//! Family of the Immich add-on services (design decision 21 of 16.11.2026):
//! register and family login. Rebuilt 1:1 from Mosaik 0.4.25
//! (`immich-mosaik/app/family.py`).
//!
//! Register: one file `family.json` (`FAMILY_FILE`, default
//! `/family/family.json`), mounted read-only into every container. A list of
//! `{"id", "name", "claim", "url", "new_path", "enabled"}` (`claim`: the English
//! brand line, optional, design decision 41). Missing or broken file: no
//! switcher, no error. Invalid entries are skipped one by one. The file is
//! read again on every request.
//!
//! Family login: after the login every service also sets the cookie
//! `family_session` on the parent domain (`FAMILY_COOKIE_DOMAIN`). Value:
//!
//! ```text
//! v1.<user, URL-encoded>.<expiry in Unix seconds>.<HMAC-SHA256 hex>
//! ```
//!
//! The signature is HMAC-SHA256 with the key `FAMILY_SECRET` (UTF-8) over
//! `v1.<user>.<expiry>`, i.e. everything before the last dot. Every service
//! with the same `FAMILY_SECRET` accepts the cookie. `FAMILY_SSO=off` or a
//! missing or short `FAMILY_SECRET` (< 16 characters) turns the family login
//! off for this service.
//!
//! Family settings (design decision 44): `family-settings.json` in
//! `FAMILY_STATE_DIR` (default `/family-state`), written only by Smart Albums,
//! `{"version":1,"openMode":"same"|"tab"|"window"}`. Rebuilt from
//! `FamilySettings` in Mosaik (`docs/family-settings.md`): read only when
//! mtime, size or inode changed; a missing, broken or foreign file or an
//! unknown value means `same`. This service never writes the file.

use axum::{extract::State, http::HeaderMap, response::IntoResponse, Json};
use hmac::{Hmac, Mac};
use serde::Serialize;
use serde_json::Value;
use sha2::Sha256;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use subtle::ConstantTimeEq;

/// Name of the family cookie.
pub const COOKIE: &str = "family_session";
const VERSION: &str = "v1";
/// Shortest `FAMILY_SECRET` that turns the family login on.
const MIN_SECRET: usize = 16;
/// Own id of this service in the register.
pub const OWN_ID: &str = "timelapse";

// ---------- Register ----------

/// One active service of the family.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Service {
    pub id: String,
    pub name: String,
    /// English brand line under the name; `None` = the page uses its own value
    pub claim: Option<String>,
    pub url: String,
    pub new_path: String,
    /// Running version (design decision 53): own from Cargo.toml, others from
    /// their `GET /health`; missing while unknown
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// `ok` or `down` (design decision 65), from the same `/health` call;
    /// missing while the first check runs
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<&'static str>,
}

/// `^[a-z0-9][a-z0-9-]{0,31}$`
fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 32
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// `^https?://[^/\s]+`
fn valid_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    rest.and_then(|r| r.chars().next())
        .is_some_and(|c| c != '/' && !c.is_whitespace())
}

/// A valid entry or `None`.
fn entry(raw: &Value) -> Option<Service> {
    let obj = raw.as_object()?;
    let id = obj.get("id")?.as_str()?;
    let name = obj.get("name")?.as_str()?.trim();
    let url = obj.get("url")?.as_str()?;
    let new_path = match obj.get("new_path") {
        None => "/",
        Some(v) => v.as_str()?,
    };
    if !valid_id(id) || name.is_empty() || !valid_url(url) {
        return None;
    }
    if !new_path.starts_with('/') || new_path.starts_with("//") {
        return None;
    }
    if !matches!(obj.get("enabled"), None | Some(Value::Bool(true))) {
        return None;
    }
    let claim = obj
        .get("claim")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(|c| c.chars().take(120).collect());
    Some(Service {
        id: id.to_string(),
        name: name.to_string(),
        claim,
        url: url.trim_end_matches('/').to_string(),
        new_path: new_path.to_string(),
        version: None,
        status: None,
    })
}

/// The active services from the text of `family.json`, in file order.
/// Broken: empty list. `{"services": [...]}` is accepted too.
pub fn parse_register(text: &[u8]) -> Vec<Service> {
    let Ok(mut data) = serde_json::from_slice::<Value>(text) else {
        return Vec::new();
    };
    if let Value::Object(mut obj) = data {
        data = obj.remove("services").unwrap_or(Value::Null);
    }
    let Value::Array(list) = data else {
        return Vec::new();
    };
    let mut out: Vec<Service> = Vec::new();
    for s in list.iter().filter_map(entry) {
        if !out.iter().any(|o| o.id == s.id) {
            out.push(s);
        }
    }
    out
}

// ---------- Family settings ----------

/// File of the family settings in `FAMILY_STATE_DIR`.
pub const SETTINGS_FILE: &str = "family-settings.json";
const SETTINGS_VERSION: u64 = 1;
/// Ways to open another service; the first is the default.
pub const OPEN_MODES: [&str; 3] = ["same", "tab", "window"];

/// `openMode` from the file content, `None` if it is unreadable or has
/// another version. An unknown or missing `openMode` is `same`.
pub fn parse_settings(raw: &[u8]) -> Option<&'static str> {
    let data: Value = serde_json::from_slice(raw).ok()?;
    let obj = data.as_object()?;
    if obj.get("version").and_then(Value::as_u64) != Some(SETTINGS_VERSION) {
        return None;
    }
    let mode = obj.get("openMode").and_then(Value::as_str).unwrap_or("");
    Some(
        OPEN_MODES
            .iter()
            .find(|m| **m == mode)
            .copied()
            .unwrap_or(OPEN_MODES[0]),
    )
}

/// What identifies one state of the file: mtime, size, inode.
type Stamp = (Option<SystemTime>, u64, u64);

/// Reads `family-settings.json`; never fails.
pub struct FamilySettings {
    pub path: Option<PathBuf>,
    cache: Mutex<Option<(Stamp, &'static str)>>,
    warned: AtomicBool,
}

impl FamilySettings {
    /// Settings in `dir`; an empty `dir` always gives the default.
    pub fn new(dir: &str) -> Self {
        Self {
            path: (!dir.is_empty()).then(|| PathBuf::from(dir).join(SETTINGS_FILE)),
            cache: Mutex::new(None),
            warned: AtomicBool::new(false),
        }
    }

    /// `FAMILY_STATE_DIR` (default `/family-state`), as for the login lock.
    pub fn from_env() -> Self {
        Self::new(
            &std::env::var("FAMILY_STATE_DIR").unwrap_or_else(|_| "/family-state".to_string()),
        )
    }

    /// `same`, `tab` or `window`.
    pub fn open_mode(&self) -> &'static str {
        let Some(path) = &self.path else {
            return OPEN_MODES[0];
        };
        let Ok(meta) = std::fs::metadata(path) else {
            return OPEN_MODES[0]; // file or mount missing
        };
        let stamp: Stamp = (meta.modified().ok(), meta.len(), inode(&meta));
        if let Some((s, mode)) = *self.cache.lock().unwrap_or_else(|e| e.into_inner()) {
            if s == stamp {
                return mode;
            }
        }
        let Ok(raw) = std::fs::read(path) else {
            return OPEN_MODES[0];
        };
        let mode = parse_settings(&raw).unwrap_or_else(|| {
            if !self.warned.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    "Family settings: {} is unreadable, using the default",
                    path.display()
                );
            }
            OPEN_MODES[0]
        });
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some((stamp, mode));
        mode
    }
}

#[cfg(unix)]
fn inode(meta: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.ino()
}

#[cfg(not(unix))]
fn inode(_meta: &std::fs::Metadata) -> u64 {
    0
}

/// Answer of `GET /api/family`.
#[derive(Debug, Serialize)]
pub struct View {
    #[serde(rename = "self")]
    pub own: String,
    pub services: Vec<Service>,
    /// How the panel "Other services" opens a service (design decision 44).
    #[serde(rename = "openMode")]
    pub open_mode: &'static str,
    /// A `/health` call is still running: the panel may load once more
    #[serde(rename = "versionsPending", skip_serializing_if = "std::ops::Not::not")]
    pub versions_pending: bool,
}

/// The register file, the own id and the family settings.
pub struct Register {
    pub path: PathBuf,
    pub own_id: String,
    pub settings: FamilySettings,
    /// Versions and status of the other services; `None` = none (tests)
    pub versions: Option<Arc<Versions>>,
}

impl Register {
    /// Without family settings (always `same`).
    pub fn new(path: impl Into<PathBuf>, own_id: impl Into<String>) -> Arc<Self> {
        Self::with_settings(path, own_id, FamilySettings::new(""))
    }

    pub fn with_settings(
        path: impl Into<PathBuf>,
        own_id: impl Into<String>,
        settings: FamilySettings,
    ) -> Arc<Self> {
        Arc::new(Self {
            path: path.into(),
            own_id: own_id.into(),
            settings,
            versions: None,
        })
    }

    /// With versions and status of the other services (decisions 53 and 65).
    pub fn with_versions(mut self: Arc<Self>, versions: Arc<Versions>) -> Arc<Self> {
        if let Some(r) = Arc::get_mut(&mut self) {
            r.versions = Some(versions);
        }
        self
    }

    /// `FAMILY_FILE` (default `/family/family.json`) and `FAMILY_ID` (default
    /// `timelapse`).
    pub fn from_env() -> Arc<Self> {
        let path = std::env::var("FAMILY_FILE")
            .ok()
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| "/family/family.json".to_string());
        let own_id = std::env::var("FAMILY_ID")
            .ok()
            .filter(|i| !i.is_empty())
            .unwrap_or_else(|| OWN_ID.to_string());
        Self::with_settings(path, own_id.trim(), FamilySettings::from_env())
            .with_versions(Versions::new(fetch_health))
    }

    /// Address of this app from the register (also when disabled there).
    pub fn own_url(&self) -> Option<String> {
        std::fs::read(&self.path)
            .map(|t| parse_register(&t))
            .unwrap_or_default()
            .into_iter()
            .find(|s| s.id == self.own_id)
            .map(|s| s.url)
    }

    /// No switcher if no service other than this one is active.
    pub fn view(&self) -> View {
        let mut services = std::fs::read(&self.path)
            .map(|t| parse_register(&t))
            .unwrap_or_default();
        if !services.iter().any(|s| s.id != self.own_id) {
            services.clear();
        }
        View {
            own: self.own_id.clone(),
            services,
            open_mode: self.settings.open_mode(),
            versions_pending: false,
        }
    }

    /// Adds version and status per service (decisions 53 and 65): this app
    /// always `ok` with its own version, the others as far as known.
    /// Never waits; must run inside the Tokio runtime.
    pub fn with_status(&self, mut view: View) -> View {
        let others: Vec<String> = view
            .services
            .iter()
            .filter(|s| s.id != self.own_id)
            .map(|s| s.url.clone())
            .collect();
        let (known, pending) = match &self.versions {
            Some(v) if !others.is_empty() => v.get(&others),
            _ => (HashMap::new(), false),
        };
        for s in &mut view.services {
            if s.id == self.own_id {
                s.version = Some(env!("CARGO_PKG_VERSION").to_string());
                s.status = Some("ok");
            } else if let Some(p) = known.get(&s.url) {
                s.version = p.version.clone();
                s.status = Some(if p.ok { "ok" } else { "down" });
            }
        }
        view.versions_pending = pending;
        view
    }
}

// ---------- Versions and status of the other services (decisions 53 and 65) ----------

/// Time per `/health` call.
const VERSION_TIMEOUT: Duration = Duration::from_millis(1500);
/// Time an answer stays in memory.
const VERSION_TTL: Duration = Duration::from_secs(60);

/// Answer of one `GET <url>/health`.
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    /// Answered with 200
    pub ok: bool,
    /// `version` from the answer, when it looks like one
    pub version: Option<String>,
}

pub type FetchFuture = Pin<Box<dyn Future<Output = Probe> + Send>>;
type Fetch = Arc<dyn Fn(String) -> FetchFuture + Send + Sync>;

/// `^[0-9A-Za-z][0-9A-Za-z.+-]{0,31}$` (as `VERSION_RE` in Mosaik).
fn valid_version(v: &str) -> bool {
    let mut chars = v.chars();
    v.len() <= 32
        && chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'))
}

/// Version from a `/health` body (`{"ok": true, "version": "x.y.z"}`).
fn version_of(data: &Value) -> Option<String> {
    let v = data.get("version")?.as_str()?.trim();
    valid_version(v).then(|| v.to_string())
}

/// Answer from the body of a 200 (as `fetch_health` in Mosaik): reachable
/// means valid JSON, also without `version`; read at most 4096 bytes.
fn probe_of(body: &[u8]) -> Probe {
    match serde_json::from_slice::<Value>(&body[..body.len().min(4096)]) {
        Ok(data) => Probe {
            ok: true,
            version: version_of(&data),
        },
        Err(_) => Probe {
            ok: false,
            version: None,
        },
    }
}

/// `GET <url>/health`: `ok` on 200 with valid JSON, the version when there
/// is one. Never fails.
pub fn fetch_health(url: String) -> FetchFuture {
    Box::pin(async move {
        let down = Probe {
            ok: false,
            version: None,
        };
        let Ok(client) = reqwest::Client::builder().timeout(VERSION_TIMEOUT).build() else {
            return down;
        };
        let res = client
            .get(format!("{}/health", url))
            .header("Accept", "application/json")
            .header("User-Agent", "immich-family")
            .send()
            .await;
        let Ok(res) = res else { return down };
        if res.status() != reqwest::StatusCode::OK {
            return down;
        }
        match res.bytes().await {
            Ok(body) => probe_of(&body),
            Err(_) => down,
        }
    })
}

/// Answers per address, `VERSION_TTL` in memory (as `Versions` in Mosaik).
/// `get()` never waits: what is missing or old is fetched in the background,
/// all in parallel; until then the old answer counts, if there is one.
pub struct Versions {
    fetch: Fetch,
    ttl: Duration,
    state: Mutex<VersionState>,
}

#[derive(Default)]
struct VersionState {
    cache: HashMap<String, (Instant, Probe)>,
    running: HashSet<String>,
}

impl Versions {
    pub fn new(fetch: impl Fn(String) -> FetchFuture + Send + Sync + 'static) -> Arc<Self> {
        Self::with_ttl(fetch, VERSION_TTL)
    }

    pub fn with_ttl(
        fetch: impl Fn(String) -> FetchFuture + Send + Sync + 'static,
        ttl: Duration,
    ) -> Arc<Self> {
        Arc::new(Self {
            fetch: Arc::new(fetch),
            ttl,
            state: Mutex::new(VersionState::default()),
        })
    }

    /// (`url -> answer` for the known ones, whether a call is still running
    /// for one of the addresses).
    pub fn get(self: &Arc<Self>, urls: &[String]) -> (HashMap<String, Probe>, bool) {
        let now = Instant::now();
        let mut known = HashMap::new();
        let mut start = Vec::new();
        let pending = {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            for url in urls {
                let hit = st.cache.get(url).cloned();
                let old = hit
                    .as_ref()
                    .is_none_or(|(at, _)| now.duration_since(*at) >= self.ttl);
                if let Some((_, probe)) = hit {
                    known.insert(url.clone(), probe);
                }
                if old && !st.running.contains(url) {
                    st.running.insert(url.clone());
                    start.push(url.clone());
                }
            }
            urls.iter().any(|u| st.running.contains(u))
        };
        for url in start {
            let me = self.clone();
            tokio::spawn(async move {
                let probe = (me.fetch)(url.clone()).await;
                let mut st = me.state.lock().unwrap_or_else(|e| e.into_inner());
                st.cache.insert(url.clone(), (Instant::now(), probe));
                st.running.remove(&url);
            });
        }
        (known, pending)
    }
}

/// `GET /api/family` (behind the login like every API).
pub async fn get_family(State(register): State<Arc<Register>>) -> impl IntoResponse {
    let r = register.clone();
    let view = tokio::task::spawn_blocking(move || r.view())
        .await
        .unwrap_or(View {
            own: register.own_id.clone(),
            services: Vec::new(),
            open_mode: OPEN_MODES[0],
            versions_pending: false,
        });
    Json(register.with_status(view))
}

/// Route of the family switcher, with its own state.
pub fn routes(register: Arc<Register>) -> axum::Router {
    axum::Router::new()
        .route("/api/family", axum::routing::get(get_family))
        .with_state(register)
}

// ---------- Family login ----------

fn sign(secret: &[u8], payload: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("HMAC takes any key length");
    mac.update(payload.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect()
}

/// The family cookie: secret, domain and on/off.
pub struct FamilyLogin {
    pub enabled: bool,
    secret: Vec<u8>,
    domain: String,
}

impl FamilyLogin {
    pub fn new(secret: &str, domain: &str, sso: bool) -> Self {
        let secret = secret.trim();
        let enabled = sso && secret.chars().count() >= MIN_SECRET;
        Self {
            enabled,
            secret: if enabled {
                secret.as_bytes().to_vec()
            } else {
                Vec::new()
            },
            domain: domain.trim().to_string(),
        }
    }

    /// Off: no cookie is set, read or cleared.
    pub fn off() -> Self {
        Self::new("", "", false)
    }

    /// `FAMILY_SECRET`, `FAMILY_COOKIE_DOMAIN`, `FAMILY_SSO` (off with
    /// off/0/false/no/aus).
    pub fn from_env() -> Self {
        let sso = std::env::var("FAMILY_SSO")
            .ok()
            .map(|v| v.trim().to_lowercase())
            .filter(|v| !v.is_empty())
            .is_none_or(|v| !matches!(v.as_str(), "off" | "0" | "false" | "no" | "aus"));
        Self::new(
            &std::env::var("FAMILY_SECRET").unwrap_or_default(),
            &std::env::var("FAMILY_COOKIE_DOMAIN").unwrap_or_default(),
            sso,
        )
    }

    /// Cookie value for `user`, valid until `now + days`.
    pub fn make_value(&self, user: &str, days: u64, now: u64) -> String {
        let expires = now + days * 86400;
        let payload = format!("{}.{}.{}", VERSION, urlencoding::encode(user), expires);
        let sig = sign(&self.secret, &payload);
        format!("{}.{}", payload, sig)
    }

    /// The user of a cookie value, else `None` (wrongly signed, expired, off).
    pub fn user_from_value(&self, value: &str, now: u64) -> Option<String> {
        if !self.enabled || value.matches('.').count() != 3 {
            return None;
        }
        let mut parts = value.split('.');
        let (version, quoted, expires, sig) =
            (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        if version != VERSION || expires.is_empty() || !expires.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let expected = sign(&self.secret, &format!("{}.{}.{}", version, quoted, expires));
        if !bool::from(sig.as_bytes().ct_eq(expected.as_bytes())) {
            return None;
        }
        // Like Python's int(expires) < time.time()
        match expires.parse::<u64>() {
            Ok(e) if e > now => {}
            _ => return None,
        }
        let user =
            String::from_utf8_lossy(&urlencoding::decode_binary(quoted.as_bytes())).into_owned();
        (!user.is_empty()).then_some(user)
    }

    /// The user of the first valid `family_session` cookie of the request.
    pub fn session_user(&self, headers: &HeaderMap, now: u64) -> Option<String> {
        if !self.enabled {
            return None;
        }
        headers
            .get_all(axum::http::header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|part| {
                let part = part.trim();
                let (name, val) = part.split_once('=').unwrap_or((part, ""));
                (name == COOKIE).then_some(val)
            })
            .find_map(|val| self.user_from_value(val, now))
    }

    /// The cookie domain if the request host lies under it, else "" (cookie
    /// only for this host).
    pub fn cookie_domain(&self, host: &str) -> String {
        let domain = self.domain.trim_start_matches('.').to_lowercase();
        let host = host.split(':').next().unwrap_or("").trim().to_lowercase();
        if !domain.is_empty() && (host == domain || host.ends_with(&format!(".{}", domain))) {
            format!(".{}", domain)
        } else {
            String::new()
        }
    }

    /// `Set-Cookie` for `family_session`; value "" with max_age 0 clears it.
    pub fn header(&self, value: &str, host: &str, https: bool, max_age: Option<u64>) -> String {
        let domain = self.cookie_domain(host);
        let mut parts = vec![format!("{}={}", COOKIE, value), "Path=/".to_string()];
        if !domain.is_empty() {
            parts.push(format!("Domain={}", domain));
        }
        parts.push("HttpOnly".to_string());
        parts.push("SameSite=Lax".to_string());
        if let Some(age) = max_age {
            parts.push(format!("Max-Age={}", age));
        }
        if https || !domain.is_empty() {
            parts.push("Secure".to_string());
        }
        parts.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "x-x-x-x-x-x-x-x-x-x-x-x-x-x-x-x";
    const NOW: u64 = 1_800_000_000;

    fn fam() -> FamilyLogin {
        FamilyLogin::new(SECRET, ".example.com", true)
    }

    fn write(name: &str, text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ft-family-{}-{}", std::process::id(), name));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("family.json");
        std::fs::write(&path, text).unwrap();
        path
    }

    fn ids(list: &[Service]) -> Vec<&str> {
        list.iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn settings_values() {
        for (raw, want) in [
            (r#"{"openMode":"same","version":1}"#, Some("same")),
            (r#"{"version":1,"openMode":"tab"}"#, Some("tab")),
            (
                r#"{"version":1,"openMode":"window","later":true}"#,
                Some("window"),
            ),
            (r#"{"version":1,"openMode":"popup"}"#, Some("same")),
            (r#"{"version":1,"openMode":2}"#, Some("same")),
            (r#"{"version":1}"#, Some("same")),
            (r#"{"version":2,"openMode":"tab"}"#, None),
            (r#"{"version":"1","openMode":"tab"}"#, None),
            (r#"{"version":1.5,"openMode":"tab"}"#, None),
            (r#"{"openMode":"tab"}"#, None),
            ("[1]", None),
            ("kaputt", None),
            ("", None),
        ] {
            assert_eq!(parse_settings(raw.as_bytes()), want, "{raw}");
        }
    }

    #[test]
    fn settings_file_cache_and_fallback() {
        let dir = std::env::temp_dir().join(format!("ft-famset-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(SETTINGS_FILE);
        let _ = std::fs::remove_file(&file);
        let set = FamilySettings::new(dir.to_str().unwrap());
        assert_eq!(set.open_mode(), "same"); // missing file
        assert_eq!(FamilySettings::new("").open_mode(), "same");
        assert_eq!(FamilySettings::new("/no/such/dir").open_mode(), "same");
        // Written like Smart: temp file, then rename (new inode)
        let put = |text: &str| {
            let tmp = dir.join("family-settings.json.1.ab.tmp");
            std::fs::write(&tmp, text).unwrap();
            std::fs::rename(&tmp, &file).unwrap();
        };
        put(r#"{"openMode":"tab","version":1}"#);
        assert_eq!(set.open_mode(), "tab");
        put(r#"{"openMode":"window","version":1}"#);
        assert_eq!(set.open_mode(), "window");
        put("kaputt");
        assert_eq!(set.open_mode(), "same");
        assert_eq!(set.open_mode(), "same"); // warned once, from the cache
        let reg = Register::with_settings(
            "/no/such/family.json",
            "timelapse",
            FamilySettings::new(dir.to_str().unwrap()),
        );
        put(r#"{"openMode":"tab","version":1}"#);
        let json = serde_json::to_value(reg.view()).unwrap();
        assert_eq!(json["openMode"], "tab");
        assert_eq!(json["self"], "timelapse");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_and_broken_file() {
        let reg = Register::new("/no/such/family.json", "timelapse");
        let v = reg.view();
        assert_eq!(v.own, "timelapse");
        assert!(v.services.is_empty());
        for raw in ["", "kaputt", "{}", "null", "42", r#"{"services": 1}"#] {
            assert!(parse_register(raw.as_bytes()).is_empty(), "{raw}");
        }
    }

    #[test]
    fn valid_disabled_and_invalid_entries() {
        let text = r#"[
          {"id":"mosaik","name":"Immich Mosaik","url":"https://mosaik.example.com/","new_path":"/","enabled":true},
          {"id":"collage","name":" Immich Collage ","claim":" Photo collages from your Immich library ","url":"https://collage.example.com"},
          {"id":"reels","name":"Immich Reels","url":"https://reels.example","enabled":false},
          {"id":"smart","name":"Smart","url":"https://smart.example","enabled":"yes"},
          {"id":"Bad","name":"x","url":"https://a.example"},
          {"id":"-bad","name":"x","url":"https://a.example"},
          {"id":"noname","name":" ","url":"https://a.example"},
          {"id":"nourl","name":"x","url":"ftp://a.example"},
          {"id":"slash","name":"x","url":"https:///a"},
          {"id":"path","name":"x","url":"https://a.example","new_path":"//evil"},
          {"id":"rel","name":"x","url":"https://a.example","new_path":"new"},
          {"id":"nullpath","name":"x","url":"https://a.example","new_path":null},
          "string",
          {"id":"mosaik","name":"Doppelt","url":"https://dup.example"},
          {"id":"timelapse","name":"Immich Face-Timelapse","url":"https://face-timelapse.example.com","new_path":"/"}
        ]"#;
        let list = parse_register(text.as_bytes());
        assert_eq!(ids(&list), ["mosaik", "collage", "timelapse"]);
        assert_eq!(
            list[1],
            Service {
                id: "collage".into(),
                name: "Immich Collage".into(),
                claim: Some("Photo collages from your Immich library".into()),
                url: "https://collage.example.com".into(),
                new_path: "/".into(),
                version: None,
                status: None,
            }
        );
        assert_eq!(list[0].url, "https://mosaik.example.com");
        assert_eq!(list[0].claim, None);
    }

    #[test]
    fn claim_missing_empty_or_not_text() {
        let text = r#"[
          {"id":"a","name":"A","url":"https://a.example","claim":"  "},
          {"id":"b","name":"B","url":"https://b.example","claim":42},
          {"id":"c","name":"C","url":"https://c.example","claim":"Share your moments"}
        ]"#;
        let list = parse_register(text.as_bytes());
        let claims: Vec<_> = list.iter().map(|s| s.claim.as_deref()).collect();
        assert_eq!(claims, [None, None, Some("Share your moments")]);
        let json = serde_json::to_value(&list[2]).unwrap();
        assert_eq!(json["claim"], "Share your moments");
    }

    #[test]
    fn services_object_and_only_self() {
        let path = write(
            "obj",
            r#"{"services":[{"id":"mosaik","name":"M","url":"https://m.example"},{"id":"timelapse","name":"T","url":"https://t.example"}]}"#,
        );
        let v = Register::new(&path, "timelapse").view();
        assert_eq!(ids(&v.services), ["mosaik", "timelapse"]);
        let json = serde_json::to_value(&v).unwrap();
        assert_eq!(json["self"], "timelapse");
        assert_eq!(json["services"][0]["new_path"], "/");

        let path = write(
            "self",
            r#"[{"id":"timelapse","name":"T","url":"https://t.example"}]"#,
        );
        assert!(Register::new(&path, "timelapse").view().services.is_empty());
    }

    #[test]
    fn probe_of_health_body() {
        let v = |b: &[u8]| probe_of(b).version;
        assert_eq!(
            v(br#"{"ok":true,"version":" 1.4.2-dev "}"#).as_deref(),
            Some("1.4.2-dev")
        );
        assert_eq!(v(br#"{"version":"<b>1</b>"}"#), None);
        assert_eq!(v(br#"{"version":"-1"}"#), None);
        assert_eq!(
            v(format!(r#"{{"version":"{}"}}"#, "1".repeat(33)).as_bytes()),
            None
        );
        assert!(valid_version("1.0.27+build.5"));
        // Reachable: valid JSON, also without version (decision 65)
        assert_eq!(
            probe_of(br#"{"ok":true}"#),
            Probe {
                ok: true,
                version: None
            }
        );
        assert!(probe_of(b"[1]").ok);
        assert!(!probe_of(b"not json").ok);
        assert!(!probe_of(b"").ok);
        assert!(!probe_of(format!(r#"{{"x":"{}"}}"#, "a".repeat(5000)).as_bytes()).ok);
    }

    fn fake(answers: Vec<(&'static str, Probe)>) -> Arc<Versions> {
        let answers: HashMap<String, Probe> = answers
            .into_iter()
            .map(|(u, p)| (u.to_string(), p))
            .collect();
        Versions::new(move |url: String| -> FetchFuture {
            let p = answers.get(&url).cloned().unwrap_or(Probe {
                ok: false,
                version: None,
            });
            Box::pin(async move { p })
        })
    }

    async fn settle(v: &Arc<Versions>, urls: &[String]) -> (HashMap<String, Probe>, bool) {
        for _ in 0..100 {
            let (known, pending) = v.get(urls);
            if !pending {
                return (known, pending);
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("versions never settled");
    }

    #[tokio::test]
    async fn versions_fetch_in_background() {
        let up = Probe {
            ok: true,
            version: Some("2.1.0".into()),
        };
        let v = fake(vec![("https://m.example", up.clone())]);
        let urls = vec![
            "https://m.example".to_string(),
            "https://x.example".to_string(),
        ];
        let (known, pending) = v.get(&urls);
        assert!(known.is_empty());
        assert!(pending);
        let (known, _) = settle(&v, &urls).await;
        assert_eq!(known["https://m.example"], up);
        assert!(!known["https://x.example"].ok);
    }

    #[tokio::test]
    async fn status_per_service() {
        let path = write(
            "status",
            r#"[{"id":"mosaik","name":"M","url":"https://m.example"},{"id":"timelapse","name":"T","url":"https://t.example"},{"id":"reels","name":"R","url":"https://r.example"}]"#,
        );
        let versions = fake(vec![(
            "https://m.example",
            Probe {
                ok: true,
                version: Some("2.1.0".into()),
            },
        )]);
        let reg = Register::new(&path, "timelapse").with_versions(versions.clone());

        // First call: others still unknown, this app already known
        let v = reg.with_status(reg.view());
        assert!(v.versions_pending);
        let json = serde_json::to_value(&v).unwrap();
        assert_eq!(json["versionsPending"], true);
        assert_eq!(json["services"][1]["status"], "ok");
        assert_eq!(json["services"][1]["version"], env!("CARGO_PKG_VERSION"));
        assert!(json["services"][0].get("status").is_none());
        assert!(json["services"][0].get("version").is_none());

        settle(
            &versions,
            &["https://m.example".into(), "https://r.example".into()],
        )
        .await;
        let json = serde_json::to_value(reg.with_status(reg.view())).unwrap();
        assert!(json.get("versionsPending").is_none());
        assert_eq!(json["services"][0]["status"], "ok");
        assert_eq!(json["services"][0]["version"], "2.1.0");
        assert_eq!(json["services"][2]["status"], "down");
        assert!(json["services"][2].get("version").is_none());
    }

    #[tokio::test]
    async fn status_without_register_or_versions() {
        let reg = Register::new("/no/such/family.json", "timelapse");
        let json = serde_json::to_value(reg.with_status(reg.view())).unwrap();
        assert_eq!(json["services"], serde_json::json!([]));
        assert!(json.get("versionsPending").is_none());
    }

    #[test]
    fn example_like_the_brand_source() {
        // Shape of docs/family.example.json in the brand source (Mosaik)
        let text = r#"[
          { "id": "mosaik", "name": "Immich Mosaik", "url": "https://mosaik.example.com", "new_path": "/", "enabled": true },
          { "id": "collage", "name": "Immich Collage", "url": "https://collage.example.com", "new_path": "/", "enabled": true },
          { "id": "timelapse", "name": "Immich Face-Timelapse", "url": "https://face-timelapse.example.com", "new_path": "/", "enabled": true },
          { "id": "reels", "name": "Immich Reels", "url": "https://reels.example.com", "new_path": "/", "enabled": true },
          { "id": "smart", "name": "Immich Smart Albums", "url": "https://smart.example.com", "new_path": "/", "enabled": true }
        ]"#;
        let list = parse_register(text.as_bytes());
        assert_eq!(
            ids(&list),
            ["mosaik", "collage", "timelapse", "reels", "smart"]
        );
    }

    #[test]
    fn cookie_valid_and_format() {
        let f = fam();
        let value = f.make_value("roger", 30, NOW);
        assert!(value.starts_with("v1.roger."));
        // Another service with the same secret (no domain) accepts it
        assert_eq!(
            FamilyLogin::new(SECRET, "", true).user_from_value(&value, NOW),
            Some("roger".into())
        );
        let odd = f.make_value("anna maria/ü", 1, NOW);
        assert_eq!(f.user_from_value(&odd, NOW), Some("anna maria/ü".into()));

        // Built by hand as documented: hmac-sha256 hex over everything before the last dot
        let payload = format!("v1.roger.{}", NOW + 3600);
        let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
        mac.update(payload.as_bytes());
        let sig: String = mac
            .finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect();
        assert_eq!(
            f.user_from_value(&format!("{}.{}", payload, sig), NOW),
            Some("roger".into())
        );
        for bad in [
            "",
            "kaputt",
            "v2.roger.1.abc",
            "v1.roger.x.abc",
            "v1..9999999999.abc",
        ] {
            assert_eq!(f.user_from_value(bad, NOW), None, "{bad}");
        }
    }

    #[test]
    fn same_value_as_mosaik() {
        // Python: payload = "v1.roger.1800003600";
        // hmac.new(b"x-x-x-x-x-x-x-x-x-x-x-x-x-x-x-x", payload.encode(), hashlib.sha256).hexdigest()
        let v = fam().make_value("roger", 0, 1_800_003_600);
        assert_eq!(
            v,
            "v1.roger.1800003600.e3c76ed8db9871fc70e5a92485129fcbba3b3e530b56506d05a1aa3b422995c5"
        );
        // URL quoting like urllib.parse.quote(user, safe="")
        assert!(fam()
            .make_value("a b/ü@x~-_", 1, NOW)
            .starts_with("v1.a%20b%2F%C3%BC%40x~-_."));
    }

    #[test]
    fn cookie_expired_and_tampered() {
        let f = fam();
        let value = f.make_value("roger", 1, NOW);
        assert_eq!(f.user_from_value(&value, NOW + 86400), None);
        assert_eq!(f.user_from_value(&value, NOW + 86399), Some("roger".into()));
        let last = value.chars().last().unwrap();
        let flipped = format!(
            "{}{}",
            &value[..value.len() - 1],
            if last == '0' { '1' } else { '0' }
        );
        assert_eq!(f.user_from_value(&flipped, NOW), None);
        assert_eq!(
            FamilyLogin::new(&"y".repeat(40), "", true).user_from_value(&value, NOW),
            None
        );
        let p: Vec<&str> = value.split('.').collect();
        assert_eq!(
            f.user_from_value(&format!("{}.anna.{}.{}", p[0], p[2], p[3]), NOW),
            None
        );
        let longer: u64 = p[2].parse::<u64>().unwrap() + 999;
        assert_eq!(
            f.user_from_value(&format!("{}.{}.{}.{}", p[0], p[1], longer, p[3]), NOW),
            None
        );
    }

    #[test]
    fn sso_off_or_short_secret() {
        let value = fam().make_value("roger", 1, NOW);
        let mut h = HeaderMap::new();
        h.insert(
            axum::http::header::COOKIE,
            format!("a=1; {}={}", COOKIE, value).parse().unwrap(),
        );
        assert_eq!(fam().session_user(&h, NOW), Some("roger".into()));
        assert_eq!(
            FamilyLogin::new(SECRET, "", false).session_user(&h, NOW),
            None
        );
        assert!(!FamilyLogin::new("", "", true).enabled);
        assert!(!FamilyLogin::new("kurz", "", true).enabled);
        assert!(!FamilyLogin::new("  fifteen-chars  ", "", true).enabled);
    }

    #[test]
    fn cookie_header() {
        let f = fam();
        assert_eq!(
            f.header("v", "face-timelapse.example.com", false, Some(100)),
            "family_session=v; Path=/; Domain=.example.com; HttpOnly; SameSite=Lax; Max-Age=100; Secure"
        );
        assert_eq!(
            f.header("v", "192.168.0.1:5000", false, None),
            "family_session=v; Path=/; HttpOnly; SameSite=Lax"
        );
        assert!(!f
            .header("v", "evilexample.com", true, None)
            .contains("Domain"));
        assert!(f
            .header("v", "EXAMPLE.com:443", false, None)
            .contains("Domain=.example.com"));
    }
}
