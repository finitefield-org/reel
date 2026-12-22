use std::path::PathBuf;

use crate::scenario::duration::DurationUs;
use crate::scenario::schema::{FitMode, TransitionType};

#[derive(Debug, Clone)]
pub struct ResolvedTimeline {
    pub output: ResolvedOutput,
    pub clips: Vec<ResolvedClip>,
    pub bgm: Option<ResolvedBgm>,
    pub total_duration: DurationUs,
}

#[derive(Debug, Clone)]
pub struct ResolvedOutput {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub fit: FitMode,
    pub background_hex: String, // normalized `0xrrggbb`
    pub video: ResolvedVideoCodec,
    pub audio: ResolvedAudioCodec,
}

impl ResolvedOutput {
    pub fn fps_string(&self) -> String {
        format_clean_f64(self.fps)
    }

    pub fn is_mp4_family(&self) -> bool {
        matches!(
            self.path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .as_deref(),
            Some("mp4" | "m4v" | "mov")
        )
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedVideoCodec {
    pub codec: String,
    pub profile: Option<String>,
    pub crf: Option<u8>,
    pub bitrate: Option<String>,
    pub preset: Option<String>,
    pub pixel_format: String,
}

#[derive(Debug, Clone)]
pub struct ResolvedAudioCodec {
    pub codec: String,
    pub bitrate: String,
    pub sample_rate: u32,
    pub channels: u16,
}

impl ResolvedAudioCodec {
    pub const fn channel_layout(&self) -> &'static str {
        match self.channels {
            1 => "mono",
            2 => "stereo",
            6 => "5.1",
            8 => "7.1",
            _ => "stereo",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedClip {
    pub source: ResolvedClipSource,
    pub duration: DurationUs,
    pub fit: FitMode,
    pub fade_in: DurationUs,
    pub fade_out: DurationUs,
    pub transition_out: Option<ResolvedTransition>,
}

impl ResolvedClip {
    pub fn summary_label(&self) -> String {
        match &self.source {
            ResolvedClipSource::Image { path } => format!("image: {}", path.display()),
            ResolvedClipSource::Video {
                path,
                start,
                has_audio,
                volume,
                ..
            } => {
                let audio_note = if *has_audio {
                    format!("vol={}", format_clean_f64(*volume))
                } else {
                    "silent".to_string()
                };
                format!(
                    "video: {} (start={}s, {})",
                    path.display(),
                    start.to_ffmpeg_seconds(),
                    audio_note
                )
            }
            ResolvedClipSource::Color { color_hex } => {
                format!("color: #{}", color_hex.trim_start_matches("0x"))
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum ResolvedClipSource {
    Image {
        path: PathBuf,
    },
    Video {
        path: PathBuf,
        start: DurationUs,
        volume: f64,
        has_audio: bool,
    },
    Color {
        color_hex: String, // normalized `0xrrggbb`
    },
}

#[derive(Debug, Clone)]
pub struct ResolvedTransition {
    pub kind: TransitionType,
    pub duration: DurationUs,
}

#[derive(Debug, Clone)]
pub struct ResolvedBgm {
    pub source_duration: DurationUs,
    pub path: PathBuf,
    pub volume: f64,
    pub r#loop: bool,
    pub start: DurationUs,
    pub fade_in: DurationUs,
    pub fade_out: DurationUs,
    /// Actual playback length of the BGM on the final timeline (capped by total_duration).
    pub effective_duration: DurationUs,
}

pub fn format_clean_f64(val: f64) -> String {
    if val == 0.0 {
        return "0".to_string();
    }
    let s = format!("{val:.6}");
    let s = s.trim_end_matches('0');
    let s = s.trim_end_matches('.');
    if s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}
