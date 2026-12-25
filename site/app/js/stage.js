// A picture with outlines on top, on which places can be marked.

import { h, svg } from './dom.js';
import { fromCorners } from './geometry.js';

export class Stage {
  /**
   * `on` holds the handlers: `add(rect)`, `pick(kind, index)` with kind
   * `mask`, `hint` or null, and `toggle(kind, index)` for the right button.
   */
  constructor(on = {}) {
    this.on = on;
    this.canvas = h('canvas');
    this.marks = svg('g');
    this.band = svg('rect', { class: 'band', hidden: '' });
    this.overlay = svg('svg', { class: 'overlay' }, this.marks, this.band);
    this.frame = h('div', { class: 'frame' }, this.canvas, this.overlay);
    this.el = h('div', { class: 'stage' }, this.frame);
    this.zoom = 'fit';
    this.overlay.addEventListener('pointerdown', (e) => this.down(e));
    this.overlay.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      const [kind, index] = target(e);
      if (kind) this.on.toggle?.(kind, index);
    });
    new ResizeObserver(() => this.resize()).observe(this.el);
  }

  setSize(width, height) {
    if (this.width === width && this.height === height) return;
    this.width = this.canvas.width = width;
    this.height = this.canvas.height = height;
    this.overlay.setAttribute('viewBox', `0 0 ${width} ${height}`);
    this.resize();
  }

  /** Show RGBA pixels. */
  show(rgba, width, height) {
    this.setSize(width, height);
    const pixels = new Uint8ClampedArray(rgba.buffer, rgba.byteOffset, rgba.byteLength);
    this.context().putImageData(new ImageData(pixels, width, height), 0, 0);
  }

  /** Show an `ImageBitmap`. */
  draw(bitmap) {
    this.setSize(bitmap.width, bitmap.height);
    this.context().drawImage(bitmap, 0, 0);
  }

  context() {
    return this.canvas.getContext('2d', { alpha: false });
  }

  setZoom(zoom) {
    this.zoom = zoom;
    this.resize();
  }

  resize() {
    if (!this.width || !this.el.clientWidth) return;
    // A picture is not blown up much: that shows nothing new.
    const fit = Math.min(
      this.el.clientWidth / this.width,
      Math.max(280, this.el.clientHeight) / this.height,
      2,
    );
    const scale = this.zoom === 'fit' ? fit : this.zoom / (window.devicePixelRatio || 1);
    this.frame.style.width = `${Math.floor(this.width * scale)}px`;
    this.frame.style.height = `${Math.floor(this.height * scale)}px`;
  }

  /**
   * Draw the outlines. Every mark is `{ kind, index, rect, cls, title }`,
   * where `kind` is `mask`, `off`, `hint` or `line`.
   */
  mark(marks) {
    this.marks.replaceChildren(
      ...marks.map((m) =>
        svg(
          'rect',
          {
            x: m.rect.x,
            y: m.rect.y,
            width: m.rect.w,
            height: m.rect.h,
            class: `${m.kind} c-${m.cls}${m.selected ? ' selected' : ''}`,
            'data-kind': m.kind === 'off' ? 'mask' : m.kind,
            'data-index': m.index,
          },
          svg('title', {}, m.title ?? ''),
        ),
      ),
    );
  }

  at(e) {
    const box = this.overlay.getBoundingClientRect();
    const clamp = (v, max) => Math.min(max, Math.max(0, v));
    return [
      clamp(((e.clientX - box.left) / box.width) * this.width, this.width),
      clamp(((e.clientY - box.top) / box.height) * this.height, this.height),
    ];
  }

  /** A click picks something; a drag marks a new place. */
  down(e) {
    if (e.button !== 0) return;
    const [x0, y0] = this.at(e);
    const hit = target(e);
    let rect = null;
    this.overlay.setPointerCapture(e.pointerId);
    const move = (e) => {
      if (!this.on.add) return;
      const [x, y] = this.at(e);
      const r = fromCorners(x0, y0, x, y);
      rect = r.w >= 4 && r.h >= 4 ? r : null;
      this.band.toggleAttribute('hidden', !rect);
      for (const [k, v] of Object.entries({ x: r.x, y: r.y, width: r.w, height: r.h })) {
        this.band.setAttribute(k, v);
      }
    };
    const end = (e) => {
      this.overlay.removeEventListener('pointermove', move);
      this.overlay.removeEventListener('pointerup', end);
      this.overlay.removeEventListener('pointercancel', end);
      this.band.setAttribute('hidden', '');
      if (e.type !== 'pointerup') return;
      if (rect) this.on.add(rect);
      else this.on.pick?.(...hit);
    };
    this.overlay.addEventListener('pointermove', move);
    this.overlay.addEventListener('pointerup', end);
    this.overlay.addEventListener('pointercancel', end);
  }
}

function target(e) {
  const { kind, index } = e.target.dataset ?? {};
  return kind === 'mask' || kind === 'hint' ? [kind, Number(index)] : [null, -1];
}

export function zoomControl(stage) {
  return h(
    'select',
    {
      'aria-label': '表示の大きさ',
      onchange: (e) => stage.setZoom(e.target.value === 'fit' ? 'fit' : Number(e.target.value)),
    },
    h('option', { value: 'fit' }, '全体を表示'),
    h('option', { value: '1' }, '100%'),
    h('option', { value: '2' }, '200%'),
  );
}
