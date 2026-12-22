use std::fs;
use std::path::{Path, PathBuf};

use crate::error::ReelError;
use crate::scenario::schema::{ClipConfig, Scenario};

/// Resolve scenario-relative paths, applying media_root to video and image clips.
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
    // Some Windows editors write a UTF-8 byte order mark.
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut scenario: Scenario =
        toml::from_str(content).map_err(|err| ReelError::ScenarioParse {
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

    if let Some(root) = &mut scenario.media_root {
        *root = resolve_one(root, base_dir);
    }
    let clip_dir = scenario.media_root.as_deref().unwrap_or(base_dir);
    for clip in &mut scenario.clips {
        match clip {
            ClipConfig::Image(c) => c.path = resolve_one(&c.path, clip_dir),
            ClipConfig::Video(c) => c.path = resolve_one(&c.path, clip_dir),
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
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let external = base.join("external clip.mp4");
        let toml = format!(
            r#"
version = 1

[output]
path = "out/result.mp4"

[[clips]]
type = "image"
path = "./img/open.png"
duration = 3

[[clips]]
type = "video"
path = '{}'
duration = "5s"

[bgm]
path = "audio/bgm.mp3"
"#,
            external.display()
        );
        let s = parse_scenario_str(&toml, &base.join("s.toml"), base).unwrap();
        assert_eq!(s.output.path.unwrap(), base.join("out/result.mp4"));
        match &s.clips[0] {
            ClipConfig::Image(c) => assert_eq!(c.path, base.join("./img/open.png")),
            _ => panic!("expected image"),
        }
        match &s.clips[1] {
            ClipConfig::Video(c) => assert_eq!(c.path, external),
            _ => panic!("expected video"),
        }
        assert_eq!(s.bgm.unwrap().path, base.join("audio/bgm.mp3"));
    }

    #[test]
    fn media_root_only_affects_relative_video_and_image_paths() {
        let dir = std::env::current_dir().unwrap();
        let external = dir.join("external.png");
        for root in [PathBuf::from("素材"), dir.join("library")] {
            let toml = format!(
                r#"
version = 1
media_root = '{}'
[output]
path = "out.mp4"
[[clips]]
type = "video"
path = "a.mp4"
[[clips]]
type = "image"
path = "titles/05.png"
duration = 2
[[clips]]
type = "image"
path = '{}'
duration = 1
[bgm]
path = "music.mp3"
"#,
                root.display(),
                external.display()
            );
            let s = parse_scenario_str(&toml, &dir.join("test.toml"), &dir).unwrap();
            let base = dir.join(root);
            assert!(matches!(&s.clips[0], ClipConfig::Video(c) if c.path == base.join("a.mp4")));
            assert!(
                matches!(&s.clips[1], ClipConfig::Image(c) if c.path == base.join("titles/05.png"))
            );
            assert!(matches!(&s.clips[2], ClipConfig::Image(c) if c.path == external));
            assert_eq!(s.output.path.unwrap(), dir.join("out.mp4"));
            assert_eq!(s.bgm.unwrap().path, dir.join("music.mp3"));
        }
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
