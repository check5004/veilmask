// Videos: a preview of single frames, and the job that writes the masked copy.

import { app, remember, summarize } from './app.js';
import { download, h, maskedName, toast } from './dom.js';
import { Places, classPicker, newId, outlines } from './image.js';
import { legend } from './legend.js';
import { Stage, zoomControl } from './stage.js';

/** How carefully to look: every n-th frame, and whether to read all of it. */
const SPEEDS = [
  { every: 1, full: true, name: '最も確実（変化のたびに全体を読む）' },
  { every: 1, full: false, name: '確実（全フレーム）' },
  { every: 2, full: false, name: '標準（2 フレームおき）' },
  { every: 4, full: false, name: '速い（4 フレームおき）' },
];

/** Time without moving the slider before the text of a frame is read. */
const SETTLE_MS = 350;

export class VideoItem {
  kind = 'video';
  places = new Places(newId());
  n = 0;
  manual = [];
  manualClass = 'secret';
  options = {
    speed: (navigator.hardwareConcurrency ?? 4) < 4 ? 3 : 2,
    auto: true,
    verify: true,
    audio: true,
    pad: 3,
  };

  constructor(name) {
    this.name = name;
  }

  static async open(file) {
    if (!('VideoDecoder' in window) || !('VideoEncoder' in window)) {
      throw new Error('このブラウザは動画の処理に対応していません。Chrome か Edge の新しい版をお使いください');
    }
    const item = new VideoItem(file.name);
    item.info = await app.backend.media.call('open', { id: item.places.id, file });
    item.stage = new Stage({
      add: (rect) => item.add(rect),
      toggle: (kind, index) => kind === 'hint' && item.add(item.open()[index].rect, item.open()[index]),
      pick: (kind, index) => kind === 'hint' && item.add(item.open()[index].rect, item.open()[index]),
    });
    item.stage.setSize(item.info.width, item.info.height);
    item.seek(0);
    return item;
  }

  get last() {
    return this.info.frames - 1;
  }

  /** Show frame `n`, and read it when the slider has come to rest. */
  async seek(n) {
    this.n = Math.min(this.last, Math.max(0, n));
    this.scanned = false;
    clearTimeout(this.settling);
    this.update?.();
    this.wanted = this.n;
    if (this.seeking) return;
    this.seeking = true;
    let frame;
    let shown;
    try {
      while (shown !== this.wanted) {
        shown = this.wanted;
        const id = this.places.id;
        frame = await app.backend.media.call('frame', { id, n: shown });
        this.stage.show(frame.rgba, frame.width, frame.height);
      }
      this.error = null;
    } catch (e) {
      this.error = `フレームを表示できません: ${e.message}`;
      app.render();
    }
    this.seeking = false;
    this.settling = setTimeout(() => this.scan(frame), SETTLE_MS);
  }

  async scan(frame) {
    if (!frame || !this.options.auto || app.running) return;
    const { n } = this;
    this.reading = true;
    this.update?.();
    try {
      await this.places.readText(new Uint8Array(frame.rgba.buffer.slice(0)), frame.width, frame.height);
    } catch (e) {
      toast(`文字の読み取りに失敗しました: ${e.message}`, true);
      return;
    } finally {
      this.reading = false;
    }
    this.scanned = n === this.n;
    this.update?.();
    if (this.scanned) app.renderSide();
  }

  rescan() {
    return this.places.rescan();
  }

  repad() {
    return this.places.repad().then(() => this.update?.());
  }

  snapshot() {
    return this.manual.map((m) => ({ ...m }));
  }

  restore(manual) {
    this.manual = manual.map((m) => ({ ...m }));
  }

  /** Manual masks of the frame on display. */
  here() {
    return this.manual.filter((m) => m.start <= this.n && this.n <= (m.end ?? this.last));
  }

  masks() {
    const found = this.scanned ? this.places.masks : [];
    return [...found, ...this.here().map((m) => ({ ...m, label: '手動', enabled: true }))];
  }

  open() {
    return this.scanned ? this.places.open(this.here()) : [];
  }

  summary() {
    return summarize(this.masks().length, this.open());
  }

