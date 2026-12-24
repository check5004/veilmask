# veilmask アセット / Assets

アプリアイコン・ロゴ・バナーなど見た目回りの素材です。

## 一覧

| パス | 内容 | 用途 |
|---|---|---|
| `icon/veilmask.png` | 1024px アプリアイコン（角丸・透過） | 汎用マスター |
| `icon/png/veilmask-{16..512}.png` | 各サイズ PNG | Linux、ウィンドウアイコン（256px を `veilmask-app` が埋め込み） |
| `icon/veilmask.ico` | 16〜256px 入り ICO | Windows の exe アイコン（`crates/veilmask-app/build.rs`） |
| `icon/veilmask.icns` | 16〜1024px 入り ICNS（Apple のグリッドに合わせた余白と影） | macOS の `veilmask.app` |
| `icon/veilmask-macos-512.png` | macOS 版アイコンのプレビュー | ドキュメント用 |
| `brand/mark.svg` | アイコンのベクター版 | 48px 以下のアイコン、ロゴ |
| `brand/logo.svg` / `brand/logo-dark.svg` | 横組みロゴ（明るい背景用 / 暗い背景用） | README、Web |
| `brand/banner.png` | 1536×512 バナー | README 冒頭、リリースノート |
| `brand/social-preview.png` | 1280×640 | GitHub の Social preview（Settings → General → Social preview でアップロード） |
| `brand/source/*.png` | AI 生成の元画像（文字なし） | 再生成用のマスター |
| `linux/veilmask.desktop` | デスクトップエントリ | Linux のアーカイブに同梱 |

## デザイン

「機密を覆うヴェール」がモチーフです。3 本の行（テキスト）のうち 1 本がコーラル色の墨消しバー、その上を半透明のヴェールが覆います。
南京錠・盾・目など、セキュリティ製品でよく使われる記号は既存ブランドとの類似を避けるため使っていません。

| 色 | 値 |
|---|---|
| ティール（背景・左上） | `#038A9E` |
| ネイビー（背景・右下） | `#01154E` |
| コーラル（墨消し） | `#FD6951` |
| 文字（明るい背景） | `#0B1E3F` |

ワードマークは Inter Display（Medium + Bold）をアウトライン化しています。

## 出典とライセンス

- `brand/source/` の 3 枚は、OpenRouter 経由で OpenAI の **GPT Image 2.6 Sunburst**（`openai/gpt-image-2.6-sunburst`）で 2026-12-08 に生成しました。
  OpenAI の利用規約では、生成物（Output）の権利は利用者に帰属します。生成時のプロンプトは下記のとおりで、既存のロゴやキャラクターは参照していません。
  国によっては AI 生成物に著作権が発生しない場合がありますが、権利が及ぶ範囲で本プロジェクトと同じ **MIT OR Apache-2.0** で提供します。
- `brand/*.svg`、アイコンの小サイズ、バナーの文字組みは手作業（コード）で作成しました。MIT OR Apache-2.0。
- Inter: SIL Open Font License 1.1（© The Inter Project Authors）。ロゴ・バナーではグリフをアウトライン化した図形のみを使い、フォント自体は同梱していません。

### 生成プロンプト

<details><summary>icon-master.png（1:1）</summary>

