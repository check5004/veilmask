<p align="center"><img src="assets/brand/banner.png" alt="veilmask — Mask secrets and personal data in text, images and video. 100% offline." width="100%"></p>

# veilmask

**テキスト・画像・動画に写り込んだシークレットや個人情報を、完全ローカルで自動マスクするアプリ**（ブラウザ版 / Windows / macOS / Linux、Rust 製）

🌐 **インストールせずに使う（ブラウザ版）**: <https://veilmask.tates.app/app/>

📖 **イラストと画面写真つきの紹介・使い方ページ**: <https://veilmask.tates.app/>

> Local-only, cross-platform tool that masks secrets and personal information in text, images and videos before you share them with AI or upload them. Written in Rust. MIT OR Apache-2.0.

- 🔒 **完全ローカル**：アプリはネットワークに一切接続しません。OCR モデルも同梱です。ブラウザ版も処理はすべてブラウザの中で行い、ファイルをどこにも送りません。
- 🗂 **機密レベルで分類**：シークレット / 個人情報 / システム固有ID / インフラ情報 / 手がかり（日時・金額・番号）の 5 段階。用途別プロファイルで「ログ解析ではシークレットだけ隠す」などを切り替え。
- 🎞 **動画で 1 フレームもマスクが剥がれない設計**：変化した部分だけを読む解析 + スクロール・ウィンドウ移動への追従 + 書き出しと同時に全フレームを再検証。書き出し済みの動画を後から「検証だけ実行」もできます。
- 📡 **画面共有のライブマスク**：会議で見せる画面を取り込み、機密を隠した映像だけを専用ウィンドウに出します。会議アプリではそのウィンドウを共有します。
- 🧭 **画面の配置も見て検出**：「氏名」などの項目名の隣の値、郵便番号のまわりの住所、表の列、別の場所に出てくる同じ氏名もまとめて隠します。
- 🧹 **メタデータ除去**：画像の EXIF / GPS、動画の位置情報・撮影機器・字幕/データトラックをすべて削除。
- ✍️ **手動マスク**：画像・動画の上をドラッグで追加。動画では内容に追従します。
- 📋 **Ctrl+V で追加**：クリップボードの画像・ファイル・テキストをそのまま貼り付け。

## ブラウザ版

<https://veilmask.tates.app/app/> を開くだけで使えます。テキスト・画像・動画・画面共有のライブマスクに対応し、検出のルールとマスクの処理はアプリ版と同じ Rust のコードです（WebAssembly）。

- パソコンの Chrome / Edge の新しい版をおすすめします。初回だけ OCR モデルなど約 30 MB を読み込みます。
- ファイルを送る先がありません。ページの Content Security Policy で、配信元のサーバー以外との通信をブラウザに禁止させています（[`site/_headers`](site/_headers)）。
- マスクの余白、常に隠す語句、独自ルールなどの設定は、そのブラウザの中（localStorage）だけに保存します。

アプリ版との違い:

| | ブラウザ版 | アプリ版 |
|---|---|---|
| 動画の処理時間（4 コア、CPU だけ） | アプリ版のおよそ 3 倍 | — |
| 動画の大きさ | 書き出した動画をメモリに置くため、長い録画には不向き | 制限なし |
| 読み込める動画 | ブラウザが再生できる形式（MP4 / MOV / WebM / MKV など） | FFmpeg が読める形式すべて |
| ライブマスク | Chrome / Edge。共有用ウィンドウは一部でも見える位置に置く | アプリのウィンドウとして動く |
| まとめて処理・自動化 | できない | `veilmask-cli` |
| ネット接続 | 開くときに必要 | 不要 |

## 使い方（アプリ版）

1. [Releases](../../releases) から OS に合ったファイルをダウンロードして展開します。
2. `veilmask`（Windows は `veilmask.exe`、macOS は `veilmask.app`）を起動します。
3. ファイルをドロップするか、**Ctrl+V** で画像・ファイル・テキストを貼り付けます。
4. 上部の **プロファイル** と **隠す種類** を選びます。画像は自動で OCR され、検出箇所が色付きの枠で表示されます。
   - **塗りつぶし枠**は今の設定で隠す場所、**薄い破線**は今は隠さないが別のモードなら隠れる場所です。色は種類を表します。
   - 破線にカーソルを合わせると、どのモードで隠れるかが出ます。右クリックでその場所だけ隠せます（画像・動画）。
   - モードの一覧や「隠す種類」にカーソルを合わせると、選ぶと隠れる場所が強調されます。凡例の種類名をクリックすると、その種類も隠します。
