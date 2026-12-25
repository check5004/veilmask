// Starts the workers and connects them to each other.
//
//   page ── engine (editor, reader, video job, live mask) ── ocr
//                         └── media

import { MODELS } from './models.js';
import { WorkerClient } from './rpc.js';

const worker = (file) => new URL(file, import.meta.url);

/** Threads for the OCR models: about one for every real processor core. */
export function threads(cores = navigator.hardwareConcurrency || 2) {
  return Math.min(8, Math.max(Math.min(cores, 4), Math.ceil(cores / 2)));
}

/** An engine worker, and the shared flag that stops it while it is busy. */
class EngineClient extends WorkerClient {
  constructor(name) {
    super(worker('./engine-worker.js'), name);
    this.flag = new Int32Array(new SharedArrayBuffer(4));
  }

  /** End the running job. */
  cancel() {
    Atomics.store(this.flag, 0, 1);
  }
}

export class Backend {
  constructor() {
    /** `(loaded, total)` in bytes. */
    this.ondownload = () => {};
    this.ondevice = () => {};
    /** A worker that cannot be replaced has failed. */
    this.onbroken = () => {};
    this.rules = { config: '', always: '' };
    this.engines = new Set();
    this.media = new WorkerClient(worker('./media-worker.js'), 'media');
    this.media.ondeath = (why) => this.broken(why);
  }

  /**
   * Start the editor's engine and return the catalogue. The models are loaded
   * in the meantime: `ocrReady` resolves when text can be read.
   */
  async start() {
    const sizes = new Map();
    this.ocr = new WorkerClient(worker('./ocr-worker.js'), 'ocr');
    this.ocr.ondeath = (why) => this.broken(why);
    this.ocr.onevent = (e) => {
      if (e.event === 'device') this.ondevice(e.device);
      if (e.event === 'download') {
        sizes.set(e.what, [e.loaded, e.total]);
        const sum = (i) => [...sizes.values()].reduce((n, s) => n + s[i], 0);
        this.ondownload(sum(0), sum(1));
      }
    };
    this.ocrReady = this.ocr.call('init', { threads: threads() }).then((r) => {
      this.ondevice(r.device);
    });
    this.ocrReady.catch(() => {});
    const dict = await fetch(new URL('ppocrv5_dict.txt', MODELS));
    if (!dict.ok) throw new Error(`HTTP ${dict.status}`);
    this.dict = await dict.text();
    return this.startEditor();
  }

  async startEditor() {
    const [editor, reader] = await Promise.all([this.engine('editor'), this.engine('reader')]);
    this.editor = editor.engine;
    this.reader = reader.engine;
    this.editor.ondeath = this.reader.ondeath = (why) => this.broken(why);
    return editor.catalog;
  }

  /** The text in a picture, to be given to `setLines` of the editor. */
  async readText(rgba, width, height) {
    await this.ocrReady;
    return this.reader.call('readText', { rgba, width, height }, [rgba.buffer]);
  }

  /** Move to the graphics chip if that is faster. */
  async tryGpu() {
    await this.ocrReady;
    const { device } = await this.ocr.call('tryGpu');
    this.ondevice(device);
  }

  async engine(name) {
    const engine = new EngineClient(name);
    const { port1, port2 } = new MessageChannel();
    this.engines.add(engine);
    await this.ocr.call('connect', { port: port2 }, [port2]);
    const catalog = await engine.call(
      'init',
      { dict: this.dict, ocrPort: port1, stop: engine.flag, ...this.rules },
      [port1],
    );
    return { engine, catalog };
  }

  close(engine) {
    engine.cancel();
    engine.close();
    this.engines.delete(engine);
  }

  /** Use other rules everywhere. Returns the new catalogue. */
  async configure(rules) {
    const catalog = await this.editor.call('configure', rules);
    this.rules = rules;
    return catalog;
  }

  /** Mask an open video. Returns the report and the new file. */
  async runVideo(id, profile, request, onprogress, started = () => {}) {
    const { engine } = await this.engine('video');
    try {
      started(engine);
      engine.onevent = onprogress;
      const { port1, port2 } = new MessageChannel();
      await this.media.call('startJob', { id, port: port2 }, [port2]);
      const report = await engine.call('runVideo', { port: port1, profile, request }, [port1]);
      const file = await this.media.call('endJob');
      return { report, ...file };
    } finally {
      this.close(engine);
      if (!this.media.dead) await this.media.call('endJob');
    }
  }

  broken(why) {
    if (this.dead) return;
    this.dead = true;
    for (const e of this.engines) e.cancel();
    this.onbroken(why);
  }
}
