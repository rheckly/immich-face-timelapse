//! Optional login with one user (`LOGIN_USER` / `LOGIN_PASSWORD`, display
//! name `LOGIN_NAME` for the profile button).
//!
//! Without `LOGIN_PASSWORD` the login is off and everything stays open as
//! before. With it, every request on the main port needs a session cookie,
//! except the health check, the login page with its icon and the login API.
//! The share listener (port 5001, `web::shares::public_router`) never asks
//! for a login.
//!
//! The session is a signed cookie: `<expiry>.<hmac>`. The HMAC covers the
//! expiry and a fingerprint of user name and password, so changing either
//! makes all old cookies invalid. The signing key is created at random on the
//! first start and kept in the config folder (`.session-key`, mode 600).
//!
//! Family login (see `web::family`): with `FAMILY_SECRET` the login also sets
//! the cookie `family_session` for all services of the family, and a valid
//! `family_session` from another service counts as signed in. Only while this
//! login is on.
//!
//! Failed sign-ins lock the client IP for 5 minutes after the fifth, shared
//! with the family through the state folder (see `web::lockout`).

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::Next,
    response::{Html, IntoResponse, Redirect, Response},
    Json,
};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;

use crate::web::family::FamilyLogin;
use crate::web::lockout::{self, FamilyLockout, LOCK_FAILS};

type HmacSha256 = Hmac<Sha256>;

/// Name of the session cookie.
pub const COOKIE_NAME: &str = "ft_session";
/// Name of the key file in the config folder.
const KEY_FILE: &str = ".session-key";
/// Validity with "Stay signed in": 30 days (also the cookie's Max-Age).
const REMEMBER_SECS: u64 = 30 * 24 * 3600;
/// Validity of a browser-session cookie on the server side.
const SESSION_SECS: u64 = 7 * 24 * 3600;

/// User name and password from the environment, with the signing key.
pub struct Login {
    user: String,
    /// Display name (`LOGIN_NAME`), only shown in the profile menu.
    name: Option<String>,
    password: String,
    key: [u8; 32],
    /// Hash of user and password, part of every signature.
    fingerprint: [u8; 32],
}

impl Login {
    pub fn new(user: impl Into<String>, password: impl Into<String>, key: [u8; 32]) -> Self {
        let user = user.into();
        let password = password.into();
        let mut h = Sha256::new();
        h.update(user.as_bytes());
        h.update([0u8]);
        h.update(password.as_bytes());
        Self {
            fingerprint: h.finalize().into(),
            user,
            name: None,
            password,
            key,
        }
    }

    /// Set the display name (empty means none).
    pub fn with_name(mut self, name: Option<String>) -> Self {
        self.name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        self
    }

    fn mac(&self, expiry: u64) -> HmacSha256 {
        let mut mac = HmacSha256::new_from_slice(&self.key).expect("HMAC takes any key length");
        mac.update(b"ft-session-v1|");
        mac.update(expiry.to_string().as_bytes());
        mac.update(b"|");
        mac.update(&self.fingerprint);
        mac
    }

    /// Cookie value valid until `expiry` (Unix seconds).
    pub fn token(&self, expiry: u64) -> String {
        let sig = self.mac(expiry).finalize().into_bytes();
        format!("{}.{}", expiry, hex(&sig))
    }

    /// Whether `token` was signed by this login and has not expired at `now`.
    pub fn verify(&self, token: &str, now: u64) -> bool {
        let Some((expiry, sig)) = token.split_once('.') else {
            return false;
        };
        let Ok(expiry) = expiry.parse::<u64>() else {
            return false;
        };
        let Some(sig) = unhex(sig) else {
            return false;
        };
        expiry > now && self.mac(expiry).verify_slice(&sig).is_ok()
    }

    /// Compare in constant time (hashes, so the length leaks nothing either).
    pub fn check(&self, user: &str, password: &str) -> bool {
        let eq = |a: &str, b: &str| -> bool {
            let a: [u8; 32] = Sha256::digest(a.as_bytes()).into();
            let b: [u8; 32] = Sha256::digest(b.as_bytes()).into();
            a.ct_eq(&b).into()
        };
        // Both comparisons always run
        let u = eq(user, &self.user);
        let p = eq(password, &self.password);
        u & p
    }
}

/// Login state shared by the middleware and the login API.
pub struct Auth {
    /// `None`: login off.
    login: Option<Login>,
    /// Counter of failed sign-ins (shared with the family or in memory).
    locks: FamilyLockout,
    /// Family login (design decision 21); only used while `login` is on.
    family: FamilyLogin,
}

impl Auth {
    pub fn new(login: Option<Login>) -> Arc<Self> {
        Self::with_family(login, FamilyLogin::off())
    }