5. **余白** のスライダーで、文字とマスクの縁の間隔を調整できます（文字の高さの 0〜150%、既定 0%）。文字の端が見えるときは大きくしてください。値は次回の起動時にも引き継ぎます。
6. 必要ならドラッグで手動マスクを追加し、**保存** します。保存したファイルにはメタデータが残りません。

### プロファイル（既定）

| プロファイル | 隠すもの | 用途 |
|---|---|---|
| ログ解析 (シークレットのみ) | シークレット | ログを AI に解析させる |
| AI・ネットへのアップロード | シークレット + 個人情報 | 同じ値は同じ仮名（`<PERSONAL:email#1>`）に置換 |
| 画面共有・録画 | + システム固有ID | 結合テストの録画など |
| 顧客提出資料 (すべて) | + インフラ情報 | 顧客に渡す資料 |
| とにかく全部隠す (最大) | + 手がかり（日時・金額・番号・読めない文字）、英数字 ID、数字だけの行 | 見せてよいものまで隠れても漏らしたくないとき |

さらに次の 2 つを用意しています。

- **すべての文字を隠す**（上部のチェック / CLI `--all-text`）：OCR で見つかった文字をすべて隠します。チャットやメールの一覧のように、人名やメッセージをルールでは見分けられない画面向けです。
- **常に隠す語句**（左の「検出ルール」→「常に隠す語句」）：自分や家族の名前・フリガナ・住所・会社名などを 1 行に 1 つ登録すると、どのプロファイルでも必ず隠します。保存先は設定ファイルと同じフォルダの `always_mask.txt` です。

よく使う操作: **Ctrl+Z** 元に戻す / **Ctrl+Y**・**Ctrl+Shift+Z** やり直す / **Ctrl+S** 保存・書き出し / **Ctrl+C** マスク済み画像をコピー / **Ctrl+O** 開く / **Ctrl+V** 貼り付け / **Delete** 選択したマスクを削除 / **Esc** 選択解除

### 独自ルール（会員IDなど）

設定ファイルに追加します（例: [`examples/config.toml`](examples/config.toml)）。

- Windows: `%APPDATA%\veilmask\config.toml`
- macOS: `~/Library/Application Support/veilmask/config.toml`
- Linux: `~/.config/veilmask/config.toml`

```toml
[[rules]]
id = "member_id"
name = "会員ID"
class = "system"          # secret | personal | system | infra | context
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
veilmask-cli -p screen_share video recording.mp4 --analyze-every 2   # 速い解析
veilmask-cli -p screen_share video recording.masked.mp4 --check-only # 書き出し済みを検証だけ
veilmask-cli -p strict --all-text image chat.png                     # 文字をすべて隠す
veilmask-cli -p screen_share --padding 50 image shot.png             # 文字の周りの余白を広げる (既定 0%)
veilmask-cli strip photo.jpg            # メタデータ除去のみ
veilmask-cli rules                      # ルールとプロファイルの一覧
veilmask-cli spec                       # マシン性能と有効な機能
```

### 画面共有のライブマスク

1. 左の **🖥 画面共有のライブマスク** を開き、取り込むウィンドウ（または画面）を選んで **▶ 開始** を押します。プロファイルは「画面共有・録画」がおすすめです。
2. **veilmask 共有用** ウィンドウが開きます。会議アプリの「画面を共有」では、ウィンドウの一覧からこれを選びます。**元の画面やデスクトップ全体は共有しないでください。**
3. 必ず隠したい場所は、プレビューの上をドラッグして指定します（右クリックで削除）。**すぐに隠す** を押すと、共有用ウィンドウが無地になります。

