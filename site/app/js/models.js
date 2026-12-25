// The two OCR models: text detection and text recognition (PP-OCRv5 mobile).

export const VENDOR = new URL('../vendor/ort-1.31.1/', import.meta.url);
export const MODELS = new URL('../models/ppocrv5/', import.meta.url);

/** onnxruntime-web on the processor. */
export async function cpuRuntime(threads) {
  const ort = await import(new URL('ort.wasm.bundle.min.mjs', VENDOR));
  ort.env.wasm.numThreads = threads;
  ort.env.wasm.wasmPaths = { wasm: new URL('ort-wasm-simd-threaded.wasm', VENDOR).href };
  return ort;
}

/** Finds text: the probability of text for every pixel. */
export async function openDetector(ort, model, provider) {
  const session = await ort.InferenceSession.create(model, options(provider));
  return async (input, w, h) => {
    const x = new ort.Tensor('float32', input, [1, 3, h, w]);
    return Object.values(await session.run({ x }))[0].data;
  };
}

/** Reads `n` lines of text. `model` must have been through `withArgMax`. */
export async function openReader(ort, model, provider) {
  const session = await ort.InferenceSession.create(model, options(provider));
  return async (input, n, w) => {
    const x = new ort.Tensor('float32', input, [n, 3, 48, w]);
    const { ids, conf } = await session.run({ x }, ['ids', 'conf']);
    // 64-bit integers, of which only the low half is used.
    const wide = new Uint32Array(ids.data.buffer, ids.data.byteOffset, ids.data.length * 2);
    return {
      steps: ids.dims[1],
      ids: Uint32Array.from({ length: ids.data.length }, (_, i) => wide[i * 2]),
      conf: conf.data,
    };
  };
}

/**
 * Read a batch, or only one line of it, from shared memory and put the answer
 * there. Returns the number of steps.
 */
export async function readInto(read, { data, input, n, w, room, ids, conf }, line = null) {
  const size = 3 * 48 * w;
  const [first, count] = line === null ? [0, n] : [line, 1];
  const pixels = new Float32Array(data, input + first * size * 4, count * size).slice();
  const out = await read(pixels, count, w);
  if (n * out.steps > room) throw new Error(`${out.steps} steps for a width of ${w}`);
  new Uint32Array(data, ids, room).set(out.ids, first * out.steps);
  new Float32Array(data, conf, room).set(out.conf, first * out.steps);
  return out.steps;
}

function options(provider) {
  return { executionProviders: [provider], graphOptimizationLevel: 'all', logSeverityLevel: 3 };
}

/**
 * The recognition model returns the probability of each of 18385 characters
 * at every step. Only the best one matters, and finding it in the model
 * saves copying some 10 MB for every few lines of text.
 *
 * A protocol buffer can be extended by appending to it: the nodes and outputs
 * below are added to those of the model's graph.
 */
export function withArgMax(model) {
  const from = 'fetch_name_0'; // the model's output: [lines, steps, characters]
  const str = (field, s) => bytes(field, new TextEncoder().encode(s));
  const int = (field, v) => [field << 3, ...varint(v)];
  const bytes = (field, b) => [(field << 3) | 2, ...varint(b.length), ...b];
  // AttributeProto: name = 1, i = 3, ints = 8, type = 20 (INT = 2, INTS = 7)
  const attribute = (name, value) => bytes(5, [...str(1, name), ...value]);
  const keepdims = attribute('keepdims', [...int(3, 0), 0xa0, 0x01, 2]);
  // NodeProto: input = 1, output = 2, name = 3, op_type = 4, attribute = 5
  const node = (op, output, axis) =>
    bytes(1, [...str(1, from), ...str(2, output), ...str(3, output), ...str(4, op), ...axis, ...keepdims]);
  // ValueInfoProto: name = 1, type = 2; TypeProto: tensor_type = 1, elem_type = 1
  const output = (name, type) => bytes(12, [...str(1, name), ...bytes(2, bytes(1, int(1, type)))]);
  const graph = [
    ...node('ArgMax', 'ids', attribute('axis', [...int(3, 2), 0xa0, 0x01, 2])),
    ...node('ReduceMax', 'conf', attribute('axes', [...int(8, 2), 0xa0, 0x01, 7])),
    ...output('ids', 7), // INT64
    ...output('conf', 1), // FLOAT
  ];
  const suffix = bytes(7, graph); // ModelProto.graph
  const out = new Uint8Array(model.length + suffix.length);
  out.set(model);
  out.set(suffix, model.length);
  return out;
}

function varint(v) {
  const out = [];
  for (; v > 127; v = Math.floor(v / 128)) out.push((v % 128) | 128);
  out.push(v);
  return out;
}
