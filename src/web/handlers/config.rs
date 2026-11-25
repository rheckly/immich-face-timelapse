//! Configuration endpoints.

use crate::config::{
    AlignmentConfig, BlurConfig, BrightnessConfig, CropConfig, EyeFilterConfig,
    FaceResolutionConfig, HeadPoseConfig, OutputConfig, ProcessingConfig, TimeIntervalConfig,
    TimestampConfig, TitleCardConfig, VideoConfig, CONFIG_PATH,
};
use crate::web::state::{validate_path_component, AppState};
use axum::{extract::State, http::StatusCode, response::Json};
use serde::{Deserialize, Serialize};

/// Configuration response (excludes sensitive API credentials).
#[derive(Serialize)]
pub struct ConfigResponse {
    pub processing: ProcessingConfig,
    pub video: VideoConfig,
}

/// Get current configuration (excluding sensitive data).
pub async fn get_config(State(state): State<AppState>) -> Json<ConfigResponse> {
    let config = state.config.read().await;

    Json(ConfigResponse {
        processing: config.processing.clone(),
        video: config.video.clone(),
    })
}

/// Get default configuration values.
pub async fn get_config_defaults() -> Json<ConfigResponse> {
    Json(ConfigResponse {
        processing: ProcessingConfig::default(),
        video: VideoConfig::default(),
    })
}

/// Configuration update request.
///
/// Uses the same nested structure as the config itself for consistency.
#[derive(Deserialize)]
pub struct ConfigUpdateRequest {
    pub processing: Option<ProcessingConfigUpdate>,
    pub video: Option<VideoConfigUpdate>,
}

/// Processing configuration update fields.
#[derive(Deserialize)]
pub struct ProcessingConfigUpdate {
    pub max_workers: Option<usize>,
    pub use_preview: Option<bool>,
    pub face_resolution: Option<FaceResolutionConfig>,
    pub crop: Option<CropConfig>,
    pub blur: Option<BlurConfig>,
    pub brightness: Option<BrightnessConfig>,
    pub head_pose: Option<HeadPoseConfig>,
    pub eye_filter: Option<EyeFilterConfig>,
    pub output: Option<OutputConfig>,
    pub alignment: Option<AlignmentConfig>,
    pub timestamp: Option<TimestampConfig>,
    pub time_interval: Option<TimeIntervalConfig>,
}

/// Video configuration update fields.
#[derive(Deserialize)]
pub struct VideoConfigUpdate {
    pub enabled: Option<bool>,
    pub framerate: Option<u32>,
    pub codec: Option<String>,
    pub crf: Option<u32>,
    pub music_tracks: Option<Vec<String>>,
    pub music_fade_out_secs: Option<f32>,
    pub fit_to_music: Option<bool>,
    pub fit_to_duration: Option<bool>,
    pub target_duration_secs: Option<f32>,
    pub min_framerate: Option<f32>,
    pub max_framerate: Option<f32>,
    pub intro: Option<TitleCardConfig>,
    pub outro: Option<TitleCardConfig>,
}

/// Validation error with field name and message.
struct ValidationError {
    field: &'static str,
    message: String,
}

impl ValidationError {
    fn new(field: &'static str, message: impl Into<String>) -> Self {
        Self {
            field,
            message: message.into(),
        }
    }
}

