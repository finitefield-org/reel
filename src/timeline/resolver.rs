use std::path::Path;

use crate::error::ReelError;
use crate::media::probe::MediaProber;
use crate::scenario::duration::DurationUs;
use crate::scenario::schema::{
    BgmConfig, ClipConfig, SUPPORTED_SCHEMA_VERSION, Scenario, TransitionConfig, parse_hex_color,
};
use crate::timeline::model::{
    ResolvedAudioCodec, ResolvedBgm, ResolvedClip, ResolvedClipSource, ResolvedOutput,
    ResolvedTimeline, ResolvedTransition, ResolvedVideoCodec,
};

/// Validates a loaded scenario against the filesystem and media probe metadata,
/// returning a fully resolved timeline with unambiguous durations and defaults.
pub fn resolve_timeline(
    scenario: &Scenario,
    output_override: Option<&Path>,
    allow_overwrite: bool,
    prober: &dyn MediaProber,
) -> Result<ResolvedTimeline, ReelError> {
    let mut errors = Vec::new();

    if scenario.version != SUPPORTED_SCHEMA_VERSION {
        errors.push(format!(
            "unsupported scenario version {} (expected {SUPPORTED_SCHEMA_VERSION})",
            scenario.version
        ));
    }

    let resolved_output = resolve_output(scenario, output_override, &mut errors);

    if scenario.clips.is_empty() {
        errors.push("clips must contain at least 1 entry".to_string());
    }

    let default_fit = scenario.output.fit;
    let mut resolved_clips = Vec::with_capacity(scenario.clips.len());
    let last_idx = scenario.clips.len().saturating_sub(1);

    for (idx, clip) in scenario.clips.iter().enumerate() {
        let is_last = idx == last_idx;
        if let Some(rc) = resolve_clip(idx, clip, is_last, default_fit, prober, &mut errors) {
            resolved_clips.push(rc);
        }
    }

    let total_duration = if resolved_clips.len() == scenario.clips.len() && !resolved_clips.is_empty()
    {
        validate_transitions(&resolved_clips, &mut errors)
    } else {
        DurationUs::ZERO
    };

    let resolved_bgm = scenario
        .bgm
        .as_ref()
        .and_then(|bgm| resolve_bgm(bgm, total_duration, prober, &mut errors));

    if !errors.is_empty() {
        return Err(ReelError::Validation(errors));
    }

    let output = resolved_output.expect("validated output must exist when errors is empty");
    if !allow_overwrite && output.path.exists() {
        return Err(ReelError::OutputExists { path: output.path });
    }

    Ok(ResolvedTimeline {
        output,
        clips: resolved_clips,
        bgm: resolved_bgm,
        total_duration,
    })
}

