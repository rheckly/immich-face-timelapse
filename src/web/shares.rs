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
//! `SMART_HUB_API_KEY` (old name `SHARES_API_KEY`, see [`internal_shares`]), may revoke one with
//! `DELETE /api/internal/shares/<id>` (see [`internal_revoke`]) and change
//! validity, download and the switch "Aktiv" with
//! `PATCH /api/internal/shares/<id>` (see [`internal_change`], design
//! decision 48). A link switched off keeps its address; its page says "Link
//! nicht aktiv" (403) without any content and does not count a view.
//!
//! Password (design decision 49): a link may have one, kept only as a
//! PBKDF2 hash. Its page then asks for it first (after "expired" and "not
//! active"); the right one sets an unlock cookie for this link, valid for
//! the page, video, poster and photos. Without it there is no content, no
//! link preview and no view. Five wrong tries from one address lock it for
//! five minutes (429).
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
    extract::{ConnectInfo, FromRequest, Path, Request, State},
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
use std::sync::{LazyLock, OnceLock};
use std::time::Instant;
use subtle::ConstantTimeEq;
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
/// The same without metadata (design decision 50): numbered names, no EXIF.
const PHOTOS_ZIP_PLAIN: &str = "share-photos-plain.zip";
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
    /// `false` = no metadata (design decision 50): page title and file names
    /// without the person's name, photos without dates in their names and
    /// without EXIF. Links before 1.0.23 show them.
    #[serde(default = "metadata_default")]
    pub metadata: bool,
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
    /// Hash of the password (design decision 49, see [`hash_password`]);
    /// never the password itself, never sent to the UI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Who likes the link (design 78, as Puzzle): the first 16 hex digits of
    /// `sha256("<token>:<visitor>")`, never the visitor id itself; at most
    /// [`LIKES_MAX`]. Never sent to the UI or the shares API.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub likers: Vec<String>,
    /// Likes set per local day (the last [`VIEW_DAYS`] days); taking a like
    /// back does not subtract.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub like_days: BTreeMap<NaiveDate, u64>,
    /// Downloads of the video or the photos ZIP (statistics, brief of
    /// 25.11.2026); the rules of [`Share::views`], no address is kept.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub downloads: u64,
    /// Downloads per local day (the last [`VIEW_DAYS`] days).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub download_days: BTreeMap<NaiveDate, u64>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// Likes kept per link (as Puzzle).
const LIKES_MAX: usize = 10_000;

fn metadata_default() -> bool {
    true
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

/// One day in `likeDays` (design 79, the rules of `viewDays`).
#[derive(Serialize, Debug, PartialEq)]
struct LikeDay {
    date: NaiveDate,
    likes: u64,
}

/// Days with likes set, newest first, the last [`VIEW_DAYS`] days only.
fn like_days(days: &BTreeMap<NaiveDate, u64>, today: NaiveDate) -> Vec<LikeDay> {
    view_days(days, today)
        .into_iter()
        .map(|d| LikeDay {
            date: d.date,
            likes: d.views,
        })
        .collect()
}

/// One day in `downloadDays` (the rules of `viewDays`).
#[derive(Serialize, Debug, PartialEq)]
struct DownloadDay {
    date: NaiveDate,
    downloads: u64,
}

/// Days with downloads, newest first, the last [`VIEW_DAYS`] days only.
fn download_days(days: &BTreeMap<NaiveDate, u64>, today: NaiveDate) -> Vec<DownloadDay> {
    view_days(days, today)
        .into_iter()
        .map(|d| DownloadDay {
            date: d.date,
            downloads: d.views,
        })
        .collect()
}

/// Time zone of all link days (validity, start, views, likes): "Gültig bis
/// TT.MM." means until 23:59:59 Zurich time on that day, whatever `TZ` says.
const ZONE: chrono_tz::Tz = chrono_tz::Europe::Zurich;

/// Today in Zurich.
fn local_today() -> NaiveDate {
    Utc::now().with_timezone(&ZONE).date_naive()
}

impl Share {
    fn is_expired(&self, now: DateTime<Utc>) -> bool {
        self.expires_at.is_some_and(|e| e <= now)
    }

    /// Not valid yet: the start day has not come.
    fn is_pending(&self, now: DateTime<Utc>) -> bool {
        self.valid_from.is_some_and(|f| now < f)
    }

    /// Anyone with the address sees the video right now: active, valid and
    /// without password. Only then Smart Albums gets the poster as preview,
    /// it loads the image straight in the browser (design decision 56).
    fn is_open(&self, now: DateTime<Utc>) -> bool {
        self.active && !self.is_expired(now) && !self.is_pending(now) && self.password.is_none()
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
    /// "Erstellt mit" (design 78, as Puzzle): address behind "Mach dein
    /// eigenes Face-Timelapse" on the recipient page, `""` = no link.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    made_with_url: String,
    /// Own text for that link, `""` = "Mach dein eigenes Face-Timelapse".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    made_with_text: String,
    /// "© <year> by <copyright>" on the recipient page; only in this file,
    /// not in the app (as Puzzle).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    copyright: String,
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
    /// Has a password (design decision 49); the hash itself stays here.
    pub protected: bool,
    /// Number of likes (design 78); who likes it stays here.
    pub likes: u64,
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
    /// "Erstellt mit" on the recipient page (design 78).
    pub made_with_url: String,
    pub made_with_text: String,
    pub shares: Vec<ShareInfo>,
}

fn info(mut share: Share, public_url: &str) -> ShareInfo {
    let url =
        (!public_url.is_empty()).then(|| format!("{}/{}/", link_base(public_url), share.token));
    let expired = share.is_expired(Utc::now());
    let protected = share.password.take().is_some();
    let likes = share.likers.len() as u64;
    share.likers.clear();
    share.like_days.clear();
    ShareInfo {
        share,
        url,
        expired,
        protected,
        likes,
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
        .route("/api/stats", get(stats))
        .route(
            "/api/internal/shares/{id}",
            delete(internal_revoke).patch(internal_change),
        )
}

/// Stack variable with the key of the internal API for the Smart hub (link
/// list, jobs hub). The only place where the name is resolved.
const ENV_API_KEY: &str = "SMART_HUB_API_KEY";
/// Old name of the same key, still read as a fallback until all stacks use
/// the new one (phase 1 of the rename; remove in phase 3).
const ENV_API_KEY_OLD: &str = "SHARES_API_KEY";

/// Where the key comes from.
#[derive(Debug, PartialEq, Clone, Copy)]
enum KeySource {
    New,
    Old,
    Missing,
}

/// The key from the new name, else from the old one. When both are set and
/// differ, the new one wins and the third value is `true` (for a warning).
fn resolve_key(new: Option<String>, old: Option<String>) -> (String, KeySource, bool) {
    let set = |v: Option<String>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    match (set(new), set(old)) {
        (Some(n), o) => {
            let differ = o.is_some_and(|o| o != n);
            (n, KeySource::New, differ)
        }
        (None, Some(o)) => (o, KeySource::Old, false),
        (None, None) => (String::new(), KeySource::Missing, false),
    }
}

fn key_from_env() -> (String, KeySource, bool) {
    resolve_key(
        std::env::var(ENV_API_KEY).ok(),
        std::env::var(ENV_API_KEY_OLD).ok(),
    )
}

/// Start line without values: which name the key comes from.
pub fn log_api_key_source() {
    let (_, source, differ) = key_from_env();
    let what = match source {
        KeySource::New => "neu",
        KeySource::Old => "alt (veraltet)",
        KeySource::Missing => "fehlt",
    };
    tracing::info!("{ENV_API_KEY}: {what}");
    if source == KeySource::Old {
        tracing::warn!("{ENV_API_KEY_OLD} is deprecated, please rename it to {ENV_API_KEY}");
    }
    if differ {
        tracing::warn!(
            "{ENV_API_KEY} and {ENV_API_KEY_OLD} are both set and differ; {ENV_API_KEY} is used"
        );
    }
}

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
pub(crate) fn key_refusal(configured: &str, headers: &HeaderMap) -> Option<Response> {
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

pub(crate) fn configured_key() -> String {
    key_from_env().0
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
    /// Number of likes (design 78), no hash and no id.
    likes: u64,
    /// Likes set per local day, newest first (design 79).
    #[serde(rename = "likeDays")]
    like_days: Vec<LikeDay>,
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
    /// The page and the downloads show metadata (design decision 50).
    metadata: bool,
    /// The work of the link: the id in `works` (the output folder).
    work: String,
    /// The work is a video (always, a timelapse).
    video: bool,
    /// Downloads of the video or the photos, only when the page has a
    /// download button (statistics, brief of 25.11.2026).
    #[serde(skip_serializing_if = "Option::is_none")]
    downloads: Option<u64>,
    /// Downloads per local day, newest first, with `downloads` only.
    #[serde(rename = "downloadDays", skip_serializing_if = "Option::is_none")]
    download_days: Option<Vec<DownloadDay>>,
}

/// What Smart Albums may change on a link (design decisions 48 and 49).
const ACTIONS: &[&str] = &[
    "expiry",
    "validFrom",
    "download",
    "metadata",
    "password",
    "off",
    "delete",
];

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
        preview: url
            .as_ref()
            .filter(|_| share.is_open(Utc::now()))
            .map(|u| format!("{u}poster.jpg")),
        url,
        item: item_name(person.as_deref(), &share.folder),
        person,
        created: share.created_at,
        valid_from: share.valid_from,
        expires: share.expires_at,
        protected: share.password.is_some(),
        views: Some(share.views),
        view_days: view_days(&share.view_days, local_today()),
        likes: share.likers.len() as u64,
        like_days: like_days(&share.like_days, local_today()),
        open: format!("{app_url}/?open={}", urlencoding::encode(&share.folder)),
        revocable: true,
        actions: ACTIONS,
        active: share.active,
        off_since: share.off_since,
        download: share.download,
        metadata: share.metadata,
        work: share.folder.clone(),
        video: true,
        downloads: has_download(share).then_some(share.downloads),
        download_days: has_download(share)
            .then(|| download_days(&share.download_days, local_today())),
    }
}

/// The share page shows a download button (video or photos).
fn has_download(share: &Share) -> bool {
    share.download || share.photos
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
/// `Authorization: Bearer <SMART_HUB_API_KEY>` instead of a login; without the
/// variable the list does not exist.
async fn internal_shares(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(refused) = key_refusal(&configured_key(), &headers) {
        return refused;
    }
    Json(shares_report(&state, &headers).await).into_response()
}

/// `GET /api/stats`: the JSON of [`internal_shares`] for the panel
/// "Statistik" of the app; behind the login like every `/api` path.
async fn stats(State(state): State<AppState>, headers: HeaderMap) -> Response {
    Json(shares_report(&state, &headers).await).into_response()
}

/// Links, works and storage: the answer of the link list and of the
/// statistics.
async fn shares_report(state: &AppState, headers: &HeaderMap) -> serde_json::Value {
    let register = crate::web::family::Register::from_env();
    let app_url = register.own_url().unwrap_or_else(|| origin(headers));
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
    let (works, storage) = works_and_storage(&output_dir).await;
    serde_json::json!({
        "source": register.own_id,
        "version": crate::web::VersionInfo::current().version,
        "today": local_today(),
        "keep": VIEW_DAYS,
        "shares": list,
        "works": works,
        "storage": storage,
    })
}

// ---------------------------------------------------------------------------
// Works and storage (statistics, brief of 25.11.2026)
// ---------------------------------------------------------------------------

/// One work in `works`: a timelapse with its video. No path, no file name.
#[derive(Serialize, Debug, PartialEq)]
struct Work {
    /// The output folder, as `work` of a link.
    id: String,
    title: String,
    /// When the run was started (else when the folder was last changed).
    created: DateTime<Utc>,
    video: bool,
    /// Size of the folder at the last measurement, missing before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes: Option<u64>,
}

/// The storage of all works, measured at most once per [`STORAGE_TTL`].
#[derive(Serialize, Clone, Debug, PartialEq)]
struct Storage {
    bytes: u64,
    files: u64,
    measured: DateTime<Utc>,
}

/// How long a measurement of the storage holds.
const STORAGE_TTL: std::time::Duration = std::time::Duration::from_secs(3600);

/// The last measurement: when, of which folder, total and bytes per folder.
struct Measured {
    at: Instant,
    dir: PathBuf,
    total: Storage,
    per_work: std::collections::HashMap<String, u64>,
}

static MEASURED: tokio::sync::Mutex<Option<Measured>> = tokio::sync::Mutex::const_new(None);

/// Bytes and files below `dir`; symbolic links are not followed.
fn dir_size(dir: &std::path::Path) -> (u64, u64) {
    let (mut bytes, mut files) = (0, 0);
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                todo.push(e.path());
            } else if t.is_file() {
                if let Ok(m) = e.metadata() {
                    bytes += m.len();
                    files += 1;
                }
            }
        }
    }
    (bytes, files)
}