> Original minimalist app icon artwork for an offline desktop tool that masks secrets and personal data. Square, full-bleed, edge-to-edge background (no rounded corners, no frame, no border). Background: rich gradient from deep teal (#0E7C86) at top-left to dark ink blue (#0B1E3F) at bottom-right. Centered bold geometric symbol with generous padding (symbol about 55% of canvas): a stylized letter-free mask made of three stacked horizontal rounded bars like redacted text lines; the middle bar is solid bright coral (#FF6B57), the top and bottom bars are white; a smooth sheer veil shape (a single elegant curved translucent white sheet) drapes over the right half of the bars, partially hiding them. Flat vector style with a subtle long soft shadow, very clean, readable at 32 pixels. No text, no letters, no padlock, no shield, no eye, no face, no theatre mask.

</details>

<details><summary>social-background.png（2:1、icon-master.png を参照画像に指定）</summary>

> Wide hero banner illustration for an open-source desktop app, matching the visual style and colors of image 1 (deep teal to dark ink-blue gradient, white rounded bars, coral redaction bar, sheer translucent veil). Composition: the LEFT 45% of the canvas is calm, empty gradient space reserved for a title (leave it completely empty, no text there). On the RIGHT side: an elegant floating arrangement of three abstract items slightly overlapping in perspective: a desktop screenshot window with grey placeholder text lines, a document page, and a short horizontal video film strip with three frames. In every item some lines are covered by solid opaque coral (#FF6B57) redaction bars. A single long sheer translucent veil of white fabric flows diagonally across the arrangement, gently covering parts of it. Flat vector style with soft depth and subtle glow, clean and modern, professional. Absolutely no text, no letters, no numbers, no logos, no padlock, no shield, no eye.

</details>

<details><summary>banner-background.png（3:1、icon-master.png を参照画像に指定）</summary>

> Very wide, short header banner illustration for a README, matching the visual style and colors of image 1 (deep teal to dark ink-blue gradient, white rounded bars, coral redaction bar, sheer translucent veil). The LEFT half of the canvas must be calm empty gradient space for a title (no text there). On the RIGHT half: a horizontal row of small abstract items floating in a line: a text log snippet with grey lines, a screenshot window, a photo card, and a video film strip; in each, some lines or regions are covered by solid opaque coral (#FF6B57) redaction bars. A sheer translucent white veil ribbon flows horizontally through the row, gently passing over the items. Flat vector style with soft depth, clean and modern. Absolutely no text, no letters, no numbers, no logos, no padlock, no shield, no eye.

</details>

### 紹介ページのイラスト（site/img/art-*.webp）

2026-12-24 に、同じく **GPT Image 2.6 Sunburst** で生成しました（参照画像なし、WebP に変換）。`art-end.webp` は `brand/source/banner-background.png` を変換したものです。
ページ内のほかの図は手作業（SVG）、画面写真は架空のデータで実際のアプリを撮ったものです（[scripts/site/README.md](../scripts/site/README.md)）。

5 枚に共通の指定:

> Bold flat vector illustration, clean geometric shapes, soft single light from top-left, simple two-tone shading, no outlines. Palette: teal #038A9E, deep navy #01154E, white, pale ice blue, coral #FD6951, a small touch of warm yellow. Absolutely no text, no letters, no numbers, no logos, no padlock, no shield, no eye symbol.

<details><summary>各イラストの内容</summary>

- `art-hero`（5:4、背景 #026F86）: A large silver laptop on a dark navy desk; on its screen a white app window with placeholder lines, four of them covered by solid opaque coral redaction bars. A long, sheer, translucent white veil sweeps in from the upper right and drapes across the right half of the screen. At the lower right, a cheerful young office worker with short dark hair and a coral sweater holds one index finger to their lips. Floating at the left: a document sheet, a photo card and a film strip, each with coral bars.
- `art-ai`（3:2、背景 #C9EFF0）: A young developer hands a tall document of log lines, three of them redacted, to a friendly rounded blue robot.
- `art-rec`（3:2、背景 #FFE6A8）: A tester in front of a big monitor being recorded; a wide film strip flows out, every frame with a coral bar at the same place.
- `art-client`（3:2、背景 #FFD9D2）: Two business people, one hands the other a neat white report with coral redaction bars.
- `art-meeting`（3:2、背景 #D3E2FF）: An online meeting on a laptop; the shared window has redacted lines under a sheer veil, with three video tiles of friendly people on the right.

</details>

## 作り直し方

Node.js + Playwright（Chromium）、Python 3 + Pillow + fonttools を使います。

```sh
cd assets/tools
# ロゴ（mark.svg を変えたら実行）
python3 make_logo.py /path/to/InterDisplay-Medium.otf /path/to/InterDisplay-Bold.otf ../brand
# アイコン一式
node render.cjs ../brand/mark.svg /tmp/mark-1024.png 1024 1024
python3 build_icons.py ../brand/source/icon-master.png /tmp/mark-1024.png ../icon
# バナー
node render.cjs "banner.html?bg=../brand/source/banner-background.png&w=1536&h=512&left=88" ../brand/banner.png 1536 512
node render.cjs "banner.html?bg=../brand/source/social-background.png&w=1280&h=640&left=72&k=0.92&narrow=1" ../brand/social-preview.png 1280 640
```