  /** Hide a place from this frame to the end. */
  add(rect, hint) {
    if (app.running?.item === this) return;
    remember();
    const cls = hint?.class ?? this.manualClass;
    this.manual.push({ rect, class: cls, start: this.n, end: null, track: true });
    app.render();
  }

  view() {
    const running = app.running?.item === this ? app.running : null;
    const busy = !!app.running;
    const { info } = this;
    const top = h('div');
    const place = h('output', { class: 'place' });
    const slider = h('input', {
      type: 'range',
      'aria-label': 'フレーム',
      min: 0,
      max: this.last,
      value: this.n,
      oninput: (e) => this.seek(Number(e.target.value)),
    });
    const list = h('div', { class: 'manual' });
    this.mark = () => this.stage.mark(outlines(this.masks(), this.open(), this.places.lines, null));
    this.update = () => {
      if (app.current !== this) return;
      slider.value = this.n;
      place.textContent = `${time(info.times[this.n])} / ${time(info.seconds)}（${this.n + 1} / ${info.frames}）`;
      top.replaceChildren(this.reading ? h('p', { class: 'status' }, 'このフレームの文字を読んでいます…') : legend(this.summary(), (cls) => this.hideClass(cls)));
      this.mark();
    };
    this.update();
    list.replaceChildren(...this.manualList(running));
    const step = (by, label, name) =>
      h('button', { type: 'button', 'aria-label': name, title: name, onclick: () => this.seek(this.n + by) }, label);
    return h(
      'section',
      { class: 'editor video' },
      h(
        'div',
        { class: 'bar' },
        h(
          'button',
          { type: 'button', class: 'primary', disabled: busy, onclick: () => this.run(false) },
          'マスクした動画を作る',
        ),
        h(
          'button',
          {
            type: 'button',
            disabled: busy,
            title: '動画を書き出さずに、隠すべき文字が見えているフレームがないかを調べます。マスク済みの動画の確認に使えます',
            onclick: () => this.run(true),
          },
          '検証だけ実行',
        ),
        h('span', { class: 'gap' }),
        h('small', {}, `${info.width}×${info.height}　${info.fps.toFixed(1)} fps　${time(info.seconds)}`),
        zoomControl(this.stage),
      ),
      this.optionList(running),
      running && this.progress(running),
      this.error && h('p', { class: 'notice bad' }, this.error),
      this.result(),
      top,
      this.stage.el,
      h('div', { class: 'seek' }, step(-1, '◀', '前のフレーム'), slider, step(1, '▶', '次のフレーム'), place),
      h(
        'div',
        { class: 'inspector' },
        h('span', {}, '枠は表示中のフレームでの目安です。書き出すときに全体を解析し直します。ドラッグすると、このフレームから最後まで中身を追いかけて隠します。'),
        classPicker(this),
      ),
      list,
    );
  }

  hideClass(cls) {
    remember();
    for (const { rect, class: c } of this.open().filter((h) => h.class === cls)) {
      this.manual.push({ rect, class: c, start: this.n, end: null, track: true });
    }
    app.render();
  }

  optionList(running) {
    const o = this.options;
    const check = (key, label, title) =>
      h(
        'label',
        { class: 'check', title },
        h('input', { type: 'checkbox', checked: o[key], onchange: (e) => (o[key] = e.target.checked) }),
        h('span', {}, label),
      );
    return h(
      'fieldset',
      { class: 'options', disabled: !!running },
      h('legend', {}, '書き出しの設定'),
      h(
        'label',
        { class: 'field inline' },
        h('span', {}, '解析'),
        h(
          'select',
          { onchange: (e) => (o.speed = Number(e.target.value)) },
          SPEEDS.map((s, i) => h('option', { value: String(i), selected: i === o.speed }, s.name)),
        ),
      ),
      check('auto', '文字を自動で検出'),
      check('verify', '書き出しながら再検証', '切ると速くなります。あとで「検証だけ実行」で確認できます'),
      this.info.audio && check('audio', '音声を残す'),
      h(
        'label',
        { class: 'field inline' },
        h('span', {}, '前後'),
        h('input', {
          type: 'number',
          min: 0,
          max: 30,
          value: String(o.pad),
          onchange: (e) => (o.pad = Math.min(30, Math.max(0, Math.round(Number(e.target.value)) || 0))),
        }),
        h('span', {}, 'フレームも隠す'),
      ),
    );
  }