fn resolve_output(
    scenario: &Scenario,
    output_override: Option<&Path>,
    errors: &mut Vec<String>,
) -> Option<ResolvedOutput> {
    let out = &scenario.output;

    let path = output_override
        .map(Path::to_path_buf)
        .or_else(|| out.path.clone());
    if path.is_none() {
        errors.push("output.path is required (set it in the scenario or pass --output / -o)".to_string());
    }

    if out.width == 0 {
        errors.push("output.width must be greater than 0".to_string());
    }
    if out.height == 0 {
        errors.push("output.height must be greater than 0".to_string());
    }
    if !out.fps.is_finite() || out.fps <= 0.0 {
        errors.push(format!("output.fps must be a positive finite number, got {}", out.fps));
    }

    let pix_fmt = out.video.pixel_format.trim();
    if pix_fmt.is_empty() {
        errors.push("output.video.pixel_format cannot be empty".to_string());
    } else if requires_even_dimensions(pix_fmt) {
        if out.width > 0 && !out.width.is_multiple_of(2) {
            errors.push(format!(
                "output.width ({}) must be even when pixel_format is '{pix_fmt}'",
                out.width
            ));
        }
        if out.height > 0 && !out.height.is_multiple_of(2) {
            errors.push(format!(
                "output.height ({}) must be even when pixel_format is '{pix_fmt}'",
                out.height
            ));
        }
    }

    let background_hex = match parse_hex_color(&out.background) {
        Ok(hex) => hex,
        Err(msg) => {
            errors.push(format!("output.background: {msg}"));
            "0x000000".to_string()
        }
    };

    let video_codec = out.video.codec.trim();
    if video_codec.is_empty() {
        errors.push("output.video.codec cannot be empty".to_string());
    }
    if out.video.crf.is_some() && out.video.bitrate.is_some() {
        errors.push(
            "output.video.crf and output.video.bitrate cannot both be specified".to_string(),
        );
    }
    if let Some(crf) = out.video.crf
        && crf > 51
    {
        errors.push(format!("output.video.crf must be between 0 and 51, got {crf}"));
    }

    let (default_profile, default_preset, default_crf) = match video_codec {
        "libx264" => (Some("high".to_string()), Some("medium".to_string()), Some(20)),
        "libx265" => (None, Some("medium".to_string()), Some(24)),
        _ => (None, None, None),
    };

    let resolved_video = ResolvedVideoCodec {
        codec: video_codec.to_string(),
        profile: out.video.profile.clone().or(default_profile),
        crf: if out.video.bitrate.is_some() {
            None
        } else {
            out.video.crf.or(default_crf)
        },
        bitrate: out.video.bitrate.clone(),
        preset: out.video.preset.clone().or(default_preset),
        pixel_format: pix_fmt.to_string(),
    };

    let audio_codec = out.audio.codec.trim();
    if audio_codec.is_empty() {
        errors.push("output.audio.codec cannot be empty".to_string());
    }
    let audio_bitrate = out.audio.bitrate.trim();
    if audio_bitrate.is_empty() {
        errors.push("output.audio.bitrate cannot be empty".to_string());
    }
    if out.audio.sample_rate == 0 {
        errors.push("output.audio.sample_rate must be greater than 0".to_string());
    }
    if !matches!(out.audio.channels, 1 | 2 | 6 | 8) {
        errors.push(format!(
            "output.audio.channels must be 1, 2, 6, or 8, got {}",
            out.audio.channels
        ));
    }

    let resolved_audio = ResolvedAudioCodec {
        codec: audio_codec.to_string(),
        bitrate: audio_bitrate.to_string(),
        sample_rate: out.audio.sample_rate,
        channels: out.audio.channels,
    };

    path.map(|p| ResolvedOutput {
        path: p,
        width: out.width,
        height: out.height,
        fps: out.fps,
        fit: out.fit,
        background_hex,
        video: resolved_video,
        audio: resolved_audio,
    })
}

fn requires_even_dimensions(pix_fmt: &str) -> bool {
    let lower = pix_fmt.to_ascii_lowercase();
    lower.contains("420") || lower == "nv12" || lower == "nv21"
}

