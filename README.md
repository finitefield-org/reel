# reel

TOML シナリオファイルから複数の動画・画像・単色クリップを結合し、macOS / Windows で再生しやすい MP4 動画を生成する Rust 製 CLI ツールです。

設計の詳細は [docs/design.md](docs/design.md) を参照してください。

## 必要環境

- Rust (Edition 2024)
- `ffmpeg` / `ffprobe` (`PATH` に配置されていること)
  - 必要エンコーダ: `libx264`, `aac`
  - フィルタグラフは FFmpeg バージョンを自動判定し、FFmpeg 7+ では `-/filter_complex`、FFmpeg 6 以下では `-filter_complex_script` を使用します。

## ビルドとインストール

```bash
cargo build --release
```

## 使い方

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