  manualList(running) {
    if (!this.manual.length) return [];
    const change = (m, key, value) => {
      remember(`video-${key}`);
      m[key] = value;
      this.update();
    };
    const number = (m, key, fallback) =>
      h('input', {
        type: 'number',
        min: 1,
        max: this.info.frames,
        value: String((m[key] ?? fallback) + 1),
        onchange: (e) => {
          const n = Math.min(this.last, Math.max(0, Math.round(Number(e.target.value)) - 1 || 0));
          change(m, key, key === 'end' && n === this.last ? null : n);
        },
      });
    return [
      h('h2', {}, `手で隠した場所 ${this.manual.length} 件`),
      h(
        'fieldset',
        { disabled: !!running },
        this.manual.map((m) =>
          h(
            'div',
            { class: 'row' },
            h('i', { class: `dot c-${m.class}` }),
            h('label', { class: 'field inline' }, h('span', {}, '開始'), number(m, 'start', 0)),
            h('label', { class: 'field inline' }, h('span', {}, '終了'), number(m, 'end', this.last)),
            h('button', { type: 'button', onclick: () => (change(m, 'end', this.n), app.render()) }, '終了＝表示中'),
            h(
              'label',
              { class: 'check' },
              h('input', {
                type: 'checkbox',
                checked: m.track,
                onchange: (e) => change(m, 'track', e.target.checked),
              }),
              h('span', {}, '中身を追いかける'),
            ),
            h('button', { type: 'button', onclick: () => this.seek(m.start) }, '表示'),
            h(
              'button',
              {
                type: 'button',
                onclick: () => {
                  remember();
                  this.manual = this.manual.filter((o) => o !== m);
                  app.render();
                },
              },
              '削除',
            ),
          ),
        ),
      ),
    ];
  }

  progress(run) {
    const bar = h('progress', { max: 1 });
    const text = h('span', {});
    run.show = () => {
      const { stage, round, frame, total } = run.last ?? {};
      const names = { analyze: '解析と書き出し', render: `直して書き出し（${round + 1} 回目）`, verify: '再検証' };
      const share = total ? Math.min(1, frame / total) : 0;
      if (run.last) bar.value = share;
      const spent = (performance.now() - run.stageStart) / 1000;
      const rest = share > 0.02 && spent > 3 ? `　残り およそ ${time(Math.ceil((spent / share) * (1 - share)))}` : '';
      text.textContent = run.last ? `${names[stage]} ${frame} / ${total}${rest}` : '準備しています…';
    };
    run.show();
    return h(
      'div',
      { class: 'progress' },
      bar,
      text,
      h('button', { type: 'button', onclick: () => run.cancel() }, '中止'),
    );
  }

  result() {
    const { checked, report, output } = this;
    const out = [];
    if (checked) {
      out.push(
        checked.verified
          ? h('p', { class: 'notice good' }, `検証 OK：${checked.frames} フレームに、隠すべき文字は見つかりませんでした。`)
          : h(
              'div',
              { class: 'notice bad' },
              h('p', {}, `要確認：${checked.leaks_found.length} フレームで隠すべき文字が見えています。押すとそのフレームを表示します。`),
              h(
                'div',
                { class: 'jumps' },
                checked.leaks_found
                  .slice(0, 200)
                  .map((n) => h('button', { type: 'button', onclick: () => this.seek(n) }, time(this.info.times[n]))),
              ),
            ),
      );
    }
    if (report) {
      const facts = [
        `${report.frames} フレーム、${time(report.seconds_total)} で処理。`,
        report.verified ? '再検証で、隠すべき文字が残っていないことを確認しました。' : '再検証はしていません。',
        report.leak_frames_fixed.length && `取りこぼした ${report.leak_frames_fixed.length} フレームは自動で直しました。`,
        report.full_frame_masked.length && `直しきれなかった ${report.full_frame_masked.length} フレームは全面を隠しました。`,
        report.fail_closed_frames.length && `読み取りに失敗した ${report.fail_closed_frames.length} フレームは全面を隠しました。`,
        report.lost_track_frames.length && `手で隠した場所を ${report.lost_track_frames.length} フレームで見失い、広めに隠しました。`,
      ];
      const url = (this.url ??= URL.createObjectURL(output.file));
      out.push(
        h(
          'div',
          { class: 'notice good done' },
          h('p', {}, facts.filter(Boolean).join('')),
          h('video', { src: url, controls: true, playsinline: true }),
          h('button', { type: 'button', class: 'primary', onclick: () => this.save() }, `保存（${extName(output)}・${size(output.file.size)}）`),
        ),
      );
    }
    return out;
  }

