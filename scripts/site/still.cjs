// Take a 2x screenshot of a sample page.
// Usage: node still.cjs <page.html> <out.png> <width> <height>
const { chromium } = require('playwright');
const { pathToFileURL } = require('url');

(async () => {
  const [page, out, width, height] = process.argv.slice(2);
  const browser = await chromium.launch();
  const tab = await browser.newPage({ viewport: { width: +width, height: +height }, deviceScaleFactor: 2 });
  await tab.goto(pathToFileURL(page).href);
  await tab.evaluate(() => document.fonts.ready);
  await tab.screenshot({ path: out });
  await browser.close();
})();
