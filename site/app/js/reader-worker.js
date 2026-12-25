// Reads lines of text with one processor core. The OCR worker starts one of
// these for every core: many small jobs side by side finish sooner than one
// after the other with all cores on each.

import { cpuRuntime, openReader, readInto } from './models.js';

let read;

self.onmessage = async ({ data: m }) => {
  try {
    if (m.model) {
      read = await openReader(await cpuRuntime(1), m.model, 'wasm');
      self.postMessage({});
      return;
    }
    self.postMessage({ steps: await readInto(read, m.batch, m.line) });
  } catch (e) {
    self.postMessage({ error: String(e?.message ?? e) });
  }
};