/// Measures the output folder: the total and the bytes of every folder.
fn measure(output_dir: &std::path::Path) -> (Storage, std::collections::HashMap<String, u64>) {
    let (mut bytes, mut files) = (0, 0);
    let mut per_work = std::collections::HashMap::new();
    if let Ok(entries) = std::fs::read_dir(output_dir) {
        for e in entries.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                let (b, f) = dir_size(&e.path());
                bytes += b;
                files += f;
                per_work.insert(e.file_name().to_string_lossy().to_string(), b);
            } else if t.is_file() {
                if let Ok(m) = e.metadata() {
                    bytes += m.len();
                    files += 1;
                }
            }
        }
    }
    let total = Storage {
        bytes,
        files,
        measured: Utc::now(),
    };
    (total, per_work)
}

/// The works (folders with their video, newest first) and the storage.
async fn works_and_storage(output_dir: &std::path::Path) -> (Vec<Work>, Storage) {
    let (total, per_work) = {
        let mut guard = MEASURED.lock().await;
        let fresh = guard
            .as_ref()
            .is_some_and(|m| m.dir == output_dir && m.at.elapsed() < STORAGE_TTL);
        if !fresh {
            let dir = output_dir.to_path_buf();
            let (total, per_work) = tokio::task::spawn_blocking(move || measure(&dir))
                .await
                .unwrap_or_else(|_| {
                    let empty = Storage {
                        bytes: 0,
                        files: 0,
                        measured: Utc::now(),
                    };
                    (empty, Default::default())
                });
            *guard = Some(Measured {
                at: Instant::now(),
                dir: output_dir.to_path_buf(),
                total,
                per_work,
            });
        }
        let m = guard.as_ref().expect("measured above");
        (m.total.clone(), m.per_work.clone())
    };
    let mut works = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(output_dir).await {
        while let Ok(Some(e)) = entries.next_entry().await {
            let id = e.file_name().to_string_lossy().to_string();
            if validate_path_component(&id, "folder name").is_err()
                || tokio::fs::metadata(video_path(output_dir, &id))
                    .await
                    .is_err()
            {
                continue;
            }
            let run = crate::run_info::read(&e.path()).await;
            let text = |k: &str| {
                run.as_ref()
                    .and_then(|r| r.get(k))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            };
            let person = text("person_name");
            let created = text("created")
                .and_then(|c| DateTime::parse_from_rfc3339(&c).ok())
                .map(|c| c.with_timezone(&Utc));
            let created = match created {
                Some(c) => c,
                None => e
                    .metadata()
                    .await
                    .and_then(|m| m.modified())
                    .map(DateTime::<Utc>::from)
                    .unwrap_or_else(|_| Utc::now()),
            };
            works.push(Work {
                title: item_name(person.as_deref(), &id),
                bytes: per_work.get(&id).copied(),
                created,
                video: true,
                id,
            });
        }
    }
    works.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| a.id.cmp(&b.id)));
    (works, total)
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
    crate::web::protocol::log_with("linkDelete", "", Some(&id), None, false);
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
    /// Switch "Metadaten anzeigen" (design decision 50).
    metadata: Option<bool>,
    active: Option<bool>,
    /// New password (plain, hashed by [`apply_change`]); `Some(None)` removes it.
    password: Option<Option<String>>,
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
            "metadata" => {
                change.metadata = Some(value.as_bool().ok_or_else(|| {
                    FieldError::new(Some("metadata"), "metadata must be true or false")
                })?)
            }
            "password" => {
                change.password = Some(match value {
                    serde_json::Value::Null => None,
                    serde_json::Value::String(p) if password_ok(p) => Some(p.clone()),
                    _ => {
                        return Err(FieldError::new(
                            Some("password"),
                            format!(
                                "password must be a text of {MIN_PASSWORD} to {MAX_PASSWORD} characters or null"
                            ),
                        ))
                    }
                })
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
    if let Some(m) = change.metadata {
        share.metadata = m;
    }
    if let Some(on) = change.active {
        share.set_active(on, now);
    }
    if let Some(p) = &change.password {
        share.password = p.as_deref().map(hash_password);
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
    let item = share_item(share);
    if let Err(e) = save(&store).await {
        return e.into_response();
    }
    tracing::info!("Share changed by Smart Albums");
    crate::web::protocol::log_with("linkEdit", &item, Some(&id), None, false);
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
        made_with_url: store.made_with_url,
        made_with_text: store.made_with_text,
    }))
}

#[derive(Deserialize)]
pub struct SettingsRequest {
    /// Missing = unchanged (the section "Erstellt mit" sends only its fields).
    #[serde(default)]
    pub public_url: Option<String>,
    #[serde(default)]
    pub made_with_url: Option<String>,
    #[serde(default)]
    pub made_with_text: Option<String>,
}

/// Address behind "Mach dein eigenes …": empty, or http(s) without spaces
/// and quotes; `https://` is added when the scheme is missing.
fn made_with_url(url: &str) -> Result<String, String> {
    let url = url.trim();
    if url.is_empty() {
        return Ok(String::new());
    }
    let url = if url.contains("://") {
        url.to_string()
    } else {
        format!("https://{url}")
    };
    if !(url.starts_with("https://") || url.starts_with("http://"))
        || url.len() > 300
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\'))
    {
        return Err("Ungültige Adresse".into());
    }
    Ok(url)
}

/// Own link text: trimmed, at most 80 characters, no control characters.
fn made_with_text(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.chars().count() > 80 || text.chars().any(char::is_control) {
        return Err("Text zu lang (höchstens 80 Zeichen)".into());
    }
    Ok(text.to_string())
}

async fn update_settings(
    Json(req): Json<SettingsRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let bad = |e| (StatusCode::BAD_REQUEST, e);
    let url = req
        .public_url
        .as_deref()
        .map(normalize_url)
        .transpose()
        .map_err(bad)?;
    let mw_url = req
        .made_with_url
        .as_deref()
        .map(made_with_url)
        .transpose()
        .map_err(bad)?;
    let mw_text = req
        .made_with_text
        .as_deref()
        .map(made_with_text)
        .transpose()
        .map_err(bad)?;
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    if let Some(url) = url {
        store.public_url = url;
    }
    if let Some(v) = mw_url {
        store.made_with_url = v;
    }
    if let Some(v) = mw_text {
        store.made_with_text = v;
    }
    save(&store).await?;
    // Empty = back to the stack default
    let public_url = effective_url(&store.public_url, &env_public_url());
    Ok(Json(serde_json::json!({
        "public_url": public_url,
        "own_url": !store.public_url.is_empty(),
        "made_with_url": store.made_with_url,
        "made_with_text": store.made_with_text,
    })))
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
    /// Switch "Metadaten anzeigen" (design decision 50); missing = on.
    #[serde(default = "metadata_default")]
    pub metadata: bool,
    /// Optional password (design decision 49); empty = none.
    #[serde(default)]
    pub password: Option<String>,
}

/// Hash of a password from the app; 400 when it is too short or too long.
fn ui_password(p: &str) -> Result<String, (StatusCode, String)> {
    if password_ok(p) {
        Ok(hash_password(p))
    } else {
        Err((
            StatusCode::BAD_REQUEST,
            format!("Das Passwort braucht {MIN_PASSWORD} bis {MAX_PASSWORD} Zeichen"),
        ))
    }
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
            "Dieses Face-Timelapse hat kein Video".into(),
        ));
    }
    let now = Utc::now();
    let start = valid_from(&ZONE, req.valid_from, now)?;
    let expires_at = expiry(&ZONE, req.days, req.until, now)?;
    check_span(start, expires_at)?;
    let password = match req.password.as_deref().filter(|p| !p.is_empty()) {
        Some(p) => Some(ui_password(p)?),
        None => None,
    };
    let share = Share {
        token: new_token(),
        folder: req.folder,
        title: clean_title(&req.title),
        created_at: now,
        valid_from: start,
        expires_at,
        download: req.download,
        photos: req.photos,
        metadata: req.metadata,
        views: 0,
        last_viewed_at: None,
        view_days: BTreeMap::new(),
        likers: Vec::new(),
        like_days: BTreeMap::new(),
        downloads: 0,
        download_days: BTreeMap::new(),
        active: true,
        off_since: None,
        password,
    };
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    store.shares.push(share.clone());
    save(&store).await?;
    tracing::info!("Shared {} until {:?}", share.folder, share.expires_at);
    crate::web::protocol::log_with(
        "linkNew",
        &share_item(&share),
        Some(&share.token),
        None,
        false,
    );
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
    pub metadata: Option<bool>,
    /// Switch "Aktiv" (design decision 48); the address stays.
    pub active: Option<bool>,
    /// New password; `null` = remove, missing = keep (design decision 49).
    #[serde(default, deserialize_with = "present")]
    pub password: Option<Option<String>>,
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
        (Some(until), _) => Some(expiry(&ZONE, None, Some(until), now)?),
        (None, Some(days)) => Some(expiry(&ZONE, days, None, now)?),
        (None, None) => None,
    };
    let start = match req.valid_from {
        Some(day) => Some(valid_from(&ZONE, day, now)?),
        None => None,
    };
    let password = match req.password {
        Some(Some(p)) => Some(Some(ui_password(&p)?)),
        Some(None) => Some(None),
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
    if let Some(m) = req.metadata {
        share.metadata = m;
    }
    if let Some(on) = req.active {
        share.set_active(on, now);
    }
    if let Some(hash) = password {
        share.password = hash;
    }
    if let Some(title) = req.title {
        share.title = clean_title(&title);
    }
    let share = share.clone();
    save(&store).await?;
    // Switching several things in a row is one entry (10 minutes)
    crate::web::protocol::log_with(
        "linkEdit",
        &share_item(&share),
        Some(&share.token),
        None,
        true,
    );
    let public_url = effective_url(&store.public_url, &env_public_url());
    Ok(Json(info(share, &public_url)))
}

async fn delete_share(Path(token): Path<String>) -> Result<StatusCode, (StatusCode, String)> {
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    let item = store
        .shares
        .iter()
        .find(|s| s.token == token)
        .map(share_item)
        .unwrap_or_default();
    if !remove_share(&mut store, &token) {
        return Err((StatusCode::NOT_FOUND, "Link nicht gefunden".into()));
    }
    save(&store).await?;
    tracing::info!("Share revoked");
    crate::web::protocol::log_with("linkDelete", &item, Some(&token), None, false);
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
        let item = store
            .shares
            .iter()
            .find(|s| s.token == token)
            .map(share_item)
            .unwrap_or_default();
        crate::web::protocol::log_with("linkView", &item, Some(token), None, false);
    }
}

/// Adds one download to the share, also for the local day `today`;
/// `false` when it is gone.
fn add_download(store: &mut ShareStore, token: &str, today: NaiveDate) -> bool {
    match store.shares.iter_mut().find(|s| s.token == token) {
        Some(s) => {
            s.downloads += 1;
            *s.download_days.entry(today).or_default() += 1;
            s.download_days.retain(|&d, _| recent_day(d, today));
            true
        }
        None => false,
    }
}

/// Whether a request starts a download: no `Range`, or one from byte 0 (a
/// player or a resumed download asks for the rest and does not count).
fn starts_download(headers: &HeaderMap) -> bool {
    match headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        None => true,
        Some(r) => r.trim().starts_with("bytes=0-"),
    }
}

