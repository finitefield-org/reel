# `reel` 設計書

複数の動画・画像素材を宣言的なシナリオ設定ファイル（TOML）から結合・編集し、macOS / Windows をはじめ幅広い環境で問題なく再生できる 1 本の動画ファイルを生成する Rust 製 CLI ツール `reel` の設計書です。

---

## 1. 背景と目的

動画制作の定型作業（オープニング画像 + 複数動画・画像クリップのカット繋ぎ/トランジション + BGM 合成 + エンディング画像など）を GUI 編集ソフトではなく、バージョン管理可能な TOML 設定ファイルと CLI で再現性高く自動化することを目的とします。

### 設計方針
- **宣言的・再現可能**: 1 つの TOML シナリオファイルから常に同じ構成の動画を生成できること。
- **高い再生互換性**: デフォルト出力は macOS（QuickTime Player / Safari）・Windows（標準メディアプレイヤー）・主要ブラウザ・スマートフォンで問題なく再生できる標準形式（MP4 / H.264 `yuv420p` `High` プロファイル / AAC-LC 48kHz ステレオ / `+faststart`）とする。
- **FFmpeg の複雑さを隠蔽**: 解像度・フレームレート・SAR・ピクセルフォーマット・音声有無の不揃いによる FFmpeg 特有のエラーを自動正規化で吸収すること。
- **外部 CLI としての FFmpeg 実行**: `libav*` の FFI バインディングではなく、`ffmpeg` / `ffprobe` コマンドをサブプロセスとして実行する。ビルドの容易さ、FFmpeg バージョン互換性、`--dry-run` による生成コマンドの透明性を確保する。
- **テスト容易性**: `ffprobe` / `ffmpeg` 呼び出しをトレイト境界で分離し、設定検証や `filter_complex` 生成ロジックを外部プロセスなしで高速にユニットテストできるようにする。

---

## 2. 動作環境・前提条件

- **実装言語**: Rust (Edition 2024 / ローカル確認環境: `rustc 1.97.1`)
- **外部依存**: `ffmpeg` および `ffprobe` が `PATH` に存在すること（ローカル確認環境: Homebrew `ffmpeg 9.1`）
  - 必要フィルタ: `scale`, `pad`, `crop`, `setsar`, `fps`, `format`, `setpts`, `trim`, `atrim`, `asetpts`, `aformat`, `anullsrc`, `apad`, `volume`, `fade`, `afade`, `concat`, `xfade`, `acrossfade`, `amix`, `aloop`, `color`（すべてローカル環境で利用可能であることを確認済み）
  - 必要エンコーダ: `libx264`, `aac`（ローカル環境で利用可能であることを確認済み）

---

## 3. 機能スコープ

### Phase 1（MVP: コア機能）
1. **シナリオファイルの読み込みとバリデーション**
   - **TOML** 形式のシナリオ定義（スキーマバージョン管理 `version = 1`）
   - 相対パスはシナリオファイルの親ディレクトリ基準で解決。トップレベルの `media_root` で動画・画像の相対パスの基準だけを変更可能
   - 素材の存在確認、時間範囲、トランジション長、出力設定（偶数解像度など）の事前検証
2. **クリップ対応**
   - `image`: 静止画（PNG / JPEG / WebP 等）を指定秒数で動画化
   - `video`: 動画（MP4 / MOV / MKV 等）のトリミング（`start` / `end` / `duration`）、音量調整、ミュート
   - `color`: 単色画面（黒幕間など）の生成
3. **映像・音声の自動正規化**
   - 出力解像度へのリサイズ（`contain`: 余白付き全体表示 / `cover`: 中央クロップ / `stretch`: 引き伸ばし）
   - フレームレート（VFR → CFR 変換含む）、SAR (`1:1`)、ピクセルフォーマット (`yuv420p`) の統一
   - 音声なしクリップ（画像・無音動画・`mute = true`）への無音音声トラック自動補完
   - 映像長と音声長の厳密な一致保証（音ズレ防止）
4. **トランジションとフェード**
   - クリップ間のトランジション（`none` / `fade` / `fadeblack` / `fadewhite` / `dissolve` / `wipeleft` / `wiperight` / `slideleft` / `slideright` 等、`xfade` + `acrossfade` 連動）
   - クリップ単体のフェードイン / フェードアウト（`fade` / `afade`）
