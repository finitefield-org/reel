use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::ffmpeg::filter_graph::build_filter_graph;
use crate::media::doctor::FilterComplexFlag;
use crate::scenario::duration::DurationUs;
use crate::timeline::model::{ResolvedClipSource, ResolvedTimeline};

#[derive(Debug, Clone)]
pub struct FfmpegPlan {
    pub executable: PathBuf,
    pub input_args: Vec<OsString>,
    pub filter_complex: String,
    pub filter_complex_flag: FilterComplexFlag,
    pub output_args: Vec<OsString>,
    pub output_path: PathBuf,
    pub overwrite: bool,
    pub total_duration: DurationUs,
}

impl FfmpegPlan {
    /// Builds the full CLI argument list for executing `ffmpeg` against a filter script file
    /// and a target output path (usually a temporary file for atomic rename).
    pub fn build_args(
        &self,
        filter_script_path: &Path,
        target_output: &Path,
        extra_global_args: &[OsString],
    ) -> Vec<OsString> {
        let mut args = Vec::new();
        args.push(OsString::from("-hide_banner"));
        args.push(OsString::from("-y"));
        args.extend(extra_global_args.iter().cloned());
        args.extend(self.input_args.iter().cloned());
        args.push(OsString::from(self.filter_complex_flag.as_str()));
        args.push(filter_script_path.as_os_str().to_os_string());
        args.extend(self.output_args.iter().cloned());
        args.push(target_output.as_os_str().to_os_string());
        args
    }

    /// Formats a human-readable shell-escaped command for `--dry-run` and verbose logging.
    pub fn display_command(&self) -> String {
        let script_placeholder = Path::new("<filter_script.txt>");
        let mut parts = Vec::new();
        #[cfg(windows)]
        parts.push("&".to_owned());
        parts.push(shell_quote(&self.executable.to_string_lossy()));
        for arg in self.build_args(script_placeholder, &self.output_path, &[]) {
            parts.push(shell_quote(&arg.to_string_lossy()));
        }
        parts.join(" ")
    }
}

pub struct FfmpegPlanner;

impl FfmpegPlanner {
    pub(super) fn inputs(
        timeline: &ResolvedTimeline,
    ) -> (Vec<OsString>, crate::ffmpeg::filter_graph::BuiltFilterGraph) {
        let mut input_args: Vec<OsString> = Vec::new();
        let mut clip_input_indices: Vec<Option<usize>> = Vec::with_capacity(timeline.clips.len());
        let mut next_input_idx: usize = 0;
        let fps = timeline.output.fps_string();

        for clip in &timeline.clips {
            let dur = clip.duration.to_ffmpeg_seconds();
            match &clip.source {
                ResolvedClipSource::Image { path } => {
                    input_args.push(OsString::from("-loop"));
                    input_args.push(OsString::from("1"));
                    input_args.push(OsString::from("-framerate"));
                    input_args.push(OsString::from(&fps));
                    input_args.push(OsString::from("-t"));
                    input_args.push(OsString::from(&dur));
                    input_args.push(OsString::from("-i"));
                    input_args.push(path.as_os_str().to_os_string());
                    clip_input_indices.push(Some(next_input_idx));
                    next_input_idx += 1;
                }
                ResolvedClipSource::Video { path, start, .. } => {
                    if !start.is_zero() {
                        input_args.push(OsString::from("-ss"));
                        input_args.push(OsString::from(start.to_ffmpeg_seconds()));
                    }
                    input_args.push(OsString::from("-t"));
                    input_args.push(OsString::from(&dur));
                    input_args.push(OsString::from("-i"));
                    input_args.push(path.as_os_str().to_os_string());
                    clip_input_indices.push(Some(next_input_idx));
                    next_input_idx += 1;
                }
                ResolvedClipSource::Color { .. } => {
                    clip_input_indices.push(None);
                }
            }
        }

        let bgm_input_index = timeline.bgm.as_ref().map(|bgm| {
            if bgm.r#loop {
                input_args.push(OsString::from("-stream_loop"));
                input_args.push(OsString::from("-1"));
            }
            if !bgm.start.is_zero() {
                input_args.push(OsString::from("-ss"));
                input_args.push(OsString::from(bgm.start.to_ffmpeg_seconds()));
            }
            input_args.push(OsString::from("-t"));
            input_args.push(OsString::from(timeline.total_duration.to_ffmpeg_seconds()));
            input_args.push(OsString::from("-i"));
            input_args.push(bgm.path.as_os_str().to_os_string());

            let idx = next_input_idx;
            next_input_idx += 1;
            idx
        });

