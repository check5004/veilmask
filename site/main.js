// 紹介・使い方ページの動く部分：モードの見本、動画の再生、コピー、最新版へのリンク
{
  const $ = (s, el = document) => el.querySelector(s), $$ = (s, el = document) => [...el.querySelectorAll(s)];

  // モードを選ぶと、そのモードで実際にマスクした画像に切り替える
  const show = (m) => $$('#stage img').forEach((i) => { i.classList.toggle('on', i.dataset.m === m); i.alt = i.dataset.m === m ? i.dataset.alt : ''; });
  $$('#stage img').forEach((i) => { i.dataset.alt = i.alt; });
  $$('input[name=mode]').forEach((r) => r.addEventListener('change', () => show(r.value)));
  show($('input[name=mode]:checked').value);

  // 動画：見えているあいだだけ流す。動きを減らす設定の人には、ボタンを押すまで流さない
  const clip = $('#clip'), play = $('#play');
  let stopped = matchMedia('(prefers-reduced-motion: reduce)').matches;
  for (const e of ['play', 'pause']) clip.addEventListener(e, () => { play.textContent = clip.paused ? '再生する' : '止める'; });
  play.addEventListener('click', () => { stopped = !clip.paused; if (stopped) clip.pause(); else clip.play(); });
  new IntersectionObserver(([e]) => { if (!e.isIntersecting) clip.pause(); else if (!stopped) clip.play().catch(() => {}); }, { threshold: 0.3 }).observe(clip);

  for (const b of $$('[data-copy]')) b.addEventListener('click', async () => {
    const p = document.getElementById(b.dataset.copy);
    try { await navigator.clipboard.writeText(p.textContent.trim() + '\n'); b.textContent = 'コピーしました'; }
    catch { getSelection().selectAllChildren(p); b.textContent = '選択しました'; }
    setTimeout(() => { b.textContent = 'コピー'; }, 2500);
  });

  // 見ている人の OS を目立たせ、最新版のファイルへ直接リンクする。取れなければ GitHub の公開ページのまま
  const ua = navigator.userAgent, os = /Android|iPhone|iPad/.test(ua) ? '' : /Windows/.test(ua) ? 'windows' : /Mac/.test(ua) ? 'macos' : /Linux/.test(ua) ? 'linux' : '';
  const mine = os && $(`#os [data-os=${os}]`);
  if (mine) {
    mine.classList.add('you');
    $('#dl').textContent = `${$('h3', mine).textContent} 版をダウンロード`;
  }
  fetch('https://api.github.com/repos/check5004/veilmask/releases/latest').then((r) => (r.ok ? r.json() : Promise.reject(r.status))).then((rel) => {
    for (const li of $$('#os li')) {
      const a = rel.assets.find((x) => x.name.startsWith('veilmask-') && x.name.includes(`-${li.dataset.os}-`));
      if (!a) continue;
      $('.btn', li).href = a.browser_download_url;
      $('.btn', li).textContent = `${rel.tag_name} をダウンロード`;
      $('small', li).textContent = `${a.name}（${Math.round(a.size / 1e6)} MB）`;
    }
  }).catch(() => {});
}