5. **BGM 合成**
   - 任意の BGM トラック（音量調整、ループ再生、開始オフセット、フェードイン / フェードアウト）
   - クリップ元音声とのミキシング
6. **CLI 機能**
   - `reel build`: 動画のビルド（`--dry-run`, `-o`, `--overwrite`, `--verbose` 対応、進捗バー表示）
   - `reel validate`: エンコードを行わずに設定と素材の整合性を検証
   - `reel init`: シナリオテンプレート（`scenario.toml`）の生成
   - `reel doctor`: `ffmpeg` / `ffprobe` の検出、バージョン・必須フィルタ・エンコーダ診断

### Phase 2 以降（将来の拡張候補）
- 再生速度変更（`speed`: `setpts` + `atempo`）
- 複数オーディオトラック（タイムスタンプ指定によるナレーション・効果音配置）
- 大規模シナリオ向けの 2 段階レンダリング（チャンク分割 + ハッシュキャッシュによる差分再ビルド）

### スコープ外（非ゴール）
- テキスト・テロップ・字幕の描画
- 静止画に対するズーム・パン（Ken Burns 効果）等のモーション演出
- GUI タイムラインエディタ

---

## 4. CLI インターフェース設計

```text
reel <COMMAND> [OPTIONS]

Commands:
  build     シナリオファイルから動画を生成する
  validate  シナリオファイルと素材ファイルの整合性を検証する
  init      サンプルのシナリオ設定ファイル (scenario.toml) を生成する
  doctor    ffmpeg / ffprobe 環境の診断を行う
```

### 各サブコマンド仕様

#### `reel build <SCENARIO>`
| オプション | 短縮 | 説明 |
|---|---|---|
| `<SCENARIO>` | - | シナリオ設定ファイルパス（必須） |
| `--output <PATH>` | `-o` | 出力ファイルパス（シナリオの `output.path` を上書き） |
| `--overwrite` | `-y` | 出力ファイルが既に存在する場合に上書きする |
| `--dry-run` | - | FFmpeg を実行せず、生成されるコマンドと `filter_complex` を表示 |
| `--verbose` | `-v` | `ffprobe` / `ffmpeg` の詳細ログを出力 |
| `--no-progress` | - | プログレスバーを無効化（CI・パイプ向け） |
| `--ffmpeg <PATH>` | - | 使用する `ffmpeg` 実行ファイルの明示指定 |
| `--ffprobe <PATH>` | - | 使用する `ffprobe` 実行ファイルの明示指定 |

#### `reel validate <SCENARIO>`
- シナリオ構文、素材存在、`ffprobe` によるメタデータ取得、タイムライン整合性チェックを実施し、総尺・クリップ構成サマリを表示。
- エラーがある場合は該当箇所と原因をすべて列挙し、非ゼロ終了コードを返す。

#### `reel init [PATH]`
- デフォルト `./scenario.toml` にコメント付きサンプルシナリオを出力（既存ファイルがある場合は `--force` なしで失敗）。

#### `reel doctor`
- `ffmpeg` / `ffprobe` のパス、バージョン、必須フィルタおよび `libx264` / `aac` エンコーダの有無を診断して一覧表示。

### 終了コード
| コード | 意味 |
|---|---|
| `0` | 正常終了 |
| `1` | 一般エラー / 実行時エラー（I/O、FFmpeg 実行失敗など） |
| `2` | 入力エラー（CLI 引数不正、シナリオ構文エラー、バリデーションエラー） |
| `3` | 環境エラー（`ffmpeg` / `ffprobe` 未検出、必須フィルタ・エンコーダ不足） |
| `130` | `SIGINT` (Ctrl+C) による中断 |

---

## 5. シナリオ設定ファイル仕様（TOML）

設定ファイル形式は **TOML**（拡張子 `.toml`）とします。TOML では未指定項目はキーを省略することで表現します。

### サンプルシナリオ (`scenario.toml`)

