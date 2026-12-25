// Uses the browser version in Chrome the way a person would, and checks that
// nothing it hands out still shows the made-up secrets.
//
//   scripts/build-web.sh dist
//   npm install --no-save playwright-core
//   node scripts/e2e-web.mjs dist          (needs a display for the live mask)
//   node scripts/e2e-web.mjs https://veilmask.tates.app    (the published one)

import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { readFile } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { extname, join, normalize } from 'node:path';

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT ?? 'playwright-core');
const root = process.argv[2];
const TOKEN = `ghp_${'A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8'}`;
const MAIL = 'hanako.sato@example.com';

function check(ok, what) {
  if (!ok) throw new Error(`FAILED: ${what}`);
  console.log(`ok: ${what} (${Math.round(performance.now() / 1000)} s)`);
}

// ------------------------------------------- a server that knows _headers

const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.svg': 'image/svg+xml' };

async function serve() {
  const rules = [];
  for (const line of (await readFile(join(root, '_headers'), 'utf8')).split('\n')) {
    if (line.startsWith('/')) rules.push([line.trim(), []]);
    else if (/^\s+\S/.test(line)) rules.at(-1)[1].push(line.trim().split(/: (.*)/s));
  }
  const server = createServer(async (req, res) => {
    const asked = normalize(new URL(req.url, 'http://x').pathname);
    let path = asked;
    if (path.endsWith('/')) path += 'index.html';
    if (!existsSync(join(root, path))) return res.writeHead(404).end();
    res.setHeader('Content-Type', TYPES[extname(path)] ?? 'application/octet-stream');
    for (const [rule, headers] of rules) {
      const fits = rule.endsWith('*') ? asked.startsWith(rule.slice(0, -1)) : asked === rule;
      if (fits) for (const [k, v] of headers) res.setHeader(k, v);
    }
    res.end(await readFile(join(root, path)));
  });
  await new Promise((r) => server.listen(0, 'localhost', r));
  return { server, origin: `http://localhost:${server.address().port}` };
}

// ------------------------------------------------------------- test data

/** Runs in the page: a screen with secrets, as PNG or as a scrolling video. */
async function draw({ lines, video }) {
  const canvas = Object.assign(document.createElement('canvas'), { width: 640, height: 360 });
  const g = canvas.getContext('2d');
  const paint = (y) => {
    g.fillStyle = '#fff';
    g.fillRect(0, 0, 640, 360);
    g.fillStyle = '#111';
    g.font = '20px monospace';
    lines.forEach((l, i) => g.fillText(l, 20, y + 50 * i));
  };
  paint(60);
  let blob;
  if (video) {
    const recorder = new MediaRecorder(canvas.captureStream(10), { mimeType: 'video/webm;codecs=vp8' });
    const chunks = [];
    recorder.ondataavailable = (e) => chunks.push(e.data);
    const stopped = new Promise((r) => (recorder.onstop = r));
    recorder.start();
    for (let i = 0; i < 16; i++) {
      await new Promise((r) => setTimeout(r, 100));
      paint(60 - Math.max(0, i - 5) * 4);
    }
    recorder.stop();
    await stopped;
    blob = new Blob(chunks);
  } else {
    blob = await new Promise((r) => canvas.toBlob(r, 'image/png'));
  }
  return [...new Uint8Array(await blob.arrayBuffer())];
}

// ------------------------------------------------------------------ steps

const { server, origin } = /^https?:/.test(root) ? { origin: new URL(root).origin } : await serve();
const browser = await chromium.launch({
  channel: process.env.PLAYWRIGHT ? undefined : 'chrome',
  headless: !process.env.DISPLAY,
  args: ['--auto-select-tab-capture-source-by-title=SOURCE', '--auto-select-desktop-capture-source=SOURCE'],
});
const context = await browser.newContext({ locale: 'ja-JP', viewport: { width: 1360, height: 1000 } });
const elsewhere = [];
context.on('request', (r) => {
  if (!/^(blob|data):/.test(r.url()) && !r.url().startsWith(origin)) elsewhere.push(r.url());
});
const page = await context.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(e.message));
page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));

