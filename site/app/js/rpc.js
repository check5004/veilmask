// Ordinary asynchronous calls to a worker. A call either returns, or fails when
// the worker dies.

export class WorkerClient {
  constructor(url, name) {
    this.name = name;
    this.worker = new Worker(url, { type: 'module', name });
    this.calls = new Map();
    this.next = 1;
    this.dead = null;
    /** Called with messages that are not answers. */
    this.onevent = () => {};
    /** Called once if the worker fails. */
    this.ondeath = () => {};
    this.worker.onmessage = ({ data }) => {
      if (data.id === undefined) return this.onevent(data);
      const call = this.calls.get(data.id);
      this.calls.delete(data.id);
      if (!call) return;
      if (data.error !== undefined) call.reject(new Error(data.error));
      else call.resolve(data.value);
      if (data.fatal) this.fail(data.error);
    };
    this.worker.onerror = (e) => {
      e.preventDefault?.();
      this.fail(e.message || 'worker error');
    };
  }

  call(op, args = {}, transfer = []) {
    if (this.dead) return Promise.reject(new Error(this.dead));
    return new Promise((resolve, reject) => {
      const id = this.next++;
      this.calls.set(id, { resolve, reject });
      this.worker.postMessage({ id, op, args }, transfer);
    });
  }

  fail(why) {
    if (this.dead) return;
    this.dead = why;
    this.worker.terminate();
    for (const c of this.calls.values()) c.reject(new Error(why));
    this.calls.clear();
    this.ondeath(why);
  }

  close() {
    this.fail('closed');
  }
}

/**
 * The worker's side. A handler may return `reply(value, transfer)` to move
 * buffers instead of copying them.
 */
export function answer(handlers, isFatal = () => false) {
  self.onmessage = async ({ data: { id, op, args } }) => {
    try {
      let value = await handlers[op](args);
      let transfer = [];
      if (value instanceof Reply) ({ value, transfer } = value);
      self.postMessage({ id, value }, transfer);
    } catch (e) {
      self.postMessage({ id, error: String(e?.message ?? e), fatal: isFatal(e) });
    }
  };
}

class Reply {
  constructor(value, transfer) {
    this.value = value;
    this.transfer = transfer;
  }
}

export function reply(value, transfer) {
  return new Reply(value, transfer);
}
