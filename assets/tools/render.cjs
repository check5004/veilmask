// Render an SVG or HTML file to PNG with Playwright's Chromium.
// Usage: node render.cjs <in.svg|in.html> <out.png> <width> <height>
const { chromium } = require('playwright');
const path = require('node:path');
const fs = require('node:fs');

(async () => {
const [inp, out, w, h] = process.argv.slice(2);
const abs = path.resolve(inp.split('?')[0]);
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: +w, height: +h }, deviceScaleFactor: 1 });
if (abs.endsWith('.svg')) {
  await page.setContent(`<html><body style="margin:0;background:transparent"><img src="data:image/svg+xml;base64,${fs.readFileSync(abs).toString('base64')}" width="${w}" height="${h}" style="display:block"></body></html>`);
} else {
  // HTML may carry a query string: keep it out of path resolution.
  const [file, query] = inp.split('?');
  await page.goto('file://' + path.resolve(file) + (query ? '?' + query : ''));
}
await page.waitForLoadState('load');
await page.evaluate(() => document.fonts.ready);
await page.screenshot({ path: out, omitBackground: true, clip: { x: 0, y: 0, width: +w, height: +h } });
await browser.close();
})();