- 文字を読み終えて隠した画面だけを出し、それまでは直前の安全な画面のままにします。そのため元の画面より少し遅れます。CPU だけ（4 コア）の場合の目安は、文字入力などの小さな変化で 0.1〜0.3 秒、スクロール中や画面の切り替えで 1〜3 秒ほどです。
- 上下が切れて途中までしか見えていない行は、全体が見えるまで表示しません。
- 共有用ウィンドウは最小化しないでください（会議アプリに映らなくなります）。画面全体を取り込むときは、共有用ウィンドウを別の画面に置いてください。
- ウィンドウ単位の取り込みでは、別ウィンドウとして開くメニューやダイアログは映らないことがあります。
- macOS では「システム設定 → プライバシーとセキュリティ → 画面収録」の許可が必要です。
- Linux は X11 で動作を確認しています。Wayland は試験的な対応で、デスクトップ環境によっては画面全体しか選べず、マウスポインターは表示されません。
- 4 コア・メモリ 6 GB 未満の PC では使えません。

### 動画について

- 動画には FFmpeg を使います。どの OS 版にも LGPL 版 FFmpeg を同梱しています（macOS 版は公式ソースから GPL 部分なしでビルドしたもので、ソース一式もリリースに添付しています）。
- 解析・書き出し・検証（マスク後のフレームをもう一度 OCR）は同時に進み、検証で見つかった取りこぼしは自動で修正して再書き出しします。仕組みは [docs/DESIGN.md](docs/DESIGN.md) を参照してください。
- 解析の速さを選べます（アプリでは既定が「標準 (2フレームおき)」）。間引いたフレームは前後のマスクを引き継いで広めに隠し、書き出し後の検証で全フレームを確認します。
- 急ぐときは「書き出し後に再検証」を切って書き出し、あとで書き出した動画を追加して **🔍 検証だけ実行** すると、隠すべき文字が見えているフレームの一覧が出ます（クリックでそのフレームへ移動）。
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

- Linux 版は glibc 2.39 以降（Ubuntu 24.04 / Debian 13 相当以降）が必要です。アプリの起動には `libpipewire-0.3` も必要です（デスクトップ版の Ubuntu / Debian には最初から入っています）。macOS 版は Apple Silicon 用です。

- 自動検出は OCR で読めた文字が対象です。極端に小さい文字・低コントラストの文字・手書きは読めないことがあります。重要な箇所は手動マスクを併用してください。
- ライブマスクも OCR で読めた文字だけを隠します。動画のような書き出し後の再検証はできないため、絶対に見せられないものは「必ず隠す場所」を指定するか、画面に出さないでください。
- 動画の OCR は Windows では DirectML、macOS では Core ML で GPU を使います（使えなければ CPU）。CPU だけの場合の目安（4 コア、2228x1194・30fps・10 秒のスクロールし続ける画面録画、検証込み）: 全フレーム解析で約 2 分、2 フレームおきで約 1 分 40 秒、4 フレームおきで約 1 分 25 秒。
- 名前だけが並ぶ画面（チャットの相手一覧など）の人名は、よくある姓や敬称・項目名がないと見分けられません。「すべての文字を隠す」か「常に隠す語句」を使ってください。

## 開発

```sh
scripts/fetch-models.sh models          # OCR モデル (SHA-256 検証付き)
export VEILMASK_MODELS=$PWD/models
cargo run -p veilmask-app               # GUI
cargo test --workspace
scripts/e2e.sh target/release/veilmask-cli   # 動画の E2E テスト (ffmpeg, Pillow が必要)
scripts/e2e-live.sh target/release/veilmask-cli target/release/examples/live_video   # ライブマスクの E2E テスト
```

ブラウザ版は次の手順で作ります。できあがった `dist/` を配信すれば動きます（`site/_headers` のヘッダーが必要です）。

```sh
scripts/build-web.sh dist
npm install --no-save playwright-core && node scripts/e2e-web.mjs dist   # Chrome での E2E テスト
```

Linux でのビルドには `libpipewire-0.3-dev libclang-dev libxcb1-dev` が必要です。

リリースは `v0.1.0` のようなタグを push すると GitHub Actions が 3 OS 分をビルドして公開します。

## ライセンス

MIT OR Apache-2.0。アイコン・ロゴなどの素材とその出典は [assets/README.md](assets/README.md)、同梱物のライセンスは [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) を参照してください。
