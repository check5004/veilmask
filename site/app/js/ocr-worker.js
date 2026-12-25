// Runs the two OCR models with onnxruntime-web.
//
// The processor is used first, because it works everywhere. The graphics chip
// is tried afterwards in the background, and used only if it gives the same
// answers faster.

import { MODELS, VENDOR, cpuRuntime, openDetector, openReader, readInto, withArgMax } from './models.js';
import { answer } from './rpc.js';
import { serve } from './sync.js';

let cpu;
let gpu = null;
let models;

answer({
  /** Load the models. Returns what they run on. */
  async init({ threads }) {
    const [det, rec] = await Promise.all([
      download(new URL('pp-ocrv5_mobile_det.onnx', MODELS), 'det'),
      download(new URL('pp-ocrv5_mobile_rec.onnx', MODELS), 'rec'),
    ]);
    models = { det, rec: withArgMax(rec) };
    cpu = new Cpu(threads);
    await cpu.start();
    started();
    return { device: cpu.name };
  },

  /** Try the graphics chip. Returns what the models run on from now on. */
  async tryGpu() {
    try {
      gpu = await openGpu();
    } catch (e) {
      console.warn('GPU not used:', e);
    }
    models = null;
    return { device: (gpu ?? cpu).name };
  },

  /** Answer blocking calls at a port of an engine worker. */
  connect({ port }) {
    serve(port, {
      async detect({ w, h }, data, inputBytes) {
        const map = await run((b) => {
          const input = new Float32Array(data, 0, 3 * w * h).slice();
          return b.detect(input, w, h);
        });
        new Float32Array(data, inputBytes, w * h).set(map);
      },
      /** `shapes`: lines, width and room for the answer of every batch. */
      recognize({ shapes }, data, inputBytes) {
        const total = shapes.reduce((sum, [, , room]) => sum + room, 0);
        let input = 0;
        let out = inputBytes;
        const batches = shapes.map(([n, w, room]) => {
          const b = { data, input, n, w, room, ids: out, conf: out + total * 4 };
          input += n * 3 * 48 * w * 4;
          out += room * 4;
          return b;
        });
        return run((b) => b.recognize(batches));
      },
    });
  },
});

// One call at a time: a session cannot run twice at once. The first ones wait
// for the models.
let started;
let queue = new Promise((resolve) => (started = resolve));

function run(work) {
  const result = queue.then(async () => {
    if (!gpu) return work(cpu);
    try {
      return await work(gpu);
    } catch (e) {
      // The driver was reset, or the memory of the graphics chip is full.
      console.warn('GPU failed, using the CPU from now on:', e);
      gpu = null;
      self.postMessage({ event: 'device', device: cpu.name });
      return work(cpu);
    }
  });
  queue = result.catch(() => {});
  return result;
}

class Cpu {
  constructor(threads) {
    this.threads = threads;
    this.name = `CPU ×${threads}`;
  }

  async start() {
    const [detect, ...readers] = await Promise.all([
      cpuRuntime(this.threads).then((ort) => openDetector(ort, models.det, 'wasm')),
      ...Array.from({ length: this.threads }, () => Reader.start()),
    ]);
    this.detect = detect;
    this.readers = readers;
  }

  /** Returns the number of steps of every batch. */
  async recognize(batches) {
    const steps = [];
    const lines = batches.flatMap((b, i) => Array.from({ length: b.n }, (_, line) => [i, line]));
    // The longest first, so that none is left alone at the end.
    lines.sort(([a], [b]) => batches[b].w - batches[a].w);
    const work = this.readers.map(async (reader) => {
      for (let next; (next = lines.shift()); ) {
        const [i, line] = next;
        steps[i] = await reader.read(batches[i], line);
      }
    });
    // Even if one fails, the others must be done with the shared memory.
    for (const { reason } of await Promise.allSettled(work)) if (reason) throw reason;
    return steps;
  }
}

/** A worker that reads one line after the other. */
class Reader {
  static async start() {
    const r = new Reader();
    r.worker = new Worker(new URL('./reader-worker.js', import.meta.url), { type: 'module' });
    await r.send({ model: models.rec });
    return r;
  }

  send(message) {
    return new Promise((resolve, reject) => {
      this.worker.onmessage = ({ data }) =>
        data.error === undefined ? resolve(data) : reject(new Error(data.error));
      this.worker.onerror = (e) => reject(new Error(e.message || 'worker error'));
      this.worker.postMessage(message);
    });
  }

