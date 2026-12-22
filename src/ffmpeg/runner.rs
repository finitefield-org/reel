use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tracing::debug;

use crate::error::ReelError;
use crate::ffmpeg::planner::FfmpegPlan;
use crate::ffmpeg::progress::ProgressState;
use crate::ui::progress_bar::RenderProgressBar;

#[derive(Debug, Clone, Copy)]
pub struct RunOptions {
    pub show_progress: bool,
    pub verbose: bool,
}

static INTERRUPTED: OnceLock<Arc<AtomicBool>> = OnceLock::new();

pub(super) fn interrupted_flag() -> Arc<AtomicBool> {
    INTERRUPTED
        .get_or_init(|| {
            let flag = Arc::new(AtomicBool::new(false));
            let handler_flag = Arc::clone(&flag);
            let _ = ctrlc::set_handler(move || {
                handler_flag.store(true, Ordering::SeqCst);
            });
            flag
        })
        .clone()
}

struct TempOutputGuard {
    temp_path: PathBuf,
    final_path: PathBuf,
    committed: bool,
}

impl TempOutputGuard {
    fn new(final_path: &Path) -> Self {
        let parent = match final_path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        let stem = final_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");
        let ext = final_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("mp4");
        let pid = std::process::id();
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_name = format!(".{stem}.{pid}.{nonce}.reel-tmp.{ext}");
        Self {
            temp_path: parent.join(temp_name),
            final_path: final_path.to_path_buf(),
            committed: false,
        }
    }

    fn path(&self) -> &Path {
        &self.temp_path
    }

    fn commit(mut self) -> Result<(), ReelError> {
        fs::rename(&self.temp_path, &self.final_path).map_err(|source| ReelError::Io {
            context: format!(
                "moving temporary output '{}' to '{}'",
                self.temp_path.display(),
                self.final_path.display()
            ),
            source,
        })?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for TempOutputGuard {
    fn drop(&mut self) {
        if !self.committed && self.temp_path.exists() {
            let _ = fs::remove_file(&self.temp_path);
        }
    }
}

pub(super) fn filter_script(script: &str) -> Result<tempfile::TempPath, ReelError> {
    let mut script_file = tempfile::Builder::new()
        .prefix("reel-filter-")
        .suffix(".txt")
        .tempfile()
        .map_err(|source| ReelError::Io {
            context: "creating temporary filter script".to_string(),
            source,
        })?;
    script_file
        .write_all(script.as_bytes())
        .map_err(|source| ReelError::Io {
            context: "writing temporary filter script".to_string(),
            source,
        })?;
    script_file.flush().map_err(|source| ReelError::Io {
        context: "flushing temporary filter script".to_string(),
        source,
    })?;

    // Close the writer before FFmpeg opens the script on Windows.
    // TempPath keeps the file alive until the child exits.
    Ok(script_file.into_temp_path())
}

pub fn run_ffmpeg(plan: &FfmpegPlan, options: &RunOptions) -> Result<(), ReelError> {
    if !plan.overwrite && plan.output_path.exists() {
        return Err(ReelError::OutputExists {
            path: plan.output_path.clone(),
        });
    }

    if let Some(parent) = plan.output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| ReelError::Io {
            context: format!("creating output directory '{}'", parent.display()),
            source,
        })?;
    }

    let script_path = filter_script(&plan.filter_complex)?;
    let temp_output = TempOutputGuard::new(&plan.output_path);
    let global_args = [
        "-progress".into(),
        "pipe:1".into(),
        "-nostats".into(),
        "-loglevel".into(),
        if options.verbose { "info" } else { "error" }.into(),
    ];
    let args = plan.build_args(&script_path, temp_output.path(), &global_args);

    debug!(command = %plan.display_command(), "executing ffmpeg");
    debug!(filter_complex = %plan.filter_complex, "filter graph script");

    let interrupted = interrupted_flag();
    interrupted.store(false, Ordering::SeqCst);

    let mut child = Command::new(&plan.executable)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                ReelError::Environment(format!(
                    "ffmpeg executable '{}' not found in PATH",
                    plan.executable.display()
                ))
            } else {
                ReelError::FfmpegFailed {
                    code: None,
                    message: err.to_string(),
                }
            }
        })?;

    let stdout = child.stdout.take().expect("stdout piped");
    let stderr = child.stderr.take().expect("stderr piped");

    let progress_bar = options
        .show_progress
        .then(|| RenderProgressBar::new(plan.total_duration));
    let total_us = plan.total_duration.as_micros();

    let stdout_thread = thread::spawn(move || {
        let reader = BufReader::new(stdout);
        let mut state = ProgressState::default();
        for line in reader.lines().map_while(Result::ok) {
            if state.apply_line(&line)
                && let Some(bar) = &progress_bar
            {
                let pos = state.out_time.as_micros().min(total_us);
                bar.update(pos, state.speed.as_deref());
            }
        }
        progress_bar
    });

    let stderr_thread = thread::spawn(move || {
        let reader = BufReader::new(stderr);
        let mut lines = Vec::new();
        for line in reader.lines().map_while(Result::ok) {
            lines.push(line);
        }
        lines.join("\n")
    });

    let status = loop {
        if interrupted.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            if let Ok(Some(bar)) = stdout_thread.join() {
                bar.abandon();
            }
            let _ = stderr_thread.join();
            return Err(ReelError::Interrupted);
        }

        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(source) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Ok(Some(bar)) = stdout_thread.join() {
                    bar.abandon();
                }
                let _ = stderr_thread.join();
                return Err(ReelError::Io {
                    context: "waiting for ffmpeg process".to_string(),
                    source,
                });
            }
        }
    };

    let progress_bar = stdout_thread.join().unwrap_or(None);
    let stderr_text = stderr_thread.join().unwrap_or_default();

    if !status.success() {
        if let Some(bar) = progress_bar {
            bar.abandon();
        }
        let message = if stderr_text.trim().is_empty() {
            format!("command failed: {}", plan.display_command())
        } else {
            format!("{}\ncommand: {}", stderr_text.trim(), plan.display_command())
        };
        return Err(ReelError::FfmpegFailed {
            code: status.code(),
            message,
        });
    }

    if let Some(bar) = progress_bar {
        bar.finish();
    }

    temp_output.commit()?;
    Ok(())
}
