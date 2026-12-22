# reel

**reel** is a command-line video editor for Windows, macOS, and Linux. It uses
FFmpeg to trim recordings, join clips, show still images, and mix background
music into a single MP4. It re-encodes the result, so your source clips can
have different resolutions, frame rates, and audio formats.

- [Install reel](#install-reel) if you already have a binary.
- [Build from source](#build-from-source) if you have a checkout or need a binary for your platform.
- [Test your installation](#first-render-without-source-files) with a two-second video.
- [Join video ranges](#join-video-ranges) for a one-off edit.
- [Preview a scenario](#preview-a-scenario) to check edits before rendering.
- [Write a scenario](#write-a-scenario) to save an edit, set the resolution, or add images and music.
- [Command reference](#command-reference) and [troubleshooting](#troubleshooting) cover automation and common errors.

## Install reel

Install the reel binary and run `reel doctor`. On Windows x64, macOS
(Apple Silicon and Intel), and Linux (ARM64 and x64), reel automatically
downloads missing **ffmpeg**, **ffprobe**, and **ffplay** executables as needed.
Rust is only needed to compile reel.

### Automatic FFmpeg setup

For each required program, reel checks the following locations in order.

1. An explicit `--ffmpeg`, `--ffprobe`, or `--ffplay` path. An invalid override is reported
   as an error and is never silently replaced.
2. An executable on PATH.
3. A verified copy in the current user's cache.

For ffmpeg and ffprobe, reel downloads missing executables over HTTPS from the
[ffmpeg-static b6.1.1 release](https://github.com/eugeneware/ffmpeg-static/releases/tag/b6.1.1)
and checks each SHA-256 against the [pinned checksums](src/media/b6.1.1.sha256)
before installing it in the cache. It checks cached binaries again before use.
The actual FFmpeg version varies by platform. The downloads are third-party
builds with their own licenses. For newer builds, install FFmpeg on PATH.

`doctor`, `preview`, `build`, and `join` can fetch ffmpeg and ffprobe, including during a dry run.
Only external playback in `preview` requests ffplay. See [preview player setup](#preview-player-setup).
`validate` only needs ffprobe. `init` and help commands require no download.
No administrator privileges or system PATH changes are needed for the cache.

| OS | Default cache directory |
| --- | --- |
| Windows | `%LOCALAPPDATA%\reel` |
| macOS | `~/Library/Caches/reel` |
| Linux | `$XDG_CACHE_HOME/reel` or `~/.cache/reel` |

Set `REEL_CACHE_DIR` to choose a writable cache directory. Run `reel doctor`
once while online to prepare ffmpeg and ffprobe. To cache ffplay as well,
run a short preview such as `reel preview show.toml --duration 1 --ffplay` while online.
Set `REEL_OFFLINE=1`
to prevent downloads. Unset the variable to allow them again.
On other platforms, install FFmpeg manually with the `libx264` and `aac`
encoders and optionally ffplay for external playback. The commands below for installing FFmpeg are optional on supported
platforms.

If you have a prebuilt archive, choose the one for your OS and CPU, then
extract it. The [platform workflow](.github/workflows/platforms.yml) also
uploads binaries as artifacts after successful builds. If you do not have
a binary, continue to [Build from source](#build-from-source).

### Windows (PowerShell)

1. Optional manual FFmpeg setup. If you use Chocolatey, run `choco install ffmpeg -y` in
   an administrator PowerShell window. For a manual installation, add the
   folder containing `ffmpeg.exe` and `ffprobe.exe` to your user `Path`.
2. Put `reel.exe` in a permanent folder such as `C:\Tools\reel`. Add that
   folder to your user `Path` to run `reel` from any directory.
3. Open a new PowerShell window and check reel and its dependencies.

```powershell
Get-Command reel
reel doctor
```

If you prefer to keep the executable in your project folder, open PowerShell
there and use `.\reel.exe` in place of `reel` throughout this guide.

```powershell
.\reel.exe doctor
.\reel.exe validate 'D:\Video Projects\show.toml'
.\reel.exe build 'D:\Video Projects\show.toml'
```

### macOS

Run these commands in the directory
containing the extracted `reel` binary.

```sh
# Optional manual installation: brew install ffmpeg
mkdir -p "$HOME/.local/bin"
install -m 755 ./reel "$HOME/.local/bin/reel"
export PATH="$HOME/.local/bin:$PATH"
reel doctor
```

To keep this directory on your PATH in future zsh sessions, add the
`export PATH` line to `~/.zshrc`.

### Linux (Debian or Ubuntu)

Extract the archive for your CPU. Use the x64 archive
for `x86_64` or the ARM64 archive for `aarch64`. Run `uname -m` to check.
The example assumes the x64 archive is in the current directory.

```sh
# Optional manual installation: sudo apt-get update && sudo apt-get install -y ffmpeg
tar -xzf reel-linux-x64.tar.gz
mkdir -p "$HOME/.local/bin"
install -m 755 ./reel "$HOME/.local/bin/reel"
export PATH="$HOME/.local/bin:$PATH"
reel doctor
```

Add the `export PATH` line to `~/.profile` if your login shell does not
already include that directory.

### Check the installation

`reel doctor` checks both executables, the required filters, and the default
encoders. Look for `[OK]` on each check. To use a specific FFmpeg installation
without changing PATH, pass both executable paths to each command that needs them.

```sh
reel doctor --ffmpeg /opt/ffmpeg/bin/ffmpeg --ffprobe /opt/ffmpeg/bin/ffprobe
reel build show.toml --ffmpeg /opt/ffmpeg/bin/ffmpeg --ffprobe /opt/ffmpeg/bin/ffprobe
```

## Build from source

Install Git, a stable Rust toolchain with Cargo and Rust 2024 edition support,
and a native linker. Use Xcode Command Line Tools on macOS, `build-essential`
on Debian or Ubuntu, or Visual Studio Build Tools with the C++ desktop
workload and a Windows SDK for the Windows MSVC toolchain. FFmpeg runs as
a separate process. You do not need FFmpeg development headers.

If you already have the source, open a terminal in the directory containing
`Cargo.toml`. Otherwise clone the repository first.

```sh
git clone https://github.com/finitefield-org/reel.git
cd reel
```

Build the optimized executable using the dependency versions in `Cargo.lock`.

Building the bundled SDL2 player requires CMake and a C compiler. On Debian or Ubuntu install `cmake build-essential libx11-dev libasound2-dev`.

```sh
rustc --version
cargo --version
cargo build --release --locked
```

| Platform | Run directly from the repository |
| --- | --- |
| Windows PowerShell | `.\target\release\reel.exe doctor` |
| macOS or Linux | `./target/release/reel doctor` |

To install the local checkout into Cargo's binary directory, run the
following commands from the repository root.

```sh
cargo install --path . --locked
reel --version
reel doctor
```

Cargo normally installs to `$HOME/.cargo/bin` on macOS and Linux or
`%USERPROFILE%\.cargo\bin` on Windows. Add that directory to PATH if needed.

### Run the tests

```sh
cargo test --locked --lib
cargo test --locked
```

The first command runs unit tests. The full suite also generates test media,
renders videos, and checks the results with ffprobe. It needs both FFmpeg
tools on PATH and an FFmpeg build that can encode the MP3 test fixture.
For development, `cargo run --locked -- doctor` runs the local debug build.

## First render without source files

To check that encoding works before editing your own footage, save this
as `test.toml` in an empty folder. It creates a two-second blue screen
with a silent audio track.

```toml
version = 1

[output]
path = "test.mp4"
width = 1280
height = 720

[[clips]]
type = "color"
color = "#1557B0"
duration = 2
```

```sh
reel validate test.toml
reel build test.toml
# Optional if ffprobe is on PATH
ffprobe -v error -show_entries stream=codec_name,width,height,duration test.mp4
```

Expect an H.264 video stream at 1280 × 720 and an AAC audio stream.

## Join video ranges

Use `join` when you know the start and end times of each excerpt. Run this
example in a folder containing `a.mp4` and `b.mp4`.

```sh
reel join --clip a.mp4 2 10.5 --clip b.mp4 00:01:00 00:01:05 -o final.mp4
```

The first excerpt lasts 8.5 seconds and the second lasts 5 seconds.
The result is a 13.5-second video. Each `--clip` takes a file, a start
time, and an **end time measured from the beginning of that file**.
Repeat a file to use multiple excerpts. The argument order determines
playback order. The output path is required.

```sh
reel join --clip "Talk 1.mp4" 00:10 00:30 --clip "Talk 1.mp4" 01:00 01:15 -o highlights.mp4 --dry-run
```

Remove `--dry-run` to render. Use a scenario for a custom resolution,
whole recordings, title cards, transitions, or background music.

## Preview a scenario

Run `reel preview show.toml` to watch the timeline with sound before
exporting. Playback starts in the built-in player. Click **Ⅱ** or **▶** below the left end of the seek bar or press **Space** to
pause or resume, **F** for full screen, and **Q** to quit. Closing the
window also stops the preview.

```sh
reel validate show.toml
reel preview show.toml
reel preview show.toml --start 00:00:05 --duration 6
reel preview show.toml --clip 2 --duration 15
```

- `--start` is a time on the assembled timeline. In the example below,
  starting at five seconds plays the last two seconds of the title card
  followed by the talk.
- `--clip` uses the one-based clip numbers printed by `reel validate`.
  It starts at the incoming transition, if any. Playback continues into
  subsequent clips. Choose either `--clip` or `--start`.
- `--duration` limits playback time. Omit it to play to the end.

The bar below the picture shows elapsed time and total duration for the selected preview range. Gold ticks mark the start of each new clip, including the start of a transition. **Left-click the bar** to seek, even while paused. The bar appears only in the preview window.

**Right-click** in the player to seek within the preview range. The left
edge is the beginning and the right edge is the end. Use **← / →** for
10 seconds or **↓ / ↑** for one minute backward or forward.

The built-in player restarts decoding at the selected position. A jump
may take a moment while FFmpeg prepares the destination. The preview
uses the build's clip ranges, image durations, scaling, transitions,
fades and audio mix. It leaves the output file untouched and works
without `output.path`. Check final quality and size after rendering.
The `--stdout` pipe remains forward-only.

### Preview player setup

Use `--ffplay` to select the external player. Reel also falls back to it if the built-in player cannot open. In ffplay, use **right-click** to seek. Only this mode uses a loopback stream and downloads ffplay if missing.

| Platform | Download | Approximate size |
| --- | --- | --- |
| macOS and Windows | [FFmpegBin 9.1](https://github.com/Tyrrrz/FFmpegBin/releases/tag/9.1) | 73–80 MB |
| Linux (glibc) | [BtbN FFmpeg 8.1](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-11-30-12-45) | 49–57 MB |

Reel verifies the archive, extracts only `ffplay` or `ffplay.exe`, then
verifies the executable against the [pinned SHA-256 checksums](src/media/ffplay.sha256).
The archive is discarded.
The player stays in the per-user cache for future previews. This does not
replace your installed FFmpeg tools or add ffplay to the system PATH.

Windowed playback needs a graphical desktop and working audio output.
To use a specific player binary, run
`reel preview show.toml --ffplay "/path/to/ffplay"`. On Windows, use a
path such as `--ffplay 'C:\Tools\ffmpeg\bin\ffplay.exe'`.

`--stdout` skips ffplay lookup and download entirely.
For another player that accepts NUT on standard input, use a binary pipe.
For example, with mpv in a POSIX shell, run the following command.

```sh
reel preview show.toml --stdout | mpv -
```

## Write a scenario

A scenario is a UTF-8 TOML file. You can write one directly or generate
a template. The templates contain example paths. Replace them with your
own filenames before validating.

```sh
reel init --join cuts.toml
reel init show.toml
```

The [video-only template](examples/join/scenario.toml) uses two excerpts.
The [mixed-media example](examples/basic/scenario.toml) includes images,
video, a solid color, transitions, and music. Running `reel init` without a
filename creates `scenario.toml`. Use `--force` only to replace an existing template.

### Example project at 1280 × 720

Arrange the files like this. The output directory is created during rendering.

```text
project/
├── show.toml
└── media/
    ├── titles/
    │   └── 01.png
    ├── talk.mp4
    └── interview.mp4
```

Save the following as `show.toml`. The example shows a title for seven seconds,
plays an excerpt from the talk, inserts the entire interview, and resumes
the talk at a later point. Use a talk recording at least 31 minutes and
38 seconds long, or adjust the timestamps to match your footage.

```toml
version = 1
media_root = "./media"

[output]
path = "out/show.mp4"
width = 1280
height = 720
fps = 30
fit = "contain"
background = "#000000"

[[clips]]
type = "image"
path = "titles/01.png"
duration = "7s"

[[clips]]
type = "video"
path = "talk.mp4"
start = "13:54"
end = "27:25"

[[clips]]
type = "video"
path = "interview.mp4"

[[clips]]
type = "video"
path = "talk.mp4"
start = "27:43"
end = "31:38"
```

From the `project` directory, check the clip order and total duration before
starting a long render.

```sh
reel validate show.toml
reel build show.toml --dry-run
reel build show.toml
```

Open `out/show.mp4` to review the result. To keep the original render and
write a second version, use `reel build show.toml -o out/revision.mp4`.
To replace the configured output, use `reel build show.toml -y`.

### How paths work

| Setting | Base for a relative path |
| --- | --- |
| `media_root` | Directory containing the TOML file |
| Image or video `path` | `media_root`, or the TOML directory if omitted |
| `output.path` and `bgm.path` | Directory containing the TOML file |
| CLI `-o` and `join --clip` filenames | Current working directory |

Place `media_root` **before** `[output]`. Absolute file paths are used
directly. For a portable project, keep the media folder beside the TOML
file and use forward slashes. Match filename capitalization exactly.

On Windows, either `media_root = "D:/Video Projects/media"` or
`media_root = 'D:\Video Projects\media'` works. Single quotes preserve
backslashes in TOML. Quote paths containing spaces on the command line.

### Times and clip types

Times accept numeric seconds (`2.5`) or strings such as `"500ms"`, `"7s"`,
`"13:54"`, and `"01:02:03.500"`. Use quotes for clock values in TOML.

| Clip type | Required fields | Timing |
| --- | --- | --- |
| `video` | `path` | Defaults to the entire file. Set `start`, `end`, or `start` plus `duration` to trim it. |
| `image` | `path`, `duration` | Holds the image for the specified time. |
| `color` | `color`, `duration` | Displays a solid `#RRGGBB` color. |

Each `[[clips]]` block adds one clip in playback order. Start times default
to zero. An end time must be later than the start and within the source.
Use either `end` or `duration` for a video. For example, `start = 10` with
`duration = 5` plays from second 10 to second 15.

Set `volume = 0.5` on a video to reduce the audio gain by half, or
`mute = true` to silence it. Images, solid colors, and videos without
an audio track contribute silence.

### Fades, transitions, and background music

To insert a two-second black card, place this block before the next clip.

```toml
[[clips]]
type = "color"
color = "#000000"
duration = 2
transition_out = { type = "fade", duration = 0.5 }
```

By default, adjacent clips use a hard cut. A transition overlaps the next
clip, so the example adds 1.5 seconds to the timeline. Other transition
names include `dissolve`, `wipeleft`, and `slideup`. Support depends on
your FFmpeg build. Leave `transition_out` off the last clip. Incoming and
outgoing overlaps together must be shorter than the clip.

Use `fade_in` and `fade_out` within a clip to fade its edges without changing
the timeline length. Their combined duration cannot exceed the clip length.

To mix music under the program, append this section to the scenario.
Create an `audio` folder beside `show.toml` and put `music.mp3` inside it.

```toml
[bgm]
path = "audio/music.mp3"
volume = 0.2
loop = true
start = 0
fade_in = 1
fade_out = 2
```

`start` selects an offset in the music file. Set `loop = false` to let the
music finish once. The default music gain is 0.3 and looping is enabled.

### Output settings

The default output is 1920 × 1080 at 30 fps. Use even dimensions with the
default `yuv420p` pixel format. Set `fit` in `[output]` or override it on
an individual image or video.

| Fit | Result |
| --- | --- |
| `contain` (default) | Keep the whole frame and fill unused space with the background color. |
| `cover` | Fill the frame and crop the excess. |
| `stretch` | Resize to the exact dimensions, which can change the aspect ratio. |

The following optional sections make the default encoding settings explicit.
Place them after the output settings and before the first `[[clips]]` block.

```toml
[output.video]
codec = "libx264"
profile = "high"
crf = 20
preset = "medium"
pixel_format = "yuv420p"

[output.audio]
codec = "aac"
bitrate = "192k"
sample_rate = 48000
channels = 2
```

For H.264, a lower CRF generally improves quality and increases file size.
To target a video bitrate instead, remove `crf` and set a value such as
`bitrate = "4M"` under `[output.video]`. MP4 output uses `+faststart`.

## Command reference

| Command | Purpose |
| --- | --- |
| `reel doctor` | Check FFmpeg, ffprobe, filters, and encoders. |
| `reel init [PATH] [--join] [--force]` | Create a scenario template. |
| `reel validate SCENARIO` | Probe inputs and print the timeline without encoding. |
| `reel preview SCENARIO` | Play the timeline or a selected range without exporting. |
| `reel build SCENARIO` | Render a TOML scenario. |
| `reel join --clip FILE START END -o OUTPUT` | Render one or more ranges directly. |

Use `reel --help` or `reel build --help` for the installed version's options.

| Option | Commands | Effect |
| --- | --- | --- |
| `-o, --output PATH` | build, validate, join | Override the scenario output or supply the required join output. |
| `-y, --overwrite` | build, join | Allow replacement of an existing output. |
| `--dry-run` | build, join | Print the timeline, filter graph, and FFmpeg command without encoding. |
| `--no-progress` | build, join | Disable the interactive progress bar for scripts and logs. |
| `-v, --verbose` | build, validate, join | Enable debug logging. |
| `--ffmpeg PATH`, `--ffprobe PATH` | doctor, build, preview, validate, join | Specify external tools. Validation uses only ffprobe. |

The dry-run command uses a placeholder for the temporary filter script.
It displays PowerShell quoting on Windows and shell quoting on macOS and
Linux. Use `reel build` to create the script and run the render.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Command not found | Reopen your terminal after changing PATH. Try `./reel` or `.\reel.exe` from the binary directory. |
| Automatic download fails | Check network access to GitHub, cache permissions, and `REEL_OFFLINE`. You can also install FFmpeg manually or pass explicit tool paths. |
| Missing encoder or filter | Run `reel doctor` and check which FFmpeg executable it uses. Install a build with the missing component. |
| File not found | Check `media_root`, filename case, and the directory containing the scenario. Run `reel validate` again. |
| Invalid clip range | Check that `end` is a source timestamp and that the excerpt fits within the file. |
| Output already exists | Choose a new name with `-o` or explicitly allow replacement with `-y`. |
| Render fails near completion | Check free space and write permissions in the output folder. Close applications locking the destination file. Retry with `-v`. |

During rendering, reel writes a temporary file beside the destination and
renames it after FFmpeg succeeds. Allow space for both the previous file
and the new render. Press Ctrl+C to interrupt a running render.

For scripts, exit codes are `0` for success, `1` for runtime errors, `2` for
input errors, `3` for environment errors, and `130` for an interrupted render.

See the [design document](docs/design.md) for implementation details in Japanese.

## License

Copyright 2026 [Finite Field, K.K.](https://finitefield.org/)

reel is licensed under the [Apache License, Version 2.0](LICENSE).
See [NOTICE](NOTICE) for attribution.
