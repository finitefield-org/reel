//! Stream the build filter graph to a player without creating a media file.
use std::io::{self, IsTerminal};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::cli::PreviewArgs;
use crate::error::ReelError;
use crate::media::doctor::detect_filter_complex_flag;
use crate::media::tools::resolve_tool_path;
use crate::scenario::duration::DurationUs;
use crate::timeline::model::{ResolvedClipSource, ResolvedTimeline};

use super::planner::FfmpegPlanner;
use super::runner::{filter_script, interrupted_flag};

fn validation(message: &str) -> ReelError {
    ReelError::Validation(vec![message.into()])
}

fn preview_start(timeline: &ResolvedTimeline, args: &PreviewArgs) -> Result<DurationUs, ReelError> {
    let mut start = args.start.unwrap_or_default();
    if let Some(number) = args.clip {
        let preceding = number.get() - 1;
        if preceding >= timeline.clips.len() {
            return Err(validation("--clip exceeds the number of clips"));
        }
        for clip in &timeline.clips[..preceding] {
            let overlap = clip
                .transition_out
                .as_ref()
                .map_or(DurationUs::ZERO, |t| t.duration);
            start = start.saturating_add(clip.duration.saturating_sub(overlap));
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

// Skip complete clips before decoding, keeping both sides of active transitions.
// For music, preserve the full graph so loops and fades keep their original timing.
fn seek(timeline: &mut ResolvedTimeline, mut skip: DurationUs) -> DurationUs {
    if skip.is_zero() || timeline.bgm.is_some() {
        return skip;
    }
    let mut count = 0;
    for clip in &timeline.clips {
        if skip < clip.duration {
            break;
        }
        let overlap = clip
            .transition_out
            .as_ref()
            .map_or(DurationUs::ZERO, |t| t.duration);
        skip = skip.saturating_sub(clip.duration.saturating_sub(overlap));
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
    skip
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
    let skip = seek(&mut timeline, start);
    let (inputs, graph) = FfmpegPlanner::inputs(&timeline);
    let script = filter_script(&graph.script)?;
    let flag = detect_filter_complex_flag(ffmpeg);
    let interrupted = interrupted_flag();
    interrupted.store(false, Ordering::SeqCst);
    eprintln!(
        "Preview from {} for {}",
        start.to_human(),
        duration.to_human()
    );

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
            &skip.to_ffmpeg_seconds(),
            "-t",
            &duration.to_ffmpeg_seconds(),
        ])
        .args([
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
    if player_path.is_some() {
        command.stdout(Stdio::piped());
    }
    let mut producer = Running(command.spawn().map_err(process_error)?);
    // Retain the read end until the player stops. A normal early quit then
    // blocks the writer until cleanup instead of reporting a broken pipe.
    let mut player_command;
    let mut player = if let Some(path) = player_path {
        let pipe = producer.0.stdout.take().expect("piped preview stream");
        player_command = Command::new(&path);
        let child = player_command
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-autoexit",
                "-window_title",
                "reel preview",
                "-i",
                "pipe:0",
            ])
            .stdin(pipe)
            .spawn()
            .map_err(|err| {
                ReelError::Environment(format!(
                    "cannot start {}: {err}. Install ffplay or pass --ffplay PATH",
                    path.display()
                ))
            })?;
        eprintln!("Space: pause/resume   Q: quit");
        Some(Running(child))
    } else {
        None
    };

    loop {
        if interrupted.load(Ordering::SeqCst) {
            return Err(ReelError::Interrupted);
        }
        let status = producer.0.try_wait().map_err(process_error)?;
        let playback = match player.as_mut() {
            Some(child) => child.0.try_wait().map_err(process_error)?,
            None => None,
        };
        if let Some(exit) = playback
            && !exit.success()
        {
            return Err(ReelError::Environment(format!("ffplay exited with {exit}")));
        }
        if let Some(exit) = status
            && !exit.success()
        {
            return Err(ReelError::FfmpegFailed {
                code: exit.code(),
                message: "preview stream failed".into(),
            });
        }
        // Closing the player early should stop the producer, including while paused.
        if playback.is_some() || (player.is_none() && status.is_some()) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}