```toml
version = 1

[output]
path = "./out/final.mp4"
width = 1920
height = 1080
fps = 30
fit = "contain"           # "contain" | "cover" | "stretch"
background = "#000000"

[output.video]
codec = "libx264"         # デフォルト: libx264 (macOS/Windows 高互換)
profile = "high"          # "baseline" | "main" | "high"
crf = 20                  # 品質値 (小さいほど高画質、一般的な推奨 18〜23)
preset = "medium"         # "ultrafast".."veryslow"
pixel_format = "yuv420p"  # macOS/Windows 再生互換性のため yuv420p を標準とする

[output.audio]
codec = "aac"             # AAC-LC
bitrate = "192k"
sample_rate = 48000
channels = 2

[[clips]]
type = "image"
path = "./assets/opening.png"
duration = 3.0
fit = "cover"
fade_in = 0.5
transition_out = { type = "fade", duration = 0.8 }

[[clips]]
type = "video"
path = "./assets/scene1.mp4"
start = "00:00:02.0"
end = "00:00:10.5"
volume = 1.0
transition_out = { type = "wipeleft", duration = 0.5 }

[[clips]]
type = "color"
color = "#111111"
duration = 1.5
transition_out = { type = "fade", duration = 0.5 }

[[clips]]
type = "video"
path = "./assets/scene2.mov"
duration = 6.0            # start 省略時は 0.0 から 6.0 秒
mute = true

[[clips]]
type = "image"
path = "./assets/ending.jpg"
duration = 4.0
fade_out = 1.0

[bgm]
path = "./assets/bgm.mp3"
volume = 0.25
loop = true
start = 0.0               # BGM 音源側の再生開始位置
fade_in = 1.0
fade_out = 2.0
```

### 時間表現仕様（`DurationSpec`）
時間フィールド（`duration`, `start`, `end`, `fade_in`, `fade_out`）は以下のいずれかを許容し、内部ではマイクロ秒精度（`u64`）または高精度秒数として扱います。
- 数値（秒）: `3`, `2.5`
- 文字列: `"5.5s"`, `"500ms"`, `"MM:SS.mmm"` (`"01:23.5"`), `"HH:MM:SS.mmm"` (`"00:01:23.500"`)

### スキーマリファレンス

#### トップレベル
| フィールド | 型 | 必須 | デフォルト | 説明 |
|---|---|---|---|---|
| `version` | `u32` | 必須 | - | スキーマバージョン（現在は `1` のみ） |
| `output` | `OutputConfig` | 必須 | - | 出力動画の設定（`[output]`） |
| `clips` | `Vec<Clip>` | 必須 | - | 結合するクリップ配列（`[[clips]]`、1 件以上） |
| `bgm` | `Option<BgmConfig>` | 任意 | 未指定 | 全体にかける BGM 設定（`[bgm]`） |

#### `[output]`
| フィールド | 型 | 必須 | デフォルト | 説明 |
|---|---|---|---|---|
| `path` | `PathBuf` | 任意 | 未指定 | 出力先パス（省略時は CLI の `-o` が必須） |
| `width` | `u32` | 任意 | `1920` | 出力幅（`yuv420p` 利用時は偶数必須） |
| `height` | `u32` | 任意 | `1080` | 出力高さ（`yuv420p` 利用時は偶数必須） |
| `fps` | `f64` | 任意 | `30.0` | 出力フレームレート（`> 0`） |
| `fit` | `FitMode` | 任意 | `"contain"` | `"contain"` / `"cover"` / `"stretch"` |
| `background` | `String` | 任意 | `"#000000"` | `contain` 時の余白背景色 (`#RRGGBB`) |
| `video` | `VideoCodecConfig` | 任意 | 下記デフォルト | `[output.video]` 映像エンコード設定 |
| `audio` | `AudioCodecConfig` | 任意 | 下記デフォルト | `[output.audio]` 音声エンコード設定 |

#### `[output.video]` / `[output.audio]` デフォルト（macOS / Windows 互換標準）
| セクション | フィールド | デフォルト | 互換性の理由 |
|---|---|---|---|
| `output.video` | `codec` | `"libx264"` | macOS・Windows・ブラウザ・スマホで最も広く再生可能な H.264 |
| `output.video` | `profile` | `"high"` | QuickTime Player / Windows 標準プレイヤーともに安定再生可能 |
| `output.video` | `pixel_format` | `"yuv420p"` | `yuv444p` や 10bit 出力による QuickTime / Windows 再生不可を防止 |
| `output.video` | `crf` | `20` | 見た目劣化が少なくファイルサイズも抑えられる標準品質 |
| `output.video` | `preset` | `"medium"` | 圧縮効率とエンコード速度の標準バランス |
| `output.video` | `bitrate` | 未指定 | 任意指定（指定時は `crf` の代わりにビットレート制御を使用） |
| `output.audio` | `codec` | `"aac"` | MP4 コンテナで最も標準的な音声コーデック（AAC-LC） |
| `output.audio` | `bitrate` | `"192k"` | 一般的な高品質ステレオ音声 |
| `output.audio` | `sample_rate` | `48000` | 映像制作・標準プレイヤーでの標準サンプルレート |
| `output.audio` | `channels` | `2` | ステレオ統一 |

