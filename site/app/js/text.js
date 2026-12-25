// Text: the original on the left, the masked version on the right.

import { app, remember, summarize, title } from './app.js';
import { download, h, maskedName, toast } from './dom.js';
import { legend } from './legend.js';

/** Longer texts are not coloured: that would make typing slow. */
const MAX_COLOURED = 200_000;

export class TextItem {
  kind = 'text';

  constructor(name, original) {
    this.name = name;
    this.original = original;
    this.result = { masked: '', findings: [], hints: [] };
    this.version = 0;
  }

  static async open(file) {
    const bytes = await file.arrayBuffer();
    return new TextItem(file.name, decode(new Uint8Array(bytes)));
  }

  async rescan() {
    const version = ++this.version;
    const { profile } = app;
    const result = await app.backend.editor.call('scanText', { profile, text: this.original });
    if (version === this.version) this.result = result;
    return version === this.version;
  }

  repad() {}

  snapshot() {
    return this.original;
  }

  restore(original) {
    if (this.original === original) return;
    this.original = original;
    this.rescan().then(() => app.render());
  }

  summary() {
    return summarize(this.result.findings.length, this.result.hints);
  }

  view() {
    const input = h('textarea', { spellcheck: 'false', 'aria-label': '元のテキスト' });
    input.value = this.original;
    const colours = h('pre', { class: 'colours', 'aria-hidden': 'true' });
    const output = h('pre', { class: 'masked', tabindex: 0, 'aria-label': 'マスク後のテキスト' });
    const top = h('div');
    const update = () => {
      top.replaceChildren(legend(this.summary()));
      colours.replaceChildren(...this.coloured());
      output.textContent = this.result.masked;
    };
    this.mark = () => {
      for (const el of colours.querySelectorAll('mark.hint')) {
        el.classList.toggle('lit', lit(el.dataset));
      }
    };
    input.oninput = async () => {
      remember('typing');
      this.original = input.value;
      if (await this.rescan()) update();
    };
    input.onscroll = () => {
      colours.scrollTop = input.scrollTop;
      colours.scrollLeft = input.scrollLeft;
    };
    update();
    return h(
      'section',
      { class: 'editor text' },
      h(
        'div',
        { class: 'bar' },
        h('button', { type: 'button', class: 'primary', onclick: () => this.copy() }, 'マスク後をコピー'),
        h('button', { type: 'button', onclick: () => this.save() }, '保存'),
      ),
      top,
      h(
        'div',
        { class: 'panes' },
        h('div', {}, h('h2', {}, '元のテキスト（編集できます）'), h('div', { class: 'input' }, colours, input)),
        h('div', {}, h('h2', {}, 'マスク後'), output),
      ),
    );
  }

  /** The original with the places that are or could be hidden. */
  coloured() {
    if (this.original.length > MAX_COLOURED) return [];
    const { findings, hints } = this.result;
    const spans = [
      ...findings.map((f) => ({ ...f, kind: 'found' })),
      ...(app.settings.showHints ? hints.map((f) => ({ ...f, kind: 'hint' })) : []),
    ].sort((a, b) => a.start - b.start);
    const out = [];
    let at = 0;
    for (const s of spans) {
      if (s.start < at) continue;
      out.push(this.original.slice(at, s.start));
      out.push(
        h(
          'mark',
          {
            class: `${s.kind} c-${s.class}`,
            title: title(s, s.kind === 'hint'),
            'data-class': s.class,
            'data-modes': s.modes?.join(' '),
          },
          this.original.slice(s.start, s.end),
        ),
      );
      at = s.end;
    }
    // A line break at the very end only shows with something after it.
    out.push(this.original.slice(at), '\n');
    return out;
  }

  async copy() {
    await navigator.clipboard.writeText(this.result.masked);
    toast('マスク後のテキストをコピーしました');
  }

  save() {
    const ext = this.name.match(/\.([^.]+)$/)?.[1] ?? 'txt';
    download(new Blob([this.result.masked], { type: 'text/plain' }), maskedName(this.name, ext));
  }

  close() {}
}

function lit(data) {
  const { highlight } = app;
  if (highlight?.cls) return data.class === highlight.cls;
  if (highlight?.mode !== undefined) return data.modes?.split(' ').includes(String(highlight.mode));
  return !!highlight?.all;
}

/** UTF-8 (or UTF-16 with a mark), and else Shift_JIS. */
function decode(bytes) {
  const [a, b] = bytes;
  if (a === 0xff && b === 0xfe) return new TextDecoder('utf-16le').decode(bytes);
  if (a === 0xfe && b === 0xff) return new TextDecoder('utf-16be').decode(bytes);
  let text;
  try {
    text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  } catch {
    try {
      text = new TextDecoder('shift_jis', { fatal: true }).decode(bytes);
    } catch {
      throw new Error('対応していない形式です');
    }
  }
  if (text.includes('\0')) throw new Error('対応していない形式です');
  return text;
}
