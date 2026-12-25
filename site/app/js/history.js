// Undo and redo. A state is whatever the page passes in.

const LIMIT = 100;
/** Changes of the same kind within this time are one step. */
const MERGE_MS = 1200;

export class History {
  constructor() {
    this.past = [];
    this.future = [];
    this.last = { kind: null, at: 0 };
  }

  /** Remember `state`, the one before a change of the given kind. */
  push(state, kind = null) {
    const now = Date.now();
    const more = kind && this.last.kind === kind && now - this.last.at < MERGE_MS;
    this.last = { kind, at: now };
    if (more) return;
    this.past.push(state);
    if (this.past.length > LIMIT) this.past.shift();
    this.future = [];
  }

  /** The state to go back to, or undefined. `now` is the present one. */
  undo(now) {
    return this.step(this.past, this.future, now);
  }

  redo(now) {
    return this.step(this.future, this.past, now);
  }

  step(from, to, now) {
    if (!from.length) return undefined;
    to.push(now);
    this.last = { kind: null, at: 0 };
    return from.pop();
  }
}