    pub fn with_family(login: Option<Login>, family: FamilyLogin) -> Arc<Self> {
        Arc::new(Self {
            login,
            locks: FamilyLockout::local(),
            family,
        })
    }

    /// With the given counter of failed sign-ins.
    fn with_locks(login: Option<Login>, family: FamilyLogin, locks: FamilyLockout) -> Arc<Self> {
        Arc::new(Self {
            login,
            locks,
            family,
        })
    }

    /// Login from `LOGIN_USER` (default `admin`) and `LOGIN_PASSWORD`; the key
    /// file is read from or written to `config_dir`.
    pub fn from_env(config_dir: &Path) -> Arc<Self> {
        let password = std::env::var("LOGIN_PASSWORD").unwrap_or_default();
        if password.is_empty() {
            tracing::info!("Login off (LOGIN_PASSWORD not set)");
            return Self::new(None);
        }
        let user = std::env::var("LOGIN_USER")
            .ok()
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| "admin".to_string());
        tracing::info!("Login on for user '{}'", user);
        let name = std::env::var("LOGIN_NAME").ok();
        Self::with_locks(
            Some(Login::new(user, password, load_key(config_dir, KEY_FILE)).with_name(name)),
            FamilyLogin::from_env(),
            FamilyLockout::from_env(),
        )
    }

    /// Whether the family cookie is set and read (login on and family on).
    pub fn family_enabled(&self) -> bool {
        self.login.is_some() && self.family.enabled
    }

    pub fn enabled(&self) -> bool {
        self.login.is_some()
    }

    /// The signed-in user: first the own cookie, then `family_session`.
    /// `None` when the login is off.
    fn session_user(&self, headers: &HeaderMap) -> Option<String> {
        let login = self.login.as_ref()?;
        let t = now();
        if cookie(headers, COOKIE_NAME).is_some_and(|c| login.verify(&c, t)) {
            return Some(login.user.clone());
        }
        self.family.session_user(headers, t)
    }

    /// Display name of a signed-in user: `LOGIN_NAME` for the own user,
    /// otherwise the user name (signed in by another service of the family).
    fn display_name(&self, user: &str) -> String {
        match &self.login {
            Some(login) if login.user == user => {
                login.name.clone().unwrap_or_else(|| user.to_string())
            }
            _ => user.to_string(),
        }
    }

    /// Who acts in this request, for the protocol: Smart Albums through the
    /// shares API, otherwise the signed-in name (empty when the login is off).
    fn actor(&self, path: &str, headers: &HeaderMap) -> crate::web::protocol::Actor {
        use crate::web::protocol::Actor;
        if path.starts_with("/api/internal/") {
            return Actor::new("smart", "Smart Albums");
        }
        match self.session_user(headers) {
            Some(user) => Actor::new("admin", self.display_name(&user)),
            None if self.login.is_none() => Actor::new("admin", ""),
            None => Actor::system(),
        }
    }

    /// Whether the request carries a valid session (always true when off).
    fn signed_in(&self, headers: &HeaderMap) -> bool {
        self.login.is_none() || self.session_user(headers).is_some()
    }

    /// Seconds until `ip` may try again, if it is locked (5 failures, then
    /// 5 minutes from the newest; design decision 33).
    fn blocked(&self, ip: IpAddr, now: i64) -> Option<u64> {
        Some(self.locks.retry_after(ip, now)).filter(|&s| s > 0)
    }

    fn record_fail(&self, ip: IpAddr, now: i64) {
        self.locks.failed(ip, now);
    }

    fn clear_fails(&self, ip: IpAddr, now: i64) {
        self.locks.succeeded(ip, now);
    }
}

/// Runs a step of the lockout off the async threads: the shared file may
/// wait up to 2 s for its lock.
async fn off_thread<T: Send + 'static>(
    auth: &Arc<Auth>,
    step: impl FnOnce(&Auth) -> T + Send + 'static,
) -> T {
    let auth = auth.clone();
    tokio::task::spawn_blocking(move || step(&auth))
        .await
        .expect("lockout step panicked")
}

/// Read the signing key `file` in `dir`, or create it (random, mode 600). If
/// it cannot be written, a key for this run only is used: sessions (and
/// unlocked share links) end with a restart.
pub(crate) fn load_key(dir: &Path, file: &str) -> [u8; 32] {
    let path = dir.join(file);
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Some(bytes) = unhex(text.trim()) {
            if let Ok(key) = <[u8; 32]>::try_from(bytes.as_slice()) {
                return key;
            }
        }
        tracing::warn!("Ignoring invalid session key in {}", path.display());
    }
    let key: [u8; 32] = rand::random();
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&path)?;
        std::io::Write::write_all(&mut file, hex(&key).as_bytes())
    };
    match write() {
        Ok(()) => tracing::info!("Session key created in {}", path.display()),
        Err(e) => tracing::warn!(
            "Cannot write session key to {}: {} - logins end with a restart",
            path.display(),
            e
        ),
    }
    key
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// Value of a cookie from the `Cookie` headers.
pub(crate) fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
}

