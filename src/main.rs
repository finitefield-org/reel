use std::fs;
use std::path::Path;
use std::process::ExitCode;

use clap::Parser;
use tracing_subscriber::EnvFilter;

use reel::cli::{
    Cli, Command, InitArgs, JoinArgs, PreviewArgs, RenderOptions, ToolArgs, ValidateArgs,
};
use reel::error::{ReelError, exit_code};
use reel::ffmpeg::planner::FfmpegPlanner;
use reel::ffmpeg::runner::{RunOptions, run_ffmpeg};
use reel::media::doctor::{detect_filter_complex_flag, print_doctor_report, run_doctor};
use reel::media::probe::FfprobeProber;
use reel::media::tools::resolve_tool_path;
use reel::scenario::loader::load_scenario;
use reel::scenario::schema::{ClipConfig, SUPPORTED_SCHEMA_VERSION, Scenario, VideoClipConfig};
use reel::timeline::model::ResolvedTimeline;
use reel::timeline::resolver::resolve_timeline;

const SAMPLE_SCENARIO_TEMPLATE: &str = r##"# reel scenario configuration (TOML)
# Docs: https://github.com/ (see docs/design.md)
version = 1
# media_root = "./media"  # Optional base directory for video and image clips

[output]
path = "./out/final.mp4"
width = 1920
height = 1080
fps = 30
fit = "contain"           # "contain" | "cover" | "stretch"
background = "#000000"

[output.video]
codec = "libx264"         # High compatibility for macOS / Windows
profile = "high"          # "baseline" | "main" | "high"
crf = 20                  # Lower = higher quality (recommended: 18-23)
preset = "medium"         # "ultrafast" .. "veryslow"
pixel_format = "yuv420p"

[output.audio]
codec = "aac"
bitrate = "192k"
sample_rate = 48000
channels = 2

[[clips]]
type = "image"
path = "./assets/opening.png"
duration = 3.0
fit = "cover"
fade_in = 0.5
transition_out = { type = "fade", duration = 0.8 }

[[clips]]
type = "video"
path = "./assets/scene1.mp4"
start = "00:00:00.0"
# end = "00:00:10.0"      # Optional (exclusive with duration)
# duration = 10.0         # Optional (exclusive with end)
volume = 1.0
transition_out = { type = "wipeleft", duration = 0.5 }

[[clips]]
type = "color"
color = "#111111"
duration = 1.5
transition_out = { type = "fade", duration = 0.5 }

[[clips]]
type = "image"
path = "./assets/ending.jpg"
duration = 4.0
fade_out = 1.0

# Optional background music
# [bgm]
# path = "./assets/bgm.mp3"
# volume = 0.25
# loop = true
# start = 0.0
# fade_in = 1.0
# fade_out = 2.0
"##;

fn main() -> ExitCode {
    let cli = Cli::parse();

    let result = match cli.command {
        Command::Build(args) => {
            init_logging(args.options.verbose);
            load_scenario(&args.scenario)
                .and_then(|scenario| render(scenario, args.output.as_deref(), args.options))
        }
        Command::Preview(args) => cmd_preview(args),
        Command::Join(args) => {
            init_logging(args.options.verbose);
            cmd_join(args)
        }
        Command::Validate(args) => {
            init_logging(args.verbose);
            cmd_validate(args)
        }
        Command::Init(args) => cmd_init(args),
        Command::Doctor(args) => cmd_doctor(args),
    };

    match result {
        Ok(()) => ExitCode::from(exit_code::SUCCESS as u8),
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(err.exit_code() as u8)
        }
    }
}

fn init_logging(verbose: bool) {
    let default_level = if verbose { "debug" } else { "warn" };
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_level));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();
}

fn cmd_init(args: InitArgs) -> Result<(), ReelError> {
    if args.path.exists() && !args.force {
        return Err(ReelError::FileExists { path: args.path });
    }
    if let Some(parent) = args.path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| ReelError::Io {
            context: format!("creating parent directory '{}'", parent.display()),
            source,
        })?;
    }
    let template = if args.join {
        include_str!("../examples/join/scenario.toml")
    } else {
        SAMPLE_SCENARIO_TEMPLATE
    };
    fs::write(&args.path, template).map_err(|source| ReelError::Io {
        context: format!("writing scenario template '{}'", args.path.display()),
        source,
    })?;
    println!("Created sample scenario at {}", args.path.display());
    Ok(())
}

fn cmd_doctor(args: ToolArgs) -> Result<(), ReelError> {
    let ffmpeg = resolve_tool_path(args.ffmpeg.as_deref(), "ffmpeg")?;
    let ffprobe = resolve_tool_path(args.ffprobe.as_deref(), "ffprobe")?;
    let report = run_doctor(&ffmpeg, &ffprobe);
    print_doctor_report(&report);
    if report.is_healthy() {
        Ok(())
    } else {
        Err(ReelError::Environment(
            "one or more required ffmpeg/ffprobe components are missing".to_string(),
        ))
    }
}

