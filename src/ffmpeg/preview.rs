//! Stream the build filter graph to a player without creating a media file.
use std::io::{self, IsTerminal};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::cli::PreviewArgs;
use crate::error::ReelError;
use crate::media::doctor::{FilterComplexFlag, detect_filter_complex_flag};
use crate::media::tools::resolve_tool_path;
use crate::scenario::duration::DurationUs;
use crate::timeline::model::{ResolvedClipSource, ResolvedTimeline};

mod bar;
mod hls;

use super::planner::FfmpegPlanner;
use super::runner::{filter_script, interrupted_flag};

fn validation(message: &str) -> ReelError {
    ReelError::Validation(vec![message.into()])
}

fn clip_step(clip: &crate::timeline::model::ResolvedClip) -> DurationUs {
    let overlap = clip
        .transition_out
        .as_ref()
        .map_or(DurationUs::ZERO, |t| t.duration);
    clip.duration.saturating_sub(overlap)
}

fn preview_start(timeline: &ResolvedTimeline, args: &PreviewArgs) -> Result<DurationUs, ReelError> {
    let mut start = args.start.unwrap_or_default();
    if let Some(number) = args.clip {
        let preceding = number.get() - 1;
        if preceding >= timeline.clips.len() {
            return Err(validation("--clip exceeds the number of clips"));
        }
        for clip in &timeline.clips[..preceding] {
            start = start.saturating_add(clip_step(clip));
        }
    }
    if start >= timeline.total_duration {
        return Err(validation("--start must be before the end of the timeline"));
    }
    if args.duration.is_some_and(|d| d.is_zero()) {
        return Err(validation("--duration must be greater than zero"));
    }
    Ok(start)
}

