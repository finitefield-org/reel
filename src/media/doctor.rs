use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const REQUIRED_FILTERS: &[&str] = &[
    "scale",
    "pad",
    "crop",
    "setsar",
    "fps",
    "format",
    "setpts",
    "settb",
    "trim",
    "tpad",
    "atrim",
    "asetpts",
    "aformat",
    "anullsrc",
    "apad",
    "volume",
    "fade",
    "afade",
    "concat",
    "xfade",
    "acrossfade",
    "amix",
    "color",
];

pub const REQUIRED_ENCODERS: &[&str] = &["libx264", "aac"];

/// CLI flag used by FFmpeg to load a filter graph from a file.
/// FFmpeg 7+ supports `-/filter_complex <file>`, and FFmpeg 9.1 removed `-filter_complex_script`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterComplexFlag {
    SlashFilterComplex,
    LegacyScript,
}

impl FilterComplexFlag {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SlashFilterComplex => "-/filter_complex",
            Self::LegacyScript => "-filter_complex_script",
        }
    }
}

#[derive(Debug)]
pub struct ToolStatus {
    pub path: PathBuf,
    pub version_line: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug)]
pub struct DoctorReport {
    pub ffmpeg: ToolStatus,
    pub ffprobe: ToolStatus,
    pub filter_complex_flag: FilterComplexFlag,
    pub missing_filters: Vec<String>,
    pub missing_encoders: Vec<String>,
}

impl DoctorReport {
    pub fn is_healthy(&self) -> bool {
        self.ffmpeg.error.is_none()
            && self.ffprobe.error.is_none()
            && self.missing_filters.is_empty()
            && self.missing_encoders.is_empty()
    }
}

pub fn run_doctor(ffmpeg_path: &Path, ffprobe_path: &Path) -> DoctorReport {
    let ffmpeg = check_tool_version(ffmpeg_path);
    let ffprobe = check_tool_version(ffprobe_path);

    let filter_complex_flag = ffmpeg
        .version_line
        .as_deref()
        .map(|v| choose_flag_from_version(v, ffmpeg_path))
        .unwrap_or(FilterComplexFlag::SlashFilterComplex);

    let (missing_filters, missing_encoders) = if ffmpeg.error.is_none() {
        let filters = query_names(ffmpeg_path, &["-hide_banner", "-filters"]);
        let encoders = query_names(ffmpeg_path, &["-hide_banner", "-encoders"]);
        let mf = REQUIRED_FILTERS
            .iter()
            .filter(|name| !filters.contains(**name))
            .map(|s| (*s).to_string())
            .collect();
        let me = REQUIRED_ENCODERS
            .iter()
            .filter(|name| !encoders.contains(**name))
            .map(|s| (*s).to_string())
            .collect();
        (mf, me)
    } else {
        (
            REQUIRED_FILTERS.iter().map(|s| (*s).to_string()).collect(),
            REQUIRED_ENCODERS.iter().map(|s| (*s).to_string()).collect(),
        )
    };

    DoctorReport {
        ffmpeg,
        ffprobe,
        filter_complex_flag,
        missing_filters,
        missing_encoders,
    }
}

pub fn detect_filter_complex_flag(ffmpeg_path: &Path) -> FilterComplexFlag {
    let status = check_tool_version(ffmpeg_path);
    match status.version_line.as_deref() {
        Some(line) => choose_flag_from_version(line, ffmpeg_path),
        None => FilterComplexFlag::SlashFilterComplex,
    }
}

fn choose_flag_from_version(version_line: &str, ffmpeg_path: &Path) -> FilterComplexFlag {
    if let Some(major) = parse_ffmpeg_major_version(version_line) {
        return if major >= 7 {
            FilterComplexFlag::SlashFilterComplex
        } else {
            FilterComplexFlag::LegacyScript
        };
    }

    // Fallback for git snapshot versions like `ffmpeg version N-118000-...`.
    if let Ok(output) = Command::new(ffmpeg_path)
        .args(["-hide_banner", "-h", "full"])
        .output()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.contains("-filter_complex_script") {
            return FilterComplexFlag::LegacyScript;
        }
    }
    FilterComplexFlag::SlashFilterComplex
}

