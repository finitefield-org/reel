# reel

TOML シナリオファイルから複数の動画・画像・単色クリップを結合し、Windows・Linux・macOS で MP4 動画を生成する Rust 製 CLI ツールです。

設計の詳細は [docs/design.md](docs/design.md) を参照してください。

## 必要環境

- ソースからビルドする場合は Rust 安定版（Edition 2024）
- `ffmpeg` / `ffprobe` (`PATH` に配置されていること)
  - 必要エンコーダ: `libx264`, `aac`
  - フィルタグラフは FFmpeg バージョンを自動判定し、FFmpeg 7+ では `-/filter_complex`、FFmpeg 6 以下では `-filter_complex_script` を使用します。

## ビルドとインストール

```bash
cargo build --release --locked
cargo install --path . --locked
```

ビルド済みの実行ファイルを使う場合、Rust は不要です。FFmpeg と ffprobe は別途用意してください。

### Windows（PowerShell）

FFmpeg と ffprobe を PATH に追加し、PowerShell を開き直します。以下は `reel.exe` のあるフォルダから実行する例です。

```powershell
.\reel.exe doctor
.\reel.exe validate 'D:\大会 動画\am.toml'
.\reel.exe build 'D:\大会 動画\am.toml' -y
```

TOML は UTF-8 で保存してください。Windows のパスは `media_root = 'D:\大会 動画\am'` のように一重引用符で囲むか、`media_root = "D:/大会 動画/am"` と書けます。`--dry-run` のコマンド表示は PowerShell 用です。

### Linux（Ubuntu / Debian）

```bash
sudo apt-get update
sudo apt-get install -y ffmpeg
chmod +x ./reel
./reel doctor
./reel validate /data/am.toml
./reel build /data/am.toml -y
```

### 複数の OS で同じ設定を使う

`am.toml` と同じ場所に素材フォルダ `am` を置き、`media_root = "./am"` と指定すると、ドライブ名やマウント先を変更しても同じ設定を使えます。クリップには `path = "titles/01.png"` のように相対パスを指定し、大文字・小文字を実際のファイル名に合わせてください。

## 開始・終了時間を指定して動画をつなぐ

`reel join` は、`--clip 動画ファイル 開始時間 終了時間` を指定した順につなぎます。同じ動画から複数の区間を選ぶこともできます。

```bash
reel join --clip a.mp4 2 10.5 --clip b.mp4 00:01:00 00:01:05 -o final.mp4
```

この例では a.mp4 の2秒から10.5秒までと、b.mp4 の1分から1分5秒までをつなぎ、合計13.5秒の動画を作ります。開始・終了はどちらも元動画の先頭からの時刻です。秒数、`MM:SS`、`HH:MM:SS` が使え、小数秒にも対応します。

`--dry-run` で書き出し前に内容を確認できます。既存の出力ファイルを上書きする場合は `-y` を付けてください。

### 設定ファイルで区間を指定する

```bash
reel init --join join.toml
# join.toml を編集してから実行
reel validate join.toml
reel build join.toml
```

[結合用テンプレート](examples/join/scenario.toml) では、video1.mp4 の5秒から15秒と video2.mp4 の2.5秒から8.5秒を順につなぎ、16秒の joined.mp4 を作ります。デフォルトでは、入出力の相対パスは設定ファイルのあるフォルダが基準です。

区間を増やすには `[[clips]]` のブロックをコピーし、各動画の `[[clips]]` に `start` と `end` を設定します。`end` と `duration` は併用できません。

### 動画・画像のルートフォルダを指定する

`version` の直後、`[output]` より前に `media_root` を指定します。

```toml
version = 1
media_root = "/Volumes/T7/media"

[output]
path = "joined.mp4"

[[clips]]
type = "image"
path = "titles/05.png"
duration = 3

[[clips]]
type = "video"
path = "scene.mp4"
start = 5
end = 15
```

`media_root = "./media"` のように相対パスで指定すると、設定ファイルのあるフォルダが基準になります。省略時は従来どおりです。動画・画像の絶対パス、BGM と出力先の指定には影響しません。

## TOML シナリオの使い方

```bash
# 1. ffmpeg / ffprobe 環境の診断
reel doctor

# 2. サンプルシナリオ (scenario.toml) の作成
reel init

# 3. 整合性チェック（エンコードなし）
reel validate scenario.toml

# 4. 生成される ffmpeg コマンドと filter_complex を確認
reel build scenario.toml --dry-run

# 5. 動画を書き出す（既存ファイルを上書きする場合は -y / --overwrite）
reel build scenario.toml -o out/final.mp4 -y
```

## デフォルト出力仕様

macOS（QuickTime Player / Safari）・Windows（標準メディアプレイヤー）・主要ブラウザで広く再生できるよう、以下を標準としています。

- コンテナ: MP4 (`-movflags +faststart`)
- 映像: H.264 (`libx264`, `profile = "high"`, `yuv420p`, `crf = 20`, `preset = "medium"`)
- 音声: AAC-LC (`48000 Hz`, ステレオ, `192k`)

## サンプルシナリオ

[examples/basic/scenario.toml](examples/basic/scenario.toml) を参照してください。
