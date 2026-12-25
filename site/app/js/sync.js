// Blocking calls from one worker to another.
//
// The engine is compiled Rust that expects an answer when it calls a
// function, but reading text and decoding video are asynchronous in the
// browser. So they run in workers of their own, and the engine's worker sleeps
// (Atomics.wait) until the answer is in shared memory.

const DONE = 0; // 1 once the answer is there
const FAILED = 1;
const LENGTH = 2; // of the JSON answer, in bytes
const ANSWER_BYTES = 64 * 1024;

export class SyncClient {
  /**
   * @param {MessagePort} port the other end is given to `serve`
   * @param {Int32Array} stop set to 1 (shared memory) when nobody will answer
   *   any more, or the job is to be cancelled
   */
  constructor(port, stop) {
    this.port = port;
    this.stop = stop;
    this.control = new Int32Array(new SharedArrayBuffer(12));
    this.answer = new Uint8Array(new SharedArrayBuffer(ANSWER_BYTES));
    this.data = new SharedArrayBuffer(0);
  }

  /**
   * Call `op` and wait. `input` is sent along with it. `outputs` are filled
   * with what the other side wrote. Both are typed arrays on the caller's
   * memory. Returns what the other side returned.
   */
  call(op, args = null, input = null, outputs = []) {
    const bytes = outputs.reduce((n, o) => n + o.byteLength, input?.byteLength ?? 0);
    if (this.data.byteLength < bytes) {
      this.data = new SharedArrayBuffer(Math.ceil(bytes * 1.25));
    }
    if (input) new Uint8Array(this.data).set(asBytes(input));
    const { control, answer, data } = this;
    Atomics.store(control, DONE, 0);
    const inputBytes = input?.byteLength ?? 0;
    this.port.postMessage({ op, args, control, answer, data, inputBytes });
    while (Atomics.wait(control, DONE, 0, 250) === 'timed-out') {
      if (Atomics.load(this.stop, 0)) {
        // The answer may still come. It must not end up in a later call.
        this.control = new Int32Array(new SharedArrayBuffer(12));
        this.answer = new Uint8Array(new SharedArrayBuffer(ANSWER_BYTES));
        this.data = new SharedArrayBuffer(0);
        throw new Error('stopped');
      }
    }
    const text = new TextDecoder().decode(answer.slice(0, control[LENGTH]));
    if (control[FAILED]) throw new Error(text);
    let at = input?.byteLength ?? 0;
    for (const o of outputs) {
      asBytes(o).set(new Uint8Array(data, at, o.byteLength));
      at += o.byteLength;
    }
    return text ? JSON.parse(text) : undefined;
  }
}

/**
 * Answer the calls that arrive at `port`. A handler gets the arguments and
 * the shared memory: the input first, then room for the outputs.
 */
export function serve(port, handlers) {
  port.onmessage = async ({ data: m }) => {
    let text = '';
    let failed = 0;
    try {
      const value = await handlers[m.op](m.args, m.data, m.inputBytes);
      if (value !== undefined) text = JSON.stringify(value);
    } catch (e) {
      failed = 1;
      text = String(e?.message ?? e);
    }
    const bytes = new TextEncoder().encode(text).subarray(0, ANSWER_BYTES);
    m.answer.set(bytes);
    m.control[LENGTH] = bytes.length;
    m.control[FAILED] = failed;
    Atomics.store(m.control, DONE, 1);
    Atomics.notify(m.control, DONE);
  };
}

function asBytes(a) {
  return new Uint8Array(a.buffer, a.byteOffset, a.byteLength);
}
