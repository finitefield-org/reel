use std::fs;
use std::path::{Path, PathBuf};

use crate::error::ReelError;
use crate::scenario::schema::{ClipConfig, Scenario};

/// Loads a TOML scenario file and resolves all relative asset/output paths
/// against the scenario file's parent directory.
pub fn load_scenario(path: &Path) -> Result<Scenario, ReelError> {
    let content = fs::read_to_string(path).map_err(|source| ReelError::ScenarioRead {
        path: path.to_path_buf(),
        source,
    })?;
    let base_dir = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    parse_scenario_str(&content, path, base_dir)
}

pub fn parse_scenario_str(
    content: &str,
    source_path: &Path,
    base_dir: &Path,
) -> Result<Scenario, ReelError> {
    let mut scenario: Scenario = toml::from_str(content).map_err(|err| ReelError::ScenarioParse {
        path: source_path.to_path_buf(),
        message: err.to_string(),
    })?;
    resolve_relative_paths(&mut scenario, base_dir);
    Ok(scenario)
}

fn resolve_relative_paths(scenario: &mut Scenario, base_dir: &Path) {
    if let Some(output_path) = scenario.output.path.as_mut() {
        *output_path = resolve_one(output_path, base_dir);
    }

    for clip in &mut scenario.clips {
        match clip {
            ClipConfig::Image(c) => c.path = resolve_one(&c.path, base_dir),
            ClipConfig::Video(c) => c.path = resolve_one(&c.path, base_dir),
            ClipConfig::Color(_) => {}
        }
    }

    if let Some(bgm) = scenario.bgm.as_mut() {
        bgm.path = resolve_one(&bgm.path, base_dir);
    }
}

fn resolve_one(path: &Path, base_dir: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base_dir.join(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_paths_against_scenario_dir() {
        let toml = r#"
version = 1

[output]
path = "out/result.mp4"

[[clips]]
type = "image"
path = "./img/open.png"
duration = 3

[[clips]]
type = "video"
path = "/abs/clip.mp4"
duration = "5s"

[bgm]
path = "audio/bgm.mp3"
"#;
        let s = parse_scenario_str(toml, Path::new("/proj/s.toml"), Path::new("/proj")).unwrap();
        assert_eq!(s.output.path.unwrap(), PathBuf::from("/proj/out/result.mp4"));
        match &s.clips[0] {
            ClipConfig::Image(c) => assert_eq!(c.path, PathBuf::from("/proj/./img/open.png")),
            _ => panic!("expected image"),
        }
        match &s.clips[1] {
            ClipConfig::Video(c) => assert_eq!(c.path, PathBuf::from("/abs/clip.mp4")),
            _ => panic!("expected video"),
        }
        assert_eq!(s.bgm.unwrap().path, PathBuf::from("/proj/audio/bgm.mp3"));
    }

    #[test]
    fn rejects_unknown_fields() {
        let toml = r#"
version = 1
[output]
path = "out.mp4"
[[clips]]
type = "image"
path = "a.png"
duration = 3
unknown_opt = true
"#;
        assert!(parse_scenario_str(toml, Path::new("s.toml"), Path::new(".")).is_err());
    }
}
