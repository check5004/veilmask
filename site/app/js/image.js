// Images: masks found automatically, and masks drawn by hand.

import { app, remember, summarize, title } from './app.js';
import { download, h, maskedName, toast } from './dom.js';
import { same, visible } from './geometry.js';
import { legend } from './legend.js';
import { Stage, zoomControl } from './stage.js';

const TYPES = { png: 'image/png', jpg: 'image/jpeg', webp: 'image/webp' };

let nextId = 1;

/** Ids of pictures in the engine, for images and frames of videos. */
export const newId = () => nextId++;

/** The masks and hints of one picture. */
export class Places {
  constructor(id) {
    this.id = id;
    this.masks = [];
    this.hints = [];
    this.lines = [];
    /** The text has been read. */
    this.read = false;
    this.version = 0;
  }

  /** Read the text in `rgba`, which is given away. */
  async readText(rgba, width, height) {
    const lines = await app.backend.readText(rgba, width, height);
    await app.backend.editor.call('setLines', { id: this.id, lines });
    this.read = true;
    await this.rescan();
  }

  /** Find the masks again. Those that were switched off stay so. */
  async rescan() {
    if (!this.read) return;
    const version = ++this.version;
    const { profile, settings } = app;
    const args = { id: this.id, profile, padding: settings.padding };
    const found = await app.backend.editor.call('places', args);
    if (version !== this.version) return;
    const off = this.masks.filter((m) => m.auto && !m.enabled);
    this.masks = this.masks.filter((m) => !m.auto);
    for (const m of found.masks) {
      const enabled = !off.some((o) => same(o.text, m.text) && o.line_h === m.line_h);
      this.masks.push({ ...m, auto: true, enabled });
    }
    this.hints = found.hints;
    this.lines = found.lines;
  }

  /** Another margin. Masks that were removed or switched off stay so. */
  async repad() {
    const all = [...this.masks, ...this.hints].filter((m) => m.text);
    if (!all.length) return;
    const args = { texts: all.map((m) => [m.text, m.line_h]), padding: app.settings.padding };
    const rects = await app.backend.editor.call('repad', args);
    all.forEach((m, i) => (m.rect = rects[i]));
  }

  /** Hints that no mask covers. `more`: other masks on the picture. */
  open(more = []) {
    const masks = [...this.masks, ...more].map((m) => m.rect);
    return this.hints.filter((h) => visible(h.rect, masks));
  }
}

/** Outlines for the stage. */
export function outlines(masks, hints, lines, selected) {
  const { highlight, settings } = app;
  const lit = (h) =>
    highlight?.cls ? h.class === highlight.cls : h.modes.includes(highlight?.mode ?? -1);
  return [
    ...(settings.showHints
      ? highlight?.all
        ? lines.map((rect) => ({ kind: 'line', rect, cls: 'context' }))
        : hints.map((h, index) => ({
            kind: 'hint',
            index,
            rect: h.rect,
            cls: h.class,
            selected: lit(h) || selected === h,
            title: title(h, true),
          }))
      : []),
    ...masks.map((m, index) => ({
      kind: m.enabled ? 'mask' : 'off',
      index,
      rect: m.rect,
      cls: m.class,
      selected: selected === m,
      title: title(m),
    })),
  ];
}

export class ImageItem {
  kind = 'image';
  places = new Places(newId());
  finished = false;
  selected = null;
  manualClass = 'secret';
  format = 'png';
  painting = 0;

  constructor(name) {
    this.name = name;
  }

  static async open(file) {
    const item = new ImageItem(file.name || '貼り付けた画像.png');
    item.file = file;
    await item.load();
    return item;
  }

  async load() {
    const { width, height, rgba } = await app.backend.editor.call('openImage', {
      id: this.places.id,
      file: this.file,
    });
    Object.assign(this, { width, height });
    this.original = rgba;
    this.stage = new Stage({
      add: (rect) => this.add(rect),
      pick: (kind, index) => this.pick(kind, index),
      toggle: (kind, index) => this.toggle(kind, index),
    });
    this.stage.show(rgba, width, height);
    this.detect();
  }

  async detect() {
    this.error = null;
    this.detecting = true;
    app.render();
    try {
      await this.places.readText(this.original.slice(), this.width, this.height);
      toast(`${this.name}: ${this.places.masks.length} 箇所を自動検出しました`);
    } catch (e) {
      this.error = `文字の読み取りに失敗しました: ${e.message}`;
    }
    this.detecting = false;
    app.render();
  }

  rescan() {
    return this.places.rescan();
  }

  repad() {
    return this.places.repad().then(() => this.update?.());
  }

  snapshot() {
    return this.places.masks.map((m) => ({ ...m }));
  }

  restore(masks) {
    this.places.masks = masks.map((m) => ({ ...m }));
    this.selected = null;
  }

  summary() {
    return summarize(this.places.masks.filter((m) => m.enabled).length, this.places.open());
  }

  /** What is painted over the picture. */
  ops() {
    const style = app.profile.image_style;
    return this.places.masks
      .filter((m) => m.enabled)
      .map((m) => ({ rect: m.rect, class: m.class, style }));
  }

  add(rect) {
    remember();
    const mask = { rect, class: this.manualClass, label: '手動', auto: false, enabled: true };
    this.places.masks.push(mask);
    this.selected = mask;
    app.render();
  }

  pick(kind, index) {
    this.selected =
      kind === 'mask' ? this.places.masks[index] : kind === 'hint' ? this.places.open()[index] : null;
    this.update();
  }