fn resolve_clip(
    idx: usize,
    clip: &ClipConfig,
    is_last: bool,
    default_fit: crate::scenario::schema::FitMode,
    prober: &dyn MediaProber,
    errors: &mut Vec<String>,
) -> Option<ResolvedClip> {
    let label = format!("clip #{}", idx + 1);
    let mut ok = true;

    let (source, duration, fit, fade_in, fade_out, transition_cfg) = match clip {
        ClipConfig::Image(c) => {
            if c.duration.is_zero() {
                errors.push(format!("{label}.duration must be greater than 0"));
                ok = false;
            }
            if check_file_readable(&c.path, &format!("{label}.path"), errors) {
                match prober.probe(&c.path) {
                    Ok(info) => {
                        if !info.has_video {
                            errors.push(format!(
                                "{label}.path ('{}') does not contain a readable image/video stream",
                                c.path.display()
                            ));
                            ok = false;
                        }
                    }
                    Err(err) => {
                        errors.push(format!("{label}.path: {err}"));
                        ok = false;
                    }
                }
            } else {
                ok = false;
            }
            (
                ResolvedClipSource::Image {
                    path: c.path.clone(),
                },
                c.duration,
                c.fit.unwrap_or(default_fit),
                c.fade_in.unwrap_or(DurationUs::ZERO),
                c.fade_out.unwrap_or(DurationUs::ZERO),
                c.transition_out.as_ref(),
            )
        }
        ClipConfig::Video(c) => {
            if !c.volume.is_finite() || c.volume < 0.0 {
                errors.push(format!(
                    "{label}.volume must be a non-negative finite number, got {}",
                    c.volume
                ));
                ok = false;
            }
            if c.end.is_some() && c.duration.is_some() {
                errors.push(format!(
                    "{label}: 'end' and 'duration' cannot both be specified"
                ));
                ok = false;
            }

            let start = c.start.unwrap_or(DurationUs::ZERO);
            let mut resolved_dur = DurationUs::ZERO;
            let mut has_audio = false;

            if check_file_readable(&c.path, &format!("{label}.path"), errors) {
                match prober.probe(&c.path) {
                    Ok(info) => {
                        if !info.has_video {
                            errors.push(format!(
                                "{label}.path ('{}') has no video stream",
                                c.path.display()
                            ));
                            ok = false;
                        }
                        let Some(source_dur) = info.duration.filter(|d| !d.is_zero()) else {
                            errors.push(format!(
                                "{label}.path ('{}') has unknown or zero duration",
                                c.path.display()
                            ));
                            return None;
                        };
                        if start >= source_dur {
                            errors.push(format!(
                                "{label}.start ({start}s) must be less than media duration ({source_dur}s)"
                            ));
                            ok = false;
                        } else if let Some(end) = c.end {
                            if end <= start {
                                errors.push(format!(
                                    "{label}.end ({end}s) must be greater than start ({start}s)"
                                ));
                                ok = false;
                            } else if end > source_dur {
                                errors.push(format!(
                                    "{label}.end ({end}s) exceeds media duration ({source_dur}s)"
                                ));
                                ok = false;
                            } else {
                                resolved_dur = end.saturating_sub(start);
                            }
                        } else if let Some(dur) = c.duration {
                            if dur.is_zero() {
                                errors.push(format!("{label}.duration must be greater than 0"));
                                ok = false;
                            } else {
                                match start.checked_add(dur) {
                                    Some(end) if end <= source_dur => {
                                        resolved_dur = dur;
                                    }
                                    _ => {
                                        errors.push(format!(
                                            "{label}: start ({start}s) + duration ({dur}s) exceeds media duration ({source_dur}s)"
                                        ));
                                        ok = false;
                                    }
                                }
                            }
                        } else {
                            resolved_dur = source_dur.saturating_sub(start);
                        }
                        has_audio = !c.mute && info.has_audio;
                    }
                    Err(err) => {
                        errors.push(format!("{label}.path: {err}"));
                        ok = false;
                    }
                }
            } else {
                ok = false;
            }

            (
                ResolvedClipSource::Video {
                    path: c.path.clone(),
                    start,
                    volume: c.volume,
                    has_audio,
                },
                resolved_dur,
                c.fit.unwrap_or(default_fit),
                c.fade_in.unwrap_or(DurationUs::ZERO),
                c.fade_out.unwrap_or(DurationUs::ZERO),
                c.transition_out.as_ref(),
            )
        }
        ClipConfig::Color(c) => {
            if c.duration.is_zero() {
                errors.push(format!("{label}.duration must be greater than 0"));
                ok = false;
            }
            let color_hex = match parse_hex_color(&c.color) {
                Ok(hex) => hex,
                Err(msg) => {
                    errors.push(format!("{label}.color: {msg}"));
                    ok = false;
                    "0x000000".to_string()
                }
            };
            (
                ResolvedClipSource::Color { color_hex },
                c.duration,
                c.fit.unwrap_or(default_fit),
                c.fade_in.unwrap_or(DurationUs::ZERO),
                c.fade_out.unwrap_or(DurationUs::ZERO),
                c.transition_out.as_ref(),
            )
        }
    };

    if ok {
        match fade_in.checked_add(fade_out) {
            Some(total_fade) if total_fade <= duration => {}
            _ => {
                errors.push(format!(
                    "{label}: fade_in ({fade_in}s) + fade_out ({fade_out}s) exceeds clip duration ({duration}s)"
                ));
                ok = false;
            }
        }
    }

    let transition_out = resolve_transition(&label, transition_cfg, is_last, errors, &mut ok);

    ok.then_some(ResolvedClip {
        source,
        duration,
        fit,
        fade_in,
        fade_out,
        transition_out,
    })
}

fn resolve_transition(
    label: &str,
    cfg: Option<&TransitionConfig>,
    is_last: bool,
    errors: &mut Vec<String>,
    ok: &mut bool,
) -> Option<ResolvedTransition> {
    let trans = cfg?;
    if trans.kind.is_none() {
        return None;
    }
    if is_last {
        errors.push(format!(
            "{label}.transition_out cannot be set on the last clip"
        ));
        *ok = false;
        return None;
    }
    match trans.duration {
        Some(d) if !d.is_zero() => Some(ResolvedTransition {
            kind: trans.kind,
            duration: d,
        }),
        Some(_) => {
            errors.push(format!(
                "{label}.transition_out.duration must be greater than 0 for type '{}'",
                trans.kind.as_ffmpeg_str()
            ));
            *ok = false;
            None
        }
        None => {
            errors.push(format!(
                "{label}.transition_out.duration is required for type '{}'",
                trans.kind.as_ffmpeg_str()
            ));
            *ok = false;
            None
        }
    }
}