/// Whether the visitor came over HTTPS (behind the reverse proxy).
pub(crate) fn is_https(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("https"))
}

/// The proxies from `TRUSTED_PROXIES` (comma list of addresses, invalid
/// entries dropped). No default in the code (design decision 55): without
/// the variable, or set but empty, no peer counts as proxy.
fn trusted_proxies(value: Option<&str>) -> HashSet<IpAddr> {
    value
        .unwrap_or_default()
        .split(',')
        .filter_map(lockout::parse_ip)
        .map(lockout::normal)
        .collect()
}

fn env_trusted_proxies() -> &'static HashSet<IpAddr> {
    static TRUSTED: OnceLock<HashSet<IpAddr>> = OnceLock::new();
    TRUSTED.get_or_init(|| trusted_proxies(std::env::var("TRUSTED_PROXIES").ok().as_deref()))
}

/// Client IP, the same for all services of the family: from a proxy of
/// `TRUSTED_PROXIES`, `X-Real-IP`, else the last `X-Forwarded-For` entry (the
/// one the proxy added); from any other peer the socket IP, headers ignored.
pub fn client_ip(peer: Option<IpAddr>, headers: &HeaderMap) -> IpAddr {
    client_ip_with(peer, headers, env_trusted_proxies())
}

/// [`client_ip`] with the given proxies.
fn client_ip_with(peer: Option<IpAddr>, headers: &HeaderMap, trusted: &HashSet<IpAddr>) -> IpAddr {
    let fallback = IpAddr::from([0, 0, 0, 0]);
    let Some(peer) = peer else {
        return fallback;
    };
    if !trusted.contains(&lockout::normal(peer)) {
        return peer;
    }
    let real = headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .and_then(lockout::parse_ip);
    if let Some(ip) = real {
        return ip;
    }
    headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .next_back()
        .and_then(lockout::parse_ip)
        .unwrap_or(peer)
}

/// `next` as a path on this server, `/` for anything else (no open redirect).
pub fn safe_next(next: Option<&str>) -> String {
    match next {
        Some(n)
            if n.starts_with('/')
                && !n.starts_with("//")
                && !n.starts_with("/\\")
                && !n.chars().any(|c| c.is_control()) =>
        {
            n.to_string()
        }
        _ => "/".to_string(),
    }
}

/// Paths reachable without a login.
fn is_public(path: &str) -> bool {
    matches!(
        path,
        "/api/health"
            | "/health" // ok and version for the other services (decision 53)
            | "/login"
            | "/favicon.svg"
            | "/api/auth/login"
            | "/api/auth/logout"
            | "/api/auth/session"
            | "/api/internal/shares" // own key instead of a login (web::shares)
            | "/api/internal/jobs" // jobs hub, same key (web::jobs)
            | "/api/internal/protocol" // protocol for the hub, same key
    ) || path.starts_with("/api/internal/shares/") // revoking, same key
        || path.starts_with("/api/internal/jobs/")
        || path.starts_with("/api/internal/queue/")
        || path.starts_with("/brand/") // logos for the login page and link previews
}

/// Middleware: lets signed-in requests (and everything when the login is
/// off) through. Otherwise the API answers 401 JSON and the browser is sent
/// to `/login?next=<path>`.
pub async fn require_login(State(auth): State<Arc<Auth>>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if !auth.enabled() || is_public(path) || auth.signed_in(req.headers()) {
        let actor = auth.actor(path, req.headers());
        return crate::web::protocol::with_actor(actor, next.run(req)).await;
    }
    if path.starts_with("/api/") || path == "/api" {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "unauthorized", "message": "Login required" })),
        )
            .into_response();
    }
    let target = req
        .uri()
        .path_and_query()
        .map_or("/", |pq| pq.as_str())
        .to_string();
    let location = if target == "/" {
        "/login".to_string()
    } else {
        format!("/login?next={}", urlencoding::encode(&target))
    };
    Redirect::to(&location).into_response()
}

#[derive(Deserialize)]
pub struct NextQuery {
    next: Option<String>,
}

