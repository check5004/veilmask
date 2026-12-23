# 検証用の別セット (holdout)

`eval/ground-truth/` を見ながら検出ルールを直すと、その 65 枚だけに合った調整になりやすい。
このフォルダーは、ルールを直したあとに「見ていない画面でも同じだけ良くなったか」を確かめるための別セットです。

**ここの見逃し一覧を見てルールを直さないでください。** 直すと別セットの意味がなくなります。
見逃しを調べるときは `eval/ground-truth/` を使い、ここは採点だけに使います。

## 中身

| パス | 内容 |
| --- | --- |
| `annotations.json` | 正解 (13 枚・1,221 領域)。形式は `eval/ground-truth/annotations.json` と同じ |
| `images/` | 画面画像 (1440×900) |
| `html/` | 画像の元の HTML |
| `gemini-raw/` | 注釈モデルの出力そのまま |
| `tools/gen_html.py` | 画面の HTML をモデルに書かせるスクリプト |
| `tools/to_annotations.py` | モデルの出力を `annotations.json` にまとめるスクリプト |

## 作り方 (2026-12-23)

1. 画面の HTML は人ではなく `google/gemini-4-hydrogen` に書かせた (`tools/gen_html.py`)。指示したのは画面の種類だけ
   (問い合わせ管理、スプリントボード、メール、チャット、決済、端末、給与、病院、不動産、請求、校務、配送、フランス語の CRM)。
   ルールを書いた側が画面を作ると、ルールに合う画面になってしまうため。
2. Playwright で 1440×900 に描画した。15 枚のうち 2 枚は真っ白に描画されたので外した。
3. 正解は `eval/ground-truth/` と同じ指示 (`../ground-truth/prompt.md`) で同じモデルに付けさせ、人の確認はしていない。

氏名・会社名・住所・番号・キーはすべてモデルが作った架空の値です。

## 採点

```sh
cargo run --release -p veilmask-cli --example eval_gt -- \
    --gt eval/holdout --cache target/eval-ocr-holdout --profile strict
```