/// Counts a download of the video or the photos with the rules of a view:
/// not HEAD, no bot, once per address and link within [`VIEW_WINDOW`].
async fn record_download(token: &str, method: &Method, headers: &HeaderMap, peer: Option<IpAddr>) {
    if !counts_as_view(method, headers) || !starts_download(headers) {
        return;
    }
    let ip = crate::web::auth::client_ip(peer, headers);
    let first = {
        let mut guard = RECENT_VIEWS.lock().unwrap_or_else(|e| e.into_inner());
        first_view(
            guard.get_or_insert_with(Default::default),
            &format!("{token}:download"),
            ip,
            Instant::now(),
        )
    };
    if !first {
        return;
    }
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    if add_download(&mut store, token, local_today()) {
        if let Err((_, e)) = save(&store).await {
            tracing::warn!("Cannot count share download: {e}");
        }
    }
}

/// The peer address of a request, if the server knows it.
fn peer_ip(req: &Request) -> Option<IpAddr> {
    req.extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip())
}

/// The visitor id of a like (`X-Visitor`, 16 random bytes as hex in the
/// browser): 8 to 64 of `A-Z a-z 0-9 _ -`.
fn valid_visitor(v: &str) -> bool {
    (8..=64).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// What is kept of a liker: `sha256("<token>:<visitor>")`, 16 hex digits.
fn liker(token: &str, visitor: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(format!("{token}:{visitor}").as_bytes())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Sets (`on`) or takes back the like of `hash`; `true` when it changed.
/// A set like counts for `today`; at [`LIKES_MAX`] no new one is taken.
fn set_like(share: &mut Share, hash: &str, on: bool, today: NaiveDate) -> bool {
    let has = share.likers.iter().any(|h| h == hash);
    if on && !has {
        if share.likers.len() >= LIKES_MAX {
            return false;
        }
        share.likers.push(hash.to_string());
        *share.like_days.entry(today).or_default() += 1;
        share.like_days.retain(|&d, _| recent_day(d, today));
        true
    } else if !on && has {
        share.likers.retain(|h| h != hash);
        true
    } else {
        false
    }
}

#[derive(Deserialize)]
struct LikeRequest {
    on: bool,
}

/// The link and the liker hash of a like request, or the answer: hint
/// status for links that show nothing, 403 while locked, 400 without a
/// valid visitor id.
async fn like_target(
    state: &AppState,
    path: SharePath,
    headers: &HeaderMap,
) -> Result<(String, String), Box<Response>> {
    if path.root().await.is_none() {
        return Err(Box::new(hint_status(Hint::Invalid)));
    }
    let share = match lookup(state, &path.token).await {
        Lookup::Found(s, _) => s,
        Lookup::Hint(h) => return Err(Box::new(hint_status(h))),
    };
    if locked(&share, headers) {
        return Err(Box::new(StatusCode::FORBIDDEN.into_response()));
    }
    let visitor = headers
        .get("x-visitor")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !valid_visitor(visitor) {
        return Err(Box::new(StatusCode::BAD_REQUEST.into_response()));
    }
    let hash = liker(&share.token, visitor);
    Ok((share.token, hash))
}

fn like_answer(likes: usize, liked: bool) -> Response {
    let mut res = Json(serde_json::json!({ "likes": likes, "liked": liked })).into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

/// `GET <link>/like`: number of likes and whether this visitor likes it.
async fn share_like_state(
    State(state): State<AppState>,
    Path(path): Path<SharePath>,
    headers: HeaderMap,
) -> Response {
    let (token, hash) = match like_target(&state, path, &headers).await {
        Ok(t) => t,
        Err(res) => return *res,
    };
    let _guard = LOCK.lock().await;
    let store = load().await;
    match store.shares.iter().find(|s| s.token == token) {
        Some(s) => like_answer(s.likers.len(), s.likers.contains(&hash)),
        None => hint_status(Hint::Invalid),
    }
}

/// `POST <link>/like` with `{"on":bool}` (design 78): sets or takes back the
/// like of this visitor; answers `{"likes":n,"liked":bool}`.
async fn share_like(
    State(state): State<AppState>,
    Path(path): Path<SharePath>,
    headers: HeaderMap,
    Json(req): Json<LikeRequest>,
) -> Response {
    let (token, hash) = match like_target(&state, path, &headers).await {
        Ok(t) => t,
        Err(res) => return *res,
    };
    let _guard = LOCK.lock().await;
    let mut store = load().await;
    let Some(s) = store.shares.iter_mut().find(|s| s.token == token) else {
        return hint_status(Hint::Invalid);
    };
    let changed = set_like(s, &hash, req.on, local_today());
    let (likes, liked, item) = (s.likers.len(), s.likers.contains(&hash), share_item(s));
    if changed {
        if let Err((_, e)) = save(&store).await {
            tracing::warn!("Cannot save like: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        let what = if req.on { "likeOn" } else { "likeOff" };
        crate::web::protocol::log_with(what, &item, Some(&token), None, false);
    }
    like_answer(likes, liked)
}

/// Name of a link in the protocol: its title, else the timelapse folder.
fn share_item(s: &Share) -> String {
    if s.title.trim().is_empty() {
        s.folder.clone()
    } else {
        s.title.clone()
    }
}

/// Everything on the public port is done by a visitor (protocol).
async fn as_visitor(req: Request, next: axum::middleware::Next) -> Response {
    crate::web::protocol::with_actor(
        crate::web::protocol::Actor::new("visitor", ""),
        next.run(req),
    )
    .await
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
        .route("/{prefix}/{token}", get(share_page).post(share_unlock))
        .route("/{prefix}/{token}/", get(share_page).post(share_unlock))
        .route("/{prefix}/{token}/video.mp4", get(share_video))
        .route("/{prefix}/{token}/poster.jpg", get(share_poster))
        .route("/{prefix}/{token}/photos.zip", get(share_photos))
        // Like (design 78): GET = state for this visitor, POST {"on":bool}
        .route(
            "/{prefix}/{token}/like",
            get(share_like_state).post(share_like),
        )
        .route("/favicon.svg", get(crate::web::auth::favicon))
        .route("/{prefix}/favicon.svg", get(crate::web::auth::favicon))
        // Statistics building block, same origin as the page
        .route("/hp-umami.js", get(crate::web::analytics::hp_umami_js))
        .route(
            "/{prefix}/hp-umami.js",
            get(crate::web::analytics::hp_umami_js),
        )
        .route(
            "/robots.txt",
            get(|| async { robots_txt(&current_prefix().await) }),
        )
        .fallback(nothing_here)
        .layer(axum::middleware::from_fn(as_visitor))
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

/// Any other address of the public port: the base address without a code
/// (design decision 52).
async fn nothing_here(headers: HeaderMap, uri: axum::http::Uri) -> Response {
    let root = current_prefix().await;
    hint_page(&root, Hint::Base, english(&headers, uri.query()))
}

/// Why a link shows the hint page instead of its content (design decision
/// 52). The first case that applies wins, in the order of the variants.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hint {
    /// Unknown, deleted or not copied completely.
    Invalid,
    Expired,
    /// Switched off (design decision 48).
    Off,
    /// Valid from this time on (design decision 39).
    NotYet(DateTime<Utc>),
    /// The base address without a code.
    Base,
}

impl Hint {
    fn status(self) -> StatusCode {
        match self {
            Hint::Invalid | Hint::Base => StatusCode::NOT_FOUND,
            Hint::Expired => StatusCode::GONE,
            Hint::Off | Hint::NotYet(_) => StatusCode::FORBIDDEN,
        }
    }

    /// The `grund` of the Umami event `Hinweis`.
    fn reason(self) -> &'static str {
        match self {
            Hint::Invalid => "ungueltig",
            Hint::Expired => "abgelaufen",
            Hint::Off => "nicht-aktiv",
            Hint::NotYet(_) => "noch-nicht",
            Hint::Base => "basis",
        }
    }

    /// Title, sentence and help sentence.
    fn texts(self, english: bool) -> (&'static str, String, &'static str) {
        match (self, english) {
            (Hint::Invalid | Hint::Expired, false) => (
                "Dieser Link gilt nicht (mehr)",
                "Der Link ist abgelaufen, wurde zurückgezogen oder ist nicht vollständig kopiert."
                    .into(),
                "Frag die Person, die ihn dir geschickt hat, nach einem neuen Link.",
            ),
            (Hint::Invalid | Hint::Expired, true) => (
                "This link is not valid (any more)",
                "The link has expired, was withdrawn or was not copied completely.".into(),
                "Ask the person who sent it to you for a new link.",
            ),
            (Hint::Off, false) => (
                "Link nicht aktiv",
                "Dieser Link ist im Moment nicht aktiv.".into(),
                "Frag die Person, die ihn dir geschickt hat.",
            ),
            (Hint::Off, true) => (
                "Link not active",
                "This link is not active at the moment.".into(),
                "Ask the person who sent it to you.",
            ),
            (Hint::NotYet(from), false) => (
                "Dieser Link gilt noch nicht",
                not_yet_text(from, false),
                "Öffne ihn ab diesem Tag nochmals.",
            ),
            (Hint::NotYet(from), true) => (
                "This link is not valid yet",
                not_yet_text(from, true),
                "Please open it again from that day on.",
            ),
            (Hint::Base, false) => (
                "Hier liegt kein Face-Timelapse",
                "Diese Adresse allein zeigt nichts an.".into(),
                "Öffne den ganzen Link, den du bekommen hast.",
            ),
            (Hint::Base, true) => (
                "There is no timelapse here",
                "This address alone shows nothing.".into(),
                "Open the full link you received.",
            ),
        }
    }
}

/// A link that can be opened, or why not.
enum Lookup {
    Found(Box<Share>, PathBuf),
    Hint(Hint),
}

async fn lookup(state: &AppState, token: &str) -> Lookup {
    if !valid_token(token) {
        return Lookup::Hint(Hint::Invalid);
    }
    let output_dir = state.config.read().await.output_dir.clone();
    let share = {
        let _guard = LOCK.lock().await;
        load().await.shares.into_iter().find(|s| s.token == token)
    };
    let Some(share) = share else {
        return Lookup::Hint(Hint::Invalid);
    };
    let video = video_path(&output_dir, &share.folder);
    let video_ok = validate_path_component(&share.folder, "folder name").is_ok()
        && tokio::fs::metadata(&video).await.is_ok();
    match check(&share, video_ok, Utc::now()) {
        Some(hint) => Lookup::Hint(hint),
        None => Lookup::Found(Box::new(share), video),
    }
}

/// Why `share` can't be opened now, `None` = it can (design decision 52):
/// deleted, expired, off, not yet valid - the first that applies.
fn check(share: &Share, video_ok: bool, now: DateTime<Utc>) -> Option<Hint> {
    if !video_ok {
        Some(Hint::Invalid)
    } else if share.is_expired(now) {
        Some(Hint::Expired)
    } else if !share.active {
        Some(Hint::Off)
    } else {
        share
            .valid_from
            .filter(|_| share.is_pending(now))
            .map(Hint::NotYet)
    }
}

/// Language of the hint and password pages: `?lang=de|en` (the language
/// link of the page), else the visitor's browser.
fn english(headers: &HeaderMap, query: Option<&str>) -> bool {
    for part in query.unwrap_or("").split('&') {
        match part {
            "lang=en" => return true,
            "lang=de" => return false,
            _ => {}
        }
    }
    visitor_english(headers)
}

/// The first `Accept-Language` entry that is German or English decides
/// (design decision 52); German without one.
fn visitor_english(headers: &HeaderMap) -> bool {
    let is = |tag: &str, lang: &str| {
        tag == lang || tag.strip_prefix(lang).is_some_and(|r| r.starts_with('-'))
    };
    headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.split(',')
                .map(|e| {
                    e.split(';')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase()
                })
                .find(|t| is(t, "de") || is(t, "en"))
        })
        .is_some_and(|t| is(&t, "en"))
}

/// "Dieser Link ist ab 24.12.2026 gültig." in the visitor's language, the
/// start day in local time.
fn not_yet_text(from: DateTime<Utc>, english: bool) -> String {
    let day = from.with_timezone(&ZONE).date_naive();
    if english {
        format!("This link is valid from {}.", day.format("%-d %b %Y"))
    } else {
        format!("Dieser Link ist ab {} gültig.", day.format("%d.%m.%Y"))
    }
}

/// The hint page of a link that shows nothing (design decision 52).
fn not_available(hint: Hint, root: &str, headers: &HeaderMap, query: Option<&str>) -> Response {
    hint_page(root, hint, english(headers, query))
}

/// Video, poster and ZIP of a link that shows nothing: the same status,
/// without a page.
fn hint_status(hint: Hint) -> Response {
    (hint.status(), [(header::CACHE_CONTROL, "no-store")]).into_response()
}

fn hint_page(root: &str, hint: Hint, english: bool) -> Response {
    let (title, sentence, help) = hint.texts(english);
    let html = card_html(root, english, title, &sentence, help, "", hint.reason());
    let mut res = (hint.status(), Html(html)).into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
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

fn expiry_text(share: &Share, english: bool) -> String {
    match share.expires_at {
        Some(e) if english => format!("Valid until {}", e.with_timezone(&ZONE).format("%-d %b %Y")),
        Some(e) => format!("Gültig bis {}", e.with_timezone(&ZONE).format("%d.%m.%Y")),
        None => String::new(),
    }
}

async fn share_page(
    State(state): State<AppState>,
    Path(path): Path<SharePath>,
    headers: HeaderMap,
    req: Request,
) -> Response {
    let query = req.uri().query().map(str::to_string);
    let query = query.as_deref();
    let Some(root) = path.root().await else {
        return not_available(Hint::Invalid, &current_prefix().await, &headers, query);
    };
    let token = path.token;
    let (share, _) = match lookup(&state, &token).await {
        Lookup::Found(s, v) => (*s, v),
        Lookup::Hint(h) => return not_available(h, &root, &headers, query),
    };
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip());
    if locked(&share, &headers) {
        // Prompt only: no content, no link preview, no view
        let ip = crate::web::auth::client_ip(peer, &headers);
        let ask = match fails_retry(ip) {
            0 => PasswordAsk::Ask,
            secs => PasswordAsk::Locked(secs),
        };
        return password_page(&root, english(&headers, query), ask);
    }
    record_view(&share.token, req.method(), &headers, peer).await;
    let base = format!("{}{root}/{}", origin(&headers), share.token);
    let output_dir = state.config.read().await.output_dir.clone();
    let title = page_title(&share, &output_dir).await;
    let en = english(&headers, query);
    let (made_url, made_text, copyright) = {
        let _guard = LOCK.lock().await;
        let store = load().await;
        (store.made_with_url, store.made_with_text, store.copyright)
    };
    let tr = |de: &'static str, en_text: &'static str| if en { en_text } else { de };
    let desc = expiry_text(&share, en);
    let mut bar = String::new();
    if share.download {
        bar += &format!(
            "<a href=\"{base}/video.mp4?download=1\" download=\"{}.mp4\">{}</a>",
            esc(&download_name(&share)),
            tr("Video herunterladen", "Download video")
        );
    }
    if share.photos {
        bar += &format!(
            "<a href=\"{base}/photos.zip\" download=\"{}-Fotos.zip\">{}</a>",
            esc(&download_name(&share)),
            tr("Fotos herunterladen (ZIP)", "Download photos (ZIP)")
        );
    }
    // Footer (design 78): "Erstellt mit Face-Timelapse" (· link), "© <year> by …"
    let mut foot = format!("<span>{} Face-Timelapse", tr("Erstellt mit", "Made with"));
    if !made_url.is_empty() {
        let label = if made_text.is_empty() {
            tr(
                "Mach dein eigenes Face-Timelapse",
                "Make your own Face-Timelapse",
            )
            .to_string()
        } else {
            made_text
        };
        foot += &format!(
            " · <a href=\"{}\" target=\"_blank\" rel=\"noopener\">{}</a>",
            esc(&made_url),
            esc(&label)
        );
    }
    foot += "</span>";
    if !copyright.trim().is_empty() {
        foot += &format!(
            "<span>© {} by {}</span>",
            Utc::now().with_timezone(&ZONE).format("%Y"),
            esc(copyright.trim())
        );
    }
    // Data for the script; "<" escaped so nothing can end the script
    let data = serde_json::json!({
        "url": format!("{root}/{}/like", share.token),
        "likes": share.likers.len(),
        "like": tr("Gefällt mir", "Like"),
        "liked1": tr("Dir gefällt das, zusammen {n} Like", "You like this, {n} like in total"),
        "likedN": tr("Dir gefällt das, zusammen {n} Likes", "You like this, {n} likes in total"),
    })
    .to_string()
    .replace('<', "\\u003c");
    let sub = if desc.is_empty() {
        String::new()
    } else {
        format!("<p>{}</p>", esc(&desc))
    };
    let html = RECIPIENT_PAGE
        .replace("{{LANG}}", if en { "en" } else { "de" })
        .replace("{{UMAMI}}", &crate::web::analytics::share_tag(&root))
        .replace("{{ROOT}}", &root)
        .replace("{{BASE}}", &base)
        .replace("{{LIKE}}", tr("Gefällt mir", "Like"))
        .replace("{{DATA}}", &data)
        // Text from the link and the settings last: nothing after it is filled
        .replace("{{BAR}}", &bar)
        .replace("{{FOOT}}", &foot)
        .replace("{{SUB}}", &sub)
        .replace("{{DESC}}", &esc(&desc))
        .replace("{{TITLE}}", &esc(&title));
    let mut res = Html(html).into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

/// The recipient page (design 78, as Puzzle `play.html`): dark, title at the
/// top, toolbar with Like at the top right, the video, actions at the bottom,
/// footer. Placeholders `{{…}}` are filled by [`share_page`].
const RECIPIENT_PAGE: &str = r##"<!DOCTYPE html>
<html lang="{{LANG}}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="robots" content="noindex, nofollow">
<meta name="theme-color" content="#16191b">
<link rel="icon" type="image/svg+xml" href="{{ROOT}}/favicon.svg">
<title>{{TITLE}}</title>
<meta property="og:type" content="video.other">
<meta property="og:title" content="{{TITLE}}">
<meta name="twitter:title" content="{{TITLE}}">
<meta property="og:description" content="{{DESC}}">
<meta property="og:url" content="{{BASE}}/">
<meta property="og:image" content="{{BASE}}/poster.jpg">
<meta property="og:image:type" content="image/jpeg">
<meta property="og:video" content="{{BASE}}/video.mp4">
<meta property="og:video:secure_url" content="{{BASE}}/video.mp4">
<meta property="og:video:type" content="video/mp4">
<meta name="twitter:card" content="summary_large_image">
{{UMAMI}}<style>
* { box-sizing:border-box; }
html, body { margin:0; background:#16191b; color:#eee; font:15px/1.45 system-ui,-apple-system,"Segoe UI",sans-serif; color-scheme:dark; }
body { display:flex; flex-direction:column; min-height:100vh; min-height:100dvh; }
#title { text-align:center; padding:max(18px, env(safe-area-inset-top)) 112px 0; }
#title h1 { margin:0; font-size:clamp(20px, 4vw, 30px); font-weight:650; }
#title p { margin:4px 0 0; font-size:14px; color:#ccc; }
#tools { position:absolute; right:max(14px, env(safe-area-inset-right)); top:max(14px, env(safe-area-inset-top)); display:flex; gap:8px; z-index:2; }
#tools button { width:40px; height:40px; border-radius:50%; border:1px solid rgba(255,255,255,.3); background:rgba(20,22,24,.6); color:#fff; font-size:17px; cursor:pointer; padding:0; }
#tools #like { width:auto; min-width:40px; padding:0 13px; border-radius:999px; display:flex; align-items:center; gap:6px; font:inherit; font-size:15px; }
#like .h { font-size:18px; line-height:1; } #like.on .h { color:#ff5a6e; } #like .n:empty { display:none; }
#like.pop .h { animation:pop .35s; } @keyframes pop { 50% { transform:scale(1.4); } }
main { flex:1; display:flex; align-items:center; justify-content:center; padding:14px 16px; min-height:0; }
video { display:block; width:100%; max-width:960px; max-height:calc(100dvh - 220px); border-radius:10px; background:transparent; }
#bar { display:flex; gap:10px; flex-wrap:wrap; justify-content:center; padding:0 12px 10px; }
#bar:empty { display:none; }
#bar a { font:inherit; font-size:14px; padding:9px 16px; border-radius:999px; border:1px solid rgba(255,255,255,.3); background:rgba(20,22,24,.75); color:#fff; text-decoration:none; }
#bar a:hover { background:rgba(60,64,68,.85); }
#foot { margin:0; text-align:center; font-size:12px; color:#aaa; padding:0 12px max(6px, env(safe-area-inset-bottom)); }
#foot a { color:#ccc; }
#foot span { display:block; line-height:1.4; }
@media (max-width:520px) { #title { padding:calc(max(14px, env(safe-area-inset-top)) + 50px) 16px 0; } }
</style>
</head>
<body>
<div id="title"><h1>{{TITLE}}</h1>{{SUB}}</div>
<div id="tools">
<button id="like" type="button" title="{{LIKE}}" aria-label="{{LIKE}}" aria-pressed="false"><span class="h" aria-hidden="true">♡</span><span class="n"></span></button>
</div>
<main><video src="{{BASE}}/video.mp4" poster="{{BASE}}/poster.jpg" controls playsinline preload="metadata"></video></main>
<div id="bar">{{BAR}}</div>
<p id="foot">{{FOOT}}</p>
<script>
"use strict";
const V = {{DATA}};
const like = document.getElementById("like");
let likes = V.likes, liked = false, busy = false;
// One like per visitor: a random id in the browser (as Puzzle)
function visitorId() {
  const make = () => Array.from(crypto.getRandomValues(new Uint8Array(16)), b => b.toString(16).padStart(2, "0")).join("");
  try { let id = localStorage.getItem("ftVisitor"); if (!id) { id = make(); localStorage.setItem("ftVisitor", id); } return id; }
  catch (e) { return visitorId.id || (visitorId.id = make()); }
}
function draw() {
  like.classList.toggle("on", liked); like.setAttribute("aria-pressed", String(liked));
  like.querySelector(".h").textContent = liked ? "♥" : "♡";
  like.querySelector(".n").textContent = likes ? String(likes) : "";
  like.title = liked ? (likes === 1 ? V.liked1 : V.likedN).replace("{n}", likes) : V.like;
  like.setAttribute("aria-label", like.title);
}
async function call(body) {
  const res = await fetch(V.url, { method: body ? "POST" : "GET", cache: "no-store", headers: { "Content-Type": "application/json", "X-Visitor": visitorId() }, body: body ? JSON.stringify(body) : undefined });
  if (!res.ok) throw new Error(res.status);
  const d = await res.json(); likes = d.likes; liked = d.liked;
}
like.onclick = async () => {
  if (busy) return;
  busy = true;
  const before = [likes, liked];
  liked = !liked; likes = Math.max(0, likes + (liked ? 1 : -1)); draw();
  if (liked) { like.classList.remove("pop"); void like.offsetWidth; like.classList.add("pop"); }
  try {
    await call({ on: liked });
    if (liked && window.hp) hp.track("Like");
  } catch (e) { [likes, liked] = before; }
  busy = false; draw();
};
draw();
call().then(draw, () => {});
// Statistics: a download counts as "Gespeichert" (no file names)
document.querySelectorAll("#bar a[download]").forEach(a => a.addEventListener("click", () => { if (window.hp) hp.track("Gespeichert"); }));
</script>
</body>
</html>"##;

async fn share_video(
    State(state): State<AppState>,
    Path(path): Path<SharePath>,
    req: Request,
) -> Response {
    if path.root().await.is_none() {
        return hint_status(Hint::Invalid);
    }
    let token = path.token;
    let (share, video) = match lookup(&state, &token).await {
        Lookup::Found(s, v) => (*s, v),
        Lookup::Hint(h) => return hint_status(h),
    };
    if locked(&share, req.headers()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Only links that allow it get the video as a download
    let attach = share.download
        && req
            .uri()
            .query()
            .is_some_and(|q| q.split('&').any(|p| p == "download=1"));
    if attach {
        let peer = peer_ip(&req);
        record_download(&share.token, req.method(), req.headers(), peer).await;
    }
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
    if path.root().await.is_none() {
        return hint_status(Hint::Invalid);
    }
    let token = path.token;
    let (share, video) = match lookup(&state, &token).await {
        Lookup::Found(s, v) => (*s, v),
        Lookup::Hint(h) => return hint_status(h),
    };
    if locked(&share, req.headers()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !share.photos {
        // Not shared: status only, like the hint cases (design decision 52)
        return hint_status(Hint::Invalid);
    }
    let Some(zip) = ensure_photos_zip(&video, !share.metadata).await else {
        return hint_status(Hint::Invalid);
    };
    let peer = peer_ip(&req);
    record_download(&share.token, req.method(), req.headers(), peer).await;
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
async fn ensure_photos_zip(video: &std::path::Path, plain: bool) -> Option<PathBuf> {
    let dir = video.parent()?.to_path_buf();
    let _guard = ZIP_LOCK.lock().await;
    let made = tokio::task::spawn_blocking(move || build_photos_zip(&dir, plain))
        .await
        .ok()?;
    made.map_err(|e| tracing::warn!("Photos ZIP: {e}")).ok()
}

/// `plain`: without metadata (design decision 50) - the names `Foto-001.jpg` …
/// instead of `<date>_<asset id>.jpg`, no EXIF and no file times.
fn build_photos_zip(dir: &std::path::Path, plain: bool) -> std::io::Result<PathBuf> {
    let images = dir.join("images");
    let zip = dir.join(if plain { PHOTOS_ZIP_PLAIN } else { PHOTOS_ZIP });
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
    let entries: Vec<(String, PathBuf)> = if plain {
        plain_names(files)
    } else {
        files
            .into_iter()
            .filter_map(|f| Some((f.file_name()?.to_str()?.to_string(), f)))
            .collect()
    };
    let tmp = dir.join(format!("share-photos-{}.tmp", new_token()));
    let written = if plain {
        crate::web::zip_store::write_plain(&tmp, &entries)
    } else {
        crate::web::zip_store::write_stored(&tmp, &entries)
    };
    if let Err(e) = written {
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

/// Names without metadata, in the order of the photos: `Foto-001.jpg` …
fn plain_names(files: Vec<PathBuf>) -> Vec<(String, PathBuf)> {
    let width = files.len().to_string().len().max(3);
    files
        .into_iter()
        .enumerate()
        .map(|(i, f)| {
            let ext = f
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("jpg")
                .to_ascii_lowercase();
            (format!("Foto-{:0width$}.{ext}", i + 1), f)
        })
        .collect()
}

/// Title of the share page: the link's title or, for a link without one, the
/// name of the timelapse (as the app suggests it: "Face-Timelapse – <name>").
async fn page_title(share: &Share, output_dir: &std::path::Path) -> String {
    if !share.title.is_empty() {
        return share.title.clone();
    }
    if !share.metadata {
        // No person's name (design decision 50)
        return fallback_title(None, "");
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

/// "Face-Timelapse – <name>" from the name in run.json or the folder (without version).
fn fallback_title(person_name: Option<String>, folder: &str) -> String {
    let name = person_name.unwrap_or_else(|| {
        crate::utils::split_folder_version(folder)
            .0
            .replace('_', " ")
            .trim()
            .to_string()
    });
    if name.is_empty() {
        "Face-Timelapse".into()
    } else {
        clean_title(&format!("Face-Timelapse – {name}"))
    }
}

/// File name of a download (without extension): the title (or folder) in plain characters.
fn download_name(share: &Share) -> String {
    let src = if share.title.trim().is_empty() {
        if !share.metadata {
            // The folder carries the person's name (design decision 50)
            return "Face-Timelapse".into();
        }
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
    if name.is_empty() {
        "Face-Timelapse"
    } else {
        name
    }
    .to_string()
}

async fn share_poster(
    State(state): State<AppState>,
    Path(path): Path<SharePath>,
    req: Request,
) -> Response {
    if path.root().await.is_none() {
        return hint_status(Hint::Invalid);
    }
    let token = path.token;
    let video = match lookup(&state, &token).await {
        Lookup::Found(s, _) if locked(&s, req.headers()) => {
            return StatusCode::FORBIDDEN.into_response()
        }
        Lookup::Found(_, v) => v,
        Lookup::Hint(h) => return hint_status(h),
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
                "-map_metadata",
                "-1",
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

/// The card of the hint and password pages (design decision 52, like the
/// login card): word mark, kicker, title, sentence, help sentence and `form`
/// (HTML); below the card the sentence about the brand and the link to the
/// other language. `reason` is the `grund` of the Umami event `Hinweis`.
/// Nothing of the link's content, not even its code.
fn card_html(
    root: &str,
    english: bool,
    title: &str,
    sentence: &str,
    help: &str,
    form: &str,
    reason: &str,
) -> String {
    let (lang, about, other) = if english {
        (
            "en",
            "Timelapse videos are shared here. A video only opens with the personal link you received.",
            r#"<a href="?lang=de" hreflang="de" lang="de">Deutsch</a>"#,
        )
    } else {
        (
            "de",
            "Hier werden Face-Timelapse-Videos geteilt. Ein Video öffnet sich nur mit dem persönlichen Link, den du bekommen hast.",
            r#"<a href="?lang=en" hreflang="en" lang="en">English</a>"#,
        )
    };
    let help = if help.is_empty() {
        String::new()
    } else {
        format!("\n  <p class=\"h\">{}</p>", esc(help))
    };
    let umami = crate::web::analytics::hint_tag(root, reason);
    format!(
        r#"<!DOCTYPE html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="robots" content="noindex, nofollow">
<meta name="referrer" content="no-referrer">
<link rel="icon" type="image/svg+xml" href="{root}/favicon.svg">
<title>Face-Timelapse</title>
{umami}<style>
  /* App palette (Mosaik design template), follows the system theme */
  :root {{ --bg: #f4f4f2; --card: #fff; --text: #23272b; --muted: #667; --line: #dcdcd8; --accent: #2f6f8f; --on-accent: #fff; --err: #a4262c; --shadow: rgba(0, 0, 0, .15); color-scheme: light; }}
  @media (prefers-color-scheme: dark) {{
    :root {{ --bg: #17191b; --card: #222528; --text: #e8e8e6; --muted: #a0a4a8; --line: #3a3e42; --accent: #6db3d6; --on-accent: #111; --err: #ff8a8f; --shadow: rgba(0, 0, 0, .5); color-scheme: dark; }}
  }}
  * {{ box-sizing: border-box; }}
  html, body {{ margin: 0; min-height: 100%; background: var(--bg); color: var(--text);
    font: 16px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; }}
  /* Hint page of a shared link (design decision 52) */
  body {{ display: flex; flex-direction: column; align-items: center; justify-content: center; min-height: 100vh;
    padding: max(24px, env(safe-area-inset-top)) 16px max(24px, env(safe-area-inset-bottom)); }}
  main {{ width: 100%; max-width: 400px; background: var(--card); border: 1px solid var(--line); border-radius: 14px;
    padding: 32px 28px; text-align: center; box-shadow: 0 10px 40px var(--shadow); }}
  /* Word mark: brand/timelapse-logo.svg inline, in the accent of the theme */
  .logo {{ height: 65px; display: flex; justify-content: center; align-items: center; margin-bottom: 18px; }}
  .logo svg {{ fill: var(--accent); max-width: 100%; }}
  .kicker {{ color: var(--muted); font-size: 13px; letter-spacing: .06em; text-transform: uppercase; margin: 0 0 18px; }}
  h1 {{ font-size: 22px; font-weight: 600; margin: 0 0 10px; overflow-wrap: anywhere; }}
  .s {{ margin: 0 0 8px; }}
  .h {{ margin: 0; color: var(--muted); font-size: 15px; }}
  footer {{ max-width: 400px; margin: 16px 0 0; text-align: center; color: var(--muted); font-size: 13px; }}
  footer a {{ color: var(--muted); }}
  /* Password prompt (design decision 49) */
  form {{ text-align: left; margin-top: 18px; }}
  input {{ width: 100%; font: 16px system-ui, sans-serif; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px; margin: 0 0 14px; }}
  input.bad {{ border-color: var(--err); }}
  .go {{ width: 100%; background: var(--accent); color: var(--on-accent); border: 0; border-radius: 8px; padding: 11px; font: 600 15px system-ui, sans-serif; cursor: pointer; }}
  .go:disabled {{ opacity: .6; cursor: default; }}
  .errbox {{ background: color-mix(in srgb, var(--err) 12%, transparent); color: var(--err); border-radius: 8px; padding: 10px 12px; font-size: 14px; margin: 0 0 14px; }}
</style>
</head>
<body>
<main>
  <div class="logo" aria-hidden="true"><svg viewBox="0 0 118 22" width="118" height="22"><rect width="16" height="22" rx="2" opacity=".2"/><rect x="20" width="16" height="22" rx="2" opacity=".4"/><rect x="40" width="16" height="22" rx="2" opacity=".6"/><rect x="60" width="16" height="22" rx="2" opacity=".8"/><rect x="80" width="16" height="22" rx="2"/><path d="M104 2 118 11 104 20z"/></svg></div>
  <p class="kicker">Face-Timelapse</p>
  <h1>{t}</h1>
  <p class="s">{sentence}</p>{help}
  {form}
</main>
<footer>{about}<br>{other}</footer>
</body>
</html>"#,
        t = esc(title),
        sentence = esc(sentence),
    )
}

// ---------------------------------------------------------------------------
// Password (design decision 49)
// ---------------------------------------------------------------------------

/// Shortest and longest password.
const MIN_PASSWORD: usize = 4;
const MAX_PASSWORD: usize = 200;
/// PBKDF2 rounds of new hashes (the stored hash names its own).
const PBKDF2_ROUNDS: u32 = 100_000;
/// Unlock cookie: name and lifetime (30 days, as in Smart Albums).
const UNLOCK_COOKIE: &str = "ftpw";
const UNLOCK_SECONDS: u32 = 30 * 24 * 60 * 60;

type HmacSha256 = hmac::Hmac<sha2::Sha256>;

fn password_ok(p: &str) -> bool {
    (MIN_PASSWORD..=MAX_PASSWORD).contains(&p.chars().count())
}

/// PBKDF2-HMAC-SHA256 (RFC 8018) into `out`.
fn pbkdf2(password: &[u8], salt: &[u8], rounds: u32, out: &mut [u8]) {
    use hmac::Mac;
    let keyed = HmacSha256::new_from_slice(password).expect("HMAC takes any key length");
    for (i, chunk) in out.chunks_mut(32).enumerate() {
        let mut mac = keyed.clone();
        mac.update(salt);
        mac.update(&(i as u32 + 1).to_be_bytes());
        let mut u = mac.finalize().into_bytes();
        let mut t = u;
        for _ in 1..rounds {
            let mut mac = keyed.clone();
            mac.update(&u);
            u = mac.finalize().into_bytes();
            t.iter_mut().zip(u.iter()).for_each(|(a, b)| *a ^= b);
        }
        chunk.copy_from_slice(&t[..chunk.len()]);
    }
}

/// `pbkdf2-sha256$<rounds>$<salt hex>$<hash hex>`, with a random salt.
fn hash_password(password: &str) -> String {
    let salt: [u8; 16] = rand::random();
    hash_with(password, &salt, PBKDF2_ROUNDS)
}

fn hash_with(password: &str, salt: &[u8], rounds: u32) -> String {
    let mut out = [0u8; 32];
    pbkdf2(password.as_bytes(), salt, rounds, &mut out);
    let hex = crate::web::auth::hex;
    format!("pbkdf2-sha256${rounds}${}${}", hex(salt), hex(&out))
}

/// Whether `password` matches the stored `hash` (constant time).
fn verify_password(password: &str, hash: &str) -> bool {
    let mut parts = hash.split('$');
    let (Some("pbkdf2-sha256"), Some(rounds), Some(salt), Some(_), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return false;
    };
    let (Ok(rounds), Some(salt)) = (rounds.parse::<u32>(), unhex(salt)) else {
        return false;
    };
    if rounds == 0 || rounds > 10_000_000 {
        return false;
    }
    let again = hash_with(password, &salt, rounds);
    again.as_bytes().ct_eq(hash.as_bytes()).into()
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

/// Key of the unlock cookies, `.share-key` next to the share file.
fn share_key() -> &'static [u8; 32] {
    static KEY: OnceLock<[u8; 32]> = OnceLock::new();
    KEY.get_or_init(|| {
        let dir = store_path()
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        crate::web::auth::load_key(&dir, ".share-key")
    })
}

/// Value of the unlock cookie of one link and password hash: a new password
/// ends all unlocks.
fn unlock_value(key: &[u8], token: &str, hash: &str) -> String {
    use hmac::Mac;
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC takes any key length");
    mac.update(token.as_bytes());
    mac.update(b"\0");
    mac.update(hash.as_bytes());
    crate::web::auth::hex(&mac.finalize().into_bytes())[..40].to_string()
}

/// Whether the link has a password and this request has not unlocked it.
fn locked(share: &Share, headers: &HeaderMap) -> bool {
    let Some(hash) = &share.password else {
        return false;
    };
    let want = unlock_value(share_key(), &share.token, hash);
    !crate::web::auth::cookie(headers, UNLOCK_COOKIE)
        .is_some_and(|c| bool::from(c.as_bytes().ct_eq(want.as_bytes())))
}

/// Wrong passwords per address (5, then 5 minutes; as the login).
static FAILS: LazyLock<crate::web::lockout::MemoryFails> =
    LazyLock::new(crate::web::lockout::MemoryFails::default);

/// Seconds until `ip` may try again, 0 = free.
fn fails_retry(ip: IpAddr) -> u64 {
    FAILS.retry_after(ip, Utc::now().timestamp())
}

/// Countdown of the locked password prompt (`data-wait` seconds).
const COUNTDOWN_JS: &str = "\n  <script>(function () { var b = document.querySelector('.go'), i = document.querySelector('input[name=pw]'), s = +b.dataset.wait, t = b.dataset.label; function tick() { if (s <= 0) { b.disabled = false; i.disabled = false; b.textContent = t; return; } b.textContent = t + ' (' + Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0') + ')'; s--; setTimeout(tick, 1000); } tick(); })();</script>";

/// What the password page shows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PasswordAsk {
    Ask,
    Wrong,
    /// Too many tries: seconds to wait.
    Locked(u64),
}

/// The password prompt of a link: 200, wrong 401, locked 429. The form
/// posts to the page's own address, so the code is not in the page.
fn password_page(root: &str, english: bool, ask: PasswordAsk) -> Response {
    let (title, line, placeholder, button, wrong, too_many) = if english {
        (
            "Password",
            "This page is protected by a password.",
            "Password",
            "Open",
            "Wrong password.",
            "Too many attempts. Please try again in 5 minutes.",
        )
    } else {
        (
            "Passwort",
            "Diese Seite ist mit einem Passwort geschützt.",
            "Passwort",
            "Öffnen",
            "Passwort falsch.",
            "Zu viele Versuche. Bitte in 5 Minuten wieder versuchen.",
        )
    };
    let (status, error, bad, disabled) = match ask {
        PasswordAsk::Ask => (StatusCode::OK, "", "", ""),
        PasswordAsk::Wrong => (StatusCode::UNAUTHORIZED, wrong, " class=\"bad\"", ""),
        PasswordAsk::Locked(_) => (StatusCode::TOO_MANY_REQUESTS, too_many, "", " disabled"),
    };
    let errbox = if error.is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"errbox\" role=\"alert\">{}</div>\n    ",
            esc(error)
        )
    };
    // Locked: the button counts the wait down and comes back at 0
    let (label, wait, script) = match ask {
        PasswordAsk::Locked(secs) => (
            format!("{button} ({}:{:02})", secs / 60, secs % 60),
            format!(" data-wait=\"{secs}\" data-label=\"{button}\""),
            COUNTDOWN_JS,
        ),
        _ => (button.to_string(), String::new(), ""),
    };
    let form = format!(
        "<form method=\"post\">\n    {errbox}<input type=\"password\" name=\"pw\" placeholder=\"{placeholder}\" aria-label=\"{placeholder}\" autocomplete=\"current-password\" required autofocus{bad}{disabled}>\n    <button class=\"go\" type=\"submit\"{disabled}{wait}>{label}</button>\n  </form>{script}",
    );
    let mut res = (
        status,
        // Statistics: a locked link counts as "gesperrt", otherwise "passwort"
        Html(card_html(
            root,
            english,
            title,
            line,
            "",
            &form,
            match ask {
                PasswordAsk::Locked(_) => "gesperrt",
                _ => "passwort",
            },
        )),
    )
        .into_response();
    let headers = res.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let PasswordAsk::Locked(secs) = ask {
        if let Ok(v) = HeaderValue::from_str(&secs.to_string()) {
            headers.insert(header::RETRY_AFTER, v);
        }
    }
    res
}

#[derive(Deserialize)]
struct UnlockForm {
    #[serde(default)]
    pw: String,
}

/// `POST /<prefix>/<token>/`: the password from the prompt. Right: unlock
/// cookie and back to the page (303); wrong: the prompt again (401); too
/// many tries: 429.
async fn share_unlock(
    State(state): State<AppState>,
    Path(path): Path<SharePath>,
    req: Request,
) -> Response {
    let headers = req.headers().clone();
    let query = req.uri().query().map(str::to_string);
    let Some(root) = path.root().await else {
        return not_available(
            Hint::Invalid,
            &current_prefix().await,
            &headers,
            query.as_deref(),
        );
    };
    let share = match lookup(&state, &path.token).await {
        Lookup::Found(s, _) => *s,
        Lookup::Hint(h) => return not_available(h, &root, &headers, query.as_deref()),
    };
    // Back to the page, in the language chosen on it
    let lang = match query.as_deref() {
        Some(q) if q.split('&').any(|p| p == "lang=en") => "?lang=en",
        Some(q) if q.split('&').any(|p| p == "lang=de") => "?lang=de",
        _ => "",
    };
    let page = format!("{root}/{}/{lang}", share.token);
    let back = || {
        (
            StatusCode::SEE_OTHER,
            [
                (header::LOCATION, page.clone()),
                (header::CACHE_CONTROL, "no-store".to_string()),
            ],
        )
    };
    let Some(hash) = share.password.clone() else {
        return back().into_response();
    };
    let english = english(&headers, query.as_deref());
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip());
    let ip = crate::web::auth::client_ip(peer, &headers);
    let secs = fails_retry(ip);
    if secs > 0 {
        return password_page(&root, english, PasswordAsk::Locked(secs));
    }
    let pw = match axum::Form::<UnlockForm>::from_request(req, &state).await {
        Ok(axum::Form(f)) => f.pw,
        Err(_) => String::new(),
    };
    let ok = !pw.is_empty() && {
        let hash = hash.clone();
        tokio::task::spawn_blocking(move || verify_password(&pw, &hash))
            .await
            .unwrap_or(false)
    };
    if !ok {
        crate::web::protocol::log_with(
            "linkPwWrong",
            &share_item(&share),
            Some(&share.token),
            None,
            false,
        );
        let now = Utc::now().timestamp();
        FAILS.failed(ip, now);
        let ask = match FAILS.retry_after(ip, now) {
            0 => PasswordAsk::Wrong,
            secs => PasswordAsk::Locked(secs),
        };
        return password_page(&root, english, ask);
    }
    FAILS.succeeded(ip);
    crate::web::protocol::log_with(
        "linkUnlock",
        &share_item(&share),
        Some(&share.token),
        None,
        false,
    );
    let mut cookie = format!(
        "{UNLOCK_COOKIE}={}; Path={root}/{}; Max-Age={UNLOCK_SECONDS}; HttpOnly; SameSite=Lax",
        unlock_value(share_key(), &share.token, &hash),
        share.token
    );
    if crate::web::auth::is_https(&headers) {
        cookie.push_str("; Secure");
    }
    let mut res = back().into_response();
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    res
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
            metadata: true,
            views: 0,
            last_viewed_at: None,
            view_days: BTreeMap::new(),
            likers: Vec::new(),
            like_days: BTreeMap::new(),
            downloads: 0,
            download_days: BTreeMap::new(),
            active: true,
            off_since: None,
            password: None,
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
            metadata: true,
            views: 0,
            last_viewed_at: None,
            view_days: BTreeMap::new(),
            likers: Vec::new(),
            like_days: BTreeMap::new(),
            downloads: 0,
            download_days: BTreeMap::new(),
            active: true,
            off_since: None,
            password: None,
        }
    }

    #[test]
    fn pbkdf2_matches_rfc_7914() {
        let mut out = [0u8; 64];
        pbkdf2(b"passwd", b"salt", 1, &mut out);
        assert_eq!(
            crate::web::auth::hex(&out),
            "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783"
        );
    }

    #[test]
    fn passwords_are_hashed_and_checked() {
        let hash = hash_password("geheim");
        assert!(hash.starts_with("pbkdf2-sha256$100000$"));
        assert!(!hash.contains("geheim"));
        assert!(verify_password("geheim", &hash));
        assert!(!verify_password("Geheim", &hash));
        assert_ne!(hash, hash_password("geheim"), "random salt");
        assert!(!verify_password("geheim", "geheim"));
        assert!(!verify_password("geheim", "pbkdf2-sha256$0$00$00"));
        assert!(!verify_password("geheim", "pbkdf2-sha256$1$zz$00"));
        assert!(password_ok("1234") && password_ok("äöüé"));
        assert!(!password_ok("abc") && !password_ok(""));
        assert!(!password_ok(&"x".repeat(MAX_PASSWORD + 1)));
    }

    #[test]
    fn password_hash_never_reaches_the_ui() {
        let mut s = share("a", None);
        s.password = Some(hash_with("geheim", b"salt", 1));
        let json = serde_json::to_value(info(s.clone(), "https://x.ch")).unwrap();
        assert_eq!(json["protected"], true);
        assert!(json.get("password").is_none());
        assert!(!json.to_string().contains("pbkdf2"));
        let listed = serde_json::to_value(listed(&s, None, "", "https://ft.example.com")).unwrap();
        assert_eq!(listed["protected"], true);
        assert!(!listed.to_string().contains("pbkdf2"));
        // Saved in the share file as hash only
        let saved = serde_json::to_string(&s).unwrap();
        assert!(saved.contains("pbkdf2-sha256$1$") && !saved.contains("geheim"));
        let open = serde_json::to_value(info(share("b", None), "")).unwrap();
        assert_eq!(open["protected"], false);
    }

    #[test]
    fn change_sets_and_removes_the_password() {
        let mut s = share("a", None);
        let now = Utc::now();
        let set = Change {
            password: Some(Some("geheim".into())),
            ..Change::default()
        };
        apply_change(&mut s, &set, now).unwrap();
        assert!(verify_password("geheim", s.password.as_deref().unwrap()));
        let keep = Change {
            download: Some(true),
            ..Change::default()
        };
        let before = s.password.clone();
        apply_change(&mut s, &keep, now).unwrap();
        assert_eq!(s.password, before);
        let remove = Change {
            password: Some(None),
            ..Change::default()
        };
        apply_change(&mut s, &remove, now).unwrap();
        assert_eq!(s.password, None);
    }

    #[test]
    fn unlock_cookie_opens_only_its_link() {
        let mut s = share("tok1", None);
        assert!(!locked(&s, &HeaderMap::new()), "no password, no prompt");
        let hash = hash_with("geheim", b"salt", 1);
        s.password = Some(hash.clone());
        assert!(locked(&s, &HeaderMap::new()));
        let with = |value: &str| {
            let mut h = HeaderMap::new();
            h.insert(
                header::COOKIE,
                HeaderValue::from_str(&format!("other=1; {UNLOCK_COOKIE}={value}")).unwrap(),
            );
            h
        };
        let good = unlock_value(share_key(), "tok1", &hash);
        assert_eq!(good.len(), 40);
        assert!(!locked(&s, &with(&good)));
        // Other link, other password, or garbage: still locked
        assert!(locked(&s, &with(&unlock_value(share_key(), "tok2", &hash))));
        let other = hash_with("anders", b"salt", 1);
        assert!(locked(
            &s,
            &with(&unlock_value(share_key(), "tok1", &other))
        ));
        assert!(locked(&s, &with("x")));
    }

    async fn body_text(res: Response) -> String {
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn password_page_asks_without_content() {
        let res = password_page("/face-timelapses", false, PasswordAsk::Ask);
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
        let html = body_text(res).await;
        assert!(html.contains("<h1>Passwort</h1>"));
        assert!(html.contains("Diese Seite ist mit einem Passwort geschützt."));
        assert!(html.contains(r#"<form method="post">"#) && !html.contains("tok1"));
        assert!(html.contains(r#"<p class="kicker">Face-Timelapse</p>"#));
        assert!(html.contains(r#"name="pw""#) && html.contains(">Öffnen</button>"));
        assert!(!html.contains("og:") && !html.contains("video") && !html.contains("errbox\""));

        let res = password_page("/face-timelapses", true, PasswordAsk::Wrong);
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        let html = body_text(res).await;
        assert!(html.contains("Wrong password.") && html.contains(r#"class="bad""#));
        assert!(html.contains(">Open</button>"));

        let res = password_page("/face-timelapses", false, PasswordAsk::Locked(90));
        assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(res.headers()[header::RETRY_AFTER], "90");
        let html = body_text(res).await;
        assert!(html.contains("Zu viele Versuche. Bitte in 5 Minuten wieder versuchen."));
        assert!(html.contains(
            r#"type="submit" disabled data-wait="90" data-label="Öffnen">Öffnen (1:30)</button>"#
        ));
        assert!(html.contains("<script>(function () {"));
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
            made_with_url: String::new(),
            made_with_text: String::new(),
            copyright: String::new(),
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
            made_with_url: String::new(),
            made_with_text: String::new(),
            copyright: String::new(),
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
            made_with_url: String::new(),
            made_with_text: String::new(),
            copyright: String::new(),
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

    /// Statistics on the link page go through the building block only:
    /// "Like" when switched on, "Gespeichert" on a download, nothing else.
    #[test]
    fn link_page_events() {
        assert!(RECIPIENT_PAGE.contains(r#"if (liked && window.hp) hp.track("Like");"#));
        assert!(RECIPIENT_PAGE.contains(r#"if (window.hp) hp.track("Gespeichert");"#));
        assert_eq!(RECIPIENT_PAGE.matches("hp.track(").count(), 2);
        // The two script lines come first in <head>, before any page script
        assert!(RECIPIENT_PAGE.find("{{UMAMI}}") < RECIPIENT_PAGE.find("<script>"));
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
            "Face-Timelapse – Jane Doe"
        );
        assert_eq!(
            fallback_title(None, "jane_doe_2026-11-12_1430"),
            "Face-Timelapse – jane doe"
        );
        assert_eq!(fallback_title(None, ""), "Face-Timelapse");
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
            // Status only, no page (design decision 52)
            assert_eq!(status, StatusCode::NOT_FOUND, "{tail}");
            assert_eq!(body, "", "{tail}");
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
            assert!(!body.contains(&token), "{path}");
        }
        let (status, _) = call(public(), "GET", "/face-timelapses/favicon.svg").await;
        assert_eq!(status, StatusCode::OK);
        // The statistics building block, unchanged, under the links prefix
        for path in ["/face-timelapses/hp-umami.js", "/hp-umami.js"] {
            let res = public()
                .oneshot(Request::get(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK, "{path}");
            assert!(res.headers()[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/javascript"));
            assert_eq!(body_text(res).await, crate::web::analytics::HP_UMAMI_JS);
        }
        // The base address: its own hint, with the event reason "basis"
        for path in ["/", "/face-timelapses/", "/face-timelapses"] {
            let (status, body) = call(public(), "GET", path).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
            assert!(
                body.contains("<h1>Hier liegt kein Face-Timelapse</h1>"),
                "{path}"
            );
            assert!(body.contains("Öffne den ganzen Link, den du bekommen hast."));
        }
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
    fn api_key_only_new_name() {
        let (key, source, differ) = resolve_key(Some(" neu ".into()), None);
        assert_eq!(
            (key.as_str(), source, differ),
            ("neu", KeySource::New, false)
        );
    }

    #[test]
    fn api_key_only_old_name() {
        let (key, source, differ) = resolve_key(None, Some("alt".into()));
        assert_eq!(
            (key.as_str(), source, differ),
            ("alt", KeySource::Old, false)
        );
        // An empty new name does not hide the old one
        let (key, source, _) = resolve_key(Some("  ".into()), Some("alt".into()));
        assert_eq!((key.as_str(), source), ("alt", KeySource::Old));
    }

    #[test]
    fn api_key_both_names() {
        let (key, source, differ) = resolve_key(Some("neu".into()), Some("alt".into()));
        assert_eq!(
            (key.as_str(), source, differ),
            ("neu", KeySource::New, true)
        );
        let (key, source, differ) = resolve_key(Some("same".into()), Some("same".into()));
        assert_eq!(
            (key.as_str(), source, differ),
            ("same", KeySource::New, false)
        );
        let (key, source, _) = resolve_key(None, None);
        assert_eq!((key.as_str(), source), ("", KeySource::Missing));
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
            made_with_url: String::new(),
            made_with_text: String::new(),
            copyright: String::new(),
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
    fn validity_follows_zurich_summer_time() {
        let day = |s: &str| s.parse::<NaiveDate>().unwrap();
        let at = |s: &str| s.parse::<DateTime<Utc>>().unwrap();
        // Winter UTC+1, summer UTC+2; the switch days themselves
        assert_eq!(
            day_end(&ZONE, day("2026-11-26")),
            at("2026-11-26T22:59:59Z")
        );
        assert_eq!(
            day_end(&ZONE, day("2026-07-01")),
            at("2026-07-01T21:59:59Z")
        );
        assert_eq!(
            day_end(&ZONE, day("2026-03-28")),
            at("2026-03-28T22:59:59Z")
        );
        assert_eq!(
            day_end(&ZONE, day("2026-03-29")),
            at("2026-03-29T21:59:59Z")
        );
        assert_eq!(
            day_end(&ZONE, day("2026-10-24")),
            at("2026-10-24T21:59:59Z")
        );
        assert_eq!(
            day_end(&ZONE, day("2026-10-25")),
            at("2026-10-25T22:59:59Z")
        );
        assert_eq!(
            day_start(&ZONE, day("2026-03-29")),
            at("2026-03-28T23:00:00Z")
        );
        assert_eq!(
            day_start(&ZONE, day("2026-10-25")),
            at("2026-10-24T22:00:00Z")
        );
        // 7 days from a summer day across the switch end in winter time
        let now = at("2026-10-20T10:00:00Z");
        assert_eq!(
            expiry(&ZONE, Some(7), None, now).unwrap(),
            Some(at("2026-10-27T22:59:59Z"))
        );
        // The page shows the Zurich day, also late in the evening
        let mut s = share("z", Some(at("2026-11-26T22:59:59Z")));
        assert_eq!(expiry_text(&s, false), "Gültig bis 26.11.2026");
        assert_eq!(expiry_text(&s, true), "Valid until 26 Nov 2026");
        // Old links (end saved as 23:59:59 UTC) keep their time, shown in Zurich
        s.expires_at = Some(at("2026-11-26T23:59:59Z"));
        assert_eq!(expiry_text(&s, false), "Gültig bis 27.11.2026");
        assert_eq!(
            not_yet_text(at("2026-12-23T23:00:00Z"), false),
            "Dieser Link ist ab 24.12.2026 gültig."
        );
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
        // The first German or English entry decides, else German
        for (v, en) in [
            ("fr-CH,en;q=0.9,de;q=0.8", true),
            ("fr,it;q=0.9", false),
            ("es, de-AT;q=0.5, en", false),
            ("EN-us", true),
            ("eno,en", true),
            ("dev,de", false),
        ] {
            h.insert(header::ACCEPT_LANGUAGE, HeaderValue::from_str(v).unwrap());
            assert_eq!(visitor_english(&h), en, "{v}");
        }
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
    async fn hint_pages_per_case() {
        let from = "2026-12-24T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let cases = [
            (
                Hint::Invalid,
                404,
                "Dieser Link gilt nicht (mehr)",
                "ungueltig",
            ),
            (
                Hint::Expired,
                410,
                "Dieser Link gilt nicht (mehr)",
                "abgelaufen",
            ),
            (Hint::Off, 403, "Link nicht aktiv", "nicht-aktiv"),
            (
                Hint::NotYet(from),
                403,
                "Dieser Link gilt noch nicht",
                "noch-nicht",
            ),
            (Hint::Base, 404, "Hier liegt kein Face-Timelapse", "basis"),
        ];
        for (hint, status, title, reason) in cases {
            assert_eq!(hint.reason(), reason);
            let res = not_available(hint, "/face-timelapses", &HeaderMap::new(), None);
            assert_eq!(res.status().as_u16(), status, "{reason}");
            assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
            let html = body_text(res).await;
            assert!(
                html.contains(&format!("<h1>{}</h1>", esc(title))),
                "{reason}"
            );
            assert!(html.contains(r#"<p class="kicker">Face-Timelapse</p>"#));
            assert!(html.contains("<p class=\"h\">"));
            assert!(html.contains("Hier werden Face-Timelapse-Videos geteilt."));
            assert!(html.contains(r#"<a href="?lang=en""#));
            assert!(!html.contains("<video") && !html.contains("og:"));
            // Video, poster, ZIP: the same status, no page
            let res = hint_status(hint);
            assert_eq!(res.status().as_u16(), status);
            assert_eq!(body_text(res).await, "");
        }
        let html = body_text(not_available(
            Hint::NotYet(from),
            "/face-timelapses",
            &HeaderMap::new(),
            None,
        ))
        .await;
        assert!(html.contains("Dieser Link ist ab 24.12.2026 gültig."));
        assert!(html.contains("Öffne ihn ab diesem Tag nochmals."));
        // English: from the browser or the language link
        let mut h = HeaderMap::new();
        h.insert(header::ACCEPT_LANGUAGE, HeaderValue::from_static("en-GB"));
        let html = body_text(not_available(Hint::Off, "/f", &h, None)).await;
        assert!(html.contains("<h1>Link not active</h1>") && html.contains(r#"<html lang="en">"#));
        assert!(html.contains("Timelapse videos are shared here."));
        assert!(html.contains(r#"<a href="?lang=de""#));
        let html = body_text(not_available(Hint::Expired, "/f", &h, Some("lang=de"))).await;
        assert!(html.contains("<h1>Dieser Link gilt nicht (mehr)</h1>"));
        let html = body_text(not_available(
            Hint::NotYet(from),
            "/f",
            &HeaderMap::new(),
            Some("x=1&lang=en"),
        ))
        .await;
        assert!(html.contains("This link is valid from 24 Dec 2026."));
        let html = body_text(not_available(Hint::Base, "/f", &h, None)).await;
        assert!(html.contains("There is no timelapse here"));
    }

    #[test]
    fn hint_order_first_case_wins() {
        let now = Utc::now();
        // Expired, off and not yet valid at once
        let mut s = share("a", Some(now - Duration::days(1)));
        s.active = false;
        s.valid_from = Some(now + Duration::days(1));
        assert_eq!(check(&s, false, now), Some(Hint::Invalid));
        assert_eq!(check(&s, true, now), Some(Hint::Expired));
        s.expires_at = None;
        assert_eq!(check(&s, true, now), Some(Hint::Off));
        s.active = true;
        assert!(matches!(check(&s, true, now), Some(Hint::NotYet(_))));
        s.valid_from = None;
        assert_eq!(check(&s, true, now), None);
    }

    #[tokio::test]
    async fn hint_pages_never_show_the_code() {
        let token = "Zq81TokenNeverShown";
        for hint in [Hint::Invalid, Hint::Expired, Hint::Off, Hint::Base] {
            let html = body_text(not_available(
                hint,
                "/face-timelapses",
                &HeaderMap::new(),
                None,
            ))
            .await;
            assert!(!html.contains(token));
        }
        for ask in [
            PasswordAsk::Ask,
            PasswordAsk::Wrong,
            PasswordAsk::Locked(30),
        ] {
            let html = body_text(password_page("/face-timelapses", false, ask)).await;
            assert!(
                !html.contains("action="),
                "the form posts to its own address"
            );
        }
    }

    #[test]
    fn views_per_day() {
        let day = |s: &str| s.parse::<NaiveDate>().unwrap();
        let mut store = ShareStore {
            public_url: String::new(),
            made_with_url: String::new(),
            made_with_text: String::new(),
            copyright: String::new(),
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
        assert_eq!(l.title, "Face-Timelapse – Anna");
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
        // Preview only while the link is open (design decision 56)
        let base = "https://links.example.com/face-timelapses";
        let app = "https://ft.example.com";
        let preview = |s: &Share| listed(s, None, base, app).preview;
        let mut off = share("off", None);
        off.active = false;
        let expired = share("exp", Some(Utc::now() - Duration::hours(1)));
        let mut pending = share("pen", None);
        pending.valid_from = Some(Utc::now() + Duration::days(1));
        let mut locked = share("pw", None);
        locked.password = Some("hash".into());
        for (s, why) in [
            (&off, "off"),
            (&expired, "expired"),
            (&pending, "pending"),
            (&locked, "password"),
        ] {
            assert_eq!(preview(s), None, "{why}");
            // The link itself stays listed
            assert!(listed(s, None, base, app).url.is_some(), "{why}");
        }
        let mut started = share("ok", Some(Utc::now() + Duration::days(1)));
        started.valid_from = Some(Utc::now() - Duration::hours(1));
        assert_eq!(
            preview(&started).as_deref(),
            Some("https://links.example.com/face-timelapses/ok/poster.jpg")
        );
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
            "likes",
            "likeDays",
            "preview",
            "open",
            "revocable",
            "actions",
            "active",
            "download",
            "metadata",
        ] {
            assert!(json.get(key).is_some(), "{key}");
        }
        assert_eq!(json["revocable"], true);
        assert_eq!(
            json["actions"],
            serde_json::json!([
                "expiry",
                "validFrom",
                "download",
                "metadata",
                "password",
                "off",
                "delete"
            ])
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
        // Main port without SMART_HUB_API_KEY: revoking does not exist either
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
        assert_eq!(
            parse_change(br#"{"password":"geheim"}"#),
            Ok(Change {
                password: Some(Some("geheim".into())),
                ..Change::default()
            })
        );
        assert_eq!(
            parse_change(br#"{"password":null}"#),
            Ok(Change {
                password: Some(None),
                ..Change::default()
            })
        );
        let field = |body: &[u8]| parse_change(body).unwrap_err().field;
        assert_eq!(field(br#"{"password":"abc"}"#), Some("password"));
        assert_eq!(field(br#"{"password":""}"#), Some("password"));
        assert_eq!(field(br#"{"password":1234}"#), Some("password"));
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
            password: None,
            metadata: None,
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
                password: None,
                metadata: None,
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
        assert!(old.metadata);
    }

    #[test]
    fn change_switches_metadata() {
        let c = parse_change(br#"{"metadata": false}"#).unwrap();
        assert_eq!(c.metadata, Some(false));
        let e = parse_change(br#"{"metadata": "no"}"#).unwrap_err();
        assert_eq!(e.field, Some("metadata"));
        // All or nothing: one bad field, no change
        let e = parse_change(br#"{"download": true, "metadata": 0}"#).unwrap_err();
        assert_eq!(e.field, Some("metadata"));
        let mut s = share("abc", None);
        assert!(s.metadata);
        apply_change(&mut s, &c, Utc::now()).unwrap();
        assert!(!s.metadata);
        let l = listed(&s, Some("Anna".into()), "", "https://ft.example.com");
        assert!(!l.metadata);
        assert!(l.actions.contains(&"metadata"));
    }

    #[tokio::test]
    async fn no_metadata_hides_the_name() {
        let mut s = share("abc", None);
        s.folder = "Anna_Muster_2026-11-12_1430".into();
        let dir = std::env::temp_dir();
        assert_eq!(download_name(&s), "Anna_Muster_2026-11-12_1430");
        s.metadata = false;
        assert_eq!(download_name(&s), "Face-Timelapse");
        assert_eq!(page_title(&s, &dir).await, "Face-Timelapse");
        // An own title stays
        s.title = "Sommer 2026".into();
        assert_eq!(download_name(&s), "Sommer_2026");
        assert_eq!(page_title(&s, &dir).await, "Sommer 2026");
    }

    #[test]
    fn photos_without_metadata_are_numbered() {
        let files: Vec<PathBuf> = ["2018-05-03T10_00_00_a.jpg", "2019-01-01T08_00_00_b.PNG"]
            .iter()
            .map(PathBuf::from)
            .collect();
        let names: Vec<String> = plain_names(files).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["Foto-001.jpg", "Foto-002.png"]);
        let dir = std::env::temp_dir().join(format!("ft-zip-{}", new_token()));
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(
            dir.join("images/2018-05-03T10_00_00_a.jpg"),
            [0xFF, 0xD8, b'x'],
        )
        .unwrap();
        let plain = build_photos_zip(&dir, true).unwrap();
        let full = build_photos_zip(&dir, false).unwrap();
        assert_ne!(plain, full);
        let p = std::fs::read(&plain).unwrap();
        let f = std::fs::read(&full).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(p.windows(12).any(|w| w == b"Foto-001.jpg"));
        assert!(!p.windows(10).any(|w| w == b"2018-05-03"));
        assert!(f.windows(10).any(|w| w == b"2018-05-03"));
    }

    #[test]
    fn html_is_escaped() {
        assert_eq!(
            esc("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }

    #[test]
    fn like_visitor_and_hash() {
        assert!(valid_visitor("0123456789abcdef0123456789abcdef"));
        assert!(valid_visitor("abc_DEF-"));
        assert!(!valid_visitor("short"));
        assert!(!valid_visitor(&"a".repeat(65)));
        assert!(!valid_visitor("abc def ghi"));
        assert!(!valid_visitor("abc/def/ghi"));
        let h = liker("tok", "visitor1");
        assert_eq!(h.len(), 16);
        assert!(h.bytes().all(|b| b.is_ascii_hexdigit()));
        // Same visitor, other link: another hash; no id in it
        assert_ne!(h, liker("tok2", "visitor1"));
        assert_eq!(h, liker("tok", "visitor1"));
        assert!(!h.contains("visitor1"));
    }

    #[test]
    fn like_set_and_take_back() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 25).unwrap();
        let mut s = share("abc", None);
        assert!(set_like(&mut s, "h1", true, today));
        assert!(!set_like(&mut s, "h1", true, today), "once per visitor");
        assert!(set_like(&mut s, "h2", true, today));
        assert_eq!(s.likers.len(), 2);
        assert!(set_like(&mut s, "h1", false, today));
        assert!(!set_like(&mut s, "h1", false, today));
        assert_eq!(s.likers, vec!["h2".to_string()]);
        // Taking back does not subtract from the day
        assert_eq!(s.like_days.get(&today), Some(&2));
        let old = today - Duration::days(400);
        s.like_days.insert(old, 5);
        assert!(set_like(&mut s, "h3", true, today));
        assert!(!s.like_days.contains_key(&old));
        // At the cap no new like
        s.likers = (0..LIKES_MAX).map(|i| i.to_string()).collect();
        assert!(!set_like(&mut s, "new", true, today));
        assert_eq!(s.likers.len(), LIKES_MAX);
    }

    #[test]
    fn likes_in_api_without_hashes() {
        let today = local_today();
        let mut s = share("abc", None);
        set_like(&mut s, "deadbeefdeadbeef", true, today);
        let l = listed(&s, None, "", "https://ft.example.com");
        assert_eq!(l.likes, 1);
        assert_eq!(
            l.like_days,
            vec![LikeDay {
                date: today,
                likes: 1
            }]
        );
        let json = serde_json::to_string(&l).unwrap();
        assert!(!json.contains("deadbeef"));
        let i = info(s, "");
        assert_eq!(i.likes, 1);
        let json = serde_json::to_string(&i).unwrap();
        assert!(!json.contains("deadbeef"));
        assert!(!json.contains("likers"));
        // Old share files without likes still load
        let old: Share = serde_json::from_str(
            r#"{"token":"t","folder":"f","created_at":"2026-01-01T00:00:00Z"}"#,
        )
        .unwrap();
        assert!(old.likers.is_empty() && old.like_days.is_empty());
    }

    #[test]
    fn made_with_values() {
        assert_eq!(made_with_url("").unwrap(), "");
        assert_eq!(
            made_with_url(" example.com ").unwrap(),
            "https://example.com"
        );
        assert_eq!(made_with_url("http://x.org/a").unwrap(), "http://x.org/a");
        assert!(made_with_url("javascript://alert(1)").is_err());
        assert!(made_with_url("https://a b").is_err());
        assert!(made_with_url("https://a\"b").is_err());
        assert_eq!(made_with_text("  Eigenes  ").unwrap(), "Eigenes");
        assert!(made_with_text(&"x".repeat(81)).is_err());
    }

    #[test]
    fn downloads_count_per_day_and_stay_out_without_a_button() {
        let mut store = ShareStore {
            public_url: String::new(),
            made_with_url: String::new(),
            made_with_text: String::new(),
            copyright: String::new(),
            shares: vec![share("a", None)],
        };
        let today = local_today();
        assert!(add_download(&mut store, "a", today));
        assert!(add_download(&mut store, "a", today));
        assert!(!add_download(&mut store, "zz", today));
        assert_eq!(store.shares[0].downloads, 2);
        assert_eq!(store.shares[0].download_days[&today], 2);
        // An old day beyond the kept year goes
        store.shares[0]
            .download_days
            .insert(today - Duration::days(VIEW_DAYS + 5), 3);
        assert!(add_download(&mut store, "a", today));
        assert_eq!(store.shares[0].download_days.len(), 1);
        // Without a download button: no download fields at all
        let s = store.shares[0].clone();
        let json = serde_json::to_value(listed(&s, None, "", "https://ft.example.com")).unwrap();
        assert_eq!(json["work"], "Anna_2024-01-01_1200");
        assert_eq!(json["video"], true);
        assert!(json.get("downloads").is_none() && json.get("downloadDays").is_none());
        // With one: the total and the days, newest first
        let mut d = s.clone();
        d.download = true;
        d.download_days.insert(today - Duration::days(2), 1);
        let json = serde_json::to_value(listed(&d, None, "", "https://ft.example.com")).unwrap();
        assert_eq!(json["downloads"], 3);
        assert_eq!(json["downloadDays"][0]["downloads"], 3);
        assert_eq!(
            json["downloadDays"][1]["date"],
            (today - Duration::days(2)).to_string()
        );
        let mut p = s;
        p.photos = true;
        let json = serde_json::to_value(listed(&p, None, "", "https://ft.example.com")).unwrap();
        assert_eq!(json["downloads"], 3);
        // Saved only when there are downloads; old files load with 0
        let saved = serde_json::to_string(&share("b", None)).unwrap();
        assert!(!saved.contains("downloads") && !saved.contains("download_days"));
    }

    #[test]
    fn only_the_start_of_a_download_counts() {
        let mut h = HeaderMap::new();
        assert!(starts_download(&h));
        h.insert(header::RANGE, HeaderValue::from_static("bytes=0-"));
        assert!(starts_download(&h));
        h.insert(header::RANGE, HeaderValue::from_static("bytes=1048576-"));
        assert!(!starts_download(&h));
    }

    #[test]
    fn storage_counts_bytes_and_files_per_folder() {
        let dir = std::env::temp_dir().join(format!("ft-storage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Anna_2024/images")).unwrap();
        std::fs::write(dir.join("Anna_2024/Anna_2024.mp4"), [0u8; 100]).unwrap();
        std::fs::write(dir.join("Anna_2024/images/1.jpg"), [0u8; 50]).unwrap();
        std::fs::create_dir_all(dir.join("Ben")).unwrap();
        std::fs::write(dir.join("Ben/x.jpg"), [0u8; 7]).unwrap();
        std::fs::write(dir.join("loose.txt"), [0u8; 3]).unwrap();
        let (total, per) = measure(&dir);
        assert_eq!((total.bytes, total.files), (160, 4));
        assert_eq!(per["Anna_2024"], 150);
        assert_eq!(per["Ben"], 7);
        let _ = std::fs::remove_dir_all(&dir);
        let (none, per) = measure(&dir);
        assert_eq!((none.bytes, none.files, per.len()), (0, 0, 0));
    }
}
