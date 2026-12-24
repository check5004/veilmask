# 紹介・使い方ページ（site/）

<https://veilmask.tates.app/> の中身です。ビルドはなく、`site/` のファイルがそのまま公開されます。
main に入ると、Cloudflare Pages の `veilmask` プロジェクトが自動で反映します。

手元で見るとき: `python3 -m http.server -d site 8000`

## 直すとき

- ダウンロードのボタンは、開いたときに GitHub の最新リリースを読んで付け替えます。新しい版を出してもページの変更は要りません。
- アプリの見た目や検出を変えたら、画像を作り直します。見本の氏名・番号・キーはすべて架空です（AWS のキーは AWS の説明書の見本）。実在の情報や実際の画面写真は使わないでください。

| 画像 | 作り方 |
|---|---|
| `demo-*.webp`, `video-compare.*`, テキストの例 | `scripts/site/build-demo.sh target/release/veilmask-cli` |
| `app-image`, `app-hover`, `app-finish`, `app-words` | `samples/console.html` の画像をアプリで開いて撮る |
| `app-video` | `samples/recording.html` の動画をアプリで開いて撮る |
| `app-live`, `live-source`, `live-share` | `samples/meeting.html` をウィンドウで開き、ライブマスクで取り込んで撮る |
| `art-*.webp` | 画像生成 AI で作成。プロンプトは [assets/README.md](../../assets/README.md) |

アプリの画面は、2 倍の細かさで撮るときれいです（Linux では `WINIT_X11_SCALE_FACTOR=2` で起動し、ウィンドウを 2560×1400 にする）。撮り直したら `site/index.html` の番号（`.pins b`）の位置も確かめてください。