fn cmd_validate(args: ValidateArgs) -> Result<(), ReelError> {
    let scenario = load_scenario(&args.scenario)?;
    let ffprobe = resolve_tool_path(args.tools.ffprobe.as_deref(), "ffprobe")?;
    let prober = FfprobeProber::new(ffprobe);
    // Validation should not fail just because the target output file already exists.
    let timeline = resolve_timeline(&scenario, args.output.as_deref(), true, &prober)?;
    print_timeline_summary(&timeline);
    println!("Scenario is valid.");
    Ok(())
}

fn cmd_preview(args: PreviewArgs) -> Result<(), ReelError> {
    let scenario = load_scenario(&args.scenario)?;
    let probe = resolve_tool_path(args.tools.ffprobe.as_deref(), "ffprobe")?;
    // A preview never needs a writable output path, even if the file exists.
    let timeline = resolve_timeline(
        &scenario,
        Some(Path::new("pipe:1")),
        true,
        &FfprobeProber::new(probe),
    )?;
    let ffmpeg = resolve_tool_path(args.tools.ffmpeg.as_deref(), "ffmpeg")?;
    reel::ffmpeg::preview::play(timeline, &ffmpeg, &args)
}

fn cmd_join(args: JoinArgs) -> Result<(), ReelError> {
    // clap enforces exactly three values per --clip occurrence.
    let mut clips = Vec::new();
    for (i, range) in args.clip.chunks_exact(3).enumerate() {
        let parse_time = |field: &str, value: &str| {
            value.parse().map_err(|err: String| {
                ReelError::Validation(vec![format!("clip #{}.{field}: {err}", i + 1)])
            })
        };
        clips.push(ClipConfig::Video(VideoClipConfig {
            path: range[0].clone().into(),
            start: Some(parse_time("start", &range[1])?),
            end: Some(parse_time("end", &range[2])?),
            duration: None,
            volume: 1.0,
            mute: false,
            fit: None,
            fade_in: None,
            fade_out: None,
            transition_out: None,
        }));
    }
    render(
        Scenario {
            version: SUPPORTED_SCHEMA_VERSION,
            media_root: None,
            output: Default::default(),
            clips,
            bgm: None,
        },
        Some(&args.output),
        args.options,
    )
}

fn render(scenario: Scenario, output: Option<&Path>, args: RenderOptions) -> Result<(), ReelError> {
    let ffmpeg = resolve_tool_path(args.tools.ffmpeg.as_deref(), "ffmpeg")?;
    let ffprobe = resolve_tool_path(args.tools.ffprobe.as_deref(), "ffprobe")?;

    let prober = FfprobeProber::new(ffprobe);
    let allow_existing = args.overwrite || args.dry_run;
    let timeline = resolve_timeline(&scenario, output, allow_existing, &prober)?;

    let flag = detect_filter_complex_flag(&ffmpeg);
    let plan = FfmpegPlanner::plan(&timeline, &ffmpeg, flag, args.overwrite);

    if args.dry_run {
        println!("# Dry run summary");
        print_timeline_summary(&timeline);
        println!("\n# Filter complex script");
        println!("{}", plan.filter_complex);
        println!("\n# Command");
        println!("{}", plan.display_command());
        return Ok(());
    }

    print_timeline_summary(&timeline);
    run_ffmpeg(
        &plan,
        &RunOptions {
            show_progress: !args.no_progress,
            verbose: args.verbose,
        },
    )?;

    println!("Done: {}", timeline.output.path.display());
    Ok(())
}

fn print_timeline_summary(timeline: &ResolvedTimeline) {
    println!(
        "Output: {} ({}x{}, {} fps, fit={}, total={})",
        timeline.output.path.display(),
        timeline.output.width,
        timeline.output.height,
        timeline.output.fps_string(),
        timeline.output.fit.as_str(),
        timeline.total_duration.to_human(),
    );
    println!(
        "Encoding: video={} (pix_fmt={}), audio={} ({}Hz, {}ch, {})",
        timeline.output.video.codec,
        timeline.output.video.pixel_format,
        timeline.output.audio.codec,
        timeline.output.audio.sample_rate,
        timeline.output.audio.channels,
        timeline.output.audio.bitrate,
    );
    println!("Clips ({}):", timeline.clips.len());
    for (idx, clip) in timeline.clips.iter().enumerate() {
        let trans = match &clip.transition_out {
            Some(t) => format!(
                " -> {} ({})",
                t.kind.as_ffmpeg_str(),
                t.duration.to_ffmpeg_seconds()
            ),
            None => String::new(),
        };
        println!(
            "  [{:>2}] {} ({}s){}",
            idx + 1,
            clip.summary_label(),
            clip.duration.to_ffmpeg_seconds(),
            trans
        );
    }
    if let Some(bgm) = &timeline.bgm {
        println!(
            "BGM: {} (volume={}, loop={}, start={}s, fade_in={}s, fade_out={}s)",
            bgm.path.display(),
            bgm.volume,
            bgm.r#loop,
            bgm.start.to_ffmpeg_seconds(),
            bgm.fade_in.to_ffmpeg_seconds(),
            bgm.fade_out.to_ffmpeg_seconds(),
        );
    }
}