/// `GET /login`: the login page (frontend/dist/login.html). Signed-in
/// visitors, and everyone when the login is off, go straight on.
pub async fn login_page(
    State(auth): State<Arc<Auth>>,
    axum::extract::Query(q): axum::extract::Query<NextQuery>,
    headers: HeaderMap,
) -> Response {
    if !auth.enabled() || auth.signed_in(&headers) {
        return Redirect::to(&safe_next(q.next.as_deref())).into_response();
    }
    match tokio::fs::read_to_string("frontend/dist/login.html").await {
        Ok(html) => (
            [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
            Html(html),
        )
            .into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "Login page not built").into_response(),
    }
}

#[derive(Deserialize)]
pub struct LoginRequest {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    remember: bool,
}

#[derive(Serialize)]
pub struct SessionInfo {
    pub enabled: bool,
    pub user: Option<String>,
    /// Display name for the profile button; the user name without `LOGIN_NAME`.
    pub name: Option<String>,
    pub version: &'static str,
}

/// `POST /api/auth/login` with `{username, password, remember}`.
pub async fn login(State(auth): State<Arc<Auth>>, req: Request) -> Response {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip());
    let ip = client_ip(peer, req.headers());
    let https = is_https(req.headers());
    let host = host(req.headers());
    let body = match axum::body::to_bytes(req.into_body(), 16 * 1024).await {
        Ok(b) => b,
        Err(_) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
    };
    let Ok(body) = serde_json::from_slice::<LoginRequest>(&body) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "bad_request" })),
        )
            .into_response();
    };
    let Some(login) = &auth.login else {
        return Json(serde_json::json!({ "ok": true, "enabled": false })).into_response();
    };

    let at = now() as i64;
    if let Some(secs) = off_thread(&auth, move |a| a.blocked(ip, at)).await {
        tracing::warn!("Login blocked for {} ({} s)", ip, secs);
        log_login("loginFailBlock", body.username.trim(), &ip);
        return too_many(secs);
    }
    if !login.check(body.username.trim(), &body.password) {
        tracing::warn!("Failed login for '{}' from {}", body.username.trim(), ip);
        let blocked = off_thread(&auth, move |a| {
            a.record_fail(ip, at);
            a.blocked(ip, at)
        })
        .await;
        if let Some(secs) = blocked {
            tracing::warn!("Login locked for {} after {} failures", ip, LOCK_FAILS);
            log_login("loginFailBlock", body.username.trim(), &ip);
            return too_many(secs);
        }
        log_login("loginFail", body.username.trim(), &ip);
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "wrong" })),
        )
            .into_response();
    }
    off_thread(&auth, move |a| a.clear_fails(ip, at)).await;
    tracing::info!("Login of '{}' from {}", login.user, ip);
    crate::web::protocol::with_actor(
        crate::web::protocol::Actor::new("admin", auth.display_name(&login.user)),
        async { crate::web::protocol::log("login", "") },
    )
    .await;

    let lifetime = if body.remember {
        REMEMBER_SECS
    } else {
        SESSION_SECS
    };
    let token = login.token(now() + lifetime);
    let mut cookie = format!("{}={}; Path=/; HttpOnly; SameSite=Lax", COOKIE_NAME, token);
    if body.remember {
        cookie.push_str(&format!("; Max-Age={}", REMEMBER_SECS));
    }
    if https {
        cookie.push_str("; Secure");
    }
    let mut res = set_cookie(
        Json(serde_json::json!({ "ok": true })).into_response(),
        &cookie,
    );
    if auth.family.enabled {
        // Family login: valid for the other services too, always 30 days
        let value = auth
            .family
            .make_value(&login.user, REMEMBER_SECS / 86400, now());
        let max_age = body.remember.then_some(REMEMBER_SECS);
        res = set_cookie(res, &auth.family.header(&value, &host, https, max_age));
    }
    res
}

/// Protocol entry for a failed sign-in: who is unknown, so the name tried
/// and the address go into the values (as Puzzle).
fn log_login(what: &str, tried: &str, ip: &IpAddr) {
    let vars = serde_json::json!({ "user": tried.chars().take(80).collect::<String>(), "ip": ip.to_string() });
    crate::web::protocol::log_with(what, "", None, Some(vars), false);
}

/// `Host` of the request (for the domain of the family cookie).
fn host(headers: &HeaderMap) -> String {
    headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string()
}

/// 429 with the waiting time in seconds (`Retry-After`, read by the login
/// card for its countdown); the same for every user name, so it does not
/// tell whether a user exists.
fn too_many(secs: u64) -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(header::RETRY_AFTER, secs.to_string())],
        Json(serde_json::json!({
            "error": "too_many",
            "seconds": secs,
            "retry_after": secs,
            "minutes": secs.div_ceil(60),
        })),
    )
        .into_response()
}

fn set_cookie(mut res: Response, cookie: &str) -> Response {
    if let Ok(v) = HeaderValue::from_str(cookie) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res
}

