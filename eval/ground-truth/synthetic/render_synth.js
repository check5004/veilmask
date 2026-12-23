// usage: node render_synth.js <dir with NN-name.html and sizes.json> 
const { chromium } = require('playwright'); const fs = require('fs'); const path = require('path');
(async () => {
  const dir = process.argv[2]; const sizes = JSON.parse(fs.readFileSync(path.join(dir, 'sizes.json')));
  const b = await chromium.launch();
  for (const [file, w, h] of sizes) {
    const p = await b.newPage({ viewport: { width: w, height: h }, deviceScaleFactor: 1 });
    await p.goto('file://' + path.join(dir, file)); await p.waitForLoadState('networkidle'); await p.evaluate(() => document.fonts.ready); await p.waitForTimeout(300);
    const out = path.join(dir, file.replace('.html', '.png')); await p.screenshot({ path: out }); await p.close(); console.log(out);
  }
  await b.close();
})();
