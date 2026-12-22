use std::path::PathBuf;

use serde::Deserialize;

use crate::scenario::duration::DurationUs;

pub const SUPPORTED_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub version: u32,
    pub media_root: Option<PathBuf>,
    pub output: OutputConfig,
    pub clips: Vec<ClipConfig>,
    pub bgm: Option<BgmConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputConfig {
    pub path: Option<PathBuf>,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_fps")]
    pub fps: f64,
    #[serde(default)]
    pub fit: FitMode,
    #[serde(default = "default_background")]
    pub background: String,
    #[serde(default)]
    pub video: VideoCodecConfig,
    #[serde(default)]
    pub audio: AudioCodecConfig,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            path: None,
            width: default_width(),
            height: default_height(),
            fps: default_fps(),
            fit: FitMode::default(),
            background: default_background(),
            video: VideoCodecConfig::default(),
            audio: AudioCodecConfig::default(),
        }
    }
}

fn default_width() -> u32 {
    1920
}
fn default_height() -> u32 {
    1080
}
fn default_fps() -> f64 {
    30.0
}
fn default_background() -> String {
    "#000000".to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FitMode {
    #[default]
    Contain,
    Cover,
    Stretch,
}

impl FitMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Contain => "contain",
            Self::Cover => "cover",
            Self::Stretch => "stretch",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoCodecConfig {
    #[serde(default = "default_video_codec")]
    pub codec: String,
    pub profile: Option<String>,
    pub crf: Option<u8>,
    pub bitrate: Option<String>,
    pub preset: Option<String>,
    #[serde(default = "default_pixel_format")]
    pub pixel_format: String,
}

impl Default for VideoCodecConfig {
    fn default() -> Self {
        Self {
            codec: default_video_codec(),
            profile: None,
            crf: None,
            bitrate: None,
            preset: None,
            pixel_format: default_pixel_format(),
        }
    }
}

fn default_video_codec() -> String {
    "libx264".to_string()
}
fn default_pixel_format() -> String {
    "yuv420p".to_string()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioCodecConfig {
    #[serde(default = "default_audio_codec")]
    pub codec: String,
    #[serde(default = "default_audio_bitrate")]
    pub bitrate: String,
    #[serde(default = "default_sample_rate")]
    pub sample_rate: u32,
    #[serde(default = "default_channels")]
    pub channels: u16,
}

impl Default for AudioCodecConfig {
    fn default() -> Self {
        Self {
            codec: default_audio_codec(),
            bitrate: default_audio_bitrate(),
            sample_rate: default_sample_rate(),
            channels: default_channels(),
        }
    }
}

fn default_audio_codec() -> String {
    "aac".to_string()
}
fn default_audio_bitrate() -> String {
    "192k".to_string()
}
fn default_sample_rate() -> u32 {
    48_000
}
fn default_channels() -> u16 {
    2
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ClipConfig {
    Image(ImageClipConfig),
    Video(VideoClipConfig),
    Color(ColorClipConfig),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageClipConfig {
    pub path: PathBuf,
    pub duration: DurationUs,
    pub fit: Option<FitMode>,
    pub fade_in: Option<DurationUs>,
    pub fade_out: Option<DurationUs>,
    pub transition_out: Option<TransitionConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoClipConfig {
    pub path: PathBuf,
    pub start: Option<DurationUs>,
    pub end: Option<DurationUs>,
    pub duration: Option<DurationUs>,
    #[serde(default = "default_video_volume")]
    pub volume: f64,
    #[serde(default)]
    pub mute: bool,
    pub fit: Option<FitMode>,
    pub fade_in: Option<DurationUs>,
    pub fade_out: Option<DurationUs>,
    pub transition_out: Option<TransitionConfig>,
}

fn default_video_volume() -> f64 {
    1.0
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColorClipConfig {
    pub color: String,
    pub duration: DurationUs,
    pub fit: Option<FitMode>,
    pub fade_in: Option<DurationUs>,
    pub fade_out: Option<DurationUs>,
    pub transition_out: Option<TransitionConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransitionConfig {
    #[serde(rename = "type")]
    pub kind: TransitionType,
    pub duration: Option<DurationUs>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransitionType {
    None,
    Fade,
    Fadeblack,
    Fadewhite,
    Fadegrays,
    Dissolve,
    Wipeleft,
    Wiperight,
    Wipeup,
    Wipedown,
    Wipetl,
    Wipetr,
    Wipebl,
    Wipebr,
    Slideleft,
    Slideright,
    Slideup,
    Slidedown,
    Smoothleft,
    Smoothright,
    Smoothup,
    Smoothdown,
    Circleopen,
    Circleclose,
    Circlecrop,
    Rectcrop,
    Radial,
    Vertopen,
    Vertclose,
    Horzopen,
    Horzclose,
    Pixelize,
    Distance,
    Diagtl,
    Diagtr,
    Diagbl,
    Diagbr,
    Hlslice,
    Hrslice,
    Vuslice,
    Vdslice,
    Hblur,
    Squeezeh,
    Squeezev,
    Zoomin,
    Fadefast,
    Fadeslow,
    Hlwind,
    Hrwind,
    Vuwind,
    Vdwind,
    Coverleft,
    Coverright,
    Coverup,
    Coverdown,
    Revealleft,
    Revealright,
    Revealup,
    Revealdown,
}

impl TransitionType {
    pub const fn is_none(self) -> bool {
        matches!(self, Self::None)
    }

    pub const fn as_ffmpeg_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Fade => "fade",
            Self::Fadeblack => "fadeblack",
            Self::Fadewhite => "fadewhite",
            Self::Fadegrays => "fadegrays",
            Self::Dissolve => "dissolve",
            Self::Wipeleft => "wipeleft",
            Self::Wiperight => "wiperight",
            Self::Wipeup => "wipeup",
            Self::Wipedown => "wipedown",
            Self::Wipetl => "wipetl",
            Self::Wipetr => "wipetr",
            Self::Wipebl => "wipebl",
            Self::Wipebr => "wipebr",
            Self::Slideleft => "slideleft",
            Self::Slideright => "slideright",
            Self::Slideup => "slideup",
            Self::Slidedown => "slidedown",
            Self::Smoothleft => "smoothleft",
            Self::Smoothright => "smoothright",
            Self::Smoothup => "smoothup",
            Self::Smoothdown => "smoothdown",
            Self::Circleopen => "circleopen",
            Self::Circleclose => "circleclose",
            Self::Circlecrop => "circlecrop",
            Self::Rectcrop => "rectcrop",
            Self::Radial => "radial",
            Self::Vertopen => "vertopen",
            Self::Vertclose => "vertclose",
            Self::Horzopen => "horzopen",
            Self::Horzclose => "horzclose",
            Self::Pixelize => "pixelize",
            Self::Distance => "distance",
            Self::Diagtl => "diagtl",
            Self::Diagtr => "diagtr",
            Self::Diagbl => "diagbl",
            Self::Diagbr => "diagbr",
            Self::Hlslice => "hlslice",
            Self::Hrslice => "hrslice",
            Self::Vuslice => "vuslice",
            Self::Vdslice => "vdslice",
            Self::Hblur => "hblur",
            Self::Squeezeh => "squeezeh",
            Self::Squeezev => "squeezev",
            Self::Zoomin => "zoomin",
            Self::Fadefast => "fadefast",
            Self::Fadeslow => "fadeslow",
            Self::Hlwind => "hlwind",
            Self::Hrwind => "hrwind",
            Self::Vuwind => "vuwind",
            Self::Vdwind => "vdwind",
            Self::Coverleft => "coverleft",
            Self::Coverright => "coverright",
            Self::Coverup => "coverup",
            Self::Coverdown => "coverdown",
            Self::Revealleft => "revealleft",
            Self::Revealright => "revealright",
            Self::Revealup => "revealup",
            Self::Revealdown => "revealdown",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BgmConfig {
    pub path: PathBuf,
    #[serde(default = "default_bgm_volume")]
    pub volume: f64,
    #[serde(default = "default_bgm_loop")]
    pub r#loop: bool,
    #[serde(default)]
    pub start: DurationUs,
    #[serde(default)]
    pub fade_in: DurationUs,
    #[serde(default)]
    pub fade_out: DurationUs,
}

fn default_bgm_volume() -> f64 {
    0.3
}
fn default_bgm_loop() -> bool {
    true
}

/// Validates `#RRGGBB` and returns normalized FFmpeg hex format `0xRRGGBB`.
pub fn parse_hex_color(raw: &str) -> Result<String, String> {
    let hex = raw
        .strip_prefix('#')
        .ok_or_else(|| format!("color must be in '#RRGGBB' format, got '{raw}'"))?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("color must be in '#RRGGBB' format, got '{raw}'"));
    }
    Ok(format!("0x{}", hex.to_ascii_lowercase()))
}
