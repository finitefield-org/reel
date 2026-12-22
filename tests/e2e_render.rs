use std::path::Path;
use std::process::Command;

use assert_cmd::cargo::cargo_bin_cmd;
use predicates::prelude::*;
use serde_json::Value;
use tempfile::tempdir;

fn run_ffmpeg_gen(args: &[&str]) {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .output()
        .expect("failed to execute ffmpeg");
    assert!(
        output.status.success(),
        "ffmpeg fixture generation failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn probe_json(path: &Path) -> Value {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .expect("failed to execute ffprobe");
    assert!(
        output.status.success(),
        "ffprobe failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("invalid ffprobe json")
}

#[test]
fn doctor_succeeds_in_local_environment() {
    cargo_bin_cmd!("reel")
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("[OK] ffmpeg:"))
        .stdout(predicate::str::contains("[OK] ffprobe:"))
        .stdout(predicate::str::contains("[OK] required filters"))
        .stdout(predicate::str::contains("[OK] required encoders"));
}

#[test]
fn init_creates_template_and_refuses_overwrite_without_force() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("my_scenario.toml");

    cargo_bin_cmd!("reel")
        .args(["init", target.to_str().unwrap()])
        .assert()
        .success();
    assert!(target.exists());

    cargo_bin_cmd!("reel")
        .args(["init", target.to_str().unwrap()])
        .assert()
        .code(2);

    cargo_bin_cmd!("reel")
        .args(["init", target.to_str().unwrap(), "--force"])
        .assert()
        .success();
}

#[test]
fn builds_mixed_clips_with_transitions_and_bgm_end_to_end() {
    let dir = tempdir().unwrap();
    let opening_png = dir.path().join("opening.png");
    let scene1_mp4 = dir.path().join("scene1.mp4");
    let silent_mp4 = dir.path().join("silent.mp4");
    let bgm_mp3 = dir.path().join("bgm.mp3");
    let out_mp4 = dir.path().join("out/result.mp4");

    // 1. Vertical image (to verify contain/cover scaling to 640x360)
    run_ffmpeg_gen(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=0x224488:s=360x640:d=1",
        "-frames:v",
        "1",
        opening_png.to_str().unwrap(),
    ]);

    // 2. Video with audio (3s, 320x240, 24fps, mono 44.1kHz -> normalized to 640x360, 30fps, stereo 48kHz)
    run_ffmpeg_gen(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=duration=3:size=320x240:rate=24",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:duration=3:sample_rate=44100",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-ac",
        "1",
        scene1_mp4.to_str().unwrap(),
    ]);

    // 3. Silent video (2s, no audio stream)
    run_ffmpeg_gen(&[
        "-f",
        "lavfi",
        "-i",
        "smptebars=duration=2:size=640x480:rate=30",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-an",
        silent_mp4.to_str().unwrap(),
    ]);

    // 4. Short BGM (2s -> looped across full timeline with start offset)
    run_ffmpeg_gen(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=220:duration=2:sample_rate=44100",
        "-c:a",
        "libmp3lame",
        bgm_mp3.to_str().unwrap(),
    ]);

    // Expected duration:
    // image(2.0) --[cut]--> video(2.0, trimmed from 0.5..2.5) --[fade 0.5]--> color(1.5) --[wipeleft 0.5]--> silent(1.5)
    // = 2.0 + 2.0 - 0.5 + 1.5 - 0.5 + 1.5 = 6.0s
    let scenario_path = dir.path().join("scenario.toml");
    let scenario_toml = r##"
version = 1

[output]
path = "out/result.mp4"
width = 640
height = 360
fps = 30
fit = "contain"
background = "#101010"

[output.video]
preset = "veryfast"
crf = 28

[[clips]]
type = "image"
path = "opening.png"
duration = 2.0
fit = "cover"
fade_in = 0.3

[[clips]]
type = "video"
path = "scene1.mp4"
start = 0.5
end = 2.5
volume = 0.8
transition_out = { type = "fade", duration = 0.5 }

[[clips]]
type = "color"
color = "#112233"
duration = 1.5
transition_out = { type = "wipeleft", duration = 0.5 }

[[clips]]
type = "video"
path = "silent.mp4"
duration = 1.5
fade_out = 0.3

