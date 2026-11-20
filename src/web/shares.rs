//! Shared links for finished videos.
//!
//! A share is a random token pointing at an output folder, with an optional
//! expiry. Shares live in `config/shares.json` together with the public
//! address under which they are reachable.
//!
//! Two routers use them:
//! - [`api_routes`] on the main (internal) port: list, create, change,
//!   revoke, and remove all expired links.
//! - [`public_router`] on a separate port, meant to be published on the
//!   internet: serves only `/<prefix>/<token>/` (a page with player and
//!   link preview), its video and its poster image, and - when the link
//!   allows it - the edited photos as ZIP. Nothing else is reachable.
//!
//! Public address: the value saved in the settings wins; without one the
//! stack variable `SHARE_PUBLIC_URL` applies (full URL, path included). The
//! path of the address is the prefix of the links, `/face-timelapses` when
//! the address has none.
//!
//! Smart Albums reads all links via `GET /api/internal/shares` on the main
//! port (never the share port), protected by the stack variable
//! `SHARES_API_KEY` (see [`internal_shares`]), may revoke one with
//! `DELETE /api/internal/shares/<id>` (see [`internal_revoke`]) and change
//! validity, download and the switch "Aktiv" with
//! `PATCH /api/internal/shares/<id>` (see [`internal_change`], design
//! decision 48). A link switched off keeps its address; its page says "Link
//! nicht aktiv" (403) without any content and does not count a view.
//!
//! Views: each share counts how often its page was opened (`views`,
//! `last_viewed_at`). Only the HTML page counts (no video, poster or range
//! requests, no HEAD), not bots or link previews, and the same address only
//! once per 30 minutes. Addresses are kept in memory for that, never stored.
//! Each view also counts for its local day (`view_days`, time zone of the
//! container, the last 365 days), for `viewDays` in the list for Smart
//! Albums (design decision 37).

use crate::config::CONFIG_PATH;
use crate::web::state::{validate_path_component, AppState};
use axum::{
    body::Body,
    extract::{ConnectInfo, Path, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{Html, IntoResponse, Json, Response},
    routing::{delete, get, patch, put},
    Router,
};
use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::time::Instant;
use tower::ServiceExt;
use tower_http::services::ServeFile;
use tower_http::set_header::SetResponseHeaderLayer;

/// Port of the public listener, overridable via `SHARE_PORT`.
pub const DEFAULT_SHARE_PORT: u16 = 5001;

/// Longest validity that can be chosen, in days.
const MAX_DAYS: u32 = 3650;

/// Poster image written next to the video on first request.
const POSTER_NAME: &str = "share-poster.jpg";
/// Edited photos of a folder as ZIP, made on the first download.
const PHOTOS_ZIP: &str = "share-photos.zip";
/// One ZIP is made at a time.
static ZIP_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Longest title of a link, in characters (more is cut off).
pub const TITLE_MAX: usize = 120;

/// A title as stored: trimmed and at most [`TITLE_MAX`] characters.
fn clean_title(title: &str) -> String {
    title
        .trim()
        .chars()
        .take(TITLE_MAX)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// Serializes reads and writes of the share file.
static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// One shared link.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Share {
    pub token: String,
    pub folder: String,
    #[serde(default)]
    pub title: String,
    pub created_at: DateTime<Utc>,
    /// Start of validity (00:00 local time of the start day, design decision
    /// 39); `None` = valid at once (all links before 1.0.17).
    #[serde(default)]
    pub valid_from: Option<DateTime<Utc>>,
    /// `None` = valid until revoked.
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
    /// The share page offers a download button.
    #[serde(default)]
    pub download: bool,
    /// The share page offers the edited photos as ZIP.
    #[serde(default)]
    pub photos: bool,
    /// How often the share page was opened (see [`counts_as_view`]).
    #[serde(default)]
    pub views: u64,
    /// When the share page was last opened.
    #[serde(default)]
    pub last_viewed_at: Option<DateTime<Utc>>,
    /// Views per local day (the last [`VIEW_DAYS`] days); views from before
    /// 1.0.16 have no day.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub view_days: BTreeMap<NaiveDate, u64>,
    /// `false` = switched off (design decision 48): the address stays, the
    /// page says "Link nicht aktiv". Links before 1.0.22 are active.
    #[serde(default = "active_default")]
    pub active: bool,
    /// When the link was switched off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off_since: Option<DateTime<Utc>>,
}

fn active_default() -> bool {
    true
}

/// Days of views kept per share (Smart Albums keeps a year).
const VIEW_DAYS: i64 = 365;

/// Whether `day` is within the last [`VIEW_DAYS`] days up to `today`.
fn recent_day(day: NaiveDate, today: NaiveDate) -> bool {
    day > today - Duration::days(VIEW_DAYS)
}

/// One day in `viewDays` (docs/shares-api.md in Smart Albums).
#[derive(Serialize, Debug, PartialEq)]
struct ViewDay {
    date: NaiveDate,
    views: u64,
}

/// Days with views, newest first, the last [`VIEW_DAYS`] days only.
fn view_days(days: &BTreeMap<NaiveDate, u64>, today: NaiveDate) -> Vec<ViewDay> {
    days.iter()
        .rev()
        .filter(|(&d, &v)| v > 0 && recent_day(d, today))
        .map(|(&date, &views)| ViewDay { date, views })
        .collect()
}

/// Today in the time zone of the container (`TZ`).
fn local_today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

impl Share {
    fn is_expired(&self, now: DateTime<Utc>) -> bool {
        self.expires_at.is_some_and(|e| e <= now)
    }

    /// Not valid yet: the start day has not come.
    fn is_pending(&self, now: DateTime<Utc>) -> bool {
        self.valid_from.is_some_and(|f| now < f)
    }

    /// Switches the link on or off; `off_since` keeps the first switch-off.
    fn set_active(&mut self, on: bool, now: DateTime<Utc>) {
        if on {
            self.off_since = None;
        } else if self.active {
            self.off_since = Some(now);
        }
        self.active = on;
    }
}

/// Content of `config/shares.json`.
#[derive(Serialize, Deserialize, Default, Debug)]
struct ShareStore {
    /// Public address of the share listener, e.g. `https://share.example.com`.
    #[serde(default)]
    public_url: String,
    #[serde(default)]
    shares: Vec<Share>,
}

fn store_path() -> PathBuf {
    std::path::Path::new(CONFIG_PATH).with_file_name("shares.json")
}

async fn load() -> ShareStore {
    match tokio::fs::read_to_string(store_path()).await {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            tracing::warn!("Ignoring unreadable {}: {}", store_path().display(), e);
            ShareStore::default()
        }),
        Err(_) => ShareStore::default(),
    }
}

async fn save(store: &ShareStore) -> Result<(), (StatusCode, String)> {
    let path = store_path();
    if let Some(dir) = path.parent() {
        let _ = tokio::fs::create_dir_all(dir).await;
    }
    let text = serde_json::to_string_pretty(store).map_err(internal)?;
    let tmp = path.with_extension("json.tmp");
    tokio::fs::write(&tmp, text).await.map_err(internal)?;
    tokio::fs::rename(&tmp, &path).await.map_err(internal)
}

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

fn new_token() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Path prefix of the links when the public address has no path.
pub const DEFAULT_PREFIX: &str = "/face-timelapses";

/// Stack variable with the default public address.
const ENV_PUBLIC_URL: &str = "SHARE_PUBLIC_URL";

/// Path of a share link: `/<prefix>/<token>/`.
#[derive(Deserialize)]
struct SharePath {
    prefix: String,
    token: String,
}

impl SharePath {
    /// `"/<prefix>"` when it is the prefix of the public address, else `None`
    /// (old `/s/<token>` links land here too and get the "not valid" page).
    async fn root(&self) -> Option<String> {
        let root = format!("/{}", self.prefix);
        (root == current_prefix().await).then_some(root)
    }
}

/// `SHARE_PUBLIC_URL` normalized; `""` when unset or invalid.
fn env_public_url() -> String {
    std::env::var(ENV_PUBLIC_URL)
        .ok()
        .and_then(|v| normalize_url(&v).ok())
        .unwrap_or_default()
}

/// Address in use: the saved one, else the stack default.
fn effective_url(saved: &str, env: &str) -> String {
    if saved.is_empty() { env } else { saved }.to_string()
}

/// Path part of an address (`""` without one).
fn url_path(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.find('/').map_or("", |i| &rest[i..])
}

/// Prefix of the links for this address: its path, else [`DEFAULT_PREFIX`].
fn prefix_of(url: &str) -> String {
    match url_path(url) {
        "" => DEFAULT_PREFIX.to_string(),
        p => p.to_string(),
    }
}

/// Start of every link: the address, with [`DEFAULT_PREFIX`] when it has no path.
fn link_base(url: &str) -> String {
    if url_path(url).is_empty() {
        format!("{url}{DEFAULT_PREFIX}")
    } else {
        url.to_string()
    }
}

/// Prefix of the links right now (saved address, else stack default).
async fn current_prefix() -> String {
    let saved = load().await.public_url;
    prefix_of(&effective_url(&saved, &env_public_url()))
}

/// Logs at start which public address applies and where it comes from.
pub fn log_public_url() {
    let raw = std::env::var(ENV_PUBLIC_URL).unwrap_or_default();
    let env = match normalize_url(&raw) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("{ENV_PUBLIC_URL} ignored ({e}): {raw}");
            String::new()
        }
    };
    let saved = std::fs::read_to_string(store_path())
        .ok()
        .and_then(|t| serde_json::from_str::<ShareStore>(&t).ok())
        .map(|s| s.public_url)
        .unwrap_or_default();
    let url = effective_url(&saved, &env);
    let source = if !saved.is_empty() {
        "settings"
    } else if !env.is_empty() {
        ENV_PUBLIC_URL
    } else {
        "not set"
    };
    let shown = if url.is_empty() {
        prefix_of("")
    } else {
        link_base(&url)
    };
    tracing::info!("Share links: {shown}/<code>/ (address from {source})");
}