        let graph = build_filter_graph(timeline, &clip_input_indices, bgm_input_index);

        (input_args, graph)
    }

    pub fn plan(
        timeline: &ResolvedTimeline,
        executable: &Path,
        filter_complex_flag: FilterComplexFlag,
        overwrite: bool,
    ) -> FfmpegPlan {
        let (input_args, graph) = Self::inputs(timeline);
        let mut output_args: Vec<OsString> = vec![
            OsString::from("-map"),
            OsString::from(&graph.video_label),
            OsString::from("-map"),
            OsString::from(&graph.audio_label),
            OsString::from("-c:v"),
            OsString::from(&timeline.output.video.codec),
        ];

        if let Some(profile) = &timeline.output.video.profile {
            output_args.push(OsString::from("-profile:v"));
            output_args.push(OsString::from(profile));
        }
        if let Some(preset) = &timeline.output.video.preset {
            output_args.push(OsString::from("-preset"));
            output_args.push(OsString::from(preset));
        }
        if let Some(bitrate) = &timeline.output.video.bitrate {
            output_args.push(OsString::from("-b:v"));
            output_args.push(OsString::from(bitrate));
        } else if let Some(crf) = timeline.output.video.crf {
            output_args.push(OsString::from("-crf"));
            output_args.push(OsString::from(crf.to_string()));
        }

        output_args.extend([
            OsString::from("-pix_fmt"),
            OsString::from(&timeline.output.video.pixel_format),
            OsString::from("-c:a"),
            OsString::from(&timeline.output.audio.codec),
            OsString::from("-b:a"),
            OsString::from(&timeline.output.audio.bitrate),
            OsString::from("-ar"),
            OsString::from(timeline.output.audio.sample_rate.to_string()),
            OsString::from("-ac"),
            OsString::from(timeline.output.audio.channels.to_string()),
        ]);

        if timeline.output.is_mp4_family() {
            output_args.push(OsString::from("-movflags"));
            output_args.push(OsString::from("+faststart"));
        }

        FfmpegPlan {
            executable: executable.to_path_buf(),
            input_args,
            filter_complex: graph.script,
            filter_complex_flag,
            output_args,
            output_path: timeline.output.path.clone(),
            overwrite,
            total_duration: timeline.total_duration,
        }
    }
}

