// usage: node dom_boxes.js <html> <w> <h> <spec.json> <out.json>  — boxes of given strings in the rendered page
const { chromium } = require('playwright'); const fs = require('fs');
(async () => {
  const [html, w, h, specF, outF] = process.argv.slice(2); const spec = JSON.parse(fs.readFileSync(specF));
  const b = await chromium.launch(); const p = await b.newPage({ viewport: { width: +w, height: +h } });
  await p.goto('file://' + html); await p.waitForLoadState('networkidle'); await p.evaluate(() => document.fonts.ready);
  const regions = await p.evaluate(({ spec, W, H }) => {
    const out = []; const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT); const nodes = [];
    while (walker.nextNode()) nodes.push(walker.currentNode);
    for (const s of spec) for (const n of nodes) { let i = -1; const t = n.textContent;
      while ((i = t.indexOf(s.text, i + 1)) >= 0) { const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + s.text.length);
        for (const q of r.getClientRects()) { if (q.width < 1) continue;
          out.push({ box_2d: [q.top / H * 1000, q.left / W * 1000, q.bottom / H * 1000, q.right / W * 1000].map(v => Math.round(v)), text: s.text, class: s.class, kind: s.kind, confidence: 'high', note_ja: s.note }); } } }
    return out; }, { spec, W: +w, H: +h });
  fs.writeFileSync(outF, JSON.stringify(regions, null, 1)); console.log(regions.length); await b.close();
})();