/// Path prefix of a shared links host: lowercase letters, digits and `-`.
fn valid_prefix(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 32
        && p.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn valid_token(token: &str) -> bool {
    token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Normalize the public address: trimmed, no trailing slash, http(s) only.
fn normalize_url(url: &str) -> Result<String, String> {
    let url = url.trim().trim_end_matches('/');
    if url.is_empty() {
        return Ok(String::new());
    }
    let url = if url.contains("://") {
        url.to_string()
    } else {
        format!("https://{url}")
    };
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Die Adresse muss mit https:// beginnen".into());
    }
    if url
        .chars()
        .any(|c| c.is_whitespace() || c == '"' || c == '<' || c == '>')
    {
        return Err("Ungültige Adresse".into());
    }
    // At most one path segment: the prefix of the links
    let path = url_path(&url);
    if !path.is_empty() && !valid_prefix(&path[1..]) {
        return Err("Nach der Adresse darf höchstens ein Pfad folgen, aus Kleinbuchstaben, Ziffern und -, z. B. /face-timelapses".into());
    }
    Ok(url)
}

/// End of `day` (23:59:59) in the time zone `tz`, in UTC.
fn day_end<Tz: TimeZone>(tz: &Tz, day: NaiveDate) -> DateTime<Utc> {
    let end = day.and_time(NaiveTime::from_hms_opt(23, 59, 59).unwrap_or_default());
    match tz.from_local_datetime(&end).latest() {
        Some(t) => t.with_timezone(&Utc),
        // 23:59:59 skipped by a clock change: an hour earlier
        None => tz
            .from_local_datetime(&(end - Duration::hours(1)))
            .latest()
            .map_or_else(|| end.and_utc(), |t| t.with_timezone(&Utc)),
    }
}

/// Start of `day` (00:00:00) in the time zone `tz`, in UTC.
fn day_start<Tz: TimeZone>(tz: &Tz, day: NaiveDate) -> DateTime<Utc> {
    let start = day.and_time(NaiveTime::MIN);
    match tz.from_local_datetime(&start).earliest() {
        Some(t) => t.with_timezone(&Utc),
        // 00:00 skipped by a clock change: an hour later
        None => tz
            .from_local_datetime(&(start + Duration::hours(1)))
            .earliest()
            .map_or_else(|| start.and_utc(), |t| t.with_timezone(&Utc)),
    }
}

/// Start of validity (design decision 39): `None` or today = at once
/// (`None`), a later day = 00:00 local time of that day.
fn valid_from<Tz: TimeZone>(
    tz: &Tz,
    day: Option<NaiveDate>,
    now: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>, (StatusCode, String)> {
    let today = now.with_timezone(tz).date_naive();
    let last = today + Duration::days(i64::from(MAX_DAYS));
    match day {
        None => Ok(None),
        Some(d) if d < today || d > last => Err((
            StatusCode::BAD_REQUEST,
            format!("valid_from must be between {today} and {last}"),
        )),
        Some(d) if d == today => Ok(None),
        Some(d) => Ok(Some(day_start(tz, d))),
    }
}

/// A link must not end before it starts.
fn check_span(
    from: Option<DateTime<Utc>>,
    expires: Option<DateTime<Utc>>,
) -> Result<(), (StatusCode, String)> {
    match (from, expires) {
        (Some(f), Some(e)) if e < f => Err((
            StatusCode::BAD_REQUEST,
            "Der Link würde ablaufen, bevor er gilt. Wähle ein späteres Ende oder einen früheren Start.".into(),
        )),
        _ => Ok(()),
    }
}

/// Validity of a link (design decision 38): `days` 0 = end of today, 1 = end
/// of tomorrow, N = end of today + N days; `until` = end of that day (from
/// today on); neither = unlimited. Days end at 23:59:59 in `tz`.
fn expiry<Tz: TimeZone>(
    tz: &Tz,
    days: Option<u32>,
    until: Option<NaiveDate>,
    now: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>, (StatusCode, String)> {
    let today = now.with_timezone(tz).date_naive();
    let last = today + Duration::days(i64::from(MAX_DAYS));
    let day = match (until, days) {
        (Some(d), _) if d < today || d > last => {
            return Err((
                StatusCode::BAD_REQUEST,
                format!("until must be between {today} and {last}"),
            ))
        }
        (Some(d), _) => d,
        (None, None) => return Ok(None),
        (None, Some(d)) if d > MAX_DAYS => {
            return Err((
                StatusCode::BAD_REQUEST,
                format!("days must be between 0 and {MAX_DAYS}"),
            ))
        }
        (None, Some(d)) => today + Duration::days(i64::from(d)),
    };
    Ok(Some(day_end(tz, day)))
}

fn video_path(output_dir: &std::path::Path, folder: &str) -> PathBuf {
    output_dir.join(folder).join(format!("{folder}.mp4"))
}

// ---------------------------------------------------------------------------
// Internal API
// ---------------------------------------------------------------------------

/// A share as the UI sees it.
#[derive(Serialize)]
pub struct ShareInfo {
    #[serde(flatten)]
    pub share: Share,
    /// Full link, `None` while no public address is set.
    pub url: Option<String>,
    /// Past its expiry: the link shows the "not valid" page until it is deleted.
    pub expired: bool,
}

#[derive(Serialize)]
pub struct SharesResponse {
    /// Address in use (saved, else stack default).
    pub public_url: String,
    /// Stack default from `SHARE_PUBLIC_URL`, `""` without one.
    pub default_url: String,
    /// A value saved in the settings overrides the stack default.
    pub own_url: bool,
    pub share_port: u16,
    pub shares: Vec<ShareInfo>,
}

fn info(share: Share, public_url: &str) -> ShareInfo {
    let url =
        (!public_url.is_empty()).then(|| format!("{}/{}/", link_base(public_url), share.token));
    let expired = share.is_expired(Utc::now());
    ShareInfo {
        share,
        url,
        expired,
    }
}

/// Removes the share with this token; `false` when there is none.
fn remove_share(store: &mut ShareStore, token: &str) -> bool {
    let before = store.shares.len();
    store.shares.retain(|s| s.token != token);
    store.shares.len() != before
}

/// Removes all shares expired at `now`; returns how many.
fn remove_expired(store: &mut ShareStore, now: DateTime<Utc>) -> usize {
    let before = store.shares.len();
    store.shares.retain(|s| !s.is_expired(now));
    before - store.shares.len()
}

pub fn share_port() -> u16 {
    std::env::var("SHARE_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(DEFAULT_SHARE_PORT)
}

/// Routes for the main port, under `/api/shares`.
pub fn api_routes() -> Router<AppState> {
    Router::new()
        .route("/api/shares", get(list_shares).post(create_share))
        .route("/api/shares/settings", put(update_settings))
        .route("/api/shares/expired", delete(delete_expired))
        .route(
            "/api/shares/{token}",
            patch(update_share).delete(delete_share),
        )
        .route("/api/internal/shares", get(internal_shares))
        .route(
            "/api/internal/shares/{id}",
            delete(internal_revoke).patch(internal_change),
        )
}

/// Stack variable with the key of the link list for Smart Albums.
const ENV_SHARES_API_KEY: &str = "SHARES_API_KEY";

/// What the key check of the link list says.
#[derive(Debug, PartialEq)]
enum KeyCheck {
    /// No key set: the list does not exist (404).
    Off,
    /// Missing or wrong key (401).
    Refused,
    Ok,
}

/// `Authorization: Bearer <key>` against the configured key, in constant time.
fn check_key(configured: &str, headers: &HeaderMap) -> KeyCheck {
    use subtle::ConstantTimeEq;
    let configured = configured.trim();
    if configured.is_empty() {
        return KeyCheck::Off;
    }
    let given = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or("");
    if bool::from(given.as_bytes().ct_eq(configured.as_bytes())) {
        KeyCheck::Ok
    } else {
        KeyCheck::Refused
    }
}

/// Answer for a refused key (404 without key, 401 for a missing or wrong
/// one); `None` when the key fits.
fn key_refusal(configured: &str, headers: &HeaderMap) -> Option<Response> {
    match check_key(configured, headers) {
        KeyCheck::Off => Some(StatusCode::NOT_FOUND.into_response()),
        KeyCheck::Refused => Some(
            (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "unauthorized" })),
            )
                .into_response(),
        ),
        KeyCheck::Ok => None,
    }
}

fn configured_key() -> String {
    std::env::var(ENV_SHARES_API_KEY).unwrap_or_default()
}

/// One link in the list for Smart Albums (docs/shares-api.md there).
#[derive(Serialize, Debug, PartialEq)]
struct ListedShare {
    id: String,
    title: String,
    url: Option<String>,
    item: String,
    person: Option<String>,
    created: DateTime<Utc>,
    /// Start of validity, `null` = at once (design decision 39).
    #[serde(rename = "validFrom")]
    valid_from: Option<DateTime<Utc>>,
    expires: Option<DateTime<Utc>>,
    protected: bool,
    views: Option<u64>,
    /// Views per local day, newest first (design decision 37).
    #[serde(rename = "viewDays")]
    view_days: Vec<ViewDay>,
    preview: Option<String>,
    open: String,
    /// Smart Albums may revoke it (`DELETE /api/internal/shares/<id>`).
    revocable: bool,
    /// What Smart Albums may change (design decision 48).
    actions: &'static [&'static str],
    /// `false` = switched off, the address stays (design decision 48).
    active: bool,
    /// When it was switched off, `null` while active.
    #[serde(rename = "offSince")]
    off_since: Option<DateTime<Utc>>,
    /// The share page offers the video for download.
    download: bool,
}

/// What Smart Albums may change on a link (design decision 48). No
/// `password`: links have none.
const ACTIONS: &[&str] = &["expiry", "validFrom", "download", "off", "delete"];

/// Name of the timelapse: person (or folder name) and the version stamp.
fn item_name(person: Option<&str>, folder: &str) -> String {
    let (base, stamp) = crate::utils::split_folder_version(folder);
    let name = person
        .map(str::to_string)
        .unwrap_or_else(|| base.replace('_', " ").trim().to_string());
    match stamp {
        // 2026-11-12_1430 → 2026-11-12 14:30 (as the app shows the version)
        Some(s) if s.len() >= 15 => format!("{name} · {} {}:{}", &s[..10], &s[11..13], &s[13..15]),
        Some(s) => format!("{name} · {s}"),
        None => name,
    }
}

fn listed(share: &Share, person: Option<String>, public_url: &str, app_url: &str) -> ListedShare {
    let url = info(share.clone(), public_url).url;
    let title = if share.title.is_empty() {
        fallback_title(person.clone(), &share.folder)
    } else {
        share.title.clone()
    };
    ListedShare {
        id: share.token.clone(),
        title,
        preview: url.as_ref().map(|u| format!("{u}poster.jpg")),
        url,
        item: item_name(person.as_deref(), &share.folder),
        person,
        created: share.created_at,
        valid_from: share.valid_from,
        expires: share.expires_at,
        protected: false,
        views: Some(share.views),
        view_days: view_days(&share.view_days, local_today()),
        open: format!("{app_url}/?open={}", urlencoding::encode(&share.folder)),
        revocable: true,
        actions: ACTIONS,
        active: share.active,
        off_since: share.off_since,
        download: share.download,
    }
}

