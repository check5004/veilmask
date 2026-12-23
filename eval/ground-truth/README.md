# 検出評価用の正解データ (ground truth)

veilmask の検出精度を、開発者自身のスクリーンショットとは独立した画像で測るためのデータです。
1 枚の画面に合わせて調整すると過学習になるため、種類の違う画面を集め、隠すべき箇所と種類を付けています。

## 中身

| パス | 内容 |
|---|---|
| `images/` | 画面のスクリーンショット。Wikimedia Commons の自由ライセンス画像と、`synthetic/` で作った日本語の業務画面。出典・作者・ライセンスは [SOURCES.md](SOURCES.md) |
| `synthetic/` | 日本語の業務画面の生成元（架空データの HTML を Playwright で撮影）。`python3 gen_synth.py <dir> && node render_synth.js <dir>`。`synth_screens.py` が j01〜j15、`synth_screens2.py` が j16〜j36 |
| `annotations.json` | 正解データ本体。画像ごとの「隠すべき領域」と種類、誤検出しやすいアイコン類の位置 |
| `gemini-raw/` | モデルが返した JSON そのまま（座標は Gemini 形式 `[ymin, xmin, ymax, xmax]`、0〜1000） |
| `prompt.md` | モデルに渡した指示文（マスクの観点と種類の定義） |
| `tools/annotate.py` | 画像を 1 枚ずつ OpenRouter の `google/gemini-4-hydrogen` に送って注釈を得るスクリプト |
| `tools/build.py` | 注釈とレビュー結果をまとめて `annotations.json` と `SOURCES.md` を作るスクリプト |

## 作り方

1. 日本語の業務画面 36 枚を `synthetic/` で作った。EC の注文一覧・注文詳細、会員一覧、CRM、メール、社内チャット、端末、`.env`、請求書・見積書・送り状、DevTools、人事、問い合わせ・登録フォーム、アプリログ、スプレッドシート、会議の画面共有、チケット、プルリクエスト、クラウド管理画面、Postman、SQL クライアント、E2E テストの実行画面、予約表、Wiki、2 段階認証、スマホのチャット、エクスプローラー、ネットバンキング、コールセンター、予定表と、機密のないアイコン中心の画面（ダッシュボード、スマホ設定、アプリ一覧、ER 図）。氏名・住所・番号・キーは全て架空で、キーは公式の例示値か無効な乱数。電話番号は `0000` を含む存在しない番号にしている。
2. Wikimedia Commons から、メール、チャット、CRM、パスワード管理、API キー設定、DB 管理、端末、日本語 UI などの画面と、アイコンが多く機密のない画面を選んだ。Commons は自由ライセンスのみを受け入れるため、全て出典表示つきで再配布できる。
3. `google/gemini-4-hydrogen`（OpenRouter 経由、reasoning high、JSON スキーマ指定）に 1 枚ずつ読ませ、`prompt.md` の観点で隠すべき箇所と種類を出させた。
4. 人のレビュー: 2026-12-16 にリポジトリ管理者が全体を確認し、モデルの出力を正解として採用した（`review.status` が `accepted`）。レビューページで個別に直した画像は `fixed`。

`annotations.json` は全画像を正解として使ってよい。モデル由来の誤りが残っている可能性はあるので、評価で極端な結果が出た画像は `gemini-raw/` と画像を見比べること。

## annotations.json の形

```json
{
  "format": "veilmask-ground-truth/1",
  "classes": ["secret", "personal", "system", "infra", "context"],
  "images": [{
    "id": "01", "file": "images/01.png", "width": 1216, "height": 758,
    "source": {"title": "File:...", "url": "https://commons.wikimedia.org/...", "author": "...", "license": "..."},
    "review": {"status": "accepted | ok | fixed | hold", "note": ""},
    "regions": [{
      "id": "g3", "class": "personal", "kind": "email", "text": "bob@example.com",
      "bbox": [x, y, width, height], "box_norm": [x0, y0, x1, y1],
      "origin": "gemini | human", "human_edited": false, "confidence": "high"
    }],
    "removed_by_reviewer": [],
    "non_sensitive": [{"bbox": [x, y, width, height], "what": "toolbar icons"}]
  }]
}
```

- `bbox` は画像ファイルのピクセル座標、`box_norm` は 0〜1000 に正規化した座標。
- `class` は veilmask の `Class`（`crates/veilmask-core/src/class.rs`）と同じ 5 種類。`kind` は細目（`email`、`api_key`、`person_name` など、一覧は `prompt.md`）。
- `non_sensitive` は「隠してはいけないのに OCR が文字と誤読しやすい」アイコンやロゴの位置。誤検出の評価に使う。
- 同じ値が画面に複数回出る場合は、出現ごとに 1 領域。

## 採点ツール

```sh
scripts/fetch-models.sh /tmp/models
VEILMASK_MODELS=/tmp/models cargo run --release -p veilmask-cli --example eval_gt -- \
    --profile strict --detail --json report.json
```

- 1 回目は全画像を OCR して `target/eval-ocr/` に保存する（4 コアで 2 分ほど）。2 回目からは OCR を省き、ルールと配置の判定だけを数秒でやり直す。
- 出力は、正解領域のうちマスクが 50% 以上を覆った割合（`hit@50`）、80% 以上の割合（`hit@80`）、平均の被覆率。種類（`class`）別・言語別、`--detail` で細目（`kind`）別と画像別。
- `overmask` はどの正解領域にも重ならないマスクの面積の割合、`icon_fp` は `non_sensitive` のアイコンが半分以上隠れた数。
- `--json` には見逃した領域と、その場所で OCR が読んだ文字も入る。`EVAL_DISABLE=rule_a,rule_b` でルールを外した場合と比べられる。
- ルールを直したあとは、見ていない画面の別セット [`eval/holdout/`](../holdout/README.md) でも採点して、ここの 65 枚だけに合った調整になっていないか確かめる。

## 評価での使い方（目安）

- 見逃し: 正解領域のうち、veilmask のマスクが面積の 50% 以上を覆っていないもの。`secret` と `personal` の見逃しは特に重い。
- 誤検出: veilmask のマスクのうち、どの正解領域とも重ならないもの。`non_sensitive` に重なるものはアイコン誤読として別に数える。
- プロファイルごとに対象の `class` を絞って比べる（例: ログ用プロファイルは `secret` のみ）。

## 再生成

```sh
export OPENROUTER_API_KEY=...        # 課金されます（1 枚あたり約 $0.02〜0.05）
python3 tools/annotate.py <作業ディレクトリ>          # final.tsv の画像を順に注釈
python3 tools/build.py <作業ディレクトリ> . [reviews.json]
```