/// Validate processing configuration update values.
fn validate_processing_config(proc: &ProcessingConfigUpdate) -> Result<(), ValidationError> {
    if let Some(v) = proc.max_workers {
        if v == 0 || v > 64 {
            return Err(ValidationError::new(
                "processing.max_workers",
                format!("must be between 1 and 64, got {}", v),
            ));
        }
    }

    if let Some(ref fr) = proc.face_resolution {
        if fr.enabled && fr.min_size == 0 {
            return Err(ValidationError::new(
                "processing.face_resolution.min_size",
                "must be greater than 0 when enabled",
            ));
        }
        if fr.min_size > 1000 {
            return Err(ValidationError::new(
                "processing.face_resolution.min_size",
                format!("must be at most 1000, got {}", fr.min_size),
            ));
        }
    }

    if let Some(ref cr) = proc.crop {
        if cr.enabled && !(0.0..=100.0).contains(&cr.max_padding_percent) {
            return Err(ValidationError::new(
                "processing.crop.max_padding_percent",
                format!(
                    "must be between 0.0 and 100.0, got {}",
                    cr.max_padding_percent
                ),
            ));
        }
    }

    if let Some(ref bl) = proc.blur {
        if bl.enabled && bl.min_sharpness < 0.0 {
            return Err(ValidationError::new(
                "processing.blur.min_sharpness",
                format!("must be non-negative, got {}", bl.min_sharpness),
            ));
        }
    }

    if let Some(ref br) = proc.brightness {
        if br.enabled {
            if br.min_brightness < 0.0 || br.min_brightness > 1.0 {
                return Err(ValidationError::new(
                    "processing.brightness.min_brightness",
                    format!("must be between 0.0 and 1.0, got {}", br.min_brightness),
                ));
            }
            if br.max_brightness < 0.0 || br.max_brightness > 1.0 {
                return Err(ValidationError::new(
                    "processing.brightness.max_brightness",
                    format!("must be between 0.0 and 1.0, got {}", br.max_brightness),
                ));
            }
            if br.min_brightness >= br.max_brightness {
                return Err(ValidationError::new(
                    "processing.brightness",
                    "min_brightness must be less than max_brightness",
                ));
            }
        }
    }

    if let Some(ref hp) = proc.head_pose {
        if hp.enabled {
            if hp.max_yaw < 0.0 || hp.max_yaw > 90.0 {
                return Err(ValidationError::new(
                    "processing.head_pose.max_yaw",
                    format!("must be between 0 and 90, got {}", hp.max_yaw),
                ));
            }
            if hp.max_pitch < 0.0 || hp.max_pitch > 90.0 {
                return Err(ValidationError::new(
                    "processing.head_pose.max_pitch",
                    format!("must be between 0 and 90, got {}", hp.max_pitch),
                ));
            }
        }
    }

    if let Some(ref ef) = proc.eye_filter {
        if ef.enabled && !(0.0..=0.5).contains(&ef.min_ear) {
            return Err(ValidationError::new(
                "processing.eye_filter.min_ear",
                format!("must be between 0.0 and 0.5, got {}", ef.min_ear),
            ));
        }
    }

    if let Some(ref out) = proc.output {
        if out.size < 64 {
            return Err(ValidationError::new(
                "processing.output.size",
                format!("must be at least 64, got {}", out.size),
            ));
        }
        if out.size > 4096 {
            return Err(ValidationError::new(
                "processing.output.size",
                format!("must be at most 4096, got {}", out.size),
            ));
        }
    }

    if let Some(ref ts) = proc.timestamp {
        if let Some(size) = ts.font_size {
            if !crate::config::TimestampConfig::FONT_SIZE_RANGE.contains(&size) {
                return Err(ValidationError::new(
                    "processing.timestamp.font_size",
                    format!("must be between 0.5 and 20 percent, got {}", size),
                ));
            }
        }
    }

    if let Some(ref pl) = proc.time_interval {
        if pl.enabled && pl.max_photos == 0 {
            return Err(ValidationError::new(
                "processing.time_interval.max_photos",
                "must be greater than 0 when enabled",
            ));
        }
        if pl.enabled && pl.max_photos > 100 {
            return Err(ValidationError::new(
                "processing.time_interval.max_photos",
                format!("must be at most 100, got {}", pl.max_photos),
            ));
        }
    }

    Ok(())
}

/// Validate video configuration update values.
fn validate_video_config(vid: &VideoConfigUpdate) -> Result<(), ValidationError> {
    if let Some(v) = vid.framerate {
        if v == 0 || v > 120 {
            return Err(ValidationError::new(
                "video.framerate",
                format!("must be between 1 and 120, got {}", v),
            ));
        }
    }
    if let Some(v) = vid.crf {
        if v > 51 {
            return Err(ValidationError::new(
                "video.crf",
                format!("must be between 0 and 51, got {}", v),
            ));
        }
    }
    if let Some(v) = vid.music_fade_out_secs {
        if !(0.0..=30.0).contains(&v) {
            return Err(ValidationError::new(
                "video.music_fade_out_secs",
                format!("must be between 0 and 30, got {}", v),
            ));
        }
    }
    for (field, value) in [
        ("video.min_framerate", vid.min_framerate),
        ("video.max_framerate", vid.max_framerate),
    ] {
        if let Some(v) = value {
            if v.is_nan() || v <= 0.0 || v > 120.0 {
                return Err(ValidationError::new(
                    field,
                    format!("must be between 0 (exclusive) and 120, got {}", v),
                ));
            }
        }
    }
    if let Some(ref tracks) = vid.music_tracks {
        for t in tracks {
            if t.is_empty() || validate_path_component(t, "music track").is_err() {
                return Err(ValidationError::new(
                    "video.music_tracks",
                    format!("invalid track name '{}'", t),
                ));
            }
        }
    }
    if let Some(ref v) = vid.codec {
        let valid_codecs = ["libx264", "libx265", "libvpx", "libvpx-vp9", "libaom-av1"];
        if !valid_codecs.contains(&v.as_str()) {
            return Err(ValidationError::new(
                "video.codec",
                format!("must be one of: {}, got '{}'", valid_codecs.join(", "), v),
            ));
        }
    }
    for (field, which, card) in [
        ("video.intro", "Intro", &vid.intro),
        ("video.outro", "Outro", &vid.outro),
    ] {
        if let Some(card) = card {
            card.validate(which)
                .map_err(|e| ValidationError::new(field, e.to_string()))?;
        }
    }
    Ok(())
}

