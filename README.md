<p align="center"><img src="assets/brand/banner.png" alt="veilmask — Mask secrets and personal data in text, images and video. 100% offline." width="100%"></p>

# veilmask

**テキスト・画像・動画に写り込んだシークレットや個人情報を、完全ローカルで自動マスクするデスクトップアプリ**（Windows / macOS / Linux、Rust 製）

> Local-only, cross-platform tool that masks secrets and personal information in text, images and videos before you share them with AI or upload them. Written in Rust. MIT OR Apache-2.0.

- 🔒 **完全ローカル**：ネットワークには一切接続しません。OCR モデルも同梱です。
- 🗂 **機密レベルで分類**：シークレット / 個人情報 / システム固有ID / インフラ情報の 4 段階。用途別プロファイルで「ログ解析ではシークレットだけ隠す」などを切り替え。
- 🎞 **動画で 1 フレームもマスクが剥がれない設計**：全フレーム解析 + スクロール・ウィンドウ移動への追従 + 書き出し後の再 OCR 検証。
- 🧹 **メタデータ除去**：画像の EXIF / GPS、動画の位置情報・撮影機器・字幕/データトラックをすべて削除。
- ✍️ **手動マスク**：画像・動画の上をドラッグで追加。動画では内容に追従します。
- 📋 **Ctrl+V で追加**：クリップボードの画像・ファイル・テキストをそのまま貼り付け。

## 使い方

1. [Releases](../../releases) から OS に合ったファイルをダウンロードして展開します。
2. `veilmask`（Windows は `veilmask.exe`、macOS は `veilmask.app`）を起動します。
3. ファイルをドロップするか、**Ctrl+V** で画像・ファイル・テキストを貼り付けます。
4. 上部の **プロファイル** と **隠す種類** を選びます。画像は自動で OCR され、検出箇所が色付きの枠で表示されます。
5. 必要ならドラッグで手動マスクを追加し、**保存** します。保存したファイルにはメタデータが残りません。

### プロファイル（既定）

| プロファイル | 隠すもの | 用途 |
|---|---|---|
| ログ解析 (シークレットのみ) | シークレット | ログを AI に解析させる |
| AI・ネットへのアップロード | シークレット + 個人情報 | 同じ値は同じ仮名（`<PERSONAL:email#1>`）に置換 |
| 画面共有・録画 | + システム固有ID | 結合テストの録画など |
| 顧客提出資料 (すべて) | + インフラ情報 | 顧客に渡す資料 |

### 独自ルール（会員IDなど）

設定ファイルに追加します（例: [`examples/config.toml`](examples/config.toml)）。

- Windows: `%APPDATA%\veilmask\config.toml`
- macOS: `~/Library/Application Support/veilmask/config.toml`
- Linux: `~/.config/veilmask/config.toml`

```toml
[[rules]]
id = "member_id"
name = "会員ID"
class = "system"          # secret | personal | system | infra
pattern = '\bM\d{8}\b'

[[rules]]
id = "customer_names"
name = "顧客名リスト"
class = "personal"
keywords = ["株式会社サンプル", "山田太郎"]
```

### コマンドライン

```sh
veilmask-cli -p log_analysis text app.log -o app.masked.log
veilmask-cli -p customer_delivery image screenshot.png
veilmask-cli -p screen_share video recording.mp4 -o recording.masked.mp4
veilmask-cli strip photo.jpg            # メタデータ除去のみ
veilmask-cli rules                      # ルールとプロファイルの一覧
veilmask-cli spec                       # マシン性能と有効な機能
```

### 動画について

- 動画には FFmpeg を使います。Windows / Linux 版には LGPL 版 FFmpeg を同梱しています。macOS は `brew install ffmpeg` でインストールしてください。
- 処理は「解析 → 書き出し → 書き出したファイルを再 OCR して検証」の順に進み、検証で見つかった取りこぼしは自動で修正して再書き出しします。仕組みは [docs/DESIGN.md](docs/DESIGN.md) を参照してください。
- マスクは不透明な塗りつぶしです。シークレットはモザイク設定でも必ず塗りつぶします（モザイクやぼかしは復元される恐れがあるため）。

### Linux でアプリメニューに登録する（任意）

展開したフォルダで次を実行すると、アプリ一覧にアイコン付きで表示されます。

```sh
mkdir -p ~/.local/share/applications ~/.local/share/icons/hicolor/512x512/apps
sed "s|^Exec=veilmask|Exec=$PWD/veilmask|" veilmask.desktop > ~/.local/share/applications/veilmask.desktop
cp veilmask.png ~/.local/share/icons/hicolor/512x512/apps/veilmask.png
```

### macOS / Windows の初回起動

コード署名をしていないため、初回は警告が出ます。

- macOS: `veilmask.app` を右クリック → 開く。または `xattr -dr com.apple.quarantine veilmask.app`
- Windows: SmartScreen の「詳細情報」→「実行」

## 制限事項（現時点）

- Linux 版は glibc 2.39 以降（Ubuntu 24.04 / Debian 13 相当以降）が必要です。macOS 版は Apple Silicon 用です。

- 自動検出は OCR で読めた文字が対象です。極端に小さい文字・低コントラストの文字・手書きは読めないことがあります。重要な箇所は手動マスクを併用してください。
- 会議の画面共有をリアルタイムでマスクするライブモードは開発中です（起動時の性能判定で利用可否を切り替える予定）。
- 動画の解析は CPU で行うため時間がかかります（4 コアで 900x540・6 秒の動画が約 80 秒）。

## 開発

```sh
scripts/fetch-models.sh models          # OCR モデル (SHA-256 検証付き)
export VEILMASK_MODELS=$PWD/models
cargo run -p veilmask-app               # GUI
cargo test --workspace
scripts/e2e.sh target/release/veilmask-cli   # 動画の E2E テスト (ffmpeg, Pillow が必要)
```

リリースは `v0.1.0` のようなタグを push すると GitHub Actions が 3 OS 分をビルドして公開します。

## ライセンス

MIT OR Apache-2.0。アイコン・ロゴなどの素材とその出典は [assets/README.md](assets/README.md)、同梱物のライセンスは [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) を参照してください。
