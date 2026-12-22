use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "reel",
    version,
    about = "Build videos declaratively from TOML scenarios using ffmpeg"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Build a video from a scenario TOML file
    Build(BuildArgs),
    /// Play a scenario with audio without writing the output file
    ///
    /// Click the bar to seek, or right-click the picture. Left/Right skip 10 seconds,
    /// Down/Up skip one minute. Space pauses or resumes. Q quits.
    Preview(PreviewArgs),
    /// Join video ranges in order, using seconds or HH:MM:SS.mmm
    Join(JoinArgs),
    /// Validate a scenario file and its referenced media without encoding
    Validate(ValidateArgs),
    /// Generate a sample scenario.toml template
    Init(InitArgs),
    /// Diagnose ffmpeg / ffprobe environment and required capabilities
    Doctor(ToolArgs),
}

#[derive(Debug, clap::Args)]
pub struct ToolArgs {
    /// Explicit path to the ffmpeg executable
    #[arg(long, value_name = "PATH")]
    pub ffmpeg: Option<PathBuf>,

    /// Explicit path to the ffprobe executable
    #[arg(long, value_name = "PATH")]
    pub ffprobe: Option<PathBuf>,
}

#[derive(Debug, clap::Args)]
pub struct BuildArgs {
    /// Path to the TOML scenario file
    #[arg(value_name = "SCENARIO")]
    pub scenario: PathBuf,

    /// Output video path
    #[arg(short, long, value_name = "PATH")]
    pub output: Option<PathBuf>,

    #[command(flatten)]
    pub options: RenderOptions,
}

#[derive(Debug, clap::Args)]
pub struct JoinArgs {
    /// Repeat for each range. END is measured from the beginning of FILE.
    #[arg(long, required = true, num_args = 3, value_names = ["FILE", "START", "END"])]
    pub clip: Vec<String>,

    /// Output video path
    #[arg(short, long, value_name = "PATH")]
    pub output: PathBuf,

    #[command(flatten)]
    pub options: RenderOptions,
}

#[derive(Debug, clap::Args)]
pub struct RenderOptions {
    /// Overwrite the output file if it already exists
    #[arg(short = 'y', long)]
    pub overwrite: bool,

    /// Print the generated ffmpeg command and filter graph without running ffmpeg
    #[arg(long)]
    pub dry_run: bool,

    /// Enable verbose debug logging
    #[arg(short, long)]
    pub verbose: bool,

    /// Disable the interactive progress bar
    #[arg(long)]
    pub no_progress: bool,

    #[command(flatten)]
    pub tools: ToolArgs,
}

#[derive(Debug, clap::Args)]
pub struct ValidateArgs {
    /// Path to the TOML scenario file
    #[arg(value_name = "SCENARIO")]
    pub scenario: PathBuf,

    /// Override output video path from the scenario
    #[arg(short, long, value_name = "PATH")]
    pub output: Option<PathBuf>,

    /// Enable verbose debug logging
    #[arg(short, long)]
    pub verbose: bool,

    #[command(flatten)]
    pub tools: ToolArgs,
}

#[derive(Debug, clap::Args)]
pub struct InitArgs {
    /// Destination path for the generated scenario file
    #[arg(value_name = "PATH", default_value = "scenario.toml")]
    pub path: PathBuf,

    /// Generate a video-only template with start and end times
    #[arg(long)]
    pub join: bool,

    /// Overwrite the file if it already exists
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, clap::Args)]
pub struct PreviewArgs {
    /// Path to the TOML scenario file
    #[arg(value_name = "SCENARIO")]
    pub scenario: PathBuf,

    /// Start on the assembled timeline (seconds or HH:MM:SS.mmm)
    #[arg(long, conflicts_with = "clip")]
    pub start: Option<crate::scenario::duration::DurationUs>,

    /// Start at a clip number from validate, including its incoming transition
    #[arg(long)]
    pub clip: Option<std::num::NonZeroUsize>,

    /// Stop after this much playback (seconds or HH:MM:SS.mmm)
    #[arg(long)]
    pub duration: Option<crate::scenario::duration::DurationUs>,

    /// Use ffplay instead of the built-in player (right-click seeking only)
    #[arg(long, value_name = "PATH", conflicts_with = "stdout", num_args = 0..=1, default_missing_value = "auto")]
    pub ffplay: Option<PathBuf>,

    /// Send the NUT video/audio stream to stdout instead of opening a player
    #[arg(long)]
    pub stdout: bool,

    #[command(flatten)]
    pub tools: ToolArgs,
}