fn validate_transitions(clips: &[ResolvedClip], errors: &mut Vec<String>) -> DurationUs {
    let mut total = DurationUs::ZERO;
    let mut prev_trans = DurationUs::ZERO;

    for (idx, clip) in clips.iter().enumerate() {
        let next_trans = clip
            .transition_out
            .as_ref()
            .map(|t| t.duration)
            .unwrap_or(DurationUs::ZERO);

        match prev_trans.checked_add(next_trans) {
            Some(overlap) if overlap < clip.duration => {}
            _ => {
                errors.push(format!(
                    "clip #{}: incoming transition ({prev_trans}s) + outgoing transition ({next_trans}s) must be strictly less than clip duration ({}s)",
                    idx + 1,
                    clip.duration
                ));
            }
        }

        total = total.saturating_add(clip.duration).saturating_sub(next_trans);
        prev_trans = next_trans;
    }

    total
}

fn resolve_bgm(
    bgm: &BgmConfig,
    total_duration: DurationUs,
    prober: &dyn MediaProber,
    errors: &mut Vec<String>,
) -> Option<ResolvedBgm> {
    let mut ok = true;

    if !bgm.volume.is_finite() || bgm.volume < 0.0 {
        errors.push(format!(
            "bgm.volume must be a non-negative finite number, got {}",
            bgm.volume
        ));
        ok = false;
    }

    let mut source_dur = None;
    if check_file_readable(&bgm.path, "bgm.path", errors) {
        match prober.probe(&bgm.path) {
            Ok(info) => {
                if !info.has_audio {
                    errors.push(format!(
                        "bgm.path ('{}') has no audio stream",
                        bgm.path.display()
                    ));
                    ok = false;
                }
                match info.duration.filter(|d| !d.is_zero()) {
                    Some(d) => {
                        if bgm.start >= d {
                            errors.push(format!(
                                "bgm.start ({}s) must be less than BGM duration ({d}s)",
                                bgm.start
                            ));
                            ok = false;
                        } else {
                            source_dur = Some(d);
                        }
                    }
                    None => {
                        errors.push(format!(
                            "bgm.path ('{}') has unknown or zero duration",
                            bgm.path.display()
                        ));
                        ok = false;
                    }
                }
            }
            Err(err) => {
                errors.push(format!("bgm.path: {err}"));
                ok = false;
            }
        }
    } else {
        ok = false;
    }

    let effective_duration = if let Some(d) = source_dur {
        if bgm.r#loop {
            total_duration
        } else {
            d.saturating_sub(bgm.start).min(total_duration)
        }
    } else {
        DurationUs::ZERO
    };

    if ok && !total_duration.is_zero() {
        match bgm.fade_in.checked_add(bgm.fade_out) {
            Some(total_fade) if total_fade <= effective_duration => {}
            _ => {
                errors.push(format!(
                    "bgm: fade_in ({}s) + fade_out ({}s) exceeds effective BGM duration ({effective_duration}s)",
                    bgm.fade_in, bgm.fade_out
                ));
                ok = false;
            }
        }
    }

    ok.then_some(ResolvedBgm {
        source_duration: source_dur?,
        path: bgm.path.clone(),
        volume: bgm.volume,
        r#loop: bgm.r#loop,
        start: bgm.start,
        fade_in: bgm.fade_in,
        fade_out: bgm.fade_out,
        effective_duration,
    })
}