/// The list entry of `s`, `None` when its video is gone (the link no longer
/// works).
async fn listed_entry(
    output_dir: &std::path::Path,
    s: &Share,
    public_url: &str,
    app_url: &str,
) -> Option<ListedShare> {
    if validate_path_component(&s.folder, "folder name").is_err()
        || tokio::fs::metadata(video_path(output_dir, &s.folder))
            .await
            .is_err()
    {
        return None;
    }
    let person = crate::run_info::read(&output_dir.join(&s.folder))
        .await
        .as_ref()
        .and_then(|r| r.get("person_name"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string);
    Some(listed(s, person, public_url, app_url))
}

/// `GET /api/internal/shares`: all links (expired ones too, newest first)
/// for the overview "Shared Links" in Smart Albums. Needs
/// `Authorization: Bearer <SHARES_API_KEY>` instead of a login; without the
/// variable the list does not exist.
async fn internal_shares(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(refused) = key_refusal(&configured_key(), &headers) {
        return refused;
    }
    let register = crate::web::family::Register::from_env();
    let app_url = register.own_url().unwrap_or_else(|| origin(&headers));
    let output_dir = state.config.read().await.output_dir.clone();
    let store = {
        let _guard = LOCK.lock().await;
        load().await
    };
    let public_url = effective_url(&store.public_url, &env_public_url());
    let mut list = Vec::with_capacity(store.shares.len());
    for s in &store.shares {
        if let Some(entry) = listed_entry(&output_dir, s, &public_url, &app_url).await {
            list.push(entry);
        }
    }
    list.sort_by_key(|s| std::cmp::Reverse(s.created));
    Json(serde_json::json!({
        "source": register.own_id,
        "version": crate::web::VersionInfo::current().version,
        "shares": list,
    }))
    .into_response()
}

/// `DELETE /api/internal/shares/{id}`: Smart Albums revokes a link (design
/// decision 35), with the same key as the list. Like "Revoke" in the app:
/// the link is gone, the timelapse stays. 204 when revoked, 404 when there
/// is no such link (any more), so a repeated call does no harm.
async fn internal_revoke(Path(id): Path<String>, headers: HeaderMap) -> Response {
    if let Some(refused) = key_refusal(&configured_key(), &headers) {
        return refused;
    }
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    if !remove_share(&mut store, &id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Err(e) = save(&store).await {
        return e.into_response();
    }
    tracing::info!("Share revoked by Smart Albums");
    StatusCode::NO_CONTENT.into_response()
}

/// A refused change from Smart Albums: `400` with `error` and `field`.
#[derive(Debug, PartialEq)]
struct FieldError {
    field: Option<&'static str>,
    error: String,
}

impl FieldError {
    fn new(field: Option<&'static str>, error: impl Into<String>) -> Self {
        Self {
            field,
            error: error.into(),
        }
    }
}

impl IntoResponse for FieldError {
    fn into_response(self) -> Response {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": self.error, "field": self.field })),
        )
            .into_response()
    }
}

/// A change from Smart Albums; `None` = keep, `Some(None)` = remove.
#[derive(Debug, Default, PartialEq)]
struct Change {
    expires: Option<Option<DateTime<Utc>>>,
    valid_from: Option<Option<DateTime<Utc>>>,
    download: Option<bool>,
    active: Option<bool>,
}

/// An ISO 8601 time or `null`.
fn time_or_null(
    value: &serde_json::Value,
    field: &'static str,
) -> Result<Option<DateTime<Utc>>, FieldError> {
    match value {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::String(s) => DateTime::parse_from_rfc3339(s.trim())
            .map(|t| Some(t.with_timezone(&Utc)))
            .map_err(|_| FieldError::new(Some(field), format!("{field} is not an ISO 8601 time"))),
        _ => Err(FieldError::new(
            Some(field),
            format!("{field} must be an ISO 8601 time or null"),
        )),
    }
}

/// Reads the body of `PATCH /api/internal/shares/<id>`. Every field must be
/// one Face-Timelapse can change (see [`ACTIONS`]); otherwise nothing changes.
fn parse_change(body: &[u8]) -> Result<Change, FieldError> {
    let data: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| FieldError::new(None, "body is not JSON"))?;
    let obj = data
        .as_object()
        .ok_or_else(|| FieldError::new(None, "body must be a JSON object"))?;
    if obj.is_empty() {
        return Err(FieldError::new(None, "nothing to change"));
    }
    let mut change = Change::default();
    for (key, value) in obj {
        match key.as_str() {
            "expires" => change.expires = Some(time_or_null(value, "expires")?),
            "validFrom" => change.valid_from = Some(time_or_null(value, "validFrom")?),
            "download" => {
                change.download = Some(value.as_bool().ok_or_else(|| {
                    FieldError::new(Some("download"), "download must be true or false")
                })?)
            }
            "password" => {
                return Err(FieldError::new(
                    Some("password"),
                    "Face-Timelapse links have no password",
                ))
            }
            "active" => {
                change.active = Some(value.as_bool().ok_or_else(|| {
                    FieldError::new(Some("active"), "active must be true or false")
                })?)
            }
            _ => return Err(FieldError::new(None, format!("unknown field {key}"))),
        }
    }
    Ok(change)
}

/// Applies `change` to `share`, or nothing when the link would end before
/// it starts. The token (and so the address) never changes.
fn apply_change(share: &mut Share, change: &Change, now: DateTime<Utc>) -> Result<(), FieldError> {
    let start = change.valid_from.unwrap_or(share.valid_from);
    let end = change.expires.unwrap_or(share.expires_at);
    if let (Some(f), Some(e)) = (start, end) {
        if e <= f {
            let field = if change.expires.is_some() {
                "expires"
            } else {
                "validFrom"
            };
            return Err(FieldError::new(
                Some(field),
                "expires must be after validFrom",
            ));
        }
    }
    share.valid_from = start;
    share.expires_at = end;
    if let Some(d) = change.download {
        share.download = d;
    }
    if let Some(on) = change.active {
        share.set_active(on, now);
    }
    Ok(())
}