#### `[[clips]]` 共通・種別別フィールド
- **共通任意フィールド**:
  - `fit`: `Option<FitMode>`（`output.fit` を上書き）
  - `fade_in`: `Option<DurationSpec>`（クリップ先頭の黒・無音からのフェードイン）
  - `fade_out`: `Option<DurationSpec>`（クリップ末尾の黒・無音へのフェードアウト）
  - `transition_out`: `Option<Transition>`（次クリップへのトランジション。最後のクリップには指定不可）
- **`type = "image"`**:
  - `path` (必須): 画像ファイルパス
  - `duration` (必須): 表示時間（`> 0`）
- **`type = "video"`**:
  - `path` (必須): 動画ファイルパス
  - `start` (任意, デフォルト `0`): 切り出し開始位置
  - `end` (任意): 切り出し終了位置（`duration` とは排他）
  - `duration` (任意): 切り出し長さ（`end` とは排他。両方省略時は `start` から動画末尾まで）
  - `volume` (任意, デフォルト `1.0`): 音量倍率（`>= 0.0`）
  - `mute` (任意, デフォルト `false`): `true` の場合は元音声を破棄し無音化
- **`type = "color"`**:
  - `color` (必須): `#RRGGBB` 形式の色コード
  - `duration` (必須): 表示時間（`> 0`）

#### `transition_out`
| フィールド | 型 | 必須 | 説明 |
|---|---|---|---|
| `type` | `TransitionType` | 必須 | `"none"`, `"fade"`, `"fadeblack"`, `"fadewhite"`, `"dissolve"`, `"wipeleft"`, `"wiperight"`, `"wipeup"`, `"wipedown"`, `"slideleft"`, `"slideright"`, `"circleopen"`, `"circleclose"` 等 |
| `duration` | `DurationSpec` | 条件付き | `type != "none"` のとき必須（`> 0`） |

#### `[bgm]`
| フィールド | 型 | 必須 | デフォルト | 説明 |
|---|---|---|---|---|
| `path` | `PathBuf` | 必須 | - | 音声ファイルパス (MP3, WAV, AAC, FLAC, OGG 等) |
| `volume` | `f64` | 任意 | `0.3` | 音量倍率（`>= 0.0`） |
| `loop` | `bool` | 任意 | `true` | 動画総尺より短い場合にループ再生するか |
| `start` | `DurationSpec` | 任意 | `0.0` | 音源ファイル側の開始オフセット |
| `fade_in` | `DurationSpec` | 任意 | `0.0` | フェードイン時間 |
| `fade_out` | `DurationSpec` | 任意 | `0.0` | 動画末尾に向けたフェードアウト時間 |

---

## 6. アーキテクチャ設計

### 処理パイプライン全体像

```mermaid
flowchart LR
    A["scenario.toml"] --> B["Scenario Loader\n(TOML Parse & Path Resolve)"]
    B --> C["Media Prober\n(ffprobe JSON)"]
    C --> D["Timeline Resolver\n& Validator"]
    D --> E["FFmpeg Planner\n(filter_complex 生成)"]
    E --> F{"--dry-run ?"}
    F -- "Yes" --> G["コマンド & フィルタ表示"]
    F -- "No" --> H["FFmpeg Runner\n(実行・進捗監視・安全書出)"]
    H --> I["output.mp4"]
```

### レイヤと責務

1. **CLI Layer (`cli.rs`, `main.rs`)**
   - `clap` による引数解析、サブコマンド振り分け、終了コード変換。
2. **Scenario Layer (`scenario/`)**
   - `toml` によるデシリアライズ、`DurationSpec` のパース、シナリオファイル配置ディレクトリを基準としたパス解決。