  async read(batch, line) {
    return (await this.send({ batch, line })).steps;
  }
}

async function openGpu() {
  const adapter = await navigator.gpu?.requestAdapter({ powerPreference: 'high-performance' });
  if (!adapter || adapter.info?.isFallbackAdapter) return null;
  const ort = await import(new URL('ort.webgpu.bundle.min.mjs', VENDOR));
  const packed = await fetch(new URL('ort-wasm-simd-threaded.asyncify.wasm.gz', VENDOR));
  if (!packed.ok) throw new Error(`HTTP ${packed.status}`);
  const unpacked = packed.body.pipeThrough(new DecompressionStream('gzip'));
  ort.env.wasm.wasmBinary = await new Response(unpacked).arrayBuffer();
  ort.env.wasm.numThreads = 1;
  ort.env.webgpu.powerPreference = 'high-performance';
  const label = [adapter.info?.vendor, adapter.info?.architecture].filter(Boolean).join(' ');
  const detect = await openDetector(ort, models.det, 'webgpu');
  const read = await openReader(ort, models.rec, 'webgpu');
  const candidate = {
    name: label ? `GPU (${label})` : 'GPU',
    detect,
    async recognize(batches) {
      const steps = [];
      for (const b of batches) steps.push(await readInto(read, b));
      return steps;
    },
  };

  // Both must read a test picture the same way.
  const a = await trial(candidate);
  const b = await run(() => trial(cpu));
  const wrong = b.map.reduce((n, v, i) => n + (v > 0.3 !== a.map[i] > 0.3), 0);
  const inked = b.map.reduce((n, v) => n + (v > 0.3), 0);
  const same = b.ids.every((v, i) => v === a.ids[i]);
  console.info(
    `GPU ${a.ms.toFixed(0)} ms, CPU ${b.ms.toFixed(0)} ms, ` +
      `${wrong} of ${inked} pixels differ, text ${same ? 'the same' : 'differs'}`,
  );
  if (!inked || wrong > inked * 0.02 || !same) throw new Error('wrong results');
  return a.ms < b.ms ? candidate : null;
}

/** Find and read text in a test picture. The first run does not count. */
async function trial(backend) {
  const page = testPicture(960, 640);
  const line = testPicture(320, 48);
  const [n, count, room] = [4, 4, 4 * 42];
  const input = line.byteLength * n * count;
  const data = new SharedArrayBuffer(input + room * count * 8);
  for (let i = 0; i < n * count; i++) new Float32Array(data).set(line, i * line.length);
  const batches = Array.from({ length: count }, (_, i) => ({
    data,
    input: i * n * line.byteLength,
    n,
    w: 320,
    room,
    ids: input + i * room * 4,
    conf: input + (count + i) * room * 4,
  }));
  let ms;
  let map;
  for (let i = 0; i < 2; i++) {
    const started = performance.now();
    map = await backend.detect(page.slice(), 960, 640);
    await backend.recognize(batches);
    ms = performance.now() - started;
  }
  return { ms, map, ids: new Uint32Array(data, input, room).slice() };
}

/** Lines of text as a normalised model input. */
function testPicture(w, h) {
  const c = new OffscreenCanvas(w, h).getContext('2d', { willReadFrequently: true });
  c.fillStyle = '#fff';
  c.fillRect(0, 0, w, h);
  c.fillStyle = '#111';
  c.font = '30px sans-serif';
  for (let y = 36; y < h; y += 60) c.fillText('Taro 03-1234-5678', 8, y);
  const { data } = c.getImageData(0, 0, w, h);
  const out = new Float32Array(3 * w * h);
  for (let i = 0; i < w * h; i++) {
    for (let k = 0; k < 3; k++) out[k * w * h + i] = data[i * 4 + 2 - k] / 127.5 - 1;
  }
  return out;
}

async function download(url, what) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url.pathname}: HTTP ${response.status}`);
  const total = Number(response.headers.get('content-length')) || 0;
  const parts = [];
  let loaded = 0;
  const reader = response.body.getReader();
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    parts.push(value);
    loaded += value.length;
    self.postMessage({ event: 'download', what, loaded, total });
  }
  return new Uint8Array(await new Blob(parts).arrayBuffer());
}
