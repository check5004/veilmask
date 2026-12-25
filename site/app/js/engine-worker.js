// Runs the engine (Rust, compiled to WebAssembly).
//
// The page starts one of these for the editor, one for each video job and one
// for the live mask, so that a long job does not stop the others.

import init, { Veilmask } from '../wasm/veilmask_web.js';
import { readPixels } from './pixels.js';
import { answer, reply } from './rpc.js';
import { SyncClient } from './sync.js';

let engine;
let ocr;
let media;
/** Shared memory: 1 when the job is to stop. */
let stop;

/** What the engine calls. It takes a string as the message of an error. */
const host = {
  detect(input, w, h, out) {
    ocr.call('detect', { w, h }, input, [out]);
  },
  /** `table` has four numbers per batch; the last one is filled in. */
  recognize(inputs, table, ids, conf) {
    const shapes = [];
    for (let i = 0; i < table.length; i += 4) shapes.push([table[i], table[i + 1], table[i + 2]]);
    const steps = ocr.call('recognize', { shapes }, inputs, [ids, conf]);
    steps.forEach((s, i) => (table[i * 4 + 3] = s));
  },
  openReader: (output) => JSON.stringify(media.call('openReader', { output })),
  readFrame: (rgba) => media.call('readFrame', null, null, [rgba]),
  openWriter: (keepAudio) => void media.call('openWriter', { keepAudio }),
  writeFrame: (rgba) => void media.call('writeFrame', null, rgba),
  closeWriter: () => void media.call('closeWriter'),
  encoderName: () => media.call('encoder'),
  progress(stage, round, frame, total) {
    self.postMessage({ event: 'progress', stage, round, frame, total });
    return !Atomics.load(stop, 0);
  },
};

self.veilmaskHost = Object.fromEntries(
  Object.entries(host).map(([name, call]) => [
    name,
    (...args) => {
      try {
        return call(...args);
      } catch (e) {
        throw e.message;
      }
    },
  ]),
);

answer(
  {
    async init({ dict, ocrPort, config, always, stop: flag }) {
      await init();
      stop = flag;
      ocr = new SyncClient(ocrPort, stop);
      engine = new Veilmask(dict);
      return JSON.parse(engine.configure(config, always));
    },
    configure: ({ config, always }) => JSON.parse(engine.configure(config, always)),
    enable({ profile, cls, rules }) {
      const out = engine.enable(JSON.stringify(profile), JSON.stringify(cls), JSON.stringify(rules));
      return out === undefined ? null : JSON.parse(out);
    },
    scanText: ({ profile, text }) => JSON.parse(engine.scan_text(JSON.stringify(profile), text)),

    /** Decode an image file. Returns its pixels too. */
    async openImage({ id, file }) {
      let width;
      let height;
      try {
        const bytes = new Uint8Array(await file.arrayBuffer());
        [width, height] = engine.open_image(id, bytes);
      } catch (e) {
        // Perhaps a format that only the browser knows (AVIF, HEIC).
        const picture = await createImageBitmap(file).catch(() => null);
        if (!picture) throw e;
        ({ width, height } = picture);
        const pixels = new Uint8Array(width * height * 4);
        await readPixels(picture, width, height, pixels);
        engine.open_pixels(id, pixels, width, height);
      }
      const rgba = engine.paint(id, '[]');
      return reply({ width, height, rgba }, [rgba.buffer]);
    },
    closeImage: ({ id }) => engine.close_image(id),
    readText: ({ rgba, width, height }) => engine.read_text(rgba, width, height),
    setLines: ({ id, lines }) => engine.set_lines(id, lines),
    places: ({ id, profile, padding }) =>
      JSON.parse(engine.places(id, JSON.stringify(profile), padding)),
    repad: ({ texts, padding }) => JSON.parse(engine.repad(JSON.stringify(texts), padding)),
    paint({ id, ops }) {
      const rgba = engine.paint(id, JSON.stringify(ops));
      return reply(rgba, [rgba.buffer]);
    },
    exportImage({ id, ops, ext, type }) {
      return new Blob([engine.export_image(id, JSON.stringify(ops), ext)], { type });
    },

    runVideo({ port, profile, request }) {
      media = new SyncClient(port, stop);
      try {
        return JSON.parse(engine.run_video(JSON.stringify(profile), JSON.stringify(request)));
      } catch (e) {
        if (Atomics.load(stop, 0)) throw new Error('cancelled');
        throw e;
      }
    },

    liveStart(args) {
      live?.stop();
      live = new Live(args);
    },
    liveRules: (args) => live?.setRules(args),
    liveFixed: ({ fixed, generation }) => live?.setFixed(fixed, generation),
    /** A picture from a browser that cannot hand over the stream. */
    liveFrame: ({ bitmap }) => live?.offer(bitmap),
    liveStop() {
      live?.stop();
      live = null;
    },
  },
  // After a trap the memory of the engine cannot be trusted any more.
  (e) => e instanceof WebAssembly.RuntimeError,
);