3. **Media Probe Layer (`media/`)**
   - `MediaProber` トレイトを定義し、本番実装で `ffprobe -v quiet -print_format json -show_format -show_streams` を実行。
   - 動画の長さ、映像ストリーム有無・解像度（回転メタデータ考慮後の実効サイズ）、音声ストリーム有無を取得。
   - `doctor` 機能で `ffmpeg -version` / `-filters` / `-encoders` を検査。
4. **Timeline & Validation Layer (`timeline/`)**
   - 曖昧さのない確定モデル `ResolvedTimeline` を構築（例: 動画クリップの `end` / `duration` 省略を `ffprobe` 結果から確定秒数へ解決）。
   - 全バリデーションを集約実行し、複数エラーをまとめて報告。
5. **FFmpeg Planner Layer (`ffmpeg/planner.rs`, `ffmpeg/filter_graph.rs`)**
   - `ResolvedTimeline` から入力引数リスト、`filter_complex` スクリプト、出力エンコード引数を持つ `FfmpegPlan` を純粋関数的に生成。
6. **FFmpeg Runner Layer (`ffmpeg/runner.rs`, `ffmpeg/progress.rs`, `ui/`)**
   - 一時フィルタスクリプトファイルの書き出し（FFmpeg 7+/9.1 では `-/filter_complex`、FFmpeg 6 以下では `-filter_complex_script` を自動判定）。
   - 一時出力ファイルへの書き出し → 正常終了時のアトミックリネーム。
   - `ffmpeg -progress pipe:1 -nostats` によるリアルタイム進捗表示と、`stderr` ログ収集。
   - `SIGINT` / `SIGTERM` 時の子プロセス終了および一時ファイルクリーンアップ。

### ディレクトリ構成案

```text
reel/
├── Cargo.toml
├── README.md
├── docs/
│   └── design.md
├── examples/
│   └── basic/
│       └── scenario.toml
├── src/
│   ├── main.rs
│   ├── lib.rs
│   ├── cli.rs
│   ├── error.rs
│   ├── scenario/
│   │   ├── mod.rs
│   │   ├── schema.rs
│   │   ├── loader.rs
│   │   └── duration.rs
│   ├── media/
│   │   ├── mod.rs
│   │   ├── probe.rs
│   │   └── doctor.rs
│   ├── timeline/
│   │   ├── mod.rs
│   │   ├── model.rs
│   │   ├── resolver.rs
│   │   └── validator.rs
│   ├── ffmpeg/
│   │   ├── mod.rs
│   │   ├── filter_graph.rs
│   │   ├── planner.rs
│   │   ├── progress.rs
│   │   └── runner.rs
│   └── ui/
│       ├── mod.rs
│       └── progress_bar.rs
└── tests/
    └── e2e_render.rs
```

---

## 7. FFmpeg パイプライン詳細設計

複数の動画・画像を破綻なく結合するため、`concat demuxer` ではなく **`filter_complex` ベースの正規化パイプライン** を採用します。

### 7.1 クリップ単位の入力と正規化

各クリップ `i` について、映像 `[vi]` と音声 `[ai]` のペアを必ず同一フォーマット・同一時間長で出力します。

#### 映像ストリームの正規化 `[vi]`
1. **ソース入力**:
   - `image`: `-loop 1 -framerate <fps> -t <dur> -i <path>`
   - `video`: `-ss <start> -t <dur> -i <path>`（フィルタ側で `trim=duration=<dur>,setpts=PTS-STARTPTS` により長さを厳密化）
   - `color`: フィルタソース `color=c=<hex>:s=<W>x<H>:r=<fps>:d=<dur>`
2. **アスペクト比調整 (`fit`)**:
   - `contain`: `scale=<W>:<H>:force_original_aspect_ratio=decrease,pad=<W>:<H>:(ow-iw)/2:(oh-ih)/2:color=<bg>`
   - `cover`: `scale=<W>:<H>:force_original_aspect_ratio=increase,crop=<W>:<H>`
   - `stretch`: `scale=<W>:<H>`
3. **フォーマット・タイムベース統一**:
   - `setsar=1,fps=<fps>,format=<pix_fmt>,setpts=PTS-STARTPTS,settb=AVTB`
   - ※ `xfade` は全入力の解像度・SAR・フレームレート・ピクセルフォーマット・タイムベースの一致を要求するため、`setsar=1` と `settb=AVTB` を明示します。