fn check_file_readable(path: &Path, field: &str, errors: &mut Vec<String>) -> bool {
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => true,
        Ok(_) => {
            errors.push(format!("{field} ('{}') is not a regular file", path.display()));
            false
        }
        Err(_) => {
            errors.push(format!("{field} ('{}') does not exist or cannot be accessed", path.display()));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use tempfile::tempdir;

    use super::*;
    use crate::media::probe::MediaInfo;
    use crate::scenario::loader::parse_scenario_str;

    struct MockProber {
        entries: HashMap<PathBuf, MediaInfo>,
    }

    impl MediaProber for MockProber {
        fn probe(&self, path: &Path) -> Result<MediaInfo, ReelError> {
            self.entries.get(path).cloned().ok_or_else(|| ReelError::ProbeFailed {
                path: path.to_path_buf(),
                message: "not in mock".to_string(),
            })
        }
    }

    fn touch(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, b"dummy").unwrap();
        p
    }

    #[test]
    fn validates_happy_path_and_computes_total_duration() {
        let dir = tempdir().unwrap();
        let img = touch(dir.path(), "a.png");
        let vid = touch(dir.path(), "b.mp4");
        let bgm = touch(dir.path(), "bgm.mp3");

        let mut entries = HashMap::new();
        entries.insert(
            img,
            MediaInfo {
                duration: None,
                has_video: true,
                video_width: Some(1280),
                video_height: Some(720),
                has_audio: false,
            },
        );
        entries.insert(
            vid,
            MediaInfo {
                duration: Some(DurationUs::from_secs_f64(10.0).unwrap()),
                has_video: true,
                video_width: Some(1920),
                video_height: Some(1080),
                has_audio: true,
            },
        );
        entries.insert(
            bgm,
            MediaInfo {
                duration: Some(DurationUs::from_secs_f64(30.0).unwrap()),
                has_video: false,
                video_width: None,
                video_height: None,
                has_audio: true,
            },
        );
        let prober = MockProber { entries };

        let toml = r#"
version = 1

[output]
path = "out.mp4"

[[clips]]
type = "image"
path = "a.png"
duration = 3.0
transition_out = { type = "fade", duration = 0.5 }

[[clips]]
type = "video"
path = "b.mp4"
start = 2.0

[bgm]
path = "bgm.mp3"
fade_in = 1.0
fade_out = 2.0
"#;
        let scenario = parse_scenario_str(toml, &dir.path().join("s.toml"), dir.path()).unwrap();
        let tl = resolve_timeline(&scenario, None, false, &prober).unwrap();
        // 3.0 + (10.0 - 2.0) - 0.5 = 10.5
        assert_eq!(tl.total_duration.as_micros(), 10_500_000);
        assert_eq!(tl.output.video.profile.as_deref(), Some("high"));
        assert_eq!(tl.output.video.crf, Some(20));
        assert_eq!(tl.output.video.preset.as_deref(), Some("medium"));
    }

    #[test]
    fn reports_multiple_validation_errors() {
        let dir = tempdir().unwrap();
        let vid = touch(dir.path(), "b.mp4");
        let mut entries = HashMap::new();
        entries.insert(
            vid,
            MediaInfo {
                duration: Some(DurationUs::from_secs_f64(2.0).unwrap()),
                has_video: true,
                video_width: Some(640),
                video_height: Some(360),
                has_audio: false,
            },
        );
        let prober = MockProber { entries };

        let toml = r#"
version = 2

[output]
width = 1921
height = 1080
background = "black"

[[clips]]
type = "video"
path = "b.mp4"
start = 0.5
end = 1.5
duration = 1.0
transition_out = { type = "fade", duration = 0.5 }
"#;
        let scenario = parse_scenario_str(toml, &dir.path().join("s.toml"), dir.path()).unwrap();
        let err = resolve_timeline(&scenario, None, false, &prober).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("version"));
        assert!(msg.contains("output.path"));
        assert!(msg.contains("output.width"));
        assert!(msg.contains("output.background"));
        assert!(msg.contains("cannot both be specified"));
        assert!(msg.contains("last clip"));
    }

    #[test]
    fn rejects_overlapping_transitions_on_middle_clip() {
        let dir = tempdir().unwrap();
        let toml = r##"
version = 1

[output]
path = "out.mp4"

[[clips]]
type = "color"
color = "#000000"
duration = 3.0
transition_out = { type = "fade", duration = 1.0 }

[[clips]]
type = "color"
color = "#ffffff"
duration = 2.0
transition_out = { type = "fade", duration = 1.0 }

[[clips]]
type = "color"
color = "#111111"
duration = 3.0
"##;
        let prober = MockProber {
            entries: HashMap::new(),
        };
        let scenario = parse_scenario_str(toml, &dir.path().join("s.toml"), dir.path()).unwrap();
        let err = resolve_timeline(&scenario, None, false, &prober).unwrap_err();
        assert!(err.to_string().contains("strictly less than clip duration"));
    }
}