const masks = () => page.locator('.overlay rect.mask').count();
const until = (test, arg, timeout = 40_000) => page.waitForFunction(test, arg, { timeout });
const button = (name) => page.getByRole('button', { name, exact: true });

async function open(name, bytes) {
  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), button('＋ 追加').click()]);
  await chooser.setFiles({ name, mimeType: '', buffer: Buffer.from(bytes) });
  await page.locator('.tab.on', { hasText: name }).waitFor();
}

async function save(click) {
  const [download] = await Promise.all([page.waitForEvent('download'), click()]);
  return { name: download.suggestedFilename(), bytes: await readFile(await download.path()) };
}

try {
  await page.goto(`${origin}/app/`);
  await until(() => document.documentElement.dataset.ready);
  check(await page.evaluate(() => crossOriginIsolated), 'the page is isolated');

  await button('テキストを貼り付ける').click();
  await page.locator('.editor.text textarea').fill(`status ok\ntoken=${TOKEN}\nmail ${MAIL}`);
  await until(() => /SECRET|PERSONAL/.test(document.querySelector('.masked').textContent));
  const text = await page.locator('.masked').textContent();
  check(!text.includes(TOKEN) && !text.includes(MAIL) && text.includes('status ok'), 'text is masked');

  const lines = ['Project status board', `mail: ${MAIL}`, 'all checks passed', `token=${TOKEN}`];
  await open('shot.png', await page.evaluate(draw, { lines }));
  await until(() => document.querySelectorAll('.overlay rect.mask').length >= 2);
  const image = await save(() => button('保存').click());
  await open(image.name, image.bytes);
  await until((name) => document.querySelector('#toast').textContent.includes(`${name}: `), image.name);
  check((await masks()) === 0, 'the saved image has nothing left to hide');

  await open('rec.webm', await page.evaluate(draw, { lines, video: true }));
  await until(() => document.querySelectorAll('.overlay rect.mask').length >= 2);
  await button('マスクした動画を作る').click();
  await page.locator('.notice.done').waitFor({ timeout: 180_000 });
  check(/再検証で、隠すべき文字が残っていない/.test(await page.locator('.notice.done').textContent()), 'the video is verified');
  const video = await save(() => page.locator('.notice.done button').click());
  await open(video.name, video.bytes);
  await button('検証だけ実行').click();
  await page.locator('.notice', { hasText: /検証 OK|要確認/ }).waitFor({ timeout: 180_000 });
  check(await page.locator('.notice.good').count(), 'the saved video has nothing left to hide');

  if (process.env.DISPLAY) {
    const source = await context.newPage();
    await source.goto(`data:text/html,<title>SOURCE</title><body style="font:24px monospace"><p>status ok<p>mail ${MAIL}`);
    await page.bringToFront();
    await button('ライブマスク').click();
    const [share] = await Promise.all([page.waitForEvent('popup'), button('開く').click()]);
    await button('選ぶ').click();
    await share.locator('body.on').waitFor({ timeout: 25_000 });
    check(/隠している箇所 [1-9]/.test(await page.locator('.status').textContent()), 'the live mask covers the address');
    await button('すぐに隠す').click();
    check(!(await share.locator('body.on').count()), 'the live mask can be taken down');
    await button('また見せる').click();
    await share.close();
    const [again] = await Promise.all([page.waitForEvent('popup'), button('開く').click()]);
    await again.locator('body.on').waitFor({ timeout: 25_000 });
    check(true, 'a new window gets the picture although nothing has changed');
  } else {
    console.log('skipped: the live mask needs a display');
  }
  check(elsewhere.length === 0, `nothing is requested from other servers ${elsewhere.slice(0, 3)}`);
  check(errors.length === 0, `no errors in the console ${errors}`);
} catch (e) {
  await page.screenshot({ path: 'e2e-web.png' }).catch(() => {});
  console.error(e.message, errors);
  process.exitCode = 1;
}
await browser.close();
server?.close();