4. **単体フェード（指定時）**:
   - `fade=t=in:st=0:d=<fade_in>`
   - `fade=t=out:st=<dur - fade_out>:d=<fade_out>`

#### 音声ストリームの正規化 `[ai]`
1. **音声あり動画 (`!mute && media.has_audio`)**:
   - `atrim=duration=<dur>,asetpts=PTS-STARTPTS,volume=<vol>,aformat=sample_fmts=fltp:sample_rates=<sr>:channel_layouts=<layout>,apad=whole_dur=<dur>,atrim=0:<dur>`
   - ※ `apad` + `atrim=0:<dur>` により、元動画の音声トラックが映像より数ミリ秒短い/長い場合でも厳密に映像長 `<dur>` に揃え、後段の `concat` / `acrossfade` での音ズレを防ぎます。
2. **音声なしクリップ (`image` / `color` / 無音動画 / `mute = true`)**:
   - `anullsrc=channel_layout=<layout>:sample_rate=<sr>,atrim=0:<dur>,asetpts=PTS-STARTPTS`
3. **単体フェード（指定時）**:
   - `afade=t=in:st=0:d=<fade_in>`
   - `afade=t=out:st=<dur - fade_out>:d=<fade_out>`

### 7.2 連結ステージ（カット繋ぎとトランジションの混在アルゴリズム）

`xfade` フィルタは `duration=0` のカット繋ぎを直接表現できないため、以下の 2 段階グループ化アルゴリズムを採用します。

1. **セグメント分割**:
   - `transition_out` が `none`（または未指定）で繋がる連続クリップ群を 1 つの「セグメント」にまとめる。
   - セグメント内に複数クリップがある場合は `concat=n=K:v=1:a=1[sv_m][sa_m]` で結合し、セグメント長 `seg_dur[m] = Σ clip_dur` とする。
2. **セグメント間トランジション結合**:
   - セグメントが 1 つのみ（全区間カット繋ぎ）の場合はそのまま `[v_main][a_main]` とする。
   - セグメントが複数ある場合は、`m = 0 .. M-2` に対して順次 `xfade` / `acrossfade` を適用する。
   - 累積長 `acc_dur` の初期値を `seg_dur[0]` とし、各ステップ `m` について:
     - `offset_m = acc_dur - trans_dur[m]`
     - 映像: `[v_acc][sv_{m+1}]xfade=transition=<type>:duration=<trans_dur[m]>:offset=<offset_m>[v_next]`
     - 音声: `[a_acc][sa_{m+1}]acrossfade=d=<trans_dur[m]>:c1=tri:c2=tri[a_next]`
     - `acc_dur = acc_dur + seg_dur[m+1] - trans_dur[m]`
3. **最終総尺**:
   - `total_duration = acc_dur`

```mermaid
flowchart LR
    subgraph Norm ["1. 各クリップ正規化"]
        C0["Clip 0 (Image)\n3.0s"] --> N0["[v0][a0]"]
        C1["Clip 1 (Video)\n5.0s"] --> N1["[v1][a1]"]
        C2["Clip 2 (Video)\n4.0s"] --> N2["[v2][a2]"]
    end

    subgraph Seg ["2. 連続カット区間を concat"]
        N0 --> CAT["concat (n=2)\nSeg 0 = 8.0s"]
        N1 --> CAT
    end

    subgraph Trans ["3. トランジション結合"]
        CAT --> XF["xfade (fade, d=1.0, offset=7.0)\nacrossfade (d=1.0)"]
        N2 --> XF
    end

    subgraph Mix ["4. BGM ミキシング (任意)"]
        BGM["BGM Input\nloop + trim + afade + volume"] --> AMIX["amix (normalize=0)"]
        XF -- "[a_main]" --> AMIX
    end

    XF -- "[v_main]" --> OUT["Output Encode\n(H.264 yuv420p High / AAC / faststart)"]
    AMIX -- "[a_out]" --> OUT
```

### 7.3 BGM ミキシングステージ（`[bgm]` 指定時）

- BGM 入力オプション:
  - `loop = true` の場合: `-stream_loop -1 -ss <bgm.start> -t <total_duration> -i <bgm.path>`
  - `loop = false` の場合: `-ss <bgm.start> -t <total_duration> -i <bgm.path>`
