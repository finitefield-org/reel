# reel

[English](../../README.md) · **日本語** · [简体中文](../zh/README.md)

**reel** は Windows、macOS、Linux で使えるコマンドライン動画編集ツールです。FFmpeg を使い、録画の切り出しや結合、静止画の表示、BGM のミックスを行い、1 本の MP4 に書き出します。書き出し時に再エンコードするため、解像度やフレームレート、音声形式が異なる素材も組み合わせられます。

- 実行ファイルをお持ちの方は [reel のインストール](#reel-のインストール) から始めてください。
- ソースコードが手元にある場合や、お使いの環境向けに実行ファイルを作成する場合は、[ソースからのビルド](#ソースからのビルド) をご覧ください。
- [素材なしで初めての書き出し](#素材なしで初めての書き出し) では、2 秒の動画で動作を確認します。
- 一度だけの編集には [動画の区間を指定して結合](#動画の区間を指定して結合) が便利です。
- [シナリオのプレビュー](#シナリオのプレビュー) で書き出し前に編集結果を確認できます。
- 編集内容の保存、解像度の指定、画像や音楽の追加については、[シナリオの作成](#シナリオの作成) をご覧ください。
- 自動化やエラーへの対処には、[コマンド一覧](#コマンド一覧) と [トラブルシューティング](#トラブルシューティング) をご活用ください。

## reel のインストール

reel の実行ファイルをインストールし、`reel doctor` を実行します。Windows x64、macOS（Apple Silicon および Intel）、Linux（ARM64 および x64）では、必要なときに **ffmpeg**、**ffprobe**、**ffplay** のうち不足しているものを自動でダウンロードします。Rust が必要なのは reel をコンパイルするときだけです。

### FFmpeg の自動セットアップ

reel は必要なプログラムごとに、次の順で実行ファイルを探します。

1. `--ffmpeg`、`--ffprobe`、`--ffplay` で明示したパス。指定が無効な場合はエラーを表示し、別の実行ファイルには切り替えません。
2. PATH に登録されたディレクトリ内の実行ファイル。
3. 現在のユーザーのキャッシュにある検証済みの実行ファイル。

ffmpeg や ffprobe が見つからない場合は、[ffmpeg-static b6.1.1](https://github.com/eugeneware/ffmpeg-static/releases/tag/b6.1.1) から HTTPS で取得します。キャッシュに保存する前に、それぞれの SHA-256 を[登録済みのチェックサム](../../src/media/b6.1.1.sha256)と照合します。キャッシュの実行ファイルも使用前に再検証します。FFmpeg のバージョンは環境によって異なります。配布物は第三者がビルドしたもので、それぞれのライセンスが適用されます。新しいバージョンを使うには、FFmpeg をインストールして PATH に追加してください。

`doctor`、`preview`、`build`、`join` は必要に応じて ffmpeg と ffprobe を取得します。`--dry-run` を指定した場合も同様です。ffplay を取得するのは、外部プレーヤーでプレビューするときだけです。[プレビュー用プレーヤーの設定](#プレビュー用プレーヤーの設定)もご覧ください。`validate` に必要なのは ffprobe だけです。`init` とヘルプ表示ではダウンロードは発生しません。キャッシュの利用に管理者権限やシステムの PATH の変更は不要です。

| OS | 既定のキャッシュディレクトリ |
| --- | --- |
| Windows | `%LOCALAPPDATA%\reel` |
| macOS | `~/Library/Caches/reel` |
| Linux | `$XDG_CACHE_HOME/reel` または `~/.cache/reel` |

書き込み可能なキャッシュディレクトリを指定するには、`REEL_CACHE_DIR` を設定します。オフラインで使う前に、ネット接続中に `reel doctor` を一度実行して ffmpeg と ffprobe を準備してください。ffplay も保存するには、`reel preview show.toml --duration 1 --ffplay` などで短いプレビューを実行します。`REEL_OFFLINE=1` を設定するとダウンロードを禁止できます。再開するにはこの環境変数を削除します。自動取得に対応していない環境では、`libx264` と `aac` エンコーダーを備えた FFmpeg を手動でインストールし、外部プレーヤーを使う場合は ffplay も用意してください。対応環境では以下の FFmpeg インストールコマンドは任意です。

ビルド済みのアーカイブを使う場合は、OS と CPU に合ったものを選んで展開します。[各 OS 向けのワークフロー](../../.github/workflows/platforms.yml)でも、ビルドに成功すると実行ファイルが成果物としてアップロードされます。実行ファイルがない場合は、[ソースからのビルド](#ソースからのビルド)に進んでください。

### Windows (PowerShell)

1. FFmpeg を手動で導入する場合、Chocolatey をお使いなら、管理者権限で PowerShell を開き `choco install ffmpeg -y` を実行します。手動で展開した場合は、`ffmpeg.exe` と `ffprobe.exe` のあるフォルダをユーザー環境変数 `Path` に追加します。
2. `reel.exe` を `C:\Tools\reel` などの常用フォルダに置きます。そのフォルダをユーザーの `Path` に追加すると、どのディレクトリからでも `reel` を実行できます。
3. 新しい PowerShell ウィンドウを開き、reel と依存ツールを確認します。

```powershell
Get-Command reel
reel doctor
```

実行ファイルをプロジェクトフォルダに置く場合は、そのフォルダで PowerShell を開き、このガイドの `reel` を `.\reel.exe` に読み替えてください。

```powershell
.\reel.exe doctor
.\reel.exe validate 'D:\Video Projects\show.toml'
.\reel.exe build 'D:\Video Projects\show.toml'
```

### macOS

展開した `reel` 実行ファイルのあるディレクトリで次のコマンドを実行します。

```sh
# 任意の手動インストール例  brew install ffmpeg
mkdir -p "$HOME/.local/bin"
install -m 755 ./reel "$HOME/.local/bin/reel"
export PATH="$HOME/.local/bin:$PATH"
reel doctor
```

次回以降の zsh セッションでもこのディレクトリを PATH に含めるには、`export PATH` の行を `~/.zshrc` に追加します。

### Linux（Debian または Ubuntu）

`uname -m` で CPU の種類を確認し、対応するアーカイブを展開します。`x86_64` なら x64 版、`aarch64` なら ARM64 版を選びます。以下はカレントディレクトリに x64 版のアーカイブがある場合の例です。

```sh
# 任意の手動インストール例  sudo apt-get update && sudo apt-get install -y ffmpeg
tar -xzf reel-linux-x64.tar.gz
mkdir -p "$HOME/.local/bin"
install -m 755 ./reel "$HOME/.local/bin/reel"
export PATH="$HOME/.local/bin:$PATH"
reel doctor
```

ログインシェルの PATH にこのディレクトリが含まれていなければ、`export PATH` の行を `~/.profile` に追加してください。

### インストールの確認

`reel doctor` は ffmpeg と ffprobe、必要なフィルター、既定のエンコーダーを確認します。各項目に `[OK]` が表示されることを確認してください。PATH を変更せずに特定の FFmpeg を使うには、必要なコマンドごとに両方の実行ファイルのパスを渡します。

```sh
reel doctor --ffmpeg /opt/ffmpeg/bin/ffmpeg --ffprobe /opt/ffmpeg/bin/ffprobe
reel build show.toml --ffmpeg /opt/ffmpeg/bin/ffmpeg --ffprobe /opt/ffmpeg/bin/ffprobe
```

## ソースからのビルド

Git、Cargo を含む Rust 2024 エディション対応の安定版 Rust ツールチェーン、ネイティブリンカーをインストールします。macOS では Xcode Command Line Tools、Debian または Ubuntu では `build-essential` を使用します。Windows で MSVC ツールチェーンを使う場合は、Visual Studio Build Tools で「C++ によるデスクトップ開発」と Windows SDK をインストールしてください。FFmpeg は別プロセスで実行するため、開発用ヘッダーファイルは不要です。

ソースが手元にある場合は、`Cargo.toml` のあるディレクトリでターミナルを開きます。まだ取得していない場合は、先にリポジトリをクローンしてください。

```sh
git clone https://github.com/finitefield-org/reel.git
cd reel
```

`Cargo.lock` に記録されたバージョンの依存パッケージを使って、最適化された実行ファイルをビルドします。

内蔵プレーヤーの SDL2 をビルドするには CMake と C コンパイラが必要です。Debian / Ubuntu では `cmake build-essential libx11-dev libasound2-dev` をインストールしてください。

```sh
rustc --version
cargo --version
cargo build --release --locked
```

| 環境 | リポジトリから直接実行するコマンド |
| --- | --- |
| Windows PowerShell | `.\target\release\reel.exe doctor` |
| macOS または Linux | `./target/release/reel doctor` |

手元のソースから Cargo の実行ファイル用ディレクトリにインストールするには、リポジトリのルートで次のコマンドを実行します。

```sh
cargo install --path . --locked
reel --version
reel doctor
```

Cargo の通常のインストール先は、macOS と Linux では `$HOME/.cargo/bin`、Windows では `%USERPROFILE%\.cargo\bin` です。必要に応じて、このディレクトリを PATH に追加してください。

### テストの実行

```sh
cargo test --locked --lib
cargo test --locked
```

1 つ目のコマンドは単体テストを実行します。全テストを実行すると、テスト用素材の生成、動画の書き出し、ffprobe による結果の確認も行います。全テストには PATH 上の ffmpeg と ffprobe、およびテスト用 MP3 をエンコードできる FFmpeg が必要です。開発中は `cargo run --locked -- doctor` でローカルのデバッグビルドを実行できます。

## 素材なしで初めての書き出し

手元の映像を編集する前にエンコードを試すには、空のフォルダに以下の内容を `test.toml` として保存します。無音の音声トラックが付いた 2 秒間の青い画面を生成します。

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
# ffprobe が PATH にある場合のみ実行可能（任意）
ffprobe -v error -show_entries stream=codec_name,width,height,duration test.mp4
```

1280 × 720 の H.264 映像と AAC 音声が出力されれば成功です。

## 動画の区間を指定して結合

切り出したい区間の開始・終了時刻がわかっている場合は、`join` を使います。`a.mp4` と `b.mp4` のあるフォルダで次の例を実行してください。

```sh
reel join --clip a.mp4 2 10.5 --clip b.mp4 00:01:00 00:01:05 -o final.mp4
```

最初の区間は 8.5 秒、次の区間は 5 秒で、合計 13.5 秒の動画になります。各 `--clip` にファイル、開始時刻、**元ファイルの先頭から測った終了時刻**を指定します。同じファイルを繰り返し指定すれば、複数の区間を使えます。再生順は引数の順番どおりです。出力先の指定は必須です。

```sh
reel join --clip "Talk 1.mp4" 00:10 00:30 --clip "Talk 1.mp4" 01:00 01:15 -o highlights.mp4 --dry-run
```

書き出すには `--dry-run` を外します。解像度を指定する場合や、録画全編、タイトル画像、トランジション、BGM を使う場合は、シナリオを作成してください。

## シナリオのプレビュー

`reel preview show.toml` を実行すると、書き出し前にタイムラインを音声付きで確認できます。内蔵プレーヤーで再生が始まります。シークバーの左下にある **Ⅱ**（一時停止）と **▶**（再生）はクリックで切り替わります。スペースキーでも操作できます。**F** で全画面表示、**Q** で終了します。ウィンドウを閉じても再生は停止します。

```sh
reel validate show.toml
reel preview show.toml
reel preview show.toml --start 00:00:05 --duration 6
reel preview show.toml --clip 2 --duration 15
```

- `--start` には結合後のタイムライン上の時刻を指定します。後述のシナリオ例で 5 秒地点から始めると、タイトル画像の最後の 2 秒間に続いて講演が再生されます。
- `--clip` には `reel validate` が表示する 1 始まりのクリップ番号を指定します。直前のクリップからのトランジションがある場合は、その開始位置から再生します。指定したクリップの後も再生は続きます。`--clip` と `--start` はどちらか一方を指定してください。
- `--duration` で再生時間を制限します。省略すると最後まで再生します。

映像の下のバーに、プレビュー範囲の経過時間と総時間が表示されます。黄色の縦線は次のクリップの開始位置です。トランジションがある場合はその開始位置を示します。バーを**左クリック**すると、一時停止中でもその位置に移動できます。バーはプレビュー画面にだけ表示されます。

再生画面を**右クリック**すると、横位置に応じて移動します。左端がプレビュー範囲の先頭、右端が末尾です。**← / →** で10秒、**↓ / ↑** で1分ずつ前後に移動できます。

移動先の準備に少し時間がかかることがあります。切り出し区間、画像の表示時間、拡大縮小、トランジション、フェード、音声ミックスには書き出しと同じ設定を使います。出力動画を作成・上書きせず、`output.path` を省略しても再生できます。最終的な画質とファイルサイズは書き出し後に確認してください。`--stdout` のパイプ出力ではシークできません。

### プレビュー用プレーヤーの設定

`--ffplay` を指定した場合や内蔵プレーヤーを起動できない場合は、外部プレーヤーの ffplay を使用します。この場合は右クリックで移動してください。ffplay が見つからない場合は自動でダウンロードします。

| 環境 | ダウンロード元 | おおよそのサイズ |
| --- | --- | --- |
| macOS と Windows | [FFmpegBin 9.1](https://github.com/Tyrrrz/FFmpegBin/releases/tag/9.1) | 73～80 MB |
| Linux（glibc） | [BtbN FFmpeg 8.1](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-11-30-12-45) | 49～57 MB |

reel はアーカイブを検証し、`ffplay` または `ffplay.exe` だけを取り出して、実行ファイルを[登録済みの SHA-256 チェックサム](../../src/media/ffplay.sha256)と照合します。アーカイブは削除し、プレーヤーは次回以降のためにユーザー別のキャッシュに保存します。インストール済みの FFmpeg 関連ツールやシステムの PATH は変更しません。

ウィンドウでの再生には、グラフィカルなデスクトップ環境と、使用可能な音声出力が必要です。プレーヤーを指定するには、`reel preview show.toml --ffplay "/path/to/ffplay"` を実行します。Windows では `--ffplay 'C:\Tools\ffmpeg\bin\ffplay.exe'` のように指定します。

`--stdout` を付けると、ffplay の検索とダウンロードを省略します。標準入力から NUT 形式を受け取れる別のプレーヤーには、バイナリデータをパイプで渡せます。POSIX シェルで mpv を使う例を示します。

```sh
reel preview show.toml --stdout | mpv -
```

## シナリオの作成

シナリオは UTF-8 の TOML ファイルです。直接記述することも、テンプレートを生成することもできます。テンプレートには例示用のパスが入っているので、検証前に実際のファイル名に置き換えてください。

```sh
reel init --join cuts.toml
reel init show.toml
```

[動画専用テンプレート](../../examples/join/scenario.toml)は 2 つの区間を結合します。[複数の素材を使う例](../../examples/basic/scenario.toml)には画像、動画、単色画面、トランジション、音楽が含まれます。ファイル名を指定せずに `reel init` を実行すると `scenario.toml` が作成されます。既存のテンプレートを上書きする場合に限り `--force` を付けてください。

### 1280 × 720 のプロジェクト例

次のようにファイルを配置します。出力ディレクトリは書き出し時に作成されます。

```text
project/
├── show.toml
└── media/
    ├── titles/
    │   └── 01.png
    ├── talk.mp4
    └── interview.mp4
```

以下の内容を `show.toml` として保存します。タイトルを 7 秒間表示し、講演の一部、インタビュー全編、講演の続きの順に再生します。31 分 38 秒以上の講演動画を用意するか、手元の素材に合わせて時刻を調整してください。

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

長い動画を書き出す前に、`project` ディレクトリで次のコマンドを実行し、クリップの順番と合計時間を確認します。

```sh
reel validate show.toml
reel build show.toml --dry-run
reel build show.toml
```

`out/show.mp4` を開いて結果を確認します。元の書き出しを残したまま別の版を作成するには、`reel build show.toml -o out/revision.mp4` を使います。設定した出力ファイルを上書きする場合は `reel build show.toml -y` を実行します。

### パスの基準

| 設定 | 相対パスの基準 |
| --- | --- |
| `media_root` | TOML ファイルのあるディレクトリ |
| 画像・動画の `path` | `media_root`。省略時は TOML ファイルのあるディレクトリ |
| `output.path` と `bgm.path` | TOML ファイルのあるディレクトリ |
| コマンドラインの `-o` と `join --clip` のファイル名 | カレントディレクトリ |

`media_root` は **`[output]` より前**に記述します。絶対パスはそのまま使われます。別の環境でも使えるようにするには、TOML ファイルと同じ階層に素材フォルダを置き、パスの区切りにスラッシュを使います。ファイル名の大文字と小文字は実際の名前に合わせてください。

Windows では `media_root = "D:/Video Projects/media"` と `media_root = 'D:\Video Projects\media'` のどちらも使えます。TOML では一重引用符で囲むとバックスラッシュがそのまま保持されます。コマンドラインで空白を含むパスを指定する場合は、引用符で囲んでください。

### 時間の指定とクリップの種類

時間は秒数を表す数値（`2.5`）または `"500ms"`、`"7s"`、`"13:54"`、`"01:02:03.500"` などの文字列で指定します。TOML で時刻形式を使う場合は引用符で囲みます。

| 種類 | 必須項目 | 時間の指定 |
| --- | --- | --- |
| `video` | `path` | 既定ではファイル全編を再生。`start`、`end`、または `start` と `duration` の組み合わせで区間を指定します。 |
| `image` | `path`、`duration` | 指定時間だけ画像を表示します。 |
| `color` | `color`、`duration` | `#RRGGBB` 形式で指定した単色画面を表示します。 |

`[[clips]]` ブロックを記述順に 1 つずつ再生します。開始時刻の既定値は 0 です。終了時刻は開始時刻より後で、元動画の長さを超えないようにします。動画の `end` と `duration` は併用できません。例えば `start = 10` と `duration = 5` を指定すると、10 秒地点から 15 秒地点まで再生します。

動画に `volume = 0.5` を指定すると音声のゲインが半分になり、`mute = true` で消音できます。画像、単色画面、音声トラックのない動画には無音の音声が入ります。

### フェード、トランジション、BGM

黒い画面を 2 秒間挿入するには、次のクリップの前に以下のブロックを置きます。

```toml
[[clips]]
type = "color"
color = "#000000"
duration = 2
transition_out = { type = "fade", duration = 0.5 }
```

既定では隣り合うクリップをそのまま切り替えます。トランジションでは次のクリップと映像が重なるため、この例で増える再生時間は 1.5 秒です。ほかに `dissolve`、`wipeleft`、`slideup` などを指定できます。利用できる効果は FFmpeg のビルドによって異なります。最後のクリップには `transition_out` を指定しないでください。クリップの前後で重なる時間の合計は、そのクリップの長さ未満にします。

クリップ内で `fade_in` と `fade_out` を使うと、タイムラインの長さを変えずに冒頭と末尾をフェードできます。両方の時間の合計はクリップの長さを超えないようにします。

BGM を重ねるには、シナリオの末尾に以下のセクションを追加します。`show.toml` と同じディレクトリに `audio` フォルダを作成し、その中に `music.mp3` を置いてください。

```toml
[bgm]
path = "audio/music.mp3"
volume = 0.2
loop = true
start = 0
fade_in = 1
fade_out = 2
```

`start` は音楽ファイル内の再生開始位置です。`loop = false` にすると、曲の終わりで再生が止まります。既定の音楽のゲインは 0.3 で、ループ再生が有効です。

### 出力設定

既定の出力は 1920 × 1080、30 fps です。既定のピクセル形式 `yuv420p` では幅と高さを偶数にします。`fit` は `[output]` で設定し、画像や動画ごとに上書きできます。

| `fit` | 表示方法 |
| --- | --- |
| `contain`（既定） | 映像全体を収め、余白を背景色で埋めます。 |
| `cover` | 画面全体を埋め、はみ出した部分を切り取ります。 |
| `stretch` | 指定した寸法に合わせて引き伸ばすため、縦横比が変わることがあります。 |

以下は既定のエンコード設定を明示する任意のセクションです。出力設定の後、最初の `[[clips]]` ブロックの前に置きます。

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

H.264 では一般に、CRF を下げると画質が向上し、ファイルサイズが大きくなります。映像ビットレートを指定する場合は `crf` を削除し、`[output.video]` に `bitrate = "4M"` などを設定します。MP4 の書き出しには `+faststart` を使います。

## コマンド一覧

| コマンド | 用途 |
| --- | --- |
| `reel doctor` | FFmpeg、ffprobe、フィルター、エンコーダーを確認します。 |
| `reel init [PATH] [--join] [--force]` | シナリオのテンプレートを生成します。 |
| `reel validate SCENARIO` | 素材を調べ、エンコードせずにタイムラインを表示します。 |
| `reel preview SCENARIO` | 書き出さずにタイムライン全体または指定区間を再生します。 |
| `reel build SCENARIO` | TOML シナリオに従って動画を書き出します。 |
| `reel join --clip FILE START END -o OUTPUT` | 1 つ以上の区間を直接指定して書き出します。 |

インストールしたバージョンで利用できるオプションは、`reel --help` または `reel build --help` で確認できます。

| オプション | 対応コマンド | 動作 |
| --- | --- | --- |
| `-o, --output PATH` | build, validate, join | シナリオの出力先を上書き指定します。join では必須です。 |
| `-y, --overwrite` | build, join | 既存の出力ファイルの置き換えを許可します。 |
| `--dry-run` | build, join | エンコードせずにタイムライン、フィルターグラフ、FFmpeg コマンドを表示します。 |
| `--no-progress` | build, join | スクリプトやログ用に対話式の進捗バーを非表示にします。 |
| `-v, --verbose` | build, validate, join | デバッグログを有効にします。 |
| `--ffmpeg PATH`、`--ffprobe PATH` | doctor, build, preview, validate, join | 外部ツールのパスを指定します。検証には ffprobe だけを使います。 |

`--dry-run` で表示するコマンドでは、一時フィルタースクリプトのパスをプレースホルダーで示します。引数の引用符は Windows では PowerShell、macOS と Linux ではシェルの形式で表示されます。スクリプトを生成して実際に書き出すには `reel build` を使います。

## トラブルシューティング

| 症状 | 確認事項 |
| --- | --- |
| コマンドが見つからない | PATH を変更したらターミナルを開き直します。実行ファイルのあるディレクトリで `./reel` または `.\reel.exe` を試してください。 |
| 自動ダウンロードに失敗する | GitHub への接続、キャッシュへの書き込み権限、`REEL_OFFLINE` を確認します。FFmpeg を手動でインストールするか、ツールのパスを明示することもできます。 |
| エンコーダーやフィルターが不足している | `reel doctor` で使用中の FFmpeg を確認し、不足している機能を含むビルドをインストールします。 |
| ファイルが見つからない | `media_root`、ファイル名の大文字と小文字、シナリオの保存先を確認し、`reel validate` を再実行します。 |
| クリップの範囲が無効 | `end` が元動画の先頭からの時刻であり、指定区間が元動画の長さを超えていないことを確認します。 |
| 出力ファイルがすでに存在する | `-o` で別名を指定するか、`-y` で上書きを許可します。 |
| 書き出しの終了間際に失敗する | 出力先の空き容量と書き込み権限を確認します。出力ファイルをロックしているアプリを閉じ、`-v` を付けて再試行します。 |

書き出し中は、出力先と同じディレクトリに一時ファイルを作成し、FFmpeg が正常に終了した時点で出力ファイル名に変更します。既存のファイルと新しい動画の両方を保存できる空き容量を確保してください。書き出しを中断するには Ctrl+C を押します。

スクリプトで使う終了コードは、`0` が成功、`1` が実行時エラー、`2` が入力エラー、`3` が環境エラー、`130` が書き出しの中断です。

実装の詳細は[設計書](../../docs/design.md)をご覧ください。

## ライセンス

Copyright 2026 [Finite Field, K.K.](https://finitefield.org/)

reel は [Apache License 2.0](../../LICENSE) のもとで提供されます。著作権表示は [NOTICE](../../NOTICE) をご覧ください。
