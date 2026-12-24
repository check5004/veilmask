// Film samples/recording.html one frame at a time.
// Usage: node film.cjs <page.html> <out.mp4> <seconds>
// Needs Playwright (Chromium) and ffmpeg.
const { chromium } = require('playwright');
const { spawn } = require('child_process');
const { once } = require('events');
const { pathToFileURL } = require('url');

(async () => {
  const [page, out, seconds] = process.argv.slice(2);
  const browser = await chromium.launch();
  const tab = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  await tab.goto(pathToFileURL(page).href);
  await tab.evaluate(() => document.fonts.ready);
  const ffmpeg = spawn('ffmpeg', ['-loglevel', 'error', '-y', '-f', 'image2pipe', '-c:v', 'mjpeg', '-r', '30', '-i', '-',
    '-c:v', 'libx264', '-crf', '16', '-pix_fmt', 'yuv420p', out], { stdio: ['pipe', 'inherit', 'inherit'] });
  const done = once(ffmpeg, 'close');
  for (let i = 0; i < seconds * 30; i++) {
    await tab.evaluate((t) => at(t), i / 30);
    if (!ffmpeg.stdin.write(await tab.screenshot({ type: 'jpeg', quality: 95 }))) await once(ffmpeg.stdin, 'drain');
  }
  ffmpeg.stdin.end();
  const [code] = await done;
  await browser.close();
  process.exit(code);
})();