#[cfg(windows)]
fn shell_quote(s: &str) -> String {
    // PowerShell literal strings use doubled apostrophes.
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(not(windows))]
fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:=@+".contains(&b))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::schema::{FitMode, TransitionType};
    use crate::timeline::model::{
        ResolvedAudioCodec, ResolvedBgm, ResolvedClip, ResolvedOutput, ResolvedTransition,
        ResolvedVideoCodec,
    };

    fn base_output() -> ResolvedOutput {
        ResolvedOutput {
            path: PathBuf::from("out/final.mp4"),
            width: 1280,
            height: 720,
            fps: 30.0,
            fit: FitMode::Contain,
            background_hex: "0x000000".to_string(),
            video: ResolvedVideoCodec {
                codec: "libx264".to_string(),
                profile: Some("high".to_string()),
                crf: Some(20),
                bitrate: None,
                preset: Some("medium".to_string()),
                pixel_format: "yuv420p".to_string(),
            },
            audio: ResolvedAudioCodec {
                codec: "aac".to_string(),
                bitrate: "192k".to_string(),
                sample_rate: 48_000,
                channels: 2,
            },
        }
    }

    #[test]
    fn plans_mixed_cuts_transition_color_and_bgm() {
        let tl = ResolvedTimeline {
            output: base_output(),
            clips: vec![
                ResolvedClip {
                    source: ResolvedClipSource::Image {
                        path: PathBuf::from("open.png"),
                    },
                    duration: DurationUs::from_micros(3_000_000),
                    fit: FitMode::Cover,
                    fade_in: DurationUs::from_micros(500_000),
                    fade_out: DurationUs::ZERO,
                    transition_out: None,
                },
                ResolvedClip {
                    source: ResolvedClipSource::Video {
                        path: PathBuf::from("v1.mp4"),
                        start: DurationUs::from_micros(2_000_000),
                        volume: 1.0,
                        has_audio: true,
                    },
                    duration: DurationUs::from_micros(5_000_000),
                    fit: FitMode::Contain,
                    fade_in: DurationUs::ZERO,
                    fade_out: DurationUs::ZERO,
                    transition_out: Some(ResolvedTransition {
                        kind: TransitionType::Fade,
                        duration: DurationUs::from_micros(1_000_000),
                    }),
                },
                ResolvedClip {
                    source: ResolvedClipSource::Color {
                        color_hex: "0x111111".to_string(),
                    },
                    duration: DurationUs::from_micros(4_000_000),
                    fit: FitMode::Contain,
                    fade_in: DurationUs::ZERO,
                    fade_out: DurationUs::from_micros(500_000),
                    transition_out: None,
                },
            ],
            bgm: Some(ResolvedBgm {
                source_duration: DurationUs::from_micros(11_000_000),
                path: PathBuf::from("bgm.mp3"),
                volume: 0.25,
                r#loop: true,
                start: DurationUs::ZERO,
                fade_in: DurationUs::from_micros(1_000_000),
                fade_out: DurationUs::from_micros(2_000_000),
                effective_duration: DurationUs::from_micros(11_000_000),
            }),
            total_duration: DurationUs::from_micros(11_000_000),
        };

        let plan = FfmpegPlanner::plan(
            &tl,
            Path::new("ffmpeg"),
            FilterComplexFlag::SlashFilterComplex,
            false,
        );

        // Clip 0 (image) = idx 0, Clip 1 (video) = idx 1, Clip 2 (color) = no input, BGM = idx 2.
        assert!(plan.filter_complex.contains("[v0][a0][v1][a1]concat=n=2:v=1:a=1[sv0][sa0]"));
        assert!(plan.filter_complex.contains("[sv0][v2]xfade=transition=fade:duration=1:offset=7[xv0]"));
        assert!(plan.filter_complex.contains("[sa0][a2]acrossfade=d=1:c1=tri:c2=tri[xa0]"));
        assert!(plan.filter_complex.contains("[2:a]atrim=duration=11"));
        assert!(plan.filter_complex.contains("amix=inputs=2:duration=first:dropout_transition=0:normalize=0[a_out]"));
        assert!(plan.filter_complex.contains("fade=t=out:st=3.5:d=0.5"));
        assert!(plan.filter_complex.contains("afade=t=out:st=9:d=2"));
        assert!(plan.display_command().contains("-/filter_complex"));
        assert!(plan.display_command().contains("+faststart"));
    }

    #[test]
    fn plans_single_cut_segment_without_xfade() {
        let tl = ResolvedTimeline {
            output: base_output(),
            clips: vec![
                ResolvedClip {
                    source: ResolvedClipSource::Color {
                        color_hex: "0x000000".to_string(),
                    },
                    duration: DurationUs::from_micros(2_000_000),
                    fit: FitMode::Contain,
                    fade_in: DurationUs::ZERO,
                    fade_out: DurationUs::ZERO,
                    transition_out: None,
                },
                ResolvedClip {
                    source: ResolvedClipSource::Color {
                        color_hex: "0xffffff".to_string(),
                    },
                    duration: DurationUs::from_micros(3_000_000),
                    fit: FitMode::Contain,
                    fade_in: DurationUs::ZERO,
                    fade_out: DurationUs::ZERO,
                    transition_out: None,
                },
            ],
            bgm: None,
            total_duration: DurationUs::from_micros(5_000_000),
        };
        let plan = FfmpegPlanner::plan(
            &tl,
            Path::new("ffmpeg"),
            FilterComplexFlag::LegacyScript,
            true,
        );
        assert!(plan.filter_complex.contains("concat=n=2:v=1:a=1[sv0][sa0]"));
        assert!(!plan.filter_complex.contains("xfade"));
        assert!(plan.display_command().contains("-filter_complex_script"));
    }
}
