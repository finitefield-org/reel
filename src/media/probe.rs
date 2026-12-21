use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use tracing::debug;

use crate::error::ReelError;
use crate::scenario::duration::DurationUs;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaInfo {
    pub duration: Option<DurationUs>,
    pub has_video: bool,
    pub video_width: Option<u32>,
    pub video_height: Option<u32>,
    pub has_audio: bool,
}

pub trait MediaProber {
    fn probe(&self, path: &Path) -> Result<MediaInfo, ReelError>;
}

#[derive(Debug, Clone)]
pub struct FfprobeProber {
    executable: PathBuf,
}

impl FfprobeProber {
    pub fn new(executable: PathBuf) -> Self {
        Self { executable }
    }
}

impl MediaProber for FfprobeProber {
    fn probe(&self, path: &Path) -> Result<MediaInfo, ReelError> {
        debug!(ffprobe = %self.executable.display(), file = %path.display(), "probing media");
        let output = Command::new(&self.executable)
            .args([
                "-v",
                "error",
                "-print_format",
                "json",
                "-show_format",
                "-show_streams",
            ])
            .arg(path)
            .output()
            .map_err(|err| {
                if err.kind() == std::io::ErrorKind::NotFound {
                    ReelError::Environment(format!(
                        "ffprobe executable '{}' not found in PATH",
                        self.executable.display()
                    ))
                } else {
                    ReelError::ProbeFailed {
                        path: path.to_path_buf(),
                        message: err.to_string(),
                    }
                }
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(ReelError::ProbeFailed {
                path: path.to_path_buf(),
                message: if stderr.is_empty() {
                    format!("exited with status {}", output.status)
                } else {
                    stderr
                },
            });
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_ffprobe_json(&stdout, path)
    }
}

#[derive(Debug, Deserialize)]
struct FfprobeOutput {
    #[serde(default)]
    streams: Vec<FfprobeStream>,
    format: Option<FfprobeFormat>,
}

#[derive(Debug, Deserialize)]
struct FfprobeFormat {
    duration: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FfprobeStream {
    codec_type: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    duration: Option<String>,
    disposition: Option<FfprobeDisposition>,
    tags: Option<FfprobeTags>,
    #[serde(default)]
    side_data_list: Vec<FfprobeSideData>,
}

#[derive(Debug, Deserialize)]
struct FfprobeDisposition {
    #[serde(default)]
    attached_pic: i32,
}

#[derive(Debug, Deserialize)]
struct FfprobeTags {
    rotate: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FfprobeSideData {
    rotation: Option<f64>,
}

pub fn parse_ffprobe_json(json: &str, path: &Path) -> Result<MediaInfo, ReelError> {
    let parsed: FfprobeOutput =
        serde_json::from_str(json).map_err(|err| ReelError::ProbeFailed {
            path: path.to_path_buf(),
            message: format!("invalid ffprobe JSON: {err}"),
        })?;

    let mut has_video = false;
    let mut video_width = None;
    let mut video_height = None;
    let mut has_audio = false;
    let mut max_stream_duration: Option<DurationUs> = None;

    for stream in &parsed.streams {
        let is_attached_pic = stream
            .disposition
            .as_ref()
            .is_some_and(|d| d.attached_pic != 0);

        if !is_attached_pic
            && let Some(d) = parse_optional_duration(stream.duration.as_deref())
        {
            max_stream_duration = Some(match max_stream_duration {
                Some(prev) => prev.max(d),
                None => d,
            });
        }

        match stream.codec_type.as_deref() {
            Some("video") if !is_attached_pic => {
                if !has_video {
                    has_video = true;
                    let (w, h) = effective_dimensions(stream);
                    video_width = w;
                    video_height = h;
                }
            }
            Some("audio") => {
                has_audio = true;
            }
            _ => {}
        }
    }

    let format_duration = parsed
        .format
        .as_ref()
        .and_then(|f| parse_optional_duration(f.duration.as_deref()));

    Ok(MediaInfo {
        duration: format_duration.or(max_stream_duration),
        has_video,
        video_width,
        video_height,
        has_audio,
    })
}

fn parse_optional_duration(raw: Option<&str>) -> Option<DurationUs> {
    let s = raw?.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("N/A") {
        return None;
    }
    let secs = s.parse::<f64>().ok()?;
    DurationUs::from_secs_f64(secs).ok()
}

fn effective_dimensions(stream: &FfprobeStream) -> (Option<u32>, Option<u32>) {
    let (Some(w), Some(h)) = (stream.width, stream.height) else {
        return (stream.width, stream.height);
    };
    let rotation = stream
        .side_data_list
        .iter()
        .find_map(|sd| sd.rotation)
        .or_else(|| {
            stream
                .tags
                .as_ref()
                .and_then(|t| t.rotate.as_deref())
                .and_then(|r| r.trim().parse::<f64>().ok())
        })
        .unwrap_or(0.0);

    let normalized = ((rotation.round() as i64).rem_euclid(360)) as u64;
    if normalized == 90 || normalized == 270 {
        (Some(h), Some(w))
    } else {
        (Some(w), Some(h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rotated_video_and_ignores_attached_pic() {
        let json = r#"{
            "streams": [
                {
                    "codec_type": "video",
                    "width": 1920,
                    "height": 1080,
                    "duration": "12.5",
                    "side_data_list": [{ "rotation": -90 }]
                },
                {
                    "codec_type": "audio",
                    "duration": "12.5"
                }
            ],
            "format": { "duration": "12.500000" }
        }"#;
        let info = parse_ffprobe_json(json, Path::new("clip.mov")).unwrap();
        assert!(info.has_video);
        assert!(info.has_audio);
        assert_eq!(info.video_width, Some(1080));
        assert_eq!(info.video_height, Some(1920));
        assert_eq!(info.duration.unwrap().as_micros(), 12_500_000);

        let mp3_json = r#"{
            "streams": [
                {
                    "codec_type": "video",
                    "width": 500,
                    "height": 500,
                    "disposition": { "attached_pic": 1 }
                },
                {
                    "codec_type": "audio",
                    "duration": "180.25"
                }
            ],
            "format": { "duration": "N/A" }
        }"#;
        let mp3 = parse_ffprobe_json(mp3_json, Path::new("song.mp3")).unwrap();
        assert!(!mp3.has_video);
        assert!(mp3.has_audio);
        assert_eq!(mp3.duration.unwrap().as_micros(), 180_250_000);
    }
}