let live = null;

const LIVE_FPS = 10;
/** An unchanged picture is looked at again this often, in milliseconds. */
const IDLE = 250;

/** The live mask: takes the newest picture, masks it, hands it out. */
class Live {
  constructor({ stream, profile, padding, fixed, generation }) {
    this.running = true;
    this.newest = null;
    this.rgba = null;
    this.setFixed(fixed, generation);
    engine.live_stop();
    engine.live_rules(JSON.stringify(profile), padding);
    if (stream) this.listen(stream.getReader());
    this.loop().catch((e) => self.postMessage({ event: 'liveFailed', why: String(e?.message ?? e) }));
  }

  async listen(reader) {
    while (this.running) {
      const { value, done } = await reader.read();
      if (done) return;
      this.offer(value);
    }
    reader.cancel();
  }

  offer(frame) {
    this.newest?.close();
    this.newest = frame;
    this.wake?.();
  }

  setRules({ profile, padding, generation }) {
    engine.live_rules(JSON.stringify(profile), padding);
    this.generation = generation;
    this.wake?.();
  }

  /** Also asks for a new frame if nothing has changed. */
  setFixed(fixed, generation) {
    this.fixed = JSON.stringify(fixed);
    this.generation = generation;
    engine.live_redraw();
    this.wake?.();
  }

  stop() {
    this.running = false;
    this.newest?.close();
    this.newest = null;
    engine.live_stop();
    this.wake?.();
  }

  async loop() {
    while (this.running) {
      const started = performance.now();
      if (this.newest) await this.take();
      if (!this.running) return;
      if (this.rgba) this.mask(started);
      const rest = 1000 / LIVE_FPS - (performance.now() - started);
      await new Promise((r) => setTimeout(r, Math.max(0, rest)));
      if (!this.newest && this.running) await this.idle();
    }
  }

  /** Wait for a new picture or new settings, but not forever. */
  idle() {
    return new Promise((resolve) => {
      const timer = setTimeout(resolve, IDLE);
      this.wake = () => {
        clearTimeout(timer);
        resolve();
      };
    });
  }

  async take() {
    const frame = this.newest;
    this.newest = null;
    const width = frame.displayWidth ?? frame.width;
    const height = frame.displayHeight ?? frame.height;
    const bytes = width * height * 4;
    if (this.rgba?.length !== bytes) this.rgba = new Uint8Array(bytes);
    [this.width, this.height] = [width, height];
    try {
      await readPixels(frame, width, height, this.rgba);
    } finally {
      frame.close();
    }
  }

  mask(started) {
    const { width, height, generation } = this;
    const out = engine.live_frame(this.rgba, width, height, this.fixed);
    if (!out) {
      self.postMessage({ event: 'liveSame', generation });
      return;
    }
    const pixels = out.rgba();
    const canvas = new OffscreenCanvas(width, height);
    const image = new ImageData(new Uint8ClampedArray(pixels.buffer), width, height);
    canvas.getContext('2d', { alpha: false }).putImageData(image, 0, 0);
    const bitmap = canvas.transferToImageBitmap();
    const ms = performance.now() - started;
    const event = { event: 'live', bitmap, masks: out.masks, pass: out.pass, ms, generation };
    out.free();
    self.postMessage(event, [bitmap]);
  }
}