/// Update configuration.
pub async fn update_config(
    State(state): State<AppState>,
    Json(update): Json<ConfigUpdateRequest>,
) -> Result<Json<ConfigResponse>, (StatusCode, String)> {
    state
        .ensure_no_job_running()
        .await
        .map_err(|e| (StatusCode::CONFLICT, e.to_string()))?;

    // Validate input before updating
    if let Some(ref proc) = update.processing {
        validate_processing_config(proc).map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                format!("Invalid {}: {}", e.field, e.message),
            )
        })?;
    }
    if let Some(ref vid) = update.video {
        validate_video_config(vid).map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                format!("Invalid {}: {}", e.field, e.message),
            )
        })?;
    }

    // Update config in-memory, then save outside the lock
    let config_snapshot = {
        let mut config = state.config.write().await;

        // Keep min <= max even when only one bound is sent (checked before any change)
        if let Some(ref vid) = update.video {
            let min = vid.min_framerate.unwrap_or(config.video.min_framerate);
            let max = vid.max_framerate.unwrap_or(config.video.max_framerate);
            if min > max {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "Invalid video.min_framerate: must not be greater than max_framerate"
                        .to_string(),
                ));
            }
        }

        if let Some(proc) = update.processing {
            if let Some(v) = proc.max_workers {
                config.processing.max_workers = v;
            }
            if let Some(v) = proc.use_preview {
                config.processing.use_preview = v;
            }
            if let Some(v) = proc.face_resolution {
                config.processing.face_resolution = v;
            }
            if let Some(v) = proc.crop {
                config.processing.crop = v;
            }
            if let Some(v) = proc.blur {
                config.processing.blur = v;
            }
            if let Some(v) = proc.brightness {
                config.processing.brightness = v;
            }
            if let Some(v) = proc.head_pose {
                config.processing.head_pose = v;
            }
            if let Some(v) = proc.eye_filter {
                config.processing.eye_filter = v;
            }
            if let Some(v) = proc.output {
                config.processing.output = v;
            }
            if let Some(v) = proc.alignment {
                config.processing.alignment = v;
            }
            if let Some(v) = proc.timestamp {
                config.processing.timestamp = v;
            }
            if let Some(v) = proc.time_interval {
                config.processing.time_interval = v;
            }
        }

        if let Some(vid) = update.video {
            if let Some(v) = vid.enabled {
                config.video.enabled = v;
            }
            if let Some(v) = vid.framerate {
                config.video.framerate = v;
            }
            if let Some(v) = vid.codec {
                config.video.codec = v;
            }
            if let Some(v) = vid.crf {
                config.video.crf = v;
            }
            if let Some(v) = vid.music_tracks {
                config.video.music_tracks = v;
            }
            if let Some(v) = vid.music_fade_out_secs {
                config.video.music_fade_out_secs = v;
            }
            if let Some(v) = vid.fit_to_music {
                config.video.fit_to_music = v;
            }
            if let Some(v) = vid.fit_to_duration {
                config.video.fit_to_duration = v;
            }
            if let Some(v) = vid.target_duration_secs {
                config.video.target_duration_secs = v;
            }
            if let Some(v) = vid.min_framerate {
                config.video.min_framerate = v;
            }
            if let Some(v) = vid.max_framerate {
                config.video.max_framerate = v;
            }
            if let Some(v) = vid.intro.clone() {
                config.video.intro = v;
            }
            if let Some(v) = vid.outro.clone() {
                config.video.outro = v;
            }
        }

        config.clone()
    }; // Write lock dropped here

    // Persist to file outside the lock using spawn_blocking for the fs write
    let save_result =
        tokio::task::spawn_blocking(move || config_snapshot.save_to_file(CONFIG_PATH)).await;

    // Saving happens on every change: one entry per 10 minutes
    crate::web::protocol::log_with("settingsEdit", "", Some("config"), None, true);
    match save_result {
        Ok(Ok(())) => tracing::info!("Configuration updated and persisted to {}", CONFIG_PATH),
        Ok(Err(e)) => tracing::warn!("Failed to persist config to file: {}", e),
        Err(e) => tracing::warn!("Config save task panicked: {}", e),
    }

    // Return updated config
    Ok(get_config(State(state)).await)
}