[bgm]
path = "bgm.mp3"
volume = 0.2
loop = true
start = 0.2
fade_in = 0.5
fade_out = 0.5
"##;
    std::fs::write(&scenario_path, scenario_toml).unwrap();

    // validate
    cargo_bin_cmd!("reel")
        .args(["validate", scenario_path.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("total=00:00:06.000"))
        .stdout(predicate::str::contains("Scenario is valid."));

    // dry-run
    cargo_bin_cmd!("reel")
        .args(["build", scenario_path.to_str().unwrap(), "--dry-run"])
        .assert()
        .success()
        .stdout(predicate::str::contains("concat=n=2:v=1:a=1"))
        .stdout(predicate::str::contains("xfade=transition=fade"))
        .stdout(predicate::str::contains("xfade=transition=wipeleft"))
        .stdout(predicate::str::contains("normalize=0"));

    // Preview includes the incoming transition and the mixed audio.
    let preview = cargo_bin_cmd!("reel")
        .arg("preview")
        .arg(&scenario_path)
        .args(["--clip", "3", "--duration", "0.5", "--stdout"])
        .assert()
        .success()
        .stderr(predicate::str::contains("00:00:03.500"));
    assert!(!out_mp4.exists());
    let stream = dir.path().join("preview.nut");
    std::fs::write(&stream, &preview.get_output().stdout).unwrap();
    let info = probe_json(&stream);
    assert_eq!(info["streams"][0]["codec_name"], "rawvideo");
    assert_eq!(info["streams"][1]["codec_name"], "pcm_s16le");
    assert_eq!(info["streams"][0]["width"], 640);

    // build
    cargo_bin_cmd!("reel")
        .args(["build", scenario_path.to_str().unwrap(), "--no-progress"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Done:"));

    assert!(out_mp4.exists());

    // Refuse overwrite without -y
    cargo_bin_cmd!("reel")
        .args(["build", scenario_path.to_str().unwrap(), "--no-progress"])
        .assert()
        .code(2);

    // Validate and dry-run still work when output already exists
    cargo_bin_cmd!("reel")
        .args(["validate", scenario_path.to_str().unwrap()])
        .assert()
        .success();
    cargo_bin_cmd!("reel")
        .args(["build", scenario_path.to_str().unwrap(), "--dry-run"])
        .assert()
        .success();

    // Probe final output
    let info = probe_json(&out_mp4);
    let streams = info["streams"].as_array().unwrap();
    let v = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .expect("video stream missing");
    let a = streams
        .iter()
        .find(|s| s["codec_type"] == "audio")
        .expect("audio stream missing");

    assert_eq!(v["codec_name"], "h264");
    assert_eq!(v["profile"], "High");
    assert_eq!(v["pix_fmt"], "yuv420p");
    assert_eq!(v["width"], 640);
    assert_eq!(v["height"], 360);
    assert_eq!(v["r_frame_rate"], "30/1");

    assert_eq!(a["codec_name"], "aac");
    assert_eq!(a["sample_rate"], "48000");
    assert_eq!(a["channels"], 2);

    let duration: f64 = info["format"]["duration"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        (duration - 6.0).abs() < 0.15,
        "expected duration ~6.0s, got {duration:.3}s"
    );
}

#[test]
fn join_seeks_and_concatenates_ranges_in_argument_order() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("two colors.mp4");
    run_ffmpeg_gen(&[
        "-f",
        "lavfi",
        "-i",
        "color=red:s=160x90:r=30:d=1[r];color=blue:s=160x90:r=30:d=1[b];[r][b]concat=n=2",
        input.to_str().unwrap(),
    ]);
    cargo_bin_cmd!("reel")
        .current_dir(dir.path())
        .args([
            "join",
            "--clip",
            "two colors.mp4",
            "00:01.2",
            "1.7",
            "--clip",
            "two colors.mp4",
            "0.2",
            "0.7",
            "-o",
            "joined.mp4",
        ])
        .assert()
        .success();
    let out = dir.path().join("joined.mp4");
    let duration = probe_json(&out)["format"]["duration"]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap();
    assert!((duration - 1.0).abs() < 0.05);
    let frames = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(out)
        .args([
            "-vf",
            "fps=2,scale=1:1",
            "-pix_fmt",
            "rgb24",
            "-f",
            "rawvideo",
            "-",
        ])
        .output()
        .unwrap();
    assert!(frames.status.success());
    assert!(matches!(
        frames.stdout.as_slice(),
        [0..=30, _, 200..=255, 200..=255, _, 0..=30]
    ));
    cargo_bin_cmd!("reel")
        .current_dir(dir.path())
        .args([
            "join",
            "--clip",
            "two colors.mp4",
            "1",
            "0.5",
            "-o",
            "bad.mp4",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("must be greater than start"));
}

#[test]
fn join_template_builds_relative_to_config_directory() {
    let dir = tempdir().unwrap();
    let config = dir.path().join("動画 project/join.toml");
    cargo_bin_cmd!("reel")
        .args(["init", "--join"])
        .arg(&config)
        .assert()
        .success();
    let project = config.parent().unwrap();
    let media = project.join("素材 files");
    std::fs::create_dir(&media).unwrap();
    for name in ["video1.mp4", "video2.mp4"] {
        run_ffmpeg_gen(&[
            "-f",
            "lavfi",
            "-i",
            "color=s=160x90:r=30:d=16",
            media.join(name).to_str().unwrap(),
        ]);
    }
    let template = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        format!(
            "\u{feff}{}",
            template.replace(
                "[output]",
                "media_root = '素材 files'\n[output]\nwidth = 160\nheight = 90"
            )
        ),
    )
    .unwrap();
    cargo_bin_cmd!("reel")
        .arg("build")
        .arg(&config)
        .assert()
        .success();
    cargo_bin_cmd!("reel")
        .args(["build", "-y"])
        .arg(&config)
        .assert()
        .success();
    let info = probe_json(&project.join("joined.mp4"));
    let duration = info["format"]["duration"]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap();
    assert!((duration - 16.0).abs() < 0.05);
}

#[test]
fn offline_mode_does_not_fetch_missing_tools() {
    let dir = tempdir().unwrap();
    let cache = dir.path().join("cache");
    cargo_bin_cmd!("reel")
        .env("PATH", dir.path())
        .env("REEL_CACHE_DIR", &cache)
        .env("REEL_OFFLINE", "1")
        .arg("doctor")
        .assert()
        .code(3)
        .stderr(
            predicate::str::contains("REEL_OFFLINE")
                .or(predicate::str::contains("no automatic download")),
        );
    cargo_bin_cmd!("reel")
        .env("PATH", dir.path())
        .env("REEL_OFFLINE", "1")
        .arg("init")
        .arg(dir.path().join("show.toml"))
        .assert()
        .success();
}

#[test]
fn preview_seeks_across_a_cut_without_touching_the_output() {
    let dir = tempdir().unwrap();
    let config = dir.path().join("show.toml");
    let output = dir.path().join("existing.mp4");
    std::fs::write(&output, b"keep this file").unwrap();
    std::fs::write(
        &config,
        r##"
version = 1
[output]
path = "existing.mp4"
width = 160
height = 90
fps = 10
[[clips]]
type = "color"
color = "#000000"
duration = 120
[[clips]]
type = "color"
color = "#ff0000"
duration = 60
[[clips]]
type = "color"
color = "#0000ff"
duration = 10
"##,
    )
    .unwrap();
    let preview = cargo_bin_cmd!("reel")
        .arg("preview")
        .arg(&config)
        .args(["--start", "02:59.5", "--duration", "1", "--stdout"])
        .assert()
        .success();
    let stream = dir.path().join("test.nut");
    std::fs::write(&stream, &preview.get_output().stdout).unwrap();
    let frames = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&stream)
        .args([
            "-an",
            "-vf",
            "scale=1:1",
            "-pix_fmt",
            "rgb24",
            "-f",
            "rawvideo",
            "-",
        ])
        .output()
        .unwrap();
    assert!(frames.status.success());
    assert_eq!(frames.stdout.len(), 10 * 3);
    for (i, pixel) in frames.stdout.chunks_exact(3).enumerate() {
        assert!(if i < 5 {
            pixel[0] > 200
        } else {
            pixel[2] > 200
        });
    }
    for args in [["--clip", "4"], ["--start", "03:10"], ["--duration", "0"]] {
        cargo_bin_cmd!("reel")
            .arg("preview")
            .arg(&config)
            .args(args)
            .assert()
            .code(2);
    }
    cargo_bin_cmd!("reel")
        .arg("preview")
        .arg(&config)
        .arg("--ffplay")
        .arg(dir.path().join("missing-player"))
        .assert()
        .code(3)
        .stderr(predicate::str::contains("cannot start"));
    assert_eq!(std::fs::read(&output).unwrap(), b"keep this file");
}