// Leave the beginning and end of any active fade in the filter graph.
fn seek(timeline: &mut ResolvedTimeline, start: DurationUs) -> DurationUs {
    let mut skip = start;
    if let Some(bgm) = &timeline.bgm {
        if start >= bgm.effective_duration {
            timeline.bgm = None;
        } else {
            skip = start.min(bgm.effective_duration.saturating_sub(bgm.fade_out));
            if skip < bgm.fade_in {
                return start;
            }
        }
    }
    let target = skip;
    let mut count = 0;
    for clip in &timeline.clips {
        if skip < clip.duration {
            break;
        }
        skip = skip.saturating_sub(clip_step(clip));
        count += 1;
    }
    timeline.clips.drain(..count);
    let first = &mut timeline.clips[0];
    // Leave a short preroll and the entire fade/transition tail in the graph.
    let tail = first.fade_out.max(
        first
            .transition_out
            .as_ref()
            .map_or(DurationUs::ZERO, |t| t.duration),
    );
    let cut = skip
        .min(first.duration.saturating_sub(tail))
        .saturating_sub(DurationUs::from_micros(1_000_000));
    if cut >= first.fade_in && !cut.is_zero() {
        if let ResolvedClipSource::Video { start, .. } = &mut first.source {
            *start = start.saturating_add(cut);
        }
        first.duration = first.duration.saturating_sub(cut);
        first.fade_in = DurationUs::ZERO;
        skip = skip.saturating_sub(cut);
    }
    let removed = target.saturating_sub(skip);
    timeline.total_duration = timeline.total_duration.saturating_sub(removed);
    if let Some(bgm) = &mut timeline.bgm {
        let position = bgm.start.saturating_add(removed);
        bgm.start = DurationUs::from_micros(position.as_micros() % bgm.source_duration.as_micros());
        bgm.effective_duration = bgm.effective_duration.saturating_sub(removed);
        bgm.fade_in = DurationUs::ZERO;
    }
    start.saturating_sub(removed)
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn process_error(source: io::Error) -> ReelError {
    ReelError::Io {
        context: "running the preview".into(),
        source,
    }
}

pub fn play(
    mut timeline: ResolvedTimeline,
    ffmpeg: &Path,
    args: &PreviewArgs,
) -> Result<(), ReelError> {
    let start = preview_start(&timeline, args)?;
    if args.stdout && io::stdout().is_terminal() {
        return Err(validation(
            "pipe --stdout to a media player or omit it to use ffplay",
        ));
    }
    let player_path = if args.stdout {
        None
    } else {
        Some(resolve_tool_path(args.ffplay.as_deref(), "ffplay")?)
    };
    let available = timeline.total_duration.saturating_sub(start);
    let duration = args.duration.unwrap_or(available).min(available);
    let flag = detect_filter_complex_flag(ffmpeg);
    let interrupted = interrupted_flag();
    interrupted.store(false, Ordering::SeqCst);
    eprintln!(
        "Preview from {} for {}",
        start.to_human(),
        duration.to_human()
    );

    if let Some(player) = player_path {
        return hls::play(
            &timeline,
            ffmpeg,
            flag,
            &player,
            start,
            duration,
            &interrupted,
        );
    }

    // --stdout remains a continuous, forward-only stream for external players.
    let (mut command, _script) =
        stream_command(&mut timeline, ffmpeg, flag, start, duration, None)?;
    command.args([
        "-c:v",
        "rawvideo",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "pcm_s16le",
        "-f",
        "nut",
        "pipe:1",
    ]);
    let mut producer = Running(command.spawn().map_err(process_error)?);
    loop {
        if interrupted.load(Ordering::SeqCst) {
            return Err(ReelError::Interrupted);
        }
        if let Some(exit) = producer.0.try_wait().map_err(process_error)? {
            return if exit.success() {
                Ok(())
            } else {
                Err(ReelError::FfmpegFailed {
                    code: exit.code(),
                    message: "preview stream failed".into(),
                })
            };
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn stream_command(
    timeline: &mut ResolvedTimeline,
    ffmpeg: &Path,
    flag: FilterComplexFlag,
    start: DurationUs,
    duration: DurationUs,
    bar: Option<&bar::Bar>,
) -> Result<(Command, tempfile::TempPath), ReelError> {
    let skip = seek(timeline, start);
    // Do not open later sources for a short preview or a single HLS segment.
    let end = skip.saturating_add(duration);
    let mut next = DurationUs::ZERO;
    let mut keep = 0;
    for clip in &timeline.clips {
        if next >= end {
            break;
        }
        keep += 1;
        next = next.saturating_add(clip_step(clip));
    }
    timeline.clips.truncate(keep);
    if let Some(last) = timeline.clips.last_mut() {
        last.transition_out = None;
    }
    let (mut inputs, mut graph) = FfmpegPlanner::inputs(timeline);
    if let Some(bar) = bar {
        let index = timeline
            .clips
            .iter()
            .filter(|c| !matches!(c.source, ResolvedClipSource::Color { .. }))
            .count()
            + usize::from(timeline.bgm.is_some());
        inputs.extend(
            [
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgb24",
                "-video_size",
                &format!("{}x{}", timeline.output.width, bar.height()),
                "-framerate",
                &timeline.output.fps_string(),
                "-i",
                "pipe:0",
            ]
            .map(std::ffi::OsString::from),
        );
        graph.script.push_str(&format!(
            ";\n{}trim=start={},setpts=PTS-STARTPTS,format=yuv420p[picture];\n[{index}:v]format=yuv420p[bar];\n[picture][bar]vstack=shortest=1[window]",
            graph.video_label,skip.to_ffmpeg_seconds()
        ));
        graph.video_label = "[window]".into();
        // Older PCM Blu-ray encoders require exactly 240 samples per packet.
        let timestamp = skip.to_ffmpeg_seconds();
        graph.script.push_str(&format!(
            ";
{}atrim=start={timestamp}:duration={},asetpts=PTS-STARTPTS,aresample=48000,asetnsamples=n=240:p=1[pcm]",
            graph.audio_label, duration.to_ffmpeg_seconds()
        ));
        graph.audio_label = "[pcm]".into();
    }
    let script = filter_script(&graph.script)?;
    let mut command = Command::new(ffmpeg);
    command
        .stdin(Stdio::null())
        .args(["-hide_banner", "-loglevel", "error", "-nostdin"])
        .args(inputs)
        .arg(flag.as_str())
        .arg(&script)
        .args(["-map", &graph.video_label, "-map", &graph.audio_label])
        .args([
            "-ss",
            &if bar.is_some() {
                "0".into()
            } else {
                skip.to_ffmpeg_seconds()
            },
            "-t",
            &duration.to_ffmpeg_seconds(),
        ]);
    Ok((command, script))
}