- フィルタ処理:
  - `aformat=sample_fmts=fltp:sample_rates=<sr>:channel_layouts=<layout>,volume=<bgm.volume>`
  - `fade_in > 0` 時: `afade=t=in:st=0:d=<fade_in>`
  - `fade_out > 0` 時: `afade=t=out:st=<fade_out_start>:d=<fade_out>`（`fade_out_start = min(bgm_effective_dur, total_duration) - fade_out`）
- メイン音声との合成:
  - `[a_main][a_bgm]amix=inputs=2:duration=first:dropout_transition=0:normalize=0[a_out]`
  - ※ `normalize=0` を指定することで、`amix` が入力数に応じて元音量を自動減衰してしまう挙動を防ぎ、シナリオの `volume` 指定が直感通りに効くようにします。

### 7.4 出力エンコード設定（クロスプラットフォーム互換標準）
- 長大な `filter_complex` による OS 引数長制限 (`ARG_MAX`) を回避するため、フィルタグラフは一時ファイルへ書き出し、FFmpeg バージョンに応じて `-/filter_complex <tmp_file>`（FFmpeg 7+ / 9.1 確認済み）または `-filter_complex_script <tmp_file>`（FFmpeg 6 以下）で渡す。
- デフォルト出力オプション（MP4 / H.264 / AAC-LC）:
  - `-map [v_out] -map [a_out]`
  - `-c:v libx264 -profile:v high -crf 20 -preset medium -pix_fmt yuv420p`
  - `-c:a aac -b:a 192k -ar 48000 -ac 2`
  - `-movflags +faststart`（MP4 の `moov` アトムを先頭へ配置し、Web や標準プレイヤーでの即座の再生開始・シークを可能にする）
- 出力先ファイル保護:
  - 出力先と同じディレクトリに `.<stem>.reel-tmp.<ext>`（拡張子を維持して FFmpeg のコンテナ判別を保証）として書き出し、FFmpeg が終了コード `0` で完了した時点で目的パスへアトミックにリネームする。

### 7.5 大規模シナリオへの将来対応（スケーラビリティ設計）
Single-pass `filter_complex` はクリップ数 1〜30 本程度で高速・無劣化に動作します。数十〜数百本を超えるシナリオへ拡張できるよう、`ResolvedTimeline` と `ExecutionStrategy` を分離し、将来的にクリップ単位・チャンク単位の 2-pass レンダリング戦略を差し込める構造にしておきます。

---

## 8. バリデーション仕様

`reel validate` および `reel build` の実行前に以下を検証し、失敗時は該当クリップ番号（1 始まり）・フィールド名・解決策を含めて報告します。

| カテゴリ | チェック内容 |
|---|---|
| スキーマ | `version == 1`、`clips` が 1 件以上、出力パスがシナリオまたは `-o` で指定されていること |
| 出力設定 | `width > 0`, `height > 0`, `fps > 0`、`yuv420p` 利用時は `width`・`height` が偶数、色コードが `#RRGGBB` 形式であること |
| ファイル存在 | 全 `image` / `video` / `bgm` のファイルが存在し読み取り可能であること、出力先既存時に `--overwrite` なしならエラー |
| メディア妥当性 | `ffprobe` で対象メディアが解析可能、`video` は映像ストリームを持ち尺 `> 0`、`bgm` は音声ストリームを持つこと |
| 時間範囲 | `duration > 0`、`video` で `start >= 0`、`end` と `duration` が同時指定されていないこと、`start < source_duration`、`end <= source_duration`、`start < end` |
| フェード整合性 | クリップ内で `fade_in + fade_out <= clip_duration`、BGM で `fade_in + fade_out <= total_duration` |
| トランジション整合性 | 最後のクリップに `transition_out` が設定されていないこと。各クリップ `i` に対し、直前のトランジション長 `t_{i-1}` と自身の `t_i` の合計がクリップ長未満であること (`t_{i-1} + t_i < clip_duration[i]`) |

---

## 9. エラーハンドリング・進捗監視・中断処理

- **進捗監視**:
  - `ffmpeg -progress pipe:1 -nostats -loglevel error` を使用して `stdout` から `out_time_us=<microseconds>` / `speed=<x>` / `progress=continue|end` を逐次読み取り、`total_duration` に対する割合を `indicatif` のプログレスバーに反映。
