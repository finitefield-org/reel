use std::path::PathBuf;

use thiserror::Error;

/// Exit codes defined in the design specification.
pub mod exit_code {
    pub const SUCCESS: i32 = 0;
    pub const RUNTIME_ERROR: i32 = 1;
    pub const INPUT_ERROR: i32 = 2;
    pub const ENV_ERROR: i32 = 3;
    pub const INTERRUPTED: i32 = 130;
}

#[derive(Debug, Error)]
pub enum ReelError {
    #[error("failed to read scenario file '{path}': {source}")]
    ScenarioRead {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse TOML scenario '{path}': {message}")]
    ScenarioParse { path: PathBuf, message: String },

    #[error("validation failed with {count} error(s):\n{details}", count = .0.len(), details = format_validation_errors(.0))]
    Validation(Vec<String>),

    #[error("file already exists: '{path}' (pass --overwrite / -y to replace it)")]
    OutputExists { path: PathBuf },

    #[error("file already exists: '{path}' (pass --force to replace it)")]
    FileExists { path: PathBuf },

    #[error("environment error: {0}")]
    Environment(String),

    #[error("ffprobe failed for '{path}': {message}")]
    ProbeFailed { path: PathBuf, message: String },

    #[error("ffmpeg execution failed (exit code {code:?}): {message}")]
    FfmpegFailed { code: Option<i32>, message: String },

    #[error("I/O error ({context}): {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },

    #[error("interrupted by signal")]
    Interrupted,
}

impl ReelError {
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::ScenarioRead { .. }
            | Self::ScenarioParse { .. }
            | Self::Validation(_)
            | Self::OutputExists { .. }
            | Self::FileExists { .. } => exit_code::INPUT_ERROR,
            Self::Environment(_) => exit_code::ENV_ERROR,
            Self::Interrupted => exit_code::INTERRUPTED,
            Self::ProbeFailed { .. } | Self::FfmpegFailed { .. } | Self::Io { .. } => {
                exit_code::RUNTIME_ERROR
            }
        }
    }
}

fn format_validation_errors(errors: &[String]) -> String {
    errors
        .iter()
        .enumerate()
        .map(|(i, msg)| format!("  {}. {msg}", i + 1))
        .collect::<Vec<_>>()
        .join("\n")
}