#[test]
fn preview_falls_back_to_ffplay_if_window_creation_fails() {
    use reel::media::tools::resolve_tool_path;
    let dir = tempdir().unwrap();
    let config = dir.path().join("preview.toml");
    std::fs::write(
        &config,
        r##"
version = 1
[output]
width = 160
height = 90
[[clips]]
type = "color"
color = "#123456"
duration = 0.2
"##,
    )
    .unwrap();
    let mut cmd = cargo_bin_cmd!("reel");
    cmd.env("SDL_VIDEODRIVER", "invalid")
        .env("PATH", dir.path())
        .env("REEL_CACHE_DIR", dir.path().join("cache"))
        .env("REEL_OFFLINE", "1")
        .arg("preview")
        .arg(config)
        .arg("--ffmpeg")
        .arg(resolve_tool_path(None, "ffmpeg").unwrap())
        .arg("--ffprobe")
        .arg(resolve_tool_path(None, "ffprobe").unwrap());
    cmd.assert()
        .code(3)
        .stderr(predicate::str::contains("ffplay"));
    cmd.arg("--stdout")
        .assert()
        .success()
        .stderr(predicate::str::contains("ffplay").not());
}

#[cfg(unix)]
#[test]
fn windowed_preview_serves_seeks_in_both_directions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let config = dir.path().join("show.toml");
    std::fs::write(
        &config,
        r##"
version = 1
[output]
width = 160
height = 90
fps = 30
[[clips]]
type = "color"
color = "#ff0000"
duration = 120
[[clips]]
type = "color"
color = "#0000ff"
duration = 60
"##,
    )
    .unwrap();
    let player = dir.path().join("player");
    // Request the final partial segment, then jump back across the cut.
    std::fs::write(
        &player,
        r#"#!/bin/sh
set -eu
for url in "$@"; do :; done
for n in 2 0; do
    ffmpeg -nostdin -v error -i "${url%/*}/$n.ts" -frames:v 1 -pix_fmt rgb24 -f rawvideo "$n.rgb"
done
"#,
    )
    .unwrap();
    std::fs::set_permissions(&player, std::fs::Permissions::from_mode(0o755)).unwrap();
    cargo_bin_cmd!("reel")
        .current_dir(dir.path())
        .arg("preview")
        .arg(config)
        .args(["--start", "116", "--duration", "4.5", "--ffplay"])
        .arg(player)
        .timeout(std::time::Duration::from_secs(30))
        .assert()
        .success();
    let late = std::fs::read(dir.path().join("2.rgb")).unwrap();
    let early = std::fs::read(dir.path().join("0.rgb")).unwrap();
    assert_eq!(early.len(), 160 * (90 + 22) * 3);
    assert_eq!(early.len(), late.len());
    assert!(late[2] > 200 && early[0] > 200);
    // A join four seconds into a 4.5-second preview lies near x=141.
    let tick = (94 * 160 + 141) * 3;
    assert!(early[tick] > 140 && early[tick + 1] > 100);
    let track = (94 * 160 + 80) * 3;
    assert!(late[track + 1] > early[track + 1] + 60);
    let clock = 101 * 160 * 3;
    assert_ne!(&early[clock..], &late[clock..]);
}