  async run(checkOnly) {
    const { info, options: o } = this;
    if (!checkOnly && !o.auto && !this.manual.length) {
      toast('隠す場所がありません。「文字を自動で検出」を入れるか、手で囲んでください', true);
      return;
    }
    clearTimeout(this.settling);
    const run = (app.running = {
      item: this,
      last: null,
      stageStart: performance.now(),
      cancel: () => {
        run.cancelled = true;
        run.engine?.cancel();
      },
    });
    this.error = null;
    this.dropResult();
    app.render();
    const speed = SPEEDS[o.speed];
    const request = {
      width: info.width,
      height: info.height,
      fps: info.fps,
      frames: info.frames,
      has_audio: !!info.audio,
      padding: app.settings.padding,
      manual: this.manual,
      auto_detect: o.auto,
      analyze_every: speed.every,
      full_ocr: speed.full,
      verify: o.verify,
      keep_audio: o.audio,
      temporal_pad: o.pad,
      check_only: checkOnly,
    };
    try {
      await app.backend.ocrReady;
      const { report, file, extension } = await app.backend.runVideo(
        this.places.id,
        app.profile,
        request,
        (e) => {
          if (`${e.stage}${e.round}` !== `${run.last?.stage}${run.last?.round}`) run.stageStart = performance.now();
          run.last = e;
          run.show?.();
        },
        (engine) => {
          run.engine = engine;
          if (run.cancelled) engine.cancel();
        },
      );
      if (checkOnly) {
        this.checked = report;
        toast(report.verified ? '検証 OK でした' : '隠すべき文字が見えているフレームがあります', !report.verified);
      } else {
        this.report = report;
        this.output = { file, extension };
        this.saved = false;
        toast('マスクした動画ができました');
      }
    } catch (e) {
      if (run.cancelled) toast('中止しました');
      else this.error = `動画の処理に失敗しました: ${e.message}`;
    }
    app.running = null;
    app.render();
  }

  dropResult() {
    if (this.url) URL.revokeObjectURL(this.url);
    this.url = this.output = this.report = this.checked = undefined;
  }

  key(e) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return false;
    this.seek(this.n + (e.key === 'ArrowLeft' ? -1 : 1) * (e.shiftKey ? 10 : 1));
    return true;
  }

  save() {
    if (this.output) {
      download(this.output.file, maskedName(this.name, this.output.extension));
      this.saved = true;
    } else if (!app.running) {
      this.run(false);
    }
  }

  close() {
    this.dropResult();
    clearTimeout(this.settling);
    if (!app.backend.media.dead) app.backend.media.call('close', { id: this.places.id });
    if (!app.backend.editor.dead) app.backend.editor.call('closeImage', { id: this.places.id });
  }
}

const extName = (output) => (output.extension === 'mp4' ? 'MP4' : 'WebM');

function size(bytes) {
  return bytes < 1e6 ? `${Math.ceil(bytes / 1e3)} KB` : `${(bytes / 1e6).toFixed(1)} MB`;
}

/** Seconds as `1:02.5`. */
export function time(seconds) {
  const s = Math.round(seconds * 10) / 10;
  const rest = (s % 60).toFixed(1).replace(/\.0$/, '');
  return `${Math.floor(s / 60)}:${rest.padStart(rest.includes('.') ? 4 : 2, '0')}`;
}
