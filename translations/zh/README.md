# reel

[English](../../README.md) · [日本語](../ja/README.md) · **简体中文**

**reel** 是一款适用于 Windows、macOS 和 Linux 的命令行视频编辑工具。它使用 FFmpeg 截取和拼接视频、插入静态图片、混合背景音乐，最终导出一个 MP4 文件。导出时会重新编码，因此可以混用分辨率、帧率和音频格式不同的素材。

- 已有可执行文件？请从[安装 reel](#安装-reel) 开始。
- 如果已有源码或需要为自己的平台生成可执行文件，请参阅[从源码构建](#从源码构建)。
- [首次导出示例视频](#首次导出示例视频)，用两秒的视频检查安装结果。
- 临时剪辑时，可以直接[按时间段拼接视频](#按时间段拼接视频)。
- 导出前可以[预览剪辑方案](#预览剪辑方案)，检查剪辑效果。
- 要保存编辑设置、指定分辨率、添加图片或音乐，请参阅[编写剪辑方案](#编写剪辑方案)。
- 有关自动化和常见错误，请参阅[命令参考](#命令参考)和[故障排查](#故障排查)。

## 安装 reel

安装 reel 可执行文件后，运行 `reel doctor`。在 Windows x64、macOS（Apple Silicon 和 Intel）及 Linux（ARM64 和 x64）上，reel 会根据需要自动下载缺少的 **ffmpeg**、**ffprobe** 和 **ffplay**。只有编译 reel 时才需要 Rust。

### 自动配置 FFmpeg

reel 会按以下顺序查找每个所需程序的可执行文件。

1. 通过 `--ffmpeg`、`--ffprobe` 或 `--ffplay` 明确指定的路径。如果路径无效，程序会报错，不会自行切换到其他文件。
2. PATH 中各目录下的可执行文件。
3. 当前用户缓存中已通过校验的可执行文件。

如果找不到 ffmpeg 或 ffprobe，reel 会通过 HTTPS 从 [ffmpeg-static b6.1.1](https://github.com/eugeneware/ffmpeg-static/releases/tag/b6.1.1) 下载缺少的程序。写入缓存之前，reel 会将每个文件的 SHA-256 与[预设校验值](../../src/media/b6.1.1.sha256)比对。每次使用缓存中的程序前也会重新校验。实际的 FFmpeg 版本因平台而异。这些程序由第三方构建，适用各自的许可证。如需更新的版本，请自行安装 FFmpeg 并将其添加到 PATH。

`doctor`、`preview`、`build` 和 `join` 会按需下载 ffmpeg 和 ffprobe，使用 `--dry-run` 试运行时也可能下载。只有在使用外部播放器预览时才会获取 ffplay，详见[预览播放器设置](#预览播放器设置)。`validate` 只需要 ffprobe。`init` 和查看帮助都不会触发下载。使用缓存无需管理员权限，也无需修改系统 PATH。

| 操作系统 | 默认缓存目录 |
| --- | --- |
| Windows | `%LOCALAPPDATA%\reel` |
| macOS | `~/Library/Caches/reel` |
| Linux | `$XDG_CACHE_HOME/reel` 或 `~/.cache/reel` |

设置 `REEL_CACHE_DIR` 可以指定可写的缓存目录。准备离线使用时，请先在联网状态下运行一次 `reel doctor`，获取 ffmpeg 和 ffprobe。要同时缓存 ffplay，请在联网时执行一次短暂预览，例如 `reel preview show.toml --duration 1 --ffplay`。设置 `REEL_OFFLINE=1` 可禁止下载，取消设置该环境变量即可恢复下载。在不支持自动下载的平台上，请手动安装带有 `libx264` 和 `aac` 编码器的 FFmpeg。如需外部播放器，还要安装 ffplay。支持自动下载的平台可以跳过以下手动安装 FFmpeg 的命令。

使用预编译的压缩包时，请选择与操作系统和 CPU 匹配的版本并解压。[跨平台工作流](../../.github/workflows/platforms.yml)也会在构建成功后上传可执行文件作为构建产物。如果没有可执行文件，请参阅[从源码构建](#从源码构建)。

### Windows (PowerShell)

1. 如需手动安装 FFmpeg，可用管理员权限打开 PowerShell，通过 Chocolatey 运行 `choco install ffmpeg -y`。如果是手动解压，请将包含 `ffmpeg.exe` 和 `ffprobe.exe` 的文件夹添加到用户环境变量 `Path`。
2. 将 `reel.exe` 放到固定目录，例如 `C:\Tools\reel`。把该目录添加到用户 `Path` 后，就能在任意目录运行 `reel`。
3. 打开新的 PowerShell 窗口，检查 reel 及其依赖程序。

```powershell
Get-Command reel
reel doctor
```

如果将可执行文件保存在项目文件夹中，请在该目录打开 PowerShell，并将本指南命令中的 `reel` 换成 `.\reel.exe`。

```powershell
.\reel.exe doctor
.\reel.exe validate 'D:\Video Projects\show.toml'
.\reel.exe build 'D:\Video Projects\show.toml'
```

### macOS

在解压出的 `reel` 可执行文件所在的目录中运行以下命令。

```sh
# 可选的手动安装命令  brew install ffmpeg
mkdir -p "$HOME/.local/bin"
install -m 755 ./reel "$HOME/.local/bin/reel"
export PATH="$HOME/.local/bin:$PATH"
reel doctor
```

要让以后的 zsh 会话也能在 PATH 中找到该目录，请将 `export PATH` 这一行添加到 `~/.zshrc`。

### Linux（Debian 或 Ubuntu）

运行 `uname -m` 查看 CPU 架构，然后解压对应的压缩包。`x86_64` 请选择 x64 版，`aarch64` 请选择 ARM64 版。以下示例假设 x64 压缩包位于当前目录。

```sh
# 可选的手动安装命令  sudo apt-get update && sudo apt-get install -y ffmpeg
tar -xzf reel-linux-x64.tar.gz
mkdir -p "$HOME/.local/bin"
install -m 755 ./reel "$HOME/.local/bin/reel"
export PATH="$HOME/.local/bin:$PATH"
reel doctor
```

如果登录 shell 的 PATH 尚未包含该目录，请将 `export PATH` 这一行添加到 `~/.profile`。

### 检查安装结果

`reel doctor` 会检查 ffmpeg、ffprobe、必需的滤镜和默认编码器。请确认每项检查都显示 `[OK]`。要在不修改 PATH 的情况下使用指定的 FFmpeg，请在每条需要这些工具的命令中传入两个可执行文件的路径。

```sh
reel doctor --ffmpeg /opt/ffmpeg/bin/ffmpeg --ffprobe /opt/ffmpeg/bin/ffprobe
reel build show.toml --ffmpeg /opt/ffmpeg/bin/ffmpeg --ffprobe /opt/ffmpeg/bin/ffprobe
```

## 从源码构建

请安装 Git、包含 Cargo 且支持 Rust 2024 版的稳定版 Rust 工具链，以及本机链接器。macOS 使用 Xcode Command Line Tools，Debian 或 Ubuntu 使用 `build-essential`。在 Windows 上使用 MSVC 工具链时，请安装 Visual Studio Build Tools，并选择“使用 C++ 的桌面开发”工作负载和 Windows SDK。FFmpeg 作为独立进程运行，无需安装 FFmpeg 开发头文件。

如果已有源码，请在包含 `Cargo.toml` 的目录中打开终端。否则，请先克隆仓库。

```sh
git clone https://github.com/finitefield-org/reel.git
cd reel
```

使用 `Cargo.lock` 锁定的依赖版本，构建经过优化的可执行文件。

编译内置播放器 SDL2 需要 CMake 和 C 编译器。在 Debian / Ubuntu 上请安装 `cmake build-essential libx11-dev libasound2-dev`。

```sh
rustc --version
cargo --version
cargo build --release --locked
```

| 平台 | 在仓库目录中直接运行的命令 |
| --- | --- |
| Windows PowerShell | `.\target\release\reel.exe doctor` |
| macOS 或 Linux | `./target/release/reel doctor` |

要从本地源码将 reel 安装到 Cargo 的可执行文件目录，请在仓库根目录运行以下命令。

```sh
cargo install --path . --locked
reel --version
reel doctor
```

Cargo 通常会将程序安装到 macOS 和 Linux 的 `$HOME/.cargo/bin` 或 Windows 的 `%USERPROFILE%\.cargo\bin`。如有需要，请将该目录添加到 PATH。

### 运行测试

```sh
cargo test --locked --lib
cargo test --locked
```

第一条命令运行单元测试。完整测试还会生成测试素材、导出视频，并用 ffprobe 检查结果。运行完整测试时，PATH 中必须能找到 ffmpeg 和 ffprobe，且 FFmpeg 需要支持将测试音频编码为 MP3。开发时，可用 `cargo run --locked -- doctor` 运行本地调试版本。

## 首次导出示例视频

在编辑自己的素材前，可以先测试编码功能。在空文件夹中将以下内容保存为 `test.toml`，即可生成一段时长为 2 秒、带静音音轨的蓝色画面。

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
# 可选，仅当 PATH 中有 ffprobe 时执行
ffprobe -v error -show_entries stream=codec_name,width,height,duration test.mp4
```

输出应包含一路 1280 × 720 的 H.264 视频和一路 AAC 音频。

## 按时间段拼接视频

如果已经知道各片段的起止时间，可以直接使用 `join`。请在包含 `a.mp4` 和 `b.mp4` 的文件夹中运行以下示例。

```sh
reel join --clip a.mp4 2 10.5 --clip b.mp4 00:01:00 00:01:05 -o final.mp4
```

第一段长 8.5 秒，第二段长 5 秒，拼接后的视频长 13.5 秒。每个 `--clip` 后依次填写文件、开始时间和**从该文件开头算起的结束时间**。重复指定同一文件即可截取多个片段。播放顺序由参数顺序决定。必须指定输出路径。

```sh
reel join --clip "Talk 1.mp4" 00:10 00:30 --clip "Talk 1.mp4" 01:00 01:15 -o highlights.mp4 --dry-run
```

去掉 `--dry-run` 即可导出。要自定义分辨率、播放整段录像、插入标题图片、添加转场或背景音乐，请使用剪辑方案文件。

## 预览剪辑方案

运行 `reel preview show.toml`，即可在导出前预览时间线上的画面和声音。视频会在内置播放器中播放。点击进度条左下方的 **Ⅱ** 暂停，点击 **▶** 继续播放，也可按空格键切换。按 **F** 切换全屏，按 **Q** 退出。关闭窗口也会停止预览。

```sh
reel validate show.toml
reel preview show.toml
reel preview show.toml --start 00:00:05 --duration 6
reel preview show.toml --clip 2 --duration 15
```

- `--start` 指定拼接后时间线上的起始位置。在下文的示例中，从第 5 秒开始会先显示标题图片的最后 2 秒，接着播放演讲。
- `--clip` 使用 `reel validate` 显示的片段编号，编号从 1 开始。如果片段开头有转场，预览会从转场开始，播完该片段后继续播放后续内容。`--clip` 和 `--start` 只能选用一个。
- `--duration` 限制预览时长。省略时会一直播放到结尾。

画面下方的进度条显示所选预览范围内的已播放时间和总时长。黄色竖线标出下一个片段的起点。如果有转场，则标在转场开始处。**左键单击进度条**即可跳转，暂停时也可操作。进度条仅在预览窗口中显示。

在播放窗口中**单击鼠标右键**，即可按水平位置跳转。最左端为预览范围的起点，最右端为终点。按 **← / →** 后退或前进 10 秒，按 **↓ / ↑** 后退或前进 1 分钟。

跳转后可能需要稍等片刻。预览与导出使用相同的截取范围、图片显示时长、缩放、转场、淡入淡出和混音设置。预览不会创建或覆盖输出视频，也可以省略 `output.path`。最终画质和文件大小请在导出后确认。`--stdout` 管道输出仅支持顺序播放。

### 预览播放器设置

指定 `--ffplay` 或内置播放器无法启动时，会使用外部播放器 ffplay。此时请用右键跳转。如果未安装 ffplay，reel 会自动下载。

| 平台 | 下载来源 | 大致大小 |
| --- | --- | --- |
| macOS 和 Windows | [FFmpegBin 9.1](https://github.com/Tyrrrz/FFmpegBin/releases/tag/9.1) | 73–80 MB |
| Linux（glibc） | [BtbN FFmpeg 8.1](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-11-30-12-45) | 49–57 MB |

reel 会先校验压缩包，只提取 `ffplay` 或 `ffplay.exe`，再根据[预设的 SHA-256 校验值](../../src/media/ffplay.sha256)验证可执行文件。随后会删除压缩包，将播放器保存在当前用户的缓存中，供下次预览使用。这个过程不会替换已安装的 FFmpeg 工具，也不会将 ffplay 添加到系统 PATH。

窗口播放需要图形桌面环境和可用的音频输出设备。要指定播放器的可执行文件，请运行 `reel preview show.toml --ffplay "/path/to/ffplay"`。在 Windows 上可使用 `--ffplay 'C:\Tools\ffmpeg\bin\ffplay.exe'` 这样的路径。

使用 `--stdout` 时，reel 不会查找或下载 ffplay。对于能从标准输入读取 NUT 格式的其他播放器，可以通过管道传送二进制数据。以下示例在 POSIX shell 中使用 mpv 播放。

```sh
reel preview show.toml --stdout | mpv -
```

## 编写剪辑方案

剪辑方案是一个采用 UTF-8 编码的 TOML 文件。可以直接编写，也可以生成模板。模板中的路径仅作示例，请在验证前换成实际文件名。

```sh
reel init --join cuts.toml
reel init show.toml
```

[纯视频模板](../../examples/join/scenario.toml)使用两个视频片段。[混合素材示例](../../examples/basic/scenario.toml)包含图片、视频、纯色画面、转场和音乐。运行 `reel init` 时如果不指定文件名，会创建 `scenario.toml`。只有在需要覆盖现有模板时才使用 `--force`。

### 1280 × 720 项目示例

按以下结构存放文件。导出时会自动创建输出目录。

```text
project/
├── show.toml
└── media/
    ├── titles/
    │   └── 01.png
    ├── talk.mp4
    └── interview.mp4
```

将以下内容保存为 `show.toml`。本例先显示 7 秒钟的标题图片，再播放一段演讲，插入完整的访谈，最后从演讲中稍后的位置继续播放。请使用时长至少为 31 分 38 秒的演讲录像，或根据实际素材调整时间。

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

导出长视频之前，请在 `project` 目录中运行以下命令，检查片段顺序和总时长。

```sh
reel validate show.toml
reel build show.toml --dry-run
reel build show.toml
```

打开 `out/show.mp4` 查看结果。要保留原来的视频并另存一个版本，请使用 `reel build show.toml -o out/revision.mp4`。要覆盖配置中指定的输出文件，请运行 `reel build show.toml -y`。

### 路径规则

| 设置 | 相对路径的基准目录 |
| --- | --- |
| `media_root` | TOML 文件所在目录 |
| 图片或视频的 `path` | `media_root`，省略时使用 TOML 文件所在目录 |
| `output.path` 和 `bgm.path` | TOML 文件所在目录 |
| 命令行中 `-o` 和 `join --clip` 的文件名 | 当前工作目录 |

请将 `media_root` 写在 **`[output]` 之前**。绝对路径会直接使用。为了方便在不同环境中使用同一项目，请将素材文件夹和 TOML 文件放在同一目录下，路径使用正斜杠分隔。文件名的大小写必须与实际文件一致。

在 Windows 上，`media_root = "D:/Video Projects/media"` 和 `media_root = 'D:\Video Projects\media'` 都可以使用。TOML 中的单引号会保留反斜杠。命令行中包含空格的路径请用引号括起来。

### 时间格式与片段类型

时间可以用以秒为单位的数值（`2.5`），也可以用 `"500ms"`、`"7s"`、`"13:54"` 或 `"01:02:03.500"` 等字符串表示。在 TOML 中，带冒号的时间值要用引号括起来。

| 片段类型 | 必填字段 | 时间设置 |
| --- | --- | --- |
| `video` | `path` | 默认播放整个文件。可用 `start`、`end` 或 `start` 加 `duration` 截取片段。 |
| `image` | `path`、`duration` | 按指定时长显示图片。 |
| `color` | `color`、`duration` | 显示以 `#RRGGBB` 指定的纯色画面。 |

每个 `[[clips]]` 块对应一个片段，按书写顺序播放。开始时间默认为 0。结束时间必须晚于开始时间，且不能超出源视频的时长。视频的 `end` 和 `duration` 不能同时设置。例如，`start = 10` 配合 `duration = 5` 会播放第 10 秒到第 15 秒的内容。

为视频设置 `volume = 0.5` 可将音频增益减半，设置 `mute = true` 则会静音。图片、纯色画面和没有音轨的视频片段会配上静音音轨。

### 淡入淡出、转场和背景音乐

要插入两秒的黑色画面，请在下一个片段之前加入以下配置块。

```toml
[[clips]]
type = "color"
color = "#000000"
duration = 2
transition_out = { type = "fade", duration = 0.5 }
```

相邻片段默认直接切换。转场会与下一片段重叠，因此本例只会让时间线增加 1.5 秒。其他转场效果包括 `dissolve`、`wipeleft` 和 `slideup`，具体支持哪些效果取决于 FFmpeg 的构建版本。请勿在最后一个片段中设置 `transition_out`。每个片段开头和结尾的转场重叠时长之和必须小于该片段的时长。

在片段内使用 `fade_in` 和 `fade_out` 可以为开头和结尾添加淡入淡出效果，时间线总长保持不变。两者的时长之和不能超过该片段的时长。

要为节目混入背景音乐，请将以下部分追加到剪辑方案末尾。在 `show.toml` 所在的目录中新建 `audio` 文件夹，并将 `music.mp3` 放入其中。

```toml
[bgm]
path = "audio/music.mp3"
volume = 0.2
loop = true
start = 0
fade_in = 1
fade_out = 2
```

`start` 指定从音乐文件的哪个位置开始播放。设置 `loop = false` 后，音乐播放到结尾就会停止。背景音乐的默认增益为 0.3，默认开启循环播放。

### 输出设置

默认输出为 1920 × 1080、30 fps。使用默认像素格式 `yuv420p` 时，宽度和高度都要设为偶数。可以在 `[output]` 中设置 `fit`，也可以为单个图片或视频片段单独指定。

| `fit` | 显示效果 |
| --- | --- |
| `contain`（默认） | 保留完整画面，用背景色填充空白区域。 |
| `cover` | 铺满画面，裁掉超出边界的部分。 |
| `stretch` | 拉伸至指定尺寸，可能会改变宽高比。 |

以下可选配置明确列出了默认编码设置。请将它们放在输出设置之后、第一个 `[[clips]]` 块之前。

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

对于 H.264，降低 CRF 通常会提高画质，同时增大文件体积。如果希望指定目标视频码率，请删除 `crf`，在 `[output.video]` 中设置 `bitrate = "4M"` 等值。导出 MP4 时会使用 `+faststart`。

## 命令参考

| 命令 | 用途 |
| --- | --- |
| `reel doctor` | 检查 FFmpeg、ffprobe、滤镜和编码器。 |
| `reel init [PATH] [--join] [--force]` | 创建剪辑方案模板。 |
| `reel validate SCENARIO` | 检查输入素材并显示时间线，不进行编码。 |
| `reel preview SCENARIO` | 播放整条时间线或指定范围，不导出视频。 |
| `reel build SCENARIO` | 根据 TOML 剪辑方案导出视频。 |
| `reel join --clip FILE START END -o OUTPUT` | 直接指定并导出一个或多个片段。 |

使用 `reel --help` 或 `reel build --help` 查看已安装版本支持的选项。

| 选项 | 适用命令 | 作用 |
| --- | --- | --- |
| `-o, --output PATH` | build, validate, join | 覆盖方案中的输出路径。使用 join 时必须指定。 |
| `-y, --overwrite` | build, join | 允许覆盖已有的输出文件。 |
| `--dry-run` | build, join | 显示时间线、滤镜图和 FFmpeg 命令，不进行编码。 |
| `--no-progress` | build, join | 关闭交互式进度条，方便在脚本中运行或记录日志。 |
| `-v, --verbose` | build, validate, join | 启用调试日志。 |
| `--ffmpeg PATH`、`--ffprobe PATH` | doctor, build, preview, validate, join | 指定外部工具的路径。验证时只使用 ffprobe。 |

`--dry-run` 显示的命令用占位符表示临时滤镜脚本的路径。参数的引号在 Windows 上采用 PowerShell 语法，在 macOS 和 Linux 上采用 shell 语法。要生成脚本并实际导出视频，请使用 `reel build`。

## 故障排查

| 现象 | 排查方法 |
| --- | --- |
| 找不到命令 | 修改 PATH 后重新打开终端。在可执行文件所在目录中尝试运行 `./reel` 或 `.\reel.exe`。 |
| 自动下载失败 | 检查能否访问 GitHub、缓存目录的写入权限和 `REEL_OFFLINE` 的设置。也可以手动安装 FFmpeg 或明确指定工具路径。 |
| 缺少编码器或滤镜 | 运行 `reel doctor` 查看实际使用的 FFmpeg，安装包含所需组件的版本。 |
| 找不到文件 | 检查 `media_root`、文件名大小写和方案文件所在目录，然后重新运行 `reel validate`。 |
| 片段时间范围无效 | 确认 `end` 是从源文件开头算起的时间，且整个片段都在源文件时长范围内。 |
| 输出文件已存在 | 用 `-o` 指定其他文件名，或用 `-y` 明确允许覆盖。 |
| 导出即将完成时失败 | 检查输出目录的可用空间和写入权限。关闭锁定目标文件的应用程序，再加上 `-v` 重试。 |

导出期间，reel 会在目标文件所在目录创建临时文件，等 FFmpeg 成功完成后再将其重命名为目标文件。请预留足够的空间，同时容纳原文件和新视频。按 Ctrl+C 可中断导出。

编写脚本时可根据退出码判断结果。`0` 表示成功，`1` 表示运行时错误，`2` 表示输入错误，`3` 表示环境错误，`130` 表示导出被中断。

有关实现细节，请参阅[日文设计文档](../../docs/design.md)。

## 许可证

Copyright 2026 [Finite Field, K.K.](https://finitefield.org/)

reel 采用 [Apache 许可证 2.0](../../LICENSE)。有关署名信息，请参阅 [NOTICE](../../NOTICE)。