- **エラー出力**:
  - `stderr` は専用スレッドでバッファリングし、FFmpeg が非ゼロ終了した場合に実行コマンドと `stderr` 出力を表示。
- **シグナル処理**:
  - `ctrlc` クレートで `SIGINT` / `SIGTERM` を捕捉し、実行中の `ffmpeg` 子プロセスを終了させた上で一時ファイル（フィルタスクリプト・一時出力ファイル）を確実に削除する。

---

## 10. 依存クレート選定

非同期ランタイム（`tokio`）は導入せず、標準ライブラリの同期 I/O + スレッドでシンプル・軽量・高速ビルドな構成とします。

| クレート | 用途 |
|---|---|
| `clap` (`derive`) | CLI 引数・サブコマンド定義 |
| `serde`, `serde_json` | シナリオおよび `ffprobe` JSON のデシリアライズ |
| `toml` | TOML シナリオファイルのパース |
| `thiserror` | 構造化されたドメインエラー型定義 |
| `anyhow` | CLI エントリポイントでのエラー集約・コンテキスト付与 |
| `indicatif` | プログレスバー表示 |
| `tempfile` | `filter_complex_script` 等の一時ファイル管理 |
| `ctrlc` | `SIGINT` / `SIGTERM` 時のクリーンアップ |
| `tracing`, `tracing-subscriber` | `--verbose` 時の構造化デバッグログ |
| *(dev)* `assert_cmd`, `predicates` | CLI 結合テスト |

---

## 11. テスト戦略

1. **ユニットテスト（外部プロセス不要）**
   - `DurationSpec` パーサ（秒数・`ms`・`MM:SS`・`HH:MM:SS`・異常系）
   - 相対パス解決・TOML シナリオ読み込み
   - `MockMediaProber` を用いた `TimelineResolver` と `Validator` の網羅テスト（トランジション長境界、無音動画、終了位置超過など）
   - `FfmpegPlanner` の生成する `filter_complex` 文字列・オフセット計算のテスト（単一クリップ、カット繋ぎのみ、トランジション混在、BGM ループあり/なし）
2. **E2E 結合テスト（実 `ffmpeg` / `ffprobe` 利用）**
   - リポジトリに重いメディアバイナリを置かず、テスト実行時に `ffmpeg -f lavfi`（`testsrc`, `sine`, `color`）で軽量な動画・静止画・BGM を一時ディレクトリへ自動生成する。
   - `reel validate` / `reel build --dry-run` / `reel build` を実際に実行し、生成された MP4 を `ffprobe` で検証する（解像度、FPS、コーデック、`yuv420p`、映像・音声ストリーム有無、期待総尺との許容誤差チェック）。

---

## 12. 実装マイルストーン

1. **M1: プロジェクト初期化 & CLI 骨格**
   - `cargo init`、クレート設定、`cli.rs`、`error.rs`、`reel init`、`reel doctor` 実装
2. **M2: シナリオパーサ & `ffprobe` 連携**
   - `scenario/`（TOML スキーマ、時間パーサ、パス解決）、`media/probe.rs` 実装
3. **M3: タイムライン解決 & バリデータ**
   - `timeline/`（確定タイムライン構築、全バリデーションルール実装）、`reel validate` 完成
4. **M4: FFmpeg プランナ & ランナー**
   - `ffmpeg/`（正規化、セグメント分割 + `xfade`/`acrossfade`、BGM ミキシング、進捗パース、アトミック出力、中断処理）、`reel build` 完成
5. **M5: E2E テスト & ドキュメント整備**
   - 合成素材を使った E2E テスト一式、`examples/basic/scenario.toml` と `README.md` 整備

---

## 13. 決定事項（合意ログ）

- **設定ファイル形式**: **TOML** (`scenario.toml`) を採用（依存クレート `toml`）。
- **スコープ**: テキスト・テロップ描画や画像のズーム・パン演出は不要（スコープ外）とし、複数動画・画像・単色の結合、正規化、フェード、トランジション、BGM 合成に集中する。
- **エンコード標準**: macOS / Windows 双方で再生互換性の高い **MP4 (`+faststart`) + H.264 (`libx264`, `profile = high`, `yuv420p`, `crf = 20`) + AAC-LC (`48kHz`, ステレオ, `192k`)** をデフォルトとする。