fn parse_ffmpeg_major_version(version_line: &str) -> Option<u32> {
    let rest = version_line.strip_prefix("ffmpeg version ")?;
    let token = rest.split_whitespace().next()?;
    let trimmed = token.strip_prefix('n').unwrap_or(token);
    let major_str = trimmed.split('.').next()?;
    if major_str.is_empty() || !major_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    major_str.parse::<u32>().ok()
}

fn check_tool_version(path: &Path) -> ToolStatus {
    match Command::new(path).arg("-version").output() {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            let first = text.lines().next().map(|s| s.trim().to_string());
            ToolStatus {
                path: path.to_path_buf(),
                version_line: first,
                error: None,
            }
        }
        Ok(out) => ToolStatus {
            path: path.to_path_buf(),
            version_line: None,
            error: Some(format!("exited with status {}", out.status)),
        },
        Err(err) => ToolStatus {
            path: path.to_path_buf(),
            version_line: None,
            error: Some(err.to_string()),
        },
    }
}

fn query_names(ffmpeg_path: &Path, args: &[&str]) -> HashSet<String> {
    let Ok(output) = Command::new(ffmpeg_path).args(args).output() else {
        return HashSet::new();
    };
    parse_component_names(&String::from_utf8_lossy(&output.stdout))
}

fn parse_component_names(text: &str) -> HashSet<String> {
    // Older FFmpeg filter lists omit the divider after the flag legend.
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let flags = fields.next()?;
            let name = fields.next()?;
            (name != "=" && flags.bytes().all(|b| b == b'.' || b.is_ascii_uppercase()))
                .then(|| name.to_owned())
        })
        .collect()
}

pub fn print_doctor_report(report: &DoctorReport) {
    print_tool_status("ffmpeg", &report.ffmpeg);
    println!(
        "  filter graph flag: {}",
        report.filter_complex_flag.as_str()
    );
    print_tool_status("ffprobe", &report.ffprobe);

    if report.missing_filters.is_empty() {
        println!(
            "[OK] required filters ({}/{})",
            REQUIRED_FILTERS.len(),
            REQUIRED_FILTERS.len()
        );
    } else {
        println!(
            "[MISSING] required filters: {}",
            report.missing_filters.join(", ")
        );
    }

    if report.missing_encoders.is_empty() {
        println!(
            "[OK] required encoders ({}/{})",
            REQUIRED_ENCODERS.len(),
            REQUIRED_ENCODERS.len()
        );
    } else {
        println!(
            "[MISSING] required encoders: {}",
            report.missing_encoders.join(", ")
        );
    }
}

fn print_tool_status(label: &str, status: &ToolStatus) {
    match (&status.version_line, &status.error) {
        (Some(ver), None) => println!("[OK] {label}: {} ({ver})", status.path.display()),
        (_, Some(err)) => println!("[ERROR] {label}: {} ({err})", status.path.display()),
        (None, None) => println!("[OK] {label}: {}", status.path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_filters_and_encoders_with_or_without_a_divider() {
        let filters = "Filters:\r\n T.. = Timeline support\r\n ... scale V->V Scale\r\n";
        let encoders = "Encoders:\n V..... = Video\n ------\n V....D libx264 H.264\n";
        assert_eq!(
            parse_component_names(filters),
            HashSet::from(["scale".into()])
        );
        assert_eq!(
            parse_component_names(encoders),
            HashSet::from(["libx264".into()])
        );
    }

    #[test]
    fn parses_major_version() {
        assert_eq!(
            parse_ffmpeg_major_version("ffmpeg version 9.1 Copyright (c) 2000-2026"),
            Some(9)
        );
        assert_eq!(
            parse_ffmpeg_major_version("ffmpeg version n6.1.2 built with gcc"),
            Some(6)
        );
        assert_eq!(
            parse_ffmpeg_major_version("ffmpeg version N-118000-gabcdef"),
            None
        );
    }
}