#[test]
fn left_click_seeks_while_paused() {
    use clap::Parser;
    use reel::cli::{Cli, Command as Action};
    use reel::media::{probe::FfprobeProber, tools::resolve_tool_path};
    use sdl2::{
        event::Event,
        keyboard::{Keycode, Mod},
        mouse::MouseButton,
    };
    use std::time::Duration;
    // Isolate SDL's process-wide drivers and keep a hard timeout on playback.
    if std::env::var_os("REEL_TEST_SDL_CLICK").is_none() {
        assert_cmd::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "left_click_seeks_while_paused"])
            .env("REEL_TEST_SDL_CLICK", "1")
            .env("SDL_VIDEODRIVER", "dummy")
            .env("SDL_AUDIODRIVER", "dummy")
            .timeout(Duration::from_secs(12))
            .assert()
            .success();
        return;
    }
    let dir = tempdir().unwrap();
    let path = dir.path().join("click.toml");
    std::fs::write(
        &path,
        r##"
version = 1
[output]
width = 320
height = 180
fps = 30
[[clips]]
type = "color"
color = "#224466"
duration = 32
"##,
    )
    .unwrap();
    let scenario = reel::scenario::loader::load_scenario(&path).unwrap();
    let timeline = reel::timeline::resolver::resolve_timeline(
        &scenario,
        Some(Path::new("pipe:1")),
        true,
        &FfprobeProber::new(resolve_tool_path(None, "ffprobe").unwrap()),
    )
    .unwrap();
    let Action::Preview(args) =
        Cli::parse_from(["reel", "preview", path.to_str().unwrap()]).command
    else {
        unreachable!()
    };
    let sdl = sdl2::init().unwrap();
    let events = sdl.event().unwrap();
    let sender = events.event_sender();
    let input = std::thread::spawn(move || {
        let pause = || Event::KeyDown {
            timestamp: 0,
            window_id: 1,
            keycode: Some(Keycode::Space),
            scancode: None,
            keymod: Mod::NOMOD,
            repeat: false,
        };
        std::thread::sleep(Duration::from_millis(500));
        sender.push_event(pause()).unwrap();
        // 310/320 of 32s leaves one second of playback.
        sender
            .push_event(Event::MouseButtonDown {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mouse_btn: MouseButton::Left,
                clicks: 1,
                x: 310,
                y: 185,
            })
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        // Resume with the button below the seek track, not another seek.
        sender
            .push_event(Event::MouseButtonDown {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mouse_btn: MouseButton::Left,
                clicks: 1,
                x: 12,
                y: 195,
            })
            .unwrap();
    });
    let now = std::time::Instant::now();
    reel::ffmpeg::preview::play(timeline, &resolve_tool_path(None, "ffmpeg").unwrap(), &args)
        .unwrap();
    input.join().unwrap();
    assert!(now.elapsed() > Duration::from_millis(1500));
}