/// `POST /api/auth/logout`: delete the cookie, and the family cookie (signed
/// out of all services of the family).
pub async fn logout(State(auth): State<Arc<Auth>>, headers: HeaderMap) -> Response {
    if let Some(user) = auth.session_user(&headers) {
        let actor = crate::web::protocol::Actor::new("admin", auth.display_name(&user));
        crate::web::protocol::with_actor(actor, async { crate::web::protocol::log("logout", "") })
            .await;
    }
    let https = is_https(&headers);
    let mut cookie = format!(
        "{}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0",
        COOKIE_NAME
    );
    if https {
        cookie.push_str("; Secure");
    }
    let mut res = set_cookie(
        Json(serde_json::json!({ "ok": true })).into_response(),
        &cookie,
    );
    if auth.family_enabled() {
        res = set_cookie(
            res,
            &auth.family.header("", &host(&headers), https, Some(0)),
        );
    }
    res
}

/// `GET /api/auth/session`: `{enabled, user, name, version}`; `user` and
/// `name` only when signed in. The version is shown on the login card.
pub async fn session(State(auth): State<Arc<Auth>>, headers: HeaderMap) -> Json<SessionInfo> {
    // The display name `LOGIN_NAME` belongs to the own user; a user signed
    // in by another service of the family shows its user name.
    let (user, name) = match (&auth.login, auth.session_user(&headers)) {
        (Some(login), Some(user)) => {
            let name = if user == login.user {
                login.name.clone().unwrap_or_else(|| user.clone())
            } else {
                user.clone()
            };
            (Some(user), Some(name))
        }
        _ => (None, None),
    };
    Json(SessionInfo {
        enabled: auth.enabled(),
        user,
        name,
        version: crate::web::VersionInfo::current().version,
    })
}

/// Tab icon of the login and share pages (same logo as on the login card).
pub const FAVICON_SVG: &str = include_str!("favicon.svg");

/// `GET /favicon.svg`, on the main and the share port.
pub async fn favicon() -> Response {
    (
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        FAVICON_SVG,
    )
        .into_response()
}

