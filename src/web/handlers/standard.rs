//! Standard for a new Face-Timelapse (as Puzzle "Standard für neue Puzzles").
//!
//! `config/standard.json` next to `config.toml` holds the settings a new
//! timelapse starts with and the steps one sets oneself:
//! `{config: {processing, video} | null, steps: [..] | null}`.
//! `config: null` means the factory settings (`/api/config/defaults`),
//! `steps: null` all steps. Without the file the standard is the current
//! working configuration on the first call, so nothing set so far is lost.

use crate::config::{ProcessingConfig, VideoConfig, CONFIG_PATH};
use crate::web::protocol;
use crate::web::state::AppState;
use axum::{extract::State, http::StatusCode, response::Json};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Steps one may leave out (the others are always set oneself).
pub const CHOOSABLE: [&str; 6] = ["period", "quality", "format", "video", "intro", "outro"];

/// The stored settings of the standard.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StdConfig {
    pub processing: ProcessingConfig,
    pub video: VideoConfig,
}

/// Content of `standard.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Standard {
    #[serde(default)]
    pub config: Option<StdConfig>,
    #[serde(default)]
    pub steps: Option<Vec<String>>,
}

/// `GET /api/standard`: the standard in effect.
#[derive(Serialize)]
pub struct StandardResponse {
    /// The settings (the factory settings when there is no own standard).
    pub config: StdConfig,
    /// `true` with an own standard, `false` for the factory settings.
    pub own: bool,
    /// Steps set oneself (of [`CHOOSABLE`]).
    pub steps: Vec<String>,
    /// `true` when the step choice is the factory one (all steps).
    pub steps_factory: bool,
    pub choosable: [&'static str; 6],
}

/// `PUT /api/standard`: `config` replaces the settings (`null` = factory),
/// `steps` the step choice (`null` = all); a missing field stays.
#[derive(Deserialize)]
pub struct StandardUpdate {
    #[serde(default, deserialize_with = "some")]
    pub config: Option<Option<StdConfig>>,
    #[serde(default, deserialize_with = "some")]
    pub steps: Option<Option<Vec<String>>>,
}

/// Present field (also `null`) → `Some`, missing field → `None` (default).
fn some<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

fn path() -> PathBuf {
    Path::new(CONFIG_PATH)
        .parent()
        .unwrap_or(Path::new("."))
        .join("standard.json")
}

fn read(p: &Path) -> Option<Standard> {
    let text = std::fs::read_to_string(p).ok()?;
    match serde_json::from_str(&text) {
        Ok(s) => Some(s),
        Err(e) => {
            tracing::warn!("Ignoring invalid {}: {}", p.display(), e);
            Some(Standard::default())
        }
    }
}

fn write(p: &Path, s: &Standard) -> std::io::Result<()> {
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(s).unwrap_or_default())?;
    std::fs::rename(&tmp, p)
}

/// Only known choosable steps, in their order, each once.
fn clean_steps(steps: &[String]) -> Vec<String> {
    CHOOSABLE
        .iter()
        .filter(|k| steps.iter().any(|s| s == *k))
        .map(|k| k.to_string())
        .collect()
}

fn response(s: &Standard) -> StandardResponse {
    StandardResponse {
        config: s.config.clone().unwrap_or_else(|| StdConfig {
            processing: ProcessingConfig::default(),
            video: VideoConfig::default(),
        }),
        own: s.config.is_some(),
        steps: s
            .steps
            .as_deref()
            .map(clean_steps)
            .unwrap_or_else(|| CHOOSABLE.iter().map(|k| k.to_string()).collect()),
        steps_factory: s.steps.is_none(),
        choosable: CHOOSABLE,
    }
}

/// Load the standard from `p`; without the file it is `seed` (written once).
fn load_or_seed(p: &Path, seed: StdConfig) -> Standard {
    if let Some(s) = read(p) {
        return s;
    }
    let s = Standard {
        config: Some(seed),
        steps: None,
    };
    if let Err(e) = write(p, &s) {
        tracing::warn!("Could not write {}: {}", p.display(), e);
    }
    s
}

async fn current(state: &AppState) -> StdConfig {
    let c = state.config.read().await;
    StdConfig {
        processing: c.processing.clone(),
        video: c.video.clone(),
    }
}

pub async fn get_standard(State(state): State<AppState>) -> Json<StandardResponse> {
    let seed = current(&state).await;
    let p = path();
    let s = tokio::task::spawn_blocking(move || load_or_seed(&p, seed))
        .await
        .unwrap_or_default();
    Json(response(&s))
}

/// Apply `u` to `s`; the protocol code (`standardSet` / `standardReset`).
fn apply(s: &mut Standard, u: StandardUpdate) -> &'static str {
    let mut what = "standardSet";
    if let Some(c) = u.config {
        if c.is_none() {
            what = "standardReset";
        }
        s.config = c;
    }
    if let Some(steps) = u.steps {
        s.steps = steps.map(|v| clean_steps(&v));
    }
    what
}

pub async fn put_standard(
    State(state): State<AppState>,
    Json(u): Json<StandardUpdate>,
) -> Result<Json<StandardResponse>, (StatusCode, String)> {
    let seed = current(&state).await;
    let p = path();
    let (s, what) = tokio::task::spawn_blocking(move || {
        let mut s = load_or_seed(&p, seed);
        let what = apply(&mut s, u);
        write(&p, &s).map(|_| (s, what))
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    // Several "Als Standard" in a row are one entry (10 minutes)
    protocol::log_with(what, "", Some("standard"), None, what == "standardSet");
    Ok(Json(response(&s)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ft-standard-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("standard.json")
    }

    fn cfg(size: u32) -> StdConfig {
        let mut processing = ProcessingConfig::default();
        processing.output.size = size;
        StdConfig {
            processing,
            video: VideoConfig::default(),
        }
    }

    #[test]
    fn seeds_from_the_working_config_once() {
        let p = tmp("seed");
        let s = load_or_seed(&p, cfg(777));
        assert_eq!(s.config.as_ref().unwrap().processing.output.size, 777);
        // The file is there now: another seed does not change it
        let s = load_or_seed(&p, cfg(555));
        assert_eq!(s.config.unwrap().processing.output.size, 777);
        let r = response(&load_or_seed(&p, cfg(1)));
        assert!(r.own && r.steps_factory);
        assert_eq!(r.steps.len(), CHOOSABLE.len());
    }

    #[test]
    fn update_steps_and_reset() {
        let mut s = Standard {
            config: Some(cfg(800)),
            steps: None,
        };
        let u: StandardUpdate =
            serde_json::from_str(r#"{"steps":["outro","video","nonsense","video"]}"#).unwrap();
        assert_eq!(apply(&mut s, u), "standardSet");
        assert_eq!(s.steps.as_deref().unwrap(), ["video", "outro"]);
        assert!(s.config.is_some()); // missing config stays
        let u: StandardUpdate = serde_json::from_str(r#"{"config":null}"#).unwrap();
        assert_eq!(apply(&mut s, u), "standardReset");
        let r = response(&s);
        assert!(!r.own);
        assert_eq!(
            r.config.processing.output.size,
            ProcessingConfig::default().output.size
        );
        assert_eq!(r.steps, ["video", "outro"]);
        let u: StandardUpdate = serde_json::from_str(r#"{"steps":null}"#).unwrap();
        apply(&mut s, u);
        assert!(response(&s).steps_factory);
    }
}