  toggle(kind, index) {
    if (kind === 'mask') this.setEnabled(this.places.masks[index]);
    else this.hide(this.places.open()[index]);
  }

  setEnabled(mask, on = !mask.enabled) {
    remember();
    // The snapshot holds copies, so this does not change the past.
    mask.enabled = on;
    app.render();
  }

  /** Hide the places of hints. They stay hidden when the mode changes. */
  hide(...hints) {
    remember();
    for (const { rect, text, line_h, class: c, label } of hints) {
      this.places.masks.push({ rect, text, line_h, class: c, label, auto: false, enabled: true });
    }
    this.selected = null;
    app.render();
  }

  remove(mask) {
    remember();
    this.places.masks = this.places.masks.filter((m) => m !== mask);
    this.selected = null;
    app.render();
  }

  key(e) {
    if ((e.key === 'Delete' || e.key === 'Backspace') && this.places.masks.includes(this.selected)) {
      this.remove(this.selected);
      return true;
    }
    return false;
  }

  view() {
    const top = h('div');
    const inspector = h('div', { class: 'inspector' });
    this.mark = () => {
      const { places, finished, selected } = this;
      this.stage.mark(finished ? [] : outlines(places.masks, places.open(), places.lines, selected));
    };
    this.update = () => {
      if (app.current !== this) return;
      const hide = (cls) => this.hide(...this.places.open().filter((h) => h.class === cls));
      top.replaceChildren(legend(this.summary(), hide));
      inspector.replaceChildren(...this.inspect());
      this.mark();
      this.paint();
    };
    this.update();
    return h(
      'section',
      { class: 'editor image' },
      h(
        'div',
        { class: 'bar' },
        h('button', { type: 'button', class: 'primary', onclick: () => this.save() }, '保存'),
        h(
          'select',
          { 'aria-label': '保存する形式', onchange: (e) => (this.format = e.target.value) },
          Object.keys(TYPES).map((f) =>
            h('option', { value: f, selected: f === this.format }, f === 'jpg' ? 'JPEG' : f === 'webp' ? 'WebP' : 'PNG'),
          ),
        ),
        h('button', { type: 'button', onclick: () => this.copy() }, 'コピー'),
        h(
          'label',
          { class: 'check' },
          h('input', {
            type: 'checkbox',
            checked: this.finished,
            onchange: (e) => {
              this.finished = e.target.checked;
              this.update();
            },
          }),
          h('span', {}, '仕上がりを表示'),
        ),
        h('span', { class: 'gap' }),
        this.detecting
          ? h('span', { class: 'busy' }, app.ocrReady ? '文字を読み取り中…' : '読み取りの準備中…')
          : h('button', { type: 'button', onclick: () => this.detect() }, '自動検出をやり直す'),
        zoomControl(this.stage),
      ),
      top,
      this.error && h('p', { class: 'notice bad' }, this.error),
      this.stage.el,
      inspector,
    );
  }

  /** The line under the picture: about the selected place, or help. */
  inspect() {
    const m = this.selected;
    if (this.places.masks.includes(m)) {
      return [
        h('b', { class: `c-${m.class}` }, title(m)),
        h('button', { type: 'button', onclick: () => this.setEnabled(m) }, m.enabled ? 'ここは隠さない' : 'ここも隠す'),
        h('button', { type: 'button', onclick: () => this.remove(m) }, '削除'),
      ];
    }
    if (m) {
      return [
        h('b', { class: `c-${m.class}` }, title(m)),
        h('span', {}, '今は隠していません'),
        h('button', { type: 'button', onclick: () => this.hide(m) }, 'ここだけ隠す'),
      ];
    }
    return [
      h('span', {}, '画像の上をドラッグすると手で隠せます。枠を押すと選べて、右クリックで隠す・隠さないを切り替えます。'),
      classPicker(this),
    ];
  }

  /** Bring the canvas up to date. */
  async paint() {
    const ops = this.finished ? this.ops() : [];
    const key = JSON.stringify(ops);
    if (key === (this.painted ?? '[]')) return;
    const turn = ++this.painting;
    const { width, height } = this;
    const rgba = ops.length
      ? await app.backend.editor.call('paint', { id: this.places.id, ops })
      : this.original;
    if (turn !== this.painting) return;
    this.painted = key;
    this.stage.show(rgba, width, height);
  }

  export(ext) {
    const args = { id: this.places.id, ops: this.ops(), ext, type: TYPES[ext] };
    return app.backend.editor.call('exportImage', args);
  }

  /** Nothing leaves before the text has been read. */
  ready() {
    if (!this.detecting) return true;
    toast('文字の読み取りが終わるまでお待ちください', true);
    return false;
  }

  async save() {
    if (!this.ready()) return;
    download(await this.export(this.format), maskedName(this.name, this.format));
    toast('保存しました（位置情報などのメタデータは含みません）');
  }

  async copy() {
    if (!this.ready()) return;
    // Safari wants the promise, not the finished picture.
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': this.export('png') })]);
    toast('マスク後の画像をコピーしました');
  }

  close() {
    if (!app.backend.editor.dead) app.backend.editor.call('closeImage', { id: this.places.id });
  }
}

/** Chooses what masks drawn by hand count as. */
export function classPicker(item) {
  return h(
    'label',
    { class: 'field inline' },
    h('span', {}, '手で隠すときの種類'),
    h(
      'select',
      { onchange: (e) => (item.manualClass = e.target.value) },
      app.catalog.classes.map((c) =>
        h('option', { value: c.id, selected: c.id === item.manualClass }, c.name),
      ),
    ),
  );
}