/// Routes of the login (page and API), with their own state.
pub fn routes(auth: Arc<Auth>) -> axum::Router {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/login", get(login_page))
        .route("/favicon.svg", get(favicon))
        .route("/api/auth/login", post(login))
        .route("/api/auth/logout", post(logout))
        .route("/api/auth/session", get(session))
        .with_state(auth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, middleware, routing::get, Router};
    use tower::ServiceExt;

    fn login() -> Login {
        Login::new("roger", "secret", [7u8; 32])
    }

    #[test]
    fn token_roundtrip_and_expiry() {
        let l = login();
        let t = l.token(1000);
        assert!(l.verify(&t, 999));
        assert!(!l.verify(&t, 1000));
        assert!(!l.verify("1000.00", 1));
        assert!(!l.verify("garbage", 1));
        // A changed expiry breaks the signature
        let forged = t.replacen("1000", "9999", 1);
        assert!(!l.verify(&forged, 999));
    }

    #[test]
    fn changed_credentials_invalidate_tokens() {
        let t = login().token(1000);
        assert!(!Login::new("roger", "other", [7u8; 32]).verify(&t, 1));
        assert!(!Login::new("anna", "secret", [7u8; 32]).verify(&t, 1));
        assert!(!Login::new("roger", "secret", [8u8; 32]).verify(&t, 1));
    }

    #[test]
    fn checks_user_and_password() {
        let l = login();
        assert!(l.check("roger", "secret"));
        assert!(!l.check("roger", "Secret"));
        assert!(!l.check("anna", "secret"));
        assert!(!l.check("", ""));
    }

    #[test]
    fn next_is_only_a_local_path() {
        assert_eq!(safe_next(Some("/output/a.mp4?x=1")), "/output/a.mp4?x=1");
        assert_eq!(safe_next(Some("//evil.example")), "/");
        assert_eq!(safe_next(Some("/\\evil.example")), "/");
        assert_eq!(safe_next(Some("https://evil.example")), "/");
        assert_eq!(safe_next(Some("/a\nb")), "/");
        assert_eq!(safe_next(None), "/");
    }

    #[test]
    fn forwarded_for_only_from_proxy() {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", "1.2.3.4, 5.6.7.8".parse().unwrap());
        let proxy: IpAddr = "172.18.0.5".parse().unwrap();
        let outside: IpAddr = "8.8.8.8".parse().unwrap();
        let list = trusted_proxies(Some("172.18.0.5"));
        assert_eq!(
            client_ip_with(Some(proxy), &h, &list),
            "5.6.7.8".parse::<IpAddr>().unwrap()
        );
        assert_eq!(client_ip_with(Some(outside), &h, &list), outside);
        assert_eq!(client_ip_with(Some(proxy), &HeaderMap::new(), &list), proxy);
    }

    #[test]
    fn real_ip_and_trusted_proxies() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", "1.2.3.4, 5.6.7.8".parse().unwrap());
        h.insert("x-real-ip", " fe80::1%eth0 ".parse().unwrap());
        let proxy = ip("192.0.2.10");
        // Without TRUSTED_PROXIES: no proxy, not even in a private network
        // (design decision 55, no default in the code)
        let none = trusted_proxies(None);
        assert!(none.is_empty());
        assert_eq!(client_ip_with(Some(proxy), &h, &none), proxy);
        assert_eq!(
            client_ip_with(Some(ip("172.18.0.5")), &h, &none),
            ip("172.18.0.5")
        );
        assert_eq!(
            client_ip_with(Some(ip("127.0.0.1")), &h, &none),
            ip("127.0.0.1")
        );
        // With the list: exactly these addresses (also IPv4 in IPv6), X-Real-IP first
        let list = trusted_proxies(Some(" 192.0.2.10 , nonsense,2001:db8::9"));
        assert_eq!(list.len(), 2);
        assert_eq!(client_ip_with(Some(proxy), &h, &list), ip("fe80::1"));
        assert_eq!(
            client_ip_with(Some(ip("::ffff:192.0.2.10")), &h, &list),
            ip("fe80::1")
        );
        assert_eq!(
            client_ip_with(Some(ip("172.18.0.5")), &h, &list),
            ip("172.18.0.5")
        );
        // Invalid X-Real-IP: the last X-Forwarded-For entry
        h.insert("x-real-ip", "unknown".parse().unwrap());
        assert_eq!(client_ip_with(Some(proxy), &h, &list), ip("5.6.7.8"));
        // Invalid last entry: the peer
        h.insert("x-forwarded-for", "5.6.7.8, garbage".parse().unwrap());
        assert_eq!(client_ip_with(Some(proxy), &h, &list), proxy);
        // Set but empty: no proxy at all
        let empty = trusted_proxies(Some(""));
        assert_eq!(
            client_ip_with(Some(ip("172.18.0.5")), &h, &empty),
            ip("172.18.0.5")
        );
    }

    #[test]
    fn blocks_after_five_failures() {
        let auth = Auth::new(Some(login()));
        let ip: IpAddr = "10.0.0.1".parse().unwrap();
        let t0 = 1_000_000;
        for _ in 0..4 {
            auth.record_fail(ip, t0);
        }
        assert_eq!(auth.blocked(ip, t0), None);
        let t1 = t0 + 60;
        auth.record_fail(ip, t1);
        // Locked for 5 minutes from the newest failure
        assert_eq!(auth.blocked(ip, t1), Some(300));
        assert_eq!(auth.blocked(ip, t1 + 299), Some(1));
        assert_eq!(auth.blocked(ip, t1 + 300), None);
        // Afterwards the count starts again
        auth.record_fail(ip, t1 + 300);
        assert_eq!(auth.blocked(ip, t1 + 300), None);
        // A success forgets the failures
        for _ in 0..4 {
            auth.record_fail(ip, t1 + 310);
        }
        auth.clear_fails(ip, t1 + 310);
        auth.record_fail(ip, t1 + 311);
        assert_eq!(auth.blocked(ip, t1 + 311), None);
        // Other IPs are not affected
        assert_eq!(auth.blocked("10.0.0.2".parse().unwrap(), t0), None);
    }

    fn app(auth: Arc<Auth>) -> Router {
        Router::new()
            .route("/api/health", get(|| async { "OK" }))
            .route("/health", get(|| async { "ok" }))
            .route("/api/people", get(|| async { "people" }))
            .route("/output/x.mp4", get(|| async { "video" }))
            .merge(routes(auth.clone()))
            .layer(middleware::from_fn_with_state(auth, require_login))
    }

    async fn call(
        app: &Router,
        method: &str,
        uri: &str,
        cookie: Option<&str>,
        body: &str,
    ) -> Response {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        if !body.is_empty() {
            req = req.header(header::CONTENT_TYPE, "application/json");
        }
        app.clone()
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn without_password_everything_is_open() {
        let app = app(Auth::new(None));
        assert_eq!(
            call(&app, "GET", "/api/people", None, "").await.status(),
            StatusCode::OK
        );
        assert_eq!(
            call(&app, "GET", "/output/x.mp4", None, "").await.status(),
            StatusCode::OK
        );
        let res = call(&app, "GET", "/api/auth/session", None, "").await;
        let body = axum::body::to_bytes(res.into_body(), 1024).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["enabled"], false);
    }

    #[tokio::test]
    async fn protected_until_login() {
        let app = app(Auth::new(Some(login())));
        assert_eq!(
            call(&app, "GET", "/api/health", None, "").await.status(),
            StatusCode::OK
        );
        assert_eq!(
            call(&app, "GET", "/health", None, "").await.status(),
            StatusCode::OK
        );
        assert_eq!(
            call(&app, "GET", "/api/people", None, "").await.status(),
            StatusCode::UNAUTHORIZED
        );
        let res = call(&app, "GET", "/output/x.mp4", None, "").await;
        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            res.headers()[header::LOCATION],
            "/login?next=%2Foutput%2Fx.mp4"
        );

        let wrong = call(
            &app,
            "POST",
            "/api/auth/login",
            None,
            r#"{"username":"roger","password":"no"}"#,
        )
        .await;
        assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);

        let ok = call(
            &app,
            "POST",
            "/api/auth/login",
            None,
            r#"{"username":"roger","password":"secret","remember":true}"#,
        )
        .await;
        assert_eq!(ok.status(), StatusCode::OK);
        let set = ok.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .to_string();
        assert!(
            set.contains("HttpOnly") && set.contains("SameSite=Lax") && set.contains("Max-Age=")
        );
        let cookie = set.split(';').next().unwrap();
        assert_eq!(
            call(&app, "GET", "/api/people", Some(cookie), "")
                .await
                .status(),
            StatusCode::OK
        );

        let res = call(&app, "GET", "/api/auth/session", Some(cookie), "").await;
        let body = axum::body::to_bytes(res.into_body(), 1024).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["enabled"], true);
        assert_eq!(v["user"], "roger");
        // Without LOGIN_NAME the user name is the display name
        assert_eq!(v["name"], "roger");

        // Signed in, the login page leads straight on (decision 42: "Back"
        // after the login never shows the form again)
        let res = call(&app, "GET", "/login", Some(cookie), "").await;
        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert_eq!(res.headers()[header::LOCATION], "/");
        let res = call(
            &app,
            "GET",
            "/login?next=%2Foutput%2Fx.mp4",
            Some(cookie),
            "",
        )
        .await;
        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert_eq!(res.headers()[header::LOCATION], "/output/x.mp4");
    }

    #[tokio::test]
    async fn session_has_display_name() {
        let named = Login::new("roger", "secret", [7u8; 32]).with_name(Some(" Jane Doe ".into()));
        let token = named.token(now() + 60);
        let app = app(Auth::new(Some(named)));
        let cookie = format!("{}={}", COOKIE_NAME, token);
        let res = call(&app, "GET", "/api/auth/session", Some(&cookie), "").await;
        let body = axum::body::to_bytes(res.into_body(), 1024).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["user"], "roger");
        assert_eq!(v["name"], "Jane Doe");
        // Not signed in: neither user nor name
        let res = call(&app, "GET", "/api/auth/session", None, "").await;
        let body = axum::body::to_bytes(res.into_body(), 1024).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(v["user"].is_null() && v["name"].is_null());
    }

    #[tokio::test]
    async fn too_many_attempts_get_429() {
        let app = app(Auth::new(Some(login())));
        for _ in 0..4 {
            let r = call(
                &app,
                "POST",
                "/api/auth/login",
                None,
                r#"{"username":"roger","password":"no"}"#,
            )
            .await;
            assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
        }
        let r = call(
            &app,
            "POST",
            "/api/auth/login",
            None,
            r#"{"username":"roger","password":"no"}"#,
        )
        .await;
        assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
        let wait: u64 = r.headers()[header::RETRY_AFTER]
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!((299..=300).contains(&wait));
        let body = axum::body::to_bytes(r.into_body(), 1024).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["retry_after"], wait);
        assert_eq!(v["seconds"], wait);
        // An unknown user gets the same answer
        let r = call(
            &app,
            "POST",
            "/api/auth/login",
            None,
            r#"{"username":"nobody","password":"no"}"#,
        )
        .await;
        assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
        // Even the right password waits now
        let r = call(
            &app,
            "POST",
            "/api/auth/login",
            None,
            r#"{"username":"roger","password":"secret"}"#,
        )
        .await;
        assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
    }
    const FAMILY_SECRET: &str = "x-x-x-x-x-x-x-x-x-x-x-x-x-x-x-x";

    fn family() -> FamilyLogin {
        FamilyLogin::new(FAMILY_SECRET, ".example.com", true)
    }

    fn set_cookies(res: &Response) -> Vec<String> {
        res.headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_string())
            .collect()
    }

    async fn call_host(
        app: &Router,
        method: &str,
        uri: &str,
        cookie: Option<&str>,
        body: &str,
    ) -> Response {
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "face-timelapse.example.com")
            .header("x-forwarded-proto", "https");
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        if !body.is_empty() {
            req = req.header(header::CONTENT_TYPE, "application/json");
        }
        app.clone()
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap()
    }

    async fn json(res: Response) -> serde_json::Value {
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    #[tokio::test]
    async fn family_cookie_from_another_service() {
        let named = Login::new("roger", "secret", [7u8; 32]).with_name(Some("Roger".into()));
        let app = app(Auth::with_family(Some(named), family()));
        // Signed by another service of the family for another user
        let value = family().make_value("anna", 1, now());
        let cookie = format!("{}={}", crate::web::family::COOKIE, value);
        assert_eq!(
            call(&app, "GET", "/api/people", Some(&cookie), "")
                .await
                .status(),
            StatusCode::OK
        );
        let v = json(call(&app, "GET", "/api/auth/session", Some(&cookie), "").await).await;
        assert_eq!(v["user"], "anna");
        assert_eq!(v["name"], "anna");
        // Own user: LOGIN_NAME as display name
        let value = family().make_value("roger", 1, now());
        let cookie = format!("{}={}", crate::web::family::COOKIE, value);
        let v = json(call(&app, "GET", "/api/auth/session", Some(&cookie), "").await).await;
        assert_eq!(v["name"], "Roger");
        // Other secret: refused
        let bad = FamilyLogin::new(&"z".repeat(40), "", true).make_value("roger", 1, now());
        let cookie = format!("{}={}", crate::web::family::COOKIE, bad);
        assert_eq!(
            call(&app, "GET", "/api/people", Some(&cookie), "")
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn login_sets_both_and_logout_clears_both() {
        let app = app(Auth::with_family(Some(login()), family()));
        let ok = call_host(
            &app,
            "POST",
            "/api/auth/login",
            None,
            r#"{"username":"roger","password":"secret","remember":true}"#,
        )
        .await;
        assert_eq!(ok.status(), StatusCode::OK);
        let cookies = set_cookies(&ok);
        assert_eq!(cookies.len(), 2);
        let fam = cookies
            .iter()
            .find(|c| c.starts_with("family_session=v1.roger."))
            .unwrap();
        for part in [
            "Path=/",
            "Domain=.example.com",
            "HttpOnly",
            "SameSite=Lax",
            "Max-Age=2592000",
            "Secure",
        ] {
            assert!(fam.contains(part), "{part} in {fam}");
        }
        let session = fam.split(';').next().unwrap();
        assert_eq!(
            call(&app, "GET", "/api/people", Some(session), "")
                .await
                .status(),
            StatusCode::OK
        );

        // Without "Stay signed in": session cookie (no Max-Age)
        let ok = call_host(
            &app,
            "POST",
            "/api/auth/login",
            None,
            r#"{"username":"roger","password":"secret"}"#,
        )
        .await;
        assert!(set_cookies(&ok).iter().all(|c| !c.contains("Max-Age")));

        let out = call_host(&app, "POST", "/api/auth/logout", None, "").await;
        let cookies = set_cookies(&out);
        assert_eq!(cookies.len(), 2);
        assert!(cookies.iter().all(|c| c.contains("Max-Age=0")));
        assert!(cookies
            .iter()
            .any(|c| c.starts_with("family_session=;") && c.contains("Domain=.example.com")));
    }

    #[tokio::test]
    async fn family_off_or_login_off() {
        let value = family().make_value("roger", 1, now());
        let cookie = format!("{}={}", crate::web::family::COOKIE, value);
        // FAMILY_SSO off: only the own cookie, the family cookie is ignored
        let app_off = app(Auth::with_family(
            Some(login()),
            FamilyLogin::new(FAMILY_SECRET, "", false),
        ));
        let ok = call(
            &app_off,
            "POST",
            "/api/auth/login",
            None,
            r#"{"username":"roger","password":"secret"}"#,
        )
        .await;
        let cookies = set_cookies(&ok);
        assert_eq!(cookies.len(), 1);
        assert!(cookies[0].starts_with(COOKIE_NAME));
        assert_eq!(
            call(&app_off, "GET", "/api/people", Some(&cookie), "")
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            set_cookies(&call(&app_off, "POST", "/api/auth/logout", None, "").await).len(),
            1
        );
        // Own login off: everything open, no family cookie
        let open = app(Auth::with_family(None, family()));
        let v = json(call(&open, "GET", "/api/auth/session", Some(&cookie), "").await).await;
        assert_eq!(v["enabled"], false);
        assert!(v["user"].is_null());
        assert_eq!(
            set_cookies(&call(&open, "POST", "/api/auth/logout", None, "").await).len(),
            1
        );
    }
}