/// `PATCH /api/internal/shares/{id}`: Smart Albums changes validity or
/// download of a link (design decision 48), with the same key as the list.
/// All or nothing; answers with the changed link as in the list.
async fn internal_change(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    if let Some(refused) = key_refusal(&configured_key(), &headers) {
        return refused;
    }
    let change = match parse_change(&body) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let register = crate::web::family::Register::from_env();
    let app_url = register.own_url().unwrap_or_else(|| origin(&headers));
    let output_dir = state.config.read().await.output_dir.clone();
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    let public_url = effective_url(&store.public_url, &env_public_url());
    let Some(share) = store.shares.iter_mut().find(|s| s.token == id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut changed = share.clone();
    if let Err(e) = apply_change(&mut changed, &change, Utc::now()) {
        return e.into_response();
    }
    // Video gone: the link no longer works and is not in the list either
    let Some(entry) = listed_entry(&output_dir, &changed, &public_url, &app_url).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    *share = changed;
    if let Err(e) = save(&store).await {
        return e.into_response();
    }
    tracing::info!("Share changed by Smart Albums");
    Json(entry).into_response()
}

/// All shares, expired ones included (marked `expired`, so they can be
/// looked at and deleted). Shares whose video is gone are dropped.
async fn list_shares(
    State(state): State<AppState>,
) -> Result<Json<SharesResponse>, (StatusCode, String)> {
    let output_dir = state.config.read().await.output_dir.clone();
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    let before = store.shares.len();
    let mut keep = Vec::with_capacity(before);
    for s in store.shares.drain(..) {
        if tokio::fs::metadata(video_path(&output_dir, &s.folder))
            .await
            .is_ok()
        {
            keep.push(s);
        }
    }
    store.shares = keep;
    if store.shares.len() != before {
        save(&store).await?;
    }
    let default_url = env_public_url();
    let public_url = effective_url(&store.public_url, &default_url);
    Ok(Json(SharesResponse {
        shares: store
            .shares
            .into_iter()
            .map(|s| info(s, &public_url))
            .collect(),
        own_url: !store.public_url.is_empty(),
        public_url,
        default_url,
        share_port: share_port(),
    }))
}

#[derive(Deserialize)]
pub struct SettingsRequest {
    pub public_url: String,
}

async fn update_settings(
    Json(req): Json<SettingsRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let url = normalize_url(&req.public_url).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    store.public_url = url.clone();
    save(&store).await?;
    // Empty = back to the stack default
    let public_url = effective_url(&url, &env_public_url());
    Ok(Json(
        serde_json::json!({ "public_url": public_url, "own_url": !url.is_empty() }),
    ))
}

#[derive(Deserialize)]
pub struct CreateRequest {
    pub folder: String,
    #[serde(default)]
    pub title: String,
    /// Validity in days from today (0 = today), `None` = until revoked.
    pub days: Option<u32>,
    /// Valid until the end of this day (instead of `days`).
    #[serde(default)]
    pub until: Option<NaiveDate>,
    /// Valid from this day on (00:00 local time); missing or today = at once.
    #[serde(default)]
    pub valid_from: Option<NaiveDate>,
    #[serde(default)]
    pub download: bool,
    #[serde(default)]
    pub photos: bool,
}

async fn create_share(
    State(state): State<AppState>,
    Json(req): Json<CreateRequest>,
) -> Result<Json<ShareInfo>, (StatusCode, String)> {
    validate_path_component(&req.folder, "folder name")
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let output_dir = state.config.read().await.output_dir.clone();
    if tokio::fs::metadata(video_path(&output_dir, &req.folder))
        .await
        .is_err()
    {
        return Err((
            StatusCode::NOT_FOUND,
            "Dieser Zeitraffer hat kein Video".into(),
        ));
    }
    let now = Utc::now();
    let start = valid_from(&chrono::Local, req.valid_from, now)?;
    let expires_at = expiry(&chrono::Local, req.days, req.until, now)?;
    check_span(start, expires_at)?;
    let share = Share {
        token: new_token(),
        folder: req.folder,
        title: clean_title(&req.title),
        created_at: now,
        valid_from: start,
        expires_at,
        download: req.download,
        photos: req.photos,
        views: 0,
        last_viewed_at: None,
        view_days: BTreeMap::new(),
        active: true,
        off_since: None,
    };
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    store.shares.push(share.clone());
    save(&store).await?;
    tracing::info!("Shared {} until {:?}", share.folder, share.expires_at);
    let public_url = effective_url(&store.public_url, &env_public_url());
    Ok(Json(info(share, &public_url)))
}

#[derive(Deserialize)]
pub struct UpdateRequest {
    pub title: Option<String>,
    /// New validity counted from today; `null` = until revoked, missing = keep.
    #[serde(default, deserialize_with = "present")]
    pub days: Option<Option<u32>>,
    /// New validity until the end of this day (instead of `days`).
    #[serde(default)]
    pub until: Option<NaiveDate>,
    /// New start day; `null` = at once, missing = keep.
    #[serde(default, deserialize_with = "present")]
    pub valid_from: Option<Option<NaiveDate>>,
    pub download: Option<bool>,
    pub photos: Option<bool>,
    /// Switch "Aktiv" (design decision 48); the address stays.
    pub active: Option<bool>,
}

/// Tells a field sent as `null` (`Some(None)`) from a missing one (`None`).
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

async fn update_share(
    Path(token): Path<String>,
    Json(req): Json<UpdateRequest>,
) -> Result<Json<ShareInfo>, (StatusCode, String)> {
    let now = Utc::now();
    let expires_at = match (req.until, req.days) {
        (Some(until), _) => Some(expiry(&chrono::Local, None, Some(until), now)?),
        (None, Some(days)) => Some(expiry(&chrono::Local, days, None, now)?),
        (None, None) => None,
    };
    let start = match req.valid_from {
        Some(day) => Some(valid_from(&chrono::Local, day, now)?),
        None => None,
    };
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    let share = store
        .shares
        .iter_mut()
        .find(|s| s.token == token)
        .ok_or((StatusCode::NOT_FOUND, "Link nicht gefunden".to_string()))?;
    let new_start = start.unwrap_or(share.valid_from);
    let new_end = expires_at.unwrap_or(share.expires_at);
    check_span(new_start, new_end)?;
    share.valid_from = new_start;
    share.expires_at = new_end;
    if let Some(d) = req.download {
        share.download = d;
    }
    if let Some(p) = req.photos {
        share.photos = p;
    }
    if let Some(on) = req.active {
        share.set_active(on, now);
    }
    if let Some(title) = req.title {
        share.title = clean_title(&title);
    }
    let share = share.clone();
    save(&store).await?;
    let public_url = effective_url(&store.public_url, &env_public_url());
    Ok(Json(info(share, &public_url)))
}

async fn delete_share(Path(token): Path<String>) -> Result<StatusCode, (StatusCode, String)> {
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    if !remove_share(&mut store, &token) {
        return Err((StatusCode::NOT_FOUND, "Link nicht gefunden".into()));
    }
    save(&store).await?;
    tracing::info!("Share revoked");
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes all expired shares; answers with `{ "removed": n }`.
async fn delete_expired() -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    let removed = remove_expired(&mut store, Utc::now());
    if removed > 0 {
        save(&store).await?;
        tracing::info!("Removed {removed} expired shares");
    }
    Ok(Json(serde_json::json!({ "removed": removed })))
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

/// Repeated opens from the same address within this time count once.
const VIEW_WINDOW: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Last counted open per (token, address); only in memory.
static RECENT_VIEWS: std::sync::Mutex<
    Option<std::collections::HashMap<(String, IpAddr), Instant>>,
> = std::sync::Mutex::new(None);

/// User agents of bots, crawlers and link previews (messengers, social networks).
fn is_bot(user_agent: &str) -> bool {
    const MARKERS: &[&str] = &[
        "bot",
        "crawler",
        "spider",
        "preview",
        "whatsapp",
        "slack",
        "telegram",
        "facebookexternalhit",
        "facebookcatalog",
        "discord",
        "skype",
        "linkedin",
        "pinterest",
        "embedly",
        "vkshare",
        "quora link",
        "outbrain",
        "headless",
        "lighthouse",
        "curl",
        "wget",
        "python-requests",
        "go-http-client",
    ];
    let ua = user_agent.to_ascii_lowercase();
    ua.trim().is_empty() || MARKERS.iter().any(|m| ua.contains(m))
}

/// Whether a request for the share page is a view: not HEAD, not a bot.
fn counts_as_view(method: &Method, headers: &HeaderMap) -> bool {
    if method == Method::HEAD {
        return false;
    }
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    !is_bot(ua)
}

/// `true` when this address has not opened this link within [`VIEW_WINDOW`];
/// remembers the open and forgets entries older than the window.
fn first_view(
    recent: &mut std::collections::HashMap<(String, IpAddr), Instant>,
    token: &str,
    ip: IpAddr,
    now: Instant,
) -> bool {
    recent.retain(|_, t| now.duration_since(*t) < VIEW_WINDOW);
    let key = (token.to_string(), ip);
    if recent.contains_key(&key) {
        return false;
    }
    recent.insert(key, now);
    true
}

/// Adds one view to the share, also for the local day `today`; `false`
/// when it is gone.
fn add_view(store: &mut ShareStore, token: &str, now: DateTime<Utc>, today: NaiveDate) -> bool {
    match store.shares.iter_mut().find(|s| s.token == token) {
        Some(s) => {
            s.views += 1;
            s.last_viewed_at = Some(now);
            *s.view_days.entry(today).or_default() += 1;
            s.view_days.retain(|&d, _| recent_day(d, today));
            true
        }
        None => false,
    }
}

/// Counts an open of the share page, if it is a view (see the module doc).
async fn record_view(token: &str, method: &Method, headers: &HeaderMap, peer: Option<IpAddr>) {
    if !counts_as_view(method, headers) {
        return;
    }
    let ip = crate::web::auth::client_ip(peer, headers);
    let first = {
        let mut guard = RECENT_VIEWS.lock().unwrap_or_else(|e| e.into_inner());
        first_view(
            guard.get_or_insert_with(Default::default),
            token,
            ip,
            Instant::now(),
        )
    };
    if !first {
        return;
    }
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    if add_view(&mut store, token, Utc::now(), local_today()) {
        if let Err((_, e)) = save(&store).await {
            tracing::warn!("Cannot count share view: {e}");
        }
    }
}

// ---------------------------------------------------------------------------
// Public listener
// ---------------------------------------------------------------------------

/// Router for the public port: only shared links, nothing else.
pub fn public_router(state: AppState) -> Router {
    Router::new()
        // `/<prefix>/<token>/`, the prefix being the path of the public
        // address (a links host shared by several apps). Old `/s/<token>`
        // links are gone: they get the "not valid" page.
        .route("/{prefix}/{token}", get(share_page))
        .route("/{prefix}/{token}/", get(share_page))
        .route("/{prefix}/{token}/video.mp4", get(share_video))
        .route("/{prefix}/{token}/poster.jpg", get(share_poster))
        .route("/{prefix}/{token}/photos.zip", get(share_photos))
        .route("/favicon.svg", get(crate::web::auth::favicon))
        .route("/{prefix}/favicon.svg", get(crate::web::auth::favicon))
        .route(
            "/robots.txt",
            get(|| async { robots_txt(&current_prefix().await) }),
        )
        .fallback(|| async { nothing_here(&current_prefix().await) })
        .layer(SetResponseHeaderLayer::overriding(
            header::HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex, nofollow"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .with_state(state)
}

/// Crawlers may see the links area only (the pages say noindex anyway).
fn robots_txt(prefix: &str) -> String {
    format!("User-agent: *\nAllow: {prefix}/\nDisallow: /\n")
}

/// Any other address of the public port.
fn nothing_here(prefix: &str) -> Response {
    let example = format!(
        "Diese Adresse allein zeigt nichts an. Öffne den ganzen Link, den du bekommen hast. Er sieht etwa so aus: …{prefix}/ und dann eine lange Folge von Buchstaben und Zahlen."
    );
    message_page(
        "",
        StatusCode::NOT_FOUND,
        "Hier liegt kein Zeitraffer",
        &[example.as_str()],
    )
}

/// Why a link can't be opened.
enum Lookup {
    Found(Share, PathBuf),
    /// Valid from this time on (design decision 39).
    NotYet(DateTime<Utc>),
    /// Switched off (design decision 48).
    Off,
    Expired,
    Missing,
}

async fn lookup(state: &AppState, token: &str) -> Lookup {
    if !valid_token(token) {
        return Lookup::Missing;
    }
    let output_dir = state.config.read().await.output_dir.clone();
    let share = {
        let _guard = LOCK.lock().await;
        load().await.shares.into_iter().find(|s| s.token == token)
    };
    let Some(share) = share else {
        return Lookup::Missing;
    };
    let now = Utc::now();
    if share.is_expired(now) {
        return Lookup::Expired;
    }
    if !share.active {
        return Lookup::Off;
    }
    if let Some(from) = share.valid_from.filter(|_| share.is_pending(now)) {
        return Lookup::NotYet(from);
    }
    if validate_path_component(&share.folder, "folder name").is_err() {
        return Lookup::Missing;
    }
    let video = video_path(&output_dir, &share.folder);
    if tokio::fs::metadata(&video).await.is_err() {
        return Lookup::Missing;
    }
    Lookup::Found(share, video)
}

/// Whether the visitor's browser prefers English (`Accept-Language`); the
/// share pages are German otherwise.
fn visitor_english(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|first| first.trim().to_ascii_lowercase())
        .is_some_and(|first| !first.is_empty() && !first.starts_with("de"))
}

/// "Dieser Link ist ab 24.12.2026 gültig." in the visitor's language, the
/// start day in local time.
fn not_yet_text(from: DateTime<Utc>, english: bool) -> String {
    let day = from.with_timezone(&chrono::Local).date_naive();
    if english {
        format!("This link is valid from {}.", day.format("%-d %b %Y"))
    } else {
        format!("Dieser Link ist ab {} gültig.", day.format("%d.%m.%Y"))
    }
}

fn not_available(l: Lookup, root: &str, headers: &HeaderMap) -> Response {
    if let Lookup::Off = l {
        // Switched off: hint page without any content of the link
        let english = visitor_english(headers);
        let (title, text) = if english {
            (
                "Link not active",
                [
                    "This link is not active at the moment.",
                    "Ask the person who sent it to you.",
                ],
            )
        } else {
            (
                "Link nicht aktiv",
                [
                    "Dieser Link ist im Moment nicht aktiv.",
                    "Frag die Person, die ihn dir geschickt hat.",
                ],
            )
        };
        return message_page_in(root, StatusCode::FORBIDDEN, english, title, &text);
    }
    if let Lookup::NotYet(from) = l {
        // Hint page without any content of the link
        let english = visitor_english(headers);
        return message_page_in(
            root,
            StatusCode::FORBIDDEN,
            english,
            &not_yet_text(from, english),
            &[],
        );
    }
    // Same text for expired, revoked and unknown links (like Mosaik-Share);
    // only the status code tells them apart.
    let status = match l {
        Lookup::Expired => StatusCode::GONE,
        _ => StatusCode::NOT_FOUND,
    };
    message_page(
        root,
        status,
        "Dieser Link gilt nicht (mehr)",
        &[
            "Der Link ist abgelaufen, wurde zurückgezogen oder ist nicht vollständig kopiert.",
            "Frag die Person, die ihn dir geschickt hat, nach einem neuen Link.",
        ],
    )
}

/// Address of this listener as the visitor sees it (behind the proxy).
fn origin(headers: &HeaderMap) -> String {
    let get = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.split(',').next().unwrap_or("").trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let host = get("x-forwarded-host")
        .or_else(|| get("host"))
        .unwrap_or_else(|| "localhost".into());
    let host: String = host
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
        .collect();
    let proto = match get("x-forwarded-proto").as_deref() {
        Some("http") => "http",
        Some(_) => "https",
        None if host.starts_with("localhost")
            || host.starts_with("127.")
            || host.starts_with("192.168.") =>
        {
            "http"
        }
        None => "https",
    };
    format!("{proto}://{host}")
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn expiry_text(share: &Share) -> String {
    match share.expires_at {
        Some(e) => format!("Link gültig bis {}", e.format("%d.%m.%Y")),
        None => String::new(),
    }
}

async fn share_page(
    State(state): State<AppState>,
    Path(path): Path<SharePath>,
    headers: HeaderMap,
    req: Request,
) -> Response {
    let Some(root) = path.root().await else {
        return not_available(Lookup::Missing, "", &headers);
    };
    let token = path.token;
    let (share, _) = match lookup(&state, &token).await {
        Lookup::Found(s, v) => (s, v),
        other => return not_available(other, &root, &headers),
    };
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip());
    record_view(&share.token, req.method(), &headers, peer).await;
    let base = format!("{}{root}/{}", origin(&headers), share.token);
    let output_dir = state.config.read().await.output_dir.clone();
    let title = page_title(&share, &output_dir).await;
    let t = esc(&title);
    let desc = esc(&expiry_text(&share));
    let mut buttons = String::new();
    if share.download {
        buttons += &format!(
            "<a class=\"dl\" href=\"{base}/video.mp4?download=1\" download=\"{}.mp4\">&#8681; Video herunterladen</a>",
            esc(&download_name(&share))
        );
    }
    if share.photos {
        buttons += &format!(
            "<a class=\"dl\" href=\"{base}/photos.zip\" download=\"{}-Fotos.zip\">&#8681; Fotos herunterladen (ZIP)</a>",
            esc(&download_name(&share))
        );
    }
    let download = if buttons.is_empty() {
        String::new()
    } else {
        format!("<div class=\"dls\">{buttons}</div>\n  ")
    };
    let umami = crate::web::analytics::share_tag(&root);
    let html = format!(
        r#"<!DOCTYPE html>
<html lang="de">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow">
<link rel="icon" type="image/svg+xml" href="{root}/favicon.svg">
<title>{t}</title>
<meta property="og:type" content="video.other">
<meta property="og:title" content="{t}">
<meta name="twitter:title" content="{t}">
<meta property="og:description" content="{desc}">
<meta property="og:url" content="{base}/">
<meta property="og:image" content="{base}/poster.jpg">
<meta property="og:image:type" content="image/jpeg">
<meta property="og:video" content="{base}/video.mp4">
<meta property="og:video:secure_url" content="{base}/video.mp4">
<meta property="og:video:type" content="video/mp4">
<meta name="twitter:card" content="summary_large_image">
{umami}<style>
  /* App palette (Mosaik design template), follows the system theme */
  :root {{ --bg: #f4f4f2; --card: #fff; --text: #23272b; --muted: #667; --line: #dcdcd8; --accent: #2f6f8f; --on-accent: #fff; --shadow: rgba(0, 0, 0, .15); color-scheme: light; }}
  @media (prefers-color-scheme: dark) {{
    :root {{ --bg: #17191b; --card: #222528; --text: #e8e8e6; --muted: #a0a4a8; --line: #3a3e42; --accent: #6db3d6; --on-accent: #111; --shadow: rgba(0, 0, 0, .5); color-scheme: dark; }}
  }}
  html, body {{ margin: 0; background: var(--bg); color: var(--text); font-family: system-ui, -apple-system, "Segoe UI", sans-serif; }}
  main {{ min-height: 100vh; box-sizing: border-box; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 14px; padding: 16px; }}
  h1 {{ font-size: 1.15rem; font-weight: 600; margin: 0; text-align: center; }}
  video {{ width: 100%; max-width: min(960px, calc((100vh - 120px) * 1)); max-height: calc(100vh - 120px); border-radius: 10px; background: #000; }}
  p {{ margin: 0; color: var(--muted); font-size: .85rem; }}
  .dl {{ display: inline-flex; align-items: center; gap: 8px; padding: 9px 18px; border-radius: 999px; background: var(--card); border: 1px solid var(--line); color: var(--text); text-decoration: none; font-size: .9rem; font-weight: 600; }}
  .dl:hover {{ border-color: var(--accent); color: var(--accent); }}
  .dl:focus-visible {{ outline: none; box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 20%, transparent); }}
  .dls {{ display: flex; flex-wrap: wrap; gap: 10px; justify-content: center; }}
</style>
</head>
<body>
<main>
  <h1>{t}</h1>
  <video src="{base}/video.mp4" poster="{base}/poster.jpg" controls playsinline preload="metadata"></video>
  {download}<p>{desc}</p>
</main>
</body>
</html>"#
    );
    let mut res = Html(html).into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

async fn share_video(
    State(state): State<AppState>,
    Path(path): Path<SharePath>,
    req: Request,
) -> Response {
    let Some(root) = path.root().await else {
        return not_available(Lookup::Missing, "", req.headers());
    };
    let token = path.token;
    let (share, video) = match lookup(&state, &token).await {
        Lookup::Found(s, v) => (s, v),
        other => return not_available(other, &root, req.headers()),
    };
    // Only links that allow it get the video as a download
    let attach = share.download
        && req
            .uri()
            .query()
            .is_some_and(|q| q.split('&').any(|p| p == "download=1"));
    let mut res = serve_file(video, req).await;
    if attach {
        let value = format!("attachment; filename=\"{}.mp4\"", download_name(&share));
        if let Ok(v) = HeaderValue::from_str(&value) {
            res.headers_mut().insert(header::CONTENT_DISPOSITION, v);
        }
    }
    res
}

/// `GET /<prefix>/{token}/photos.zip`: the edited photos, if the link allows it.
async fn share_photos(
    State(state): State<AppState>,
    Path(path): Path<SharePath>,
    req: Request,
) -> Response {
    let Some(root) = path.root().await else {
        return not_available(Lookup::Missing, "", req.headers());
    };
    let token = path.token;
    let (share, video) = match lookup(&state, &token).await {
        Lookup::Found(s, v) => (s, v),
        other => return not_available(other, &root, req.headers()),
    };
    if !share.photos {
        return message_page(
            &root,
            StatusCode::NOT_FOUND,
            "Fotos nicht freigegeben",
            &["Die Fotos dieses Zeitraffers sind nicht zum Herunterladen freigegeben."],
        );
    }
    let Some(zip) = ensure_photos_zip(&video).await else {
        return message_page(
            &root,
            StatusCode::NOT_FOUND,
            "Keine Fotos",
            &["Zu diesem Zeitraffer liegen keine bearbeiteten Fotos vor."],
        );
    };
    let mut res = serve_file(zip, req).await;
    let value = format!(
        "attachment; filename=\"{}-Fotos.zip\"",
        download_name(&share)
    );
    if let Ok(v) = HeaderValue::from_str(&value) {
        res.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    res
}

/// ZIP of the folder's `images/`, made again when a photo was added or
/// taken out since.
async fn ensure_photos_zip(video: &std::path::Path) -> Option<PathBuf> {
    let dir = video.parent()?.to_path_buf();
    let _guard = ZIP_LOCK.lock().await;
    let made = tokio::task::spawn_blocking(move || build_photos_zip(&dir))
        .await
        .ok()?;
    made.map_err(|e| tracing::warn!("Photos ZIP: {e}")).ok()
}

fn build_photos_zip(dir: &std::path::Path) -> std::io::Result<PathBuf> {
    let images = dir.join("images");
    let zip = dir.join(PHOTOS_ZIP);
    let modified = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified());
    let mut files: Vec<PathBuf> = std::fs::read_dir(&images)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png")
                })
        })
        .collect();
    if files.is_empty() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    files.sort();
    // The folder changes when photos are moved out or back in
    let newest = files
        .iter()
        .filter_map(|f| modified(f).ok())
        .chain(modified(&images).ok())
        .max();
    if let (Ok(z), Some(n)) = (modified(&zip), newest) {
        if z >= n {
            return Ok(zip);
        }
    }
    let entries: Vec<(String, PathBuf)> = files
        .into_iter()
        .filter_map(|f| Some((f.file_name()?.to_str()?.to_string(), f)))
        .collect();
    let tmp = dir.join(format!("share-photos-{}.tmp", new_token()));
    if let Err(e) = crate::web::zip_store::write_stored(&tmp, &entries) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, &zip)?;
    tracing::info!(
        "Photos ZIP made: {} ({} photos)",
        zip.display(),
        entries.len()
    );
    Ok(zip)
}

/// Title of the share page: the link's title or, for a link without one, the
/// name of the timelapse (as the app suggests it: "Zeitraffer – <name>").
async fn page_title(share: &Share, output_dir: &std::path::Path) -> String {
    if !share.title.is_empty() {
        return share.title.clone();
    }
    let run = crate::run_info::read(&output_dir.join(&share.folder)).await;
    let name = run
        .as_ref()
        .and_then(|r| r.get("person_name"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);
    fallback_title(name, &share.folder)
}

/// "Zeitraffer – <name>" from the name in run.json or the folder (without version).
fn fallback_title(person_name: Option<String>, folder: &str) -> String {
    let name = person_name.unwrap_or_else(|| {
        crate::utils::split_folder_version(folder)
            .0
            .replace('_', " ")
            .trim()
            .to_string()
    });
    if name.is_empty() {
        "Zeitraffer".into()
    } else {
        clean_title(&format!("Zeitraffer – {name}"))
    }
}

/// File name of a download (without extension): the title (or folder) in plain characters.
fn download_name(share: &Share) -> String {
    let src = if share.title.trim().is_empty() {
        &share.folder
    } else {
        &share.title
    };
    let mut name: String = src
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    while name.contains("__") {
        name = name.replace("__", "_");
    }
    let name = name.trim_matches('_');
    if name.is_empty() { "Zeitraffer" } else { name }.to_string()
}

async fn share_poster(
    State(state): State<AppState>,
    Path(path): Path<SharePath>,
    req: Request,
) -> Response {
    let Some(root) = path.root().await else {
        return not_available(Lookup::Missing, "", req.headers());
    };
    let token = path.token;
    let video = match lookup(&state, &token).await {
        Lookup::Found(_, v) => v,
        other => return not_available(other, &root, req.headers()),
    };
    match ensure_poster(&video).await {
        Some(poster) => serve_file(poster, req).await,
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Serve a file with range support (type from its extension: .mp4 / .jpg).
async fn serve_file(path: PathBuf, req: Request) -> Response {
    match ServeFile::new(path).oneshot(req).await {
        Ok(mut res) => {
            res.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, max-age=300"),
            );
            res.map(Body::new)
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Poster image for the link preview, taken from the video. Made again
/// when the video is newer (recompiled).
async fn ensure_poster(video: &std::path::Path) -> Option<PathBuf> {
    let poster = video.with_file_name(POSTER_NAME);
    let modified = |p: PathBuf| async move { tokio::fs::metadata(p).await.ok()?.modified().ok() };
    if let (Some(p), Some(v)) = (
        modified(poster.clone()).await,
        modified(video.to_path_buf()).await,
    ) {
        if p >= v {
            return Some(poster);
        }
    }
    let tmp = video.with_file_name(format!("share-poster-{}.jpg", new_token()));
    for seek in ["1", "0"] {
        let ok = tokio::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-ss",
                seek,
                "-i",
            ])
            .arg(video)
            .args([
                "-frames:v",
                "1",
                "-vf",
                "scale='min(1200,iw)':-2",
                "-q:v",
                "3",
            ])
            .arg(&tmp)
            .status()
            .await
            .is_ok_and(|s| s.success());
        if ok && tokio::fs::metadata(&tmp).await.is_ok_and(|m| m.len() > 0) {
            if tokio::fs::rename(&tmp, &poster).await.is_ok() {
                return Some(poster);
            }
            break;
        }
    }
    let _ = tokio::fs::remove_file(&tmp).await;
    None
}

/// Info page of the public port, same look as the Mosaik-Share pages.
fn message_page(root: &str, status: StatusCode, title: &str, paragraphs: &[&str]) -> Response {
    message_page_in(root, status, false, title, paragraphs)
}

/// Message page in German or (`english`) English.
fn message_page_in(
    root: &str,
    status: StatusCode,
    english: bool,
    title: &str,
    paragraphs: &[&str],
) -> Response {
    let (lang, about) = if english {
        (
            "en",
            "Timelapse videos are shared here. A video only opens with the personal link you were given.",
        )
    } else {
        (
            "de",
            "Hier werden Zeitraffer-Videos geteilt. Ein Video öffnet sich nur mit dem persönlichen Link, den du bekommen hast.",
        )
    };
    let text: String = paragraphs
        .iter()
        .map(|p| format!("<p>{}</p>", esc(p)))
        .collect();
    let html = format!(
        r#"<!DOCTYPE html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="robots" content="noindex, nofollow">
<meta name="referrer" content="no-referrer">
<link rel="icon" type="image/svg+xml" href="{root}/favicon.svg">
<title>Face-Timelapse</title>
<style>
  /* App palette (Mosaik design template), follows the system theme */
  :root {{ --bg: #f4f4f2; --card: #fff; --text: #23272b; --muted: #667; --line: #dcdcd8; --accent: #2f6f8f; --on-accent: #fff; --shadow: rgba(0, 0, 0, .15); color-scheme: light; }}
  @media (prefers-color-scheme: dark) {{
    :root {{ --bg: #17191b; --card: #222528; --text: #e8e8e6; --muted: #a0a4a8; --line: #3a3e42; --accent: #6db3d6; --on-accent: #111; --shadow: rgba(0, 0, 0, .5); color-scheme: dark; }}
  }}
  * {{ box-sizing: border-box; }}
  html, body {{ margin: 0; min-height: 100%; background: var(--bg); color: var(--text);
    font: 16px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; }}
  body {{ display: flex; align-items: center; justify-content: center; min-height: 100vh;
    padding: max(24px, env(safe-area-inset-top)) 16px max(24px, env(safe-area-inset-bottom)); }}
  main {{ background: var(--card); border-radius: 14px; padding: 32px 28px; max-width: 460px; width: 100%; text-align: center;
    box-shadow: 0 10px 40px var(--shadow); }}
  /* Word mark: brand/timelapse-logo.svg inline, in the accent of the theme */
  .logo {{ height: 36px; display: flex; justify-content: center; align-items: center; margin-bottom: 18px; }}
  .logo svg {{ fill: var(--accent); }}
  h1 {{ font-size: 22px; margin: 0 0 6px; font-weight: 600; }}
  .kicker {{ color: var(--muted); font-size: 13px; letter-spacing: .06em; text-transform: uppercase; margin: 0 0 14px; }}
  p {{ margin: 0 0 12px; color: var(--text); }}
  p.muted {{ color: var(--muted); font-size: 14px; margin: 18px 0 0; }}
</style>
</head>
<body>
<main>
  <div class="logo" aria-hidden="true"><svg viewBox="0 0 118 22" width="118" height="22"><rect width="16" height="22" rx="2" opacity=".2"/><rect x="20" width="16" height="22" rx="2" opacity=".4"/><rect x="40" width="16" height="22" rx="2" opacity=".6"/><rect x="60" width="16" height="22" rx="2" opacity=".8"/><rect x="80" width="16" height="22" rx="2"/><path d="M104 2 118 11 104 20z"/></svg></div>
  <p class="kicker">Face-Timelapse</p>
  <h1>{t}</h1>
  {text}
  <p class="muted">{about}</p>
</main>
</body>
</html>"#,
        t = esc(title),
    );
    (status, Html(html)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_normalized() {
        assert_eq!(normalize_url(" ").unwrap(), "");
        assert_eq!(
            normalize_url("yourtimelapse.example.org/").unwrap(),
            "https://yourtimelapse.example.org"
        );
        assert_eq!(
            normalize_url("http://host:5001").unwrap(),
            "http://host:5001"
        );
        assert!(normalize_url("ftp://x").is_err());
        assert!(normalize_url("https://a\"b").is_err());
    }

    #[test]
    fn tokens_are_checked() {
        assert!(valid_token(&new_token()));
        assert!(!valid_token("../etc"));
        assert!(!valid_token("abc"));
    }

    #[test]
    fn expiry_rules() {
        let now = Utc::now();
        let utc = Utc;
        let today = now.date_naive();
        let end = |d: i64| Some(day_end(&utc, today + Duration::days(d)));
        assert_eq!(expiry(&utc, None, None, now).unwrap(), None);
        assert_eq!(expiry(&utc, Some(0), None, now).unwrap(), end(0));
        assert_eq!(expiry(&utc, Some(1), None, now).unwrap(), end(1));
        assert_eq!(expiry(&utc, Some(7), None, now).unwrap(), end(7));
        assert_eq!(expiry(&utc, Some(365), None, now).unwrap(), end(365));
        assert!(expiry(&utc, Some(MAX_DAYS + 1), None, now).is_err());
        // until wins over days, from today on
        let until = today + Duration::days(3);
        assert_eq!(expiry(&utc, Some(7), Some(until), now).unwrap(), end(3));
        assert_eq!(expiry(&utc, None, Some(today), now).unwrap(), end(0));
        assert!(expiry(&utc, None, Some(today - Duration::days(1)), now).is_err());
        let s = Share {
            token: new_token(),
            folder: "a".into(),
            title: String::new(),
            created_at: now,
            valid_from: None,
            expires_at: Some(now - Duration::seconds(1)),
            download: false,
            photos: false,
            views: 0,
            last_viewed_at: None,
            view_days: BTreeMap::new(),
            active: true,
            off_since: None,
        };
        assert_eq!(
            download_name(&Share {
                title: "Anna – 2024!".into(),
                ..s.clone()
            }),
            "Anna_2024"
        );
        assert!(s.is_expired(now));
    }

    #[test]
    fn origin_uses_proxy_headers() {
        let mut h = HeaderMap::new();
        h.insert(
            "host",
            HeaderValue::from_static("yourtimelapse.example.org"),
        );
        assert_eq!(origin(&h), "https://yourtimelapse.example.org");
        h.insert("x-forwarded-proto", HeaderValue::from_static("http"));
        assert_eq!(origin(&h), "http://yourtimelapse.example.org");
        let mut h = HeaderMap::new();
        h.insert("host", HeaderValue::from_static("evil\"<x>.ch"));
        assert_eq!(origin(&h), "https://evilx.ch");
    }

    fn share(token: &str, expires_at: Option<DateTime<Utc>>) -> Share {
        Share {
            token: token.into(),
            folder: "Anna_2024-01-01_1200".into(),
            title: String::new(),
            created_at: Utc::now() - Duration::days(10),
            valid_from: None,
            expires_at,
            download: false,
            photos: false,
            views: 0,
            last_viewed_at: None,
            view_days: BTreeMap::new(),
            active: true,
            off_since: None,
        }
    }

    #[test]
    fn list_marks_expired_shares() {
        let now = Utc::now();
        let old = info(share("a", Some(now - Duration::days(1))), "https://x.ch");
        let open = info(share("b", None), "");
        let later = info(share("c", Some(now + Duration::days(1))), "https://x.ch");
        assert!(old.expired);
        assert_eq!(old.url.as_deref(), Some("https://x.ch/face-timelapses/a/"));
        assert!(!open.expired);
        assert_eq!(open.url, None);
        assert!(!later.expired);
        let json = serde_json::to_value(&old).unwrap();
        assert_eq!(json["expired"], true);
        assert_eq!(json["token"], "a");
        assert_eq!(json["folder"], "Anna_2024-01-01_1200");
    }

    #[test]
    fn bots_and_head_do_not_count() {
        let ua = |v: &'static str| {
            let mut h = HeaderMap::new();
            h.insert(header::USER_AGENT, HeaderValue::from_static(v));
            h
        };
        let firefox =
            ua("Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0");
        let iphone = ua("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148");
        assert!(counts_as_view(&Method::GET, &firefox));
        assert!(counts_as_view(&Method::GET, &iphone));
        assert!(!counts_as_view(&Method::HEAD, &firefox));
        assert!(!counts_as_view(&Method::GET, &HeaderMap::new()));
        for bot in [
            "WhatsApp/2.23.20.0 A",
            "Slackbot-LinkExpanding 1.0 (+https://api.slack.com/robots)",
            "TelegramBot (like TwitterBot)",
            "facebookexternalhit/1.1 (+http://www.facebook.com/externalhit_uatext.php)",
            "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)",
            "Twitterbot/1.0",
            "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)",
            "Mozilla/5.0 (compatible; SomeCrawler/1.0)",
            "Mozilla/5.0 (compatible; link preview)",
        ] {
            assert!(!counts_as_view(&Method::GET, &ua(bot)), "{bot}");
        }
    }

    #[test]
    fn same_address_counts_once_per_30_minutes() {
        let mut recent = std::collections::HashMap::new();
        let t0 = Instant::now();
        let a = IpAddr::from([10, 0, 0, 1]);
        let b = IpAddr::from([10, 0, 0, 2]);
        assert!(first_view(&mut recent, "x", a, t0));
        assert!(!first_view(
            &mut recent,
            "x",
            a,
            t0 + std::time::Duration::from_secs(60)
        ));
        assert!(!first_view(
            &mut recent,
            "x",
            a,
            t0 + std::time::Duration::from_secs(29 * 60)
        ));
        // Another address, or another link from the same address, counts
        assert!(first_view(
            &mut recent,
            "x",
            b,
            t0 + std::time::Duration::from_secs(60)
        ));
        assert!(first_view(
            &mut recent,
            "y",
            a,
            t0 + std::time::Duration::from_secs(60)
        ));
        // After 30 minutes it counts again
        assert!(first_view(
            &mut recent,
            "x",
            a,
            t0 + std::time::Duration::from_secs(30 * 60)
        ));
    }

    #[test]
    fn views_are_stored_with_the_share() {
        let now = Utc::now();
        let mut store = ShareStore {
            public_url: String::new(),
            shares: vec![share("a", None)],
        };
        let today = local_today();
        assert!(add_view(&mut store, "a", now, today));
        assert!(add_view(&mut store, "a", now, today));
        assert!(!add_view(&mut store, "zz", now, today));
        assert_eq!(store.shares[0].view_days[&today], 2);
        assert_eq!(store.shares[0].views, 2);
        assert_eq!(store.shares[0].last_viewed_at, Some(now));
        // Old shares without the fields load with 0 views
        let old: Share = serde_json::from_str(
            r#"{"token":"a","folder":"f","created_at":"2026-01-01T00:00:00Z","expires_at":null}"#,
        )
        .unwrap();
        assert_eq!(old.views, 0);
        assert_eq!(old.last_viewed_at, None);
        assert!(old.view_days.is_empty());
        let json = serde_json::to_value(info(store.shares[0].clone(), "")).unwrap();
        assert_eq!(json["views"], 2);
        assert!(json["last_viewed_at"].is_string());
    }

    #[test]
    fn delete_one_share() {
        let mut store = ShareStore {
            public_url: String::new(),
            shares: vec![share("a", None), share("b", None)],
        };
        assert!(remove_share(&mut store, "a"));
        assert!(!remove_share(&mut store, "a"));
        assert_eq!(store.shares.len(), 1);
        assert_eq!(store.shares[0].token, "b");
    }

    #[test]
    fn delete_expired_shares() {
        let now = Utc::now();
        let mut store = ShareStore {
            public_url: String::new(),
            shares: vec![
                share("a", Some(now - Duration::days(1))),
                share("b", None),
                share("c", Some(now + Duration::days(1))),
                share("d", Some(now)),
            ],
        };
        assert_eq!(remove_expired(&mut store, now), 2);
        let left: Vec<_> = store.shares.iter().map(|s| s.token.as_str()).collect();
        assert_eq!(left, ["b", "c"]);
        assert_eq!(remove_expired(&mut store, now), 0);
    }

    async fn call(router: Router, method: &str, uri: &str) -> (StatusCode, String) {
        let res = router
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = res.status();
        let body = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn delete_api_routes() {
        let state = AppState::new(crate::config::Config::default());
        let api = || api_routes().with_state(state.clone());
        // "expired" is its own route, not taken for a token
        let (status, body) = call(api(), "DELETE", "/api/shares/expired").await;
        assert_eq!(status, StatusCode::OK);
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert!(json["removed"].is_u64());
        let (status, _) = call(api(), "DELETE", &format!("/api/shares/{}", new_token())).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        // The public share port knows nothing of the API
        let public = || public_router(state.clone());
        let (status, _) = call(public(), "GET", "/api/shares").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = call(public(), "DELETE", "/api/shares/expired").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[test]
    fn link_titles() {
        // Trimmed and at most TITLE_MAX characters (counted as characters, not bytes)
        assert_eq!(clean_title("  Anna  "), "Anna");
        let long = "ä".repeat(200);
        assert_eq!(clean_title(&long).chars().count(), TITLE_MAX);
        // A link without a title shows the name of the timelapse
        assert_eq!(
            fallback_title(Some("Jane Doe".into()), "jane_doe_2026-11-12_1430"),
            "Zeitraffer – Jane Doe"
        );
        assert_eq!(
            fallback_title(None, "jane_doe_2026-11-12_1430"),
            "Zeitraffer – jane doe"
        );
        assert_eq!(fallback_title(None, ""), "Zeitraffer");
    }

    #[tokio::test]
    async fn links_below_the_prefix() {
        // No address saved or set in tests: the default prefix applies
        let state = AppState::new(crate::config::Config::default());
        let public = || public_router(state.clone());
        let token = new_token();
        // Unknown link: the share handler answers, icon under the prefix
        for path in [
            format!("/face-timelapses/{token}"),
            format!("/face-timelapses/{token}/"),
        ] {
            let (status, body) = call(public(), "GET", &path).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
            assert!(body.contains("Dieser Link gilt nicht"), "{path}");
            assert!(body.contains("href=\"/face-timelapses/favicon.svg\""));
        }
        for tail in ["video.mp4", "poster.jpg", "photos.zip"] {
            let (status, body) =
                call(public(), "GET", &format!("/face-timelapses/{token}/{tail}")).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{tail}");
            assert!(body.contains("Dieser Link gilt nicht"), "{tail}");
        }
        // Old link forms and other prefixes are not valid (no redirect)
        for path in [
            format!("/s/{token}"),
            format!("/face-timelapses/s/{token}"),
            format!("/timelapse/{token}/"),
            format!("/s/{token}/video.mp4"),
        ] {
            let (status, body) = call(public(), "GET", &path).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
            assert!(!body.contains("/face-timelapses/favicon.svg"), "{path}");
        }
        let (status, _) = call(public(), "GET", "/face-timelapses/favicon.svg").await;
        assert_eq!(status, StatusCode::OK);
        let (_, body) = call(public(), "GET", "/").await;
        assert!(body.contains("…/face-timelapses/ und dann"));
        let (_, body) = call(public(), "GET", "/robots.txt").await;
        assert_eq!(
            body,
            "User-agent: *\nAllow: /face-timelapses/\nDisallow: /\n"
        );
        assert!(valid_prefix("timelapse") && valid_prefix("face-tl2"));
        assert!(!valid_prefix("") && !valid_prefix("Ab") && !valid_prefix("a.b"));
    }

    #[test]
    fn public_address_and_prefix() {
        let env = "https://links.example.com/face-timelapses";
        // The saved value wins, the stack variable is the default
        assert_eq!(effective_url("", env), env);
        assert_eq!(effective_url("https://x.ch", env), "https://x.ch");
        assert_eq!(effective_url("", ""), "");
        // The path is the prefix; without one the default applies
        assert_eq!(prefix_of(env), "/face-timelapses");
        assert_eq!(prefix_of("https://x.ch/tl"), "/tl");
        assert_eq!(prefix_of("https://x.ch"), DEFAULT_PREFIX);
        assert_eq!(link_base(env), env);
        assert_eq!(link_base("https://x.ch"), "https://x.ch/face-timelapses");
        let link = info(share("a", None), env).url.unwrap();
        assert_eq!(link, "https://links.example.com/face-timelapses/a/");
        // Normalized; at most one path segment
        assert_eq!(
            normalize_url(" links.example.com/face-timelapses/ ").unwrap(),
            env
        );
        assert!(normalize_url("https://x.ch/a/b").is_err());
        assert!(normalize_url("https://x.ch/Big").is_err());
        assert_eq!(normalize_url("").unwrap(), "");
    }

    #[test]
    fn shares_api_key() {
        let with = |v: &'static str| {
            let mut h = HeaderMap::new();
            h.insert(header::AUTHORIZATION, HeaderValue::from_static(v));
            h
        };
        assert_eq!(check_key("", &with("Bearer x")), KeyCheck::Off);
        assert_eq!(check_key("  ", &HeaderMap::new()), KeyCheck::Off);
        assert_eq!(
            check_key("secret-key", &HeaderMap::new()),
            KeyCheck::Refused
        );
        assert_eq!(
            check_key("secret-key", &with("Bearer wrong")),
            KeyCheck::Refused
        );
        assert_eq!(
            check_key("secret-key", &with("secret-key")),
            KeyCheck::Refused
        );
        assert_eq!(
            check_key("secret-key", &with("Bearer secret-key")),
            KeyCheck::Ok
        );
        // Answers of the list and of revoking
        let status = |r: Option<Response>| r.map(|r| r.status());
        assert_eq!(
            status(key_refusal("", &with("Bearer x"))),
            Some(StatusCode::NOT_FOUND)
        );
        assert_eq!(
            status(key_refusal("secret-key", &HeaderMap::new())),
            Some(StatusCode::UNAUTHORIZED)
        );
        assert_eq!(
            status(key_refusal("secret-key", &with("Bearer wrong"))),
            Some(StatusCode::UNAUTHORIZED)
        );
        assert!(key_refusal("secret-key", &with("Bearer secret-key")).is_none());
    }

    #[test]
    fn revoking_removes_only_the_link() {
        // The timelapse (output folder) is never touched, only the store
        let dir = std::env::temp_dir().join(format!("ft-revoke-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("timelapse.mp4");
        std::fs::write(&video, b"x").unwrap();
        let mut store = ShareStore {
            public_url: String::new(),
            shares: vec![share("a", None), share("b", None)],
        };
        assert!(remove_share(&mut store, "a"));
        let left: Vec<_> = store.shares.iter().map(|s| s.token.as_str()).collect();
        assert_eq!(left, ["b"]);
        // Unknown or already revoked: nothing happens (answer 404)
        assert!(!remove_share(&mut store, "a"));
        assert!(!remove_share(&mut store, "zzz"));
        assert_eq!(store.shares.len(), 1);
        assert!(video.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validity_ends_at_local_midnight() {
        // Zurich in winter is UTC+1, in summer UTC+2
        let zurich = chrono::FixedOffset::east_opt(3600).unwrap();
        let day = |s: &str| s.parse::<NaiveDate>().unwrap();
        let at = |s: &str| s.parse::<DateTime<Utc>>().unwrap();
        assert_eq!(
            day_end(&zurich, day("2026-11-17")),
            at("2026-11-17T22:59:59Z")
        );
        // 23:30 UTC is already the 18th in Zurich: "today" is the 18th
        let now = at("2026-11-17T23:30:00Z");
        assert_eq!(
            expiry(&zurich, Some(0), None, now).unwrap(),
            Some(at("2026-11-18T22:59:59Z"))
        );
        assert_eq!(
            expiry(&zurich, Some(7), None, now).unwrap(),
            Some(at("2026-11-25T22:59:59Z"))
        );
        assert!(expiry(&zurich, None, Some(day("2026-11-17")), now).is_err());
        // The request fields
        let r: CreateRequest =
            serde_json::from_str(r#"{"folder":"f","days":null,"until":"2026-12-24"}"#).unwrap();
        assert_eq!(r.until, Some(day("2026-12-24")));
        let u: UpdateRequest = serde_json::from_str(r#"{"days":null}"#).unwrap();
        assert_eq!((u.days, u.until), (Some(None), None));
    }

    #[test]
    fn valid_from_rules() {
        let zurich = chrono::FixedOffset::east_opt(3600).unwrap();
        let day = |s: &str| s.parse::<NaiveDate>().unwrap();
        let at = |s: &str| s.parse::<DateTime<Utc>>().unwrap();
        // 23:30 UTC on the 17th is already the 18th in Zurich
        let now = at("2026-11-17T23:30:00Z");
        assert_eq!(valid_from(&zurich, None, now).unwrap(), None);
        // Today = at once
        assert_eq!(
            valid_from(&zurich, Some(day("2026-11-18")), now).unwrap(),
            None
        );
        // A later day: 00:00 local time
        assert_eq!(
            valid_from(&zurich, Some(day("2026-12-24")), now).unwrap(),
            Some(at("2026-12-23T23:00:00Z"))
        );
        // Not in the past
        assert!(valid_from(&zurich, Some(day("2026-11-17")), now).is_err());
        assert!(valid_from(&zurich, Some(day("2040-01-01")), now).is_err());
        // Ends before it starts: refused; ending on the start day is fine
        let from = valid_from(&zurich, Some(day("2026-12-24")), now).unwrap();
        let end_23 = expiry(&zurich, None, Some(day("2026-12-23")), now).unwrap();
        let end_24 = expiry(&zurich, None, Some(day("2026-12-24")), now).unwrap();
        assert!(check_span(from, end_23).is_err());
        assert!(check_span(from, end_24).is_ok());
        assert!(check_span(from, None).is_ok());
        assert!(check_span(None, end_23).is_ok());
        // Pending until the start
        let mut s = share("a", end_24);
        s.valid_from = from;
        assert!(s.is_pending(at("2026-12-23T22:59:59Z")));
        assert!(!s.is_pending(at("2026-12-23T23:00:00Z")));
        assert!(!share("b", None).is_pending(now));
        // Request fields: missing, null and a day
        let u: UpdateRequest = serde_json::from_str(r#"{"title":"x"}"#).unwrap();
        assert_eq!(u.valid_from, None);
        let u: UpdateRequest = serde_json::from_str(r#"{"valid_from":null}"#).unwrap();
        assert_eq!(u.valid_from, Some(None));
        let u: UpdateRequest = serde_json::from_str(r#"{"valid_from":"2026-12-24"}"#).unwrap();
        assert_eq!(u.valid_from, Some(Some(day("2026-12-24"))));
        let c: CreateRequest =
            serde_json::from_str(r#"{"folder":"f","days":7,"valid_from":"2026-12-24"}"#).unwrap();
        assert_eq!(c.valid_from, Some(day("2026-12-24")));
        // Old links have no start
        let old: Share = serde_json::from_str(
            r#"{"token":"a","folder":"f","created_at":"2026-01-01T00:00:00Z","expires_at":null}"#,
        )
        .unwrap();
        assert_eq!(old.valid_from, None);
    }

    #[test]
    fn not_yet_page_in_the_visitors_language() {
        let mut h = HeaderMap::new();
        assert!(!visitor_english(&h));
        h.insert(
            header::ACCEPT_LANGUAGE,
            HeaderValue::from_static("de-CH,de;q=0.9,en;q=0.8"),
        );
        assert!(!visitor_english(&h));
        h.insert(
            header::ACCEPT_LANGUAGE,
            HeaderValue::from_static("en-GB,en;q=0.9,de;q=0.8"),
        );
        assert!(visitor_english(&h));
        // Noon UTC is the same day in every zone from UTC-11 to UTC+11
        let from = "2026-12-24T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        assert_eq!(
            not_yet_text(from, false),
            "Dieser Link ist ab 24.12.2026 gültig."
        );
        assert_eq!(
            not_yet_text(from, true),
            "This link is valid from 24 Dec 2026."
        );
    }

    #[tokio::test]
    async fn pending_link_shows_only_the_hint() {
        let html = not_available(
            Lookup::NotYet(Utc::now()),
            "/face-timelapses",
            &HeaderMap::new(),
        );
        assert_eq!(html.status(), StatusCode::FORBIDDEN);
        let body = axum::body::to_bytes(html.into_body(), 1 << 20)
            .await
            .unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();
        assert!(body.contains("ab ") && body.contains("gültig."));
        assert!(!body.contains("<video"));
    }

    #[tokio::test]
    async fn switched_off_link_shows_only_the_hint() {
        let html = not_available(Lookup::Off, "/face-timelapses", &HeaderMap::new());
        assert_eq!(html.status(), StatusCode::FORBIDDEN);
        let body = axum::body::to_bytes(html.into_body(), 1 << 20)
            .await
            .unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();
        assert!(body.contains("Link nicht aktiv"));
        assert!(body.contains("Dieser Link ist im Moment nicht aktiv."));
        assert!(!body.contains("<video") && !body.contains("og:image"));
        let mut h = HeaderMap::new();
        h.insert(header::ACCEPT_LANGUAGE, HeaderValue::from_static("en-GB"));
        let html = not_available(Lookup::Off, "/face-timelapses", &h);
        let body = axum::body::to_bytes(html.into_body(), 1 << 20)
            .await
            .unwrap();
        assert!(String::from_utf8(body.to_vec())
            .unwrap()
            .contains("Link not active"));
    }

    #[test]
    fn views_per_day() {
        let day = |s: &str| s.parse::<NaiveDate>().unwrap();
        let mut store = ShareStore {
            public_url: String::new(),
            shares: vec![share("a", None)],
        };
        // 2 views before 1.0.16 have no day
        store.shares[0].views = 2;
        let now = Utc::now();
        add_view(&mut store, "a", now, day("2025-11-17"));
        add_view(&mut store, "a", now, day("2026-11-15"));
        add_view(&mut store, "a", now, day("2026-11-15"));
        add_view(&mut store, "a", now, day("2026-11-17"));
        let s = &store.shares[0];
        assert_eq!(s.views, 6);
        // The day a year back went with the newer ones
        assert_eq!(s.view_days.len(), 2);
        let today = day("2026-11-17");
        assert_eq!(
            view_days(&s.view_days, today),
            vec![
                ViewDay {
                    date: day("2026-11-17"),
                    views: 1
                },
                ViewDay {
                    date: day("2026-11-15"),
                    views: 2
                },
            ]
        );
        // Never more than views
        let sum: u64 = view_days(&s.view_days, today).iter().map(|d| d.views).sum();
        assert!(sum <= s.views);
        // Older than 365 days and empty days are not listed
        let mut old = BTreeMap::new();
        old.insert(day("2025-11-17"), 4);
        old.insert(day("2025-11-18"), 3);
        old.insert(day("2026-01-01"), 0);
        assert_eq!(
            view_days(&old, today),
            vec![ViewDay {
                date: day("2025-11-18"),
                views: 3
            }]
        );
        // JSON as in docs/shares-api.md of Smart Albums
        let json = serde_json::to_value(view_days(&s.view_days, today)).unwrap();
        assert_eq!(
            json,
            serde_json::json!([
                {"date": "2026-11-17", "views": 1},
                {"date": "2026-11-15", "views": 2}
            ])
        );
        // Stored as a map of days, round trip
        let stored = serde_json::to_string(&store.shares[0]).unwrap();
        assert!(stored.contains(r#""view_days":{"2026-11-15":2,"2026-11-17":1}"#));
        let back: Share = serde_json::from_str(&stored).unwrap();
        assert_eq!(back.view_days, store.shares[0].view_days);
    }

    #[test]
    fn listed_share_fields() {
        let mut s = share("abc", None);
        s.views = 3;
        let l = listed(
            &s,
            Some("Anna".into()),
            "https://links.example.com/face-timelapses",
            "https://ft.example.com",
        );
        assert_eq!(l.id, "abc");
        assert_eq!(l.title, "Zeitraffer – Anna");
        assert_eq!(
            l.url.as_deref(),
            Some("https://links.example.com/face-timelapses/abc/")
        );
        assert_eq!(
            l.preview.as_deref(),
            Some("https://links.example.com/face-timelapses/abc/poster.jpg")
        );
        assert_eq!(l.item, "Anna · 2024-01-01 12:00");
        assert_eq!(l.person.as_deref(), Some("Anna"));
        assert_eq!(l.views, Some(3));
        assert!(!l.protected);
        assert_eq!(l.open, "https://ft.example.com/?open=Anna_2024-01-01_1200");
        // Own title wins; without public address no link and no preview
        s.title = "Sommer".into();
        let l = listed(&s, None, "", "https://ft.example.com");
        assert_eq!(l.title, "Sommer");
        assert_eq!(l.url, None);
        assert_eq!(l.preview, None);
        let json = serde_json::to_value(&l).unwrap();
        for key in [
            "id",
            "title",
            "url",
            "item",
            "person",
            "created",
            "validFrom",
            "expires",
            "protected",
            "views",
            "viewDays",
            "preview",
            "open",
            "revocable",
            "actions",
            "active",
            "download",
        ] {
            assert!(json.get(key).is_some(), "{key}");
        }
        assert_eq!(json["revocable"], true);
        assert_eq!(
            json["actions"],
            serde_json::json!(["expiry", "validFrom", "download", "off", "delete"])
        );
        assert_eq!(json["active"], true);
        assert!(json["offSince"].is_null());
        assert_eq!(json["download"], false);
        assert!(json["expires"].is_null());
        assert!(json["validFrom"].is_null());
        assert_eq!(
            item_name(None, "jane_doe_2026-11-12_1430"),
            "jane doe · 2026-11-12 14:30"
        );
        assert_eq!(item_name(Some("Jane"), "jane_doe"), "Jane");
    }

    #[tokio::test]
    async fn internal_list_only_on_the_main_port() {
        let state = AppState::new(crate::config::Config::default());
        // Never on the share port
        let (status, _) = call(public_router(state.clone()), "GET", "/api/internal/shares").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = call(
            public_router(state.clone()),
            "DELETE",
            "/api/internal/shares/abc",
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        // Main port without SHARES_API_KEY: revoking does not exist either
        let (status, _) = call(
            public_router(state.clone()),
            "PATCH",
            "/api/internal/shares/abc",
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let main = api_routes().with_state(state);
        let (status, _) = call(main.clone(), "DELETE", "/api/internal/shares/abc").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = call(main, "PATCH", "/api/internal/shares/abc").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[test]
    fn smart_albums_change_body() {
        let t = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        assert_eq!(
            parse_change(br#"{"expires":"2027-01-31T23:00:00Z","download":true}"#),
            Ok(Change {
                expires: Some(Some(t("2027-01-31T23:00:00Z"))),
                download: Some(true),
                ..Change::default()
            })
        );
        assert_eq!(
            parse_change(br#"{"expires":null,"validFrom":null}"#),
            Ok(Change {
                expires: Some(None),
                valid_from: Some(None),
                ..Change::default()
            })
        );
        assert_eq!(
            parse_change(br#"{"active":false}"#),
            Ok(Change {
                active: Some(false),
                ..Change::default()
            })
        );
        let field = |body: &[u8]| parse_change(body).unwrap_err().field;
        assert_eq!(field(br#"{"password":"x"}"#), Some("password"));
        assert_eq!(field(br#"{"password":null}"#), Some("password"));
        assert_eq!(field(br#"{"active":"aus"}"#), Some("active"));
        assert_eq!(field(br#"{"expires":"morgen"}"#), Some("expires"));
        assert_eq!(field(br#"{"validFrom":5}"#), Some("validFrom"));
        assert_eq!(field(br#"{"download":"ja"}"#), Some("download"));
        // One bad field refuses the whole change
        assert_eq!(
            field(br#"{"active":false,"password":"x"}"#),
            Some("password")
        );
        assert_eq!(field(b"{}"), None);
        assert_eq!(field(b""), None);
        assert_eq!(field(b"[]"), None);
        assert_eq!(field(br#"{"title":"x"}"#), None);
    }

    #[test]
    fn smart_albums_change_is_all_or_nothing() {
        let t = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        let mut s = share("abc", Some(t("2027-01-10T22:59:59Z")));
        let before = s.clone();
        let now = Utc::now();
        // Ends before it starts: nothing changes
        let bad = Change {
            valid_from: Some(Some(t("2027-02-01T23:00:00Z"))),
            download: Some(true),
            ..Change::default()
        };
        assert_eq!(
            apply_change(&mut s, &bad, now).unwrap_err().field,
            Some("validFrom")
        );
        let bad = Change {
            expires: Some(Some(t("2027-01-01T00:00:00Z"))),
            valid_from: Some(Some(t("2027-01-01T00:00:00Z"))),
            ..Change::default()
        };
        assert_eq!(
            apply_change(&mut s, &bad, now).unwrap_err().field,
            Some("expires")
        );
        assert_eq!(s, before);
        // Valid change: stored as sent, token stays
        let good = Change {
            expires: Some(Some(t("2027-01-31T23:00:00Z"))),
            valid_from: Some(Some(t("2027-01-01T23:00:00Z"))),
            download: Some(true),
            active: Some(false),
        };
        apply_change(&mut s, &good, now).unwrap();
        assert!(!s.active);
        assert_eq!(s.off_since, Some(now));
        // Switching off again keeps the first time; on clears it
        let off = Change {
            active: Some(false),
            ..Change::default()
        };
        apply_change(&mut s, &off, now + Duration::hours(1)).unwrap();
        assert_eq!(s.off_since, Some(now));
        assert_eq!(s.token, "abc");
        assert_eq!(s.expires_at, Some(t("2027-01-31T23:00:00Z")));
        assert_eq!(s.valid_from, Some(t("2027-01-01T23:00:00Z")));
        assert!(s.download);
        // null = unlimited / valid at once
        apply_change(
            &mut s,
            &Change {
                expires: Some(None),
                valid_from: Some(None),
                download: None,
                active: Some(true),
            },
            now,
        )
        .unwrap();
        assert_eq!((s.expires_at, s.valid_from, s.download), (None, None, true));
        assert!(s.active && s.off_since.is_none());
        // Old share files without the field are active
        let old: Share = serde_json::from_value(serde_json::json!({
            "token": "abc", "folder": "a", "created_at": "2026-01-01T00:00:00Z"
        }))
        .unwrap();
        assert!(old.active);
    }

    #[test]
    fn html_is_escaped() {
        assert_eq!(
            esc("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }
}
