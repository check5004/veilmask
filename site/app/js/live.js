// The live mask: takes a window or screen, and shows it with everything to
// hide covered in a second window, which is the one to share in a meeting.
//
// The safe side: the second window only ever gets finished frames. Whenever a
// setting changes, or the source stops, it goes blank until there is a frame
// made with the new settings.

import { app, live } from './app.js';
import { h, toast } from './dom.js';
import { Stage } from './stage.js';

/** A picture that could not be renewed for this long is taken down. */
const STALE_MS = 3000;

export class Live {
  kind = 'live';
  name = 'ライブマスク';
  /** Places that are always covered, with the size of the frame they were drawn on. */
  fixed = [];
  paused = false;
  pointer = true;
  /** Frames made with older settings carry a smaller number. */
  generation = 0;

  constructor() {
    this.stage = new Stage({
      add: (rect) => {
        this.fixed.push({ rect, frame: [this.stage.width, this.stage.height] });
        this.fixedChanged();
      },
      toggle: (kind, index) => {
        if (kind !== 'mask') return;
        this.fixed.splice(index, 1);
        this.fixedChanged();
      },
    });
    live.rulesChanged = () => this.rulesChanged();
    window.addEventListener('pagehide', () => this.share?.close());
    // Workers are not slowed down in the background, but this page is.
    setInterval(() => this.watch(), 1000);
  }

  get supported() {
    return !!navigator.mediaDevices?.getDisplayMedia;
  }

  /** Step 1: the window to share. It must be opened by a click. */
  openShare() {
    if (this.share && !this.share.closed) {
      this.share.focus();
      return;
    }
    this.share = window.open('live.html', 'veilmask-share', 'popup,width=1280,height=760');
    if (!this.share) {
      toast('ウィンドウを開けませんでした。このサイトのポップアップを許可してください', true);
      return;
    }
    this.share.addEventListener('load', () => this.meetShare());
    app.render();
  }

  /** Start with a page that has appeared in the window to share. */
  meetShare() {
    const page = this.share && !this.share.closed ? this.share.document : null;
    if (!page?.getElementById('picture') || page === this.page) return;
    this.page = page;
    this.showCover();
    // The engine only hands out pictures that have changed.
    if (this.engine) this.fixedChanged();
  }

  /** Step 2: the window or screen to take. */
  async start() {
    let stream;
    try {
      stream = await navigator.mediaDevices.getDisplayMedia({
        video: { frameRate: { ideal: 10, max: 15 }, cursor: this.pointer ? 'always' : 'never' },
        audio: false,
        selfBrowserSurface: 'exclude',
        surfaceSwitching: 'exclude',
      });
    } catch (e) {
      // "NotAllowed" is the cancel button, or the system forbids it.
      if (e.name !== 'NotAllowedError' || /system/i.test(e.message)) {
        toast(`画面を取り込めません: ${e.message}`, true);
      }
      return;
    }
    await this.stop();
    this.lastSign = null;
    const [track] = stream.getVideoTracks();
    this.why = null;
    this.state = 'starting';
    this.media = stream;
    this.wholeScreen = track.getSettings().displaySurface === 'monitor';
    track.onended = () => this.end('画面の取り込みは終了しました');
    track.onmute = () => (this.mutedAt = performance.now());
    track.onunmute = () => (this.mutedAt = null);
    app.render();
    try {
      await app.backend.ocrReady;
      const { engine } = await app.backend.engine('live');
      if (this.media !== stream) {
        app.backend.close(engine);
        return;
      }
      this.engine = engine;
      engine.onevent = (e) => this.onevent(e);
      engine.ondeath = (why) => this.end(`内部エラーで停止しました: ${why}`);
      const args = {
        profile: app.profile,
        padding: app.settings.padding,
        fixed: this.fixed,
        generation: ++this.generation,
      };
      if ('MediaStreamTrackProcessor' in window) {
        const { readable } = new MediaStreamTrackProcessor({ track, maxBufferSize: 1 });
        await engine.call('liveStart', { ...args, stream: readable }, [readable]);
      } else {
        await engine.call('liveStart', args);
        this.feed(stream, engine);
      }
    } catch (e) {
      this.end(`開始できませんでした: ${e.message}`);
    }
  }

  /** For browsers that cannot hand the stream to a worker. */
  async feed(stream, engine) {
    const video = h('video', { muted: true, playsinline: true });
    video.srcObject = stream;
    await video.play();
    const send = async () => {
      if (this.engine !== engine) return;
      if (video.videoWidth) {
        const bitmap = await createImageBitmap(video);
        engine.call('liveFrame', { bitmap }, [bitmap]).catch(() => {});
      }
      setTimeout(send, 150);
    };
    send();
  }

  onevent(e) {
    if (e.event === 'liveFailed') return this.end(`内部エラーで停止しました: ${e.why}`);
    this.lastSign = performance.now();
    if (e.event !== 'live') return;
    if (e.generation !== this.generation) return e.bitmap.close();
    const first = this.state !== 'running';
    this.state = 'running';
    this.info = { masks: e.masks, ms: e.ms };
    this.stage.draw(e.bitmap);
    if (this.canShow()) {
      const canvas = this.share.document.getElementById('picture');
      canvas.width = e.bitmap.width;
      canvas.height = e.bitmap.height;
      canvas.getContext('bitmaprenderer').transferFromImageBitmap(e.bitmap);
      this.uncover();
    } else {
      e.bitmap.close();
    }
    if (first) app.render();
    else this.update?.();
  }

  canShow() {
    return !this.paused && this.share && !this.share.closed && this.share.document === this.page;
  }

  uncover() {
    this.share.document.body.classList.add('on');
  }

  /** Take the picture down in the window that is shared. */
  showCover() {
    const page = this.share && !this.share.closed ? this.share.document : null;
    const canvas = page?.getElementById('picture');
    if (!canvas) return;
    page.body.classList.remove('on');
    canvas.getContext('bitmaprenderer').transferFromImageBitmap(null);
    page.getElementById('cover').textContent = this.paused
      ? '一時的に隠しています'
      : this.state === 'ended'
        ? '画面の取り込みは終了しました'
        : this.state === 'waiting'
          ? '画面の取り込みを待っています'
          : '準備しています…';
  }

  takeDown() {
    this.generation++;
    this.showCover();
  }

  rulesChanged() {
    if (!this.engine) return;
    this.takeDown();
    const { profile, settings } = app;
    const args = { profile, padding: settings.padding, generation: this.generation };
    this.engine.call('liveRules', args).catch(() => {});
  }

  fixedChanged() {
    if (this.engine) {
      this.takeDown();
      const args = { fixed: this.fixed, generation: this.generation };
      this.engine.call('liveFixed', args).catch(() => {});
    }
    app.render();
  }

  pause(on) {
    this.paused = on;
    if (on) this.showCover();
    else if (this.engine) this.fixedChanged(); // Asks for a new frame.
    app.render();
  }

  /** Once a second: is the source still alive, and the shared window visible? */
  watch() {
    this.meetShare();
    const hidden = !!this.share && !this.share.closed && this.share.document?.visibilityState === 'hidden';
    const closed = !this.share || this.share.closed;
    if (hidden !== this.hidden || closed !== this.closed) {
      Object.assign(this, { hidden, closed });
      app.render();
    }
    if (!this.engine) return;
    if (this.state === 'starting' && !this.lastSign) this.nudge();
    const now = performance.now();
    const silent = this.mutedAt && now - this.mutedAt > STALE_MS;
    if (silent && this.state === 'running') {
      this.state = 'waiting';
      this.takeDown();
      app.render();
    } else if (!silent && this.state === 'waiting') {
      this.state = 'starting';
      this.fixedChanged();
    }
  }

  /**
   * Now and then Chrome sends no picture at all of a screen on which nothing
   * moves. It sends one when somebody new asks, and then to everyone.
   */
  async nudge() {
    const [track] = this.media.getVideoTracks();
    if (!('MediaStreamTrackProcessor' in window) || track.readyState !== 'live') return;
    const reader = new MediaStreamTrackProcessor({ track }).readable.getReader();
    setTimeout(() => reader.cancel(), 900);
    const { value } = await reader.read();
    value?.close();
  }

  end(why) {
    this.stop();
    this.state = 'ended';
    this.why = why;
    this.showCover();
    app.render();
  }

  async stop() {
    this.media?.getTracks().forEach((t) => {
      t.onended = null;
      t.stop();
    });
    const { engine } = this;
    this.media = this.engine = this.info = this.mutedAt = null;
    this.state = null;
    this.takeDown();
    if (engine) {
      engine.ondeath = () => {};
      app.backend.close(engine);
    }
  }

  summary() {
    return undefined;
  }

  mark() {
    this.stage.mark(
      this.fixed.map((f, index) => ({ kind: 'mask', index, rect: f.rect, cls: 'secret', title: '必ず隠す場所' })),
    );
  }

  view() {
    if (!this.supported) {
      return h('section', { class: 'editor' }, h('p', { class: 'notice bad' }, 'このブラウザは画面の取り込みに対応していません。パソコンの Chrome か Edge をお使いください。'));
    }
    const on = !!this.media;
    const open = this.share && !this.share.closed;
    const status = h('p', { class: 'status' });
    this.update = () => {
      status.className = `status ${this.state ?? ''}`;
      status.textContent = this.message();
      this.mark();
    };
    this.update();
    return h(
      'section',
      { class: 'editor live' },
      h('h1', {}, '画面共有のライブマスク'),
      h('p', { class: 'lead' }, '選んだ画面を取り込み、機密を隠した映像だけを別のウィンドウに出します。会議では、そのウィンドウを共有します。'),
      h(
        'ol',
        { class: 'steps' },
        h(
          'li',
          { class: open ? 'done' : '' },
          h('b', {}, '共有用ウィンドウを開く'),
          h('button', { type: 'button', class: open ? '' : 'primary', onclick: () => this.openShare() }, open ? '手前に出す' : '開く'),
        ),
        h(
          'li',
          { class: on ? 'done' : '' },
          h('b', {}, '見せたい画面を選ぶ'),
          h('button', { type: 'button', class: open && !on ? 'primary' : '', onclick: () => this.start() }, on ? '選び直す' : '選ぶ'),
          on && h('button', { type: 'button', onclick: () => this.end('停止しました') }, '終了'),
        ),
        h(
          'li',
          {},
          h('b', {}, '会議で「veilmask 共有用」を共有する'),
          h('small', {}, '元の画面やデスクトップ全体は共有しないでください。'),
        ),
      ),
      h(
        'div',
        { class: 'bar' },
        h('button', { type: 'button', class: `panic${this.paused ? ' on' : ''}`, disabled: !on, 'aria-pressed': String(this.paused), onclick: () => this.pause(!this.paused) }, this.paused ? 'また見せる' : 'すぐに隠す'),
        h(
          'label',
          { class: 'check', title: '次に画面を選ぶときから反映されます' },
          h('input', { type: 'checkbox', checked: this.pointer, onchange: (e) => (this.pointer = e.target.checked) }),
          h('span', {}, 'マウスポインターを写す'),
        ),
        h('span', { class: 'gap' }),
        this.fixed.length > 0 &&
          h('button', { type: 'button', onclick: () => ((this.fixed = []), this.fixedChanged()) }, `必ず隠す場所 ${this.fixed.length} 件を消す`),
      ),
      status,
      on && !open && h('p', { class: 'notice bad' }, '共有用ウィンドウが開いていません。'),
      on && this.hidden && h('p', { class: 'notice bad' }, '共有用ウィンドウが最小化されているか、ほかのウィンドウに完全に隠れています。映像の更新が止まることがあるので、少しでも見えるように置いてください。'),
      on && this.wholeScreen && h('p', { class: 'notice' }, '画面全体を取り込んでいます。共有用ウィンドウは別のディスプレイに置いてください。'),
      !('MediaStreamTrackProcessor' in window) && h('p', { class: 'notice' }, 'このブラウザでは、このタブを裏に回すと更新が遅くなります。Chrome か Edge をおすすめします。'),
      this.stage.el,
      on && h('div', { class: 'inspector' }, h('span', {}, 'プレビューの上をドラッグすると、そこを必ず隠します。右クリックで取り消します。')),
    );
  }

  message() {
    switch (this.state) {
      case 'starting':
        return app.ocrReady ? '最初の画面を読んでいます…' : '読み取りの準備中…';
      case 'running':
        return `表示中　隠している箇所 ${this.info?.masks ?? 0}　直近の更新にかかった時間 ${((this.info?.ms ?? 0) / 1000).toFixed(1)} 秒`;
      case 'waiting':
        return '画面の取り込みを待っています';
      case 'ended':
        return this.why;
      default:
        return '';
    }
  }

  key() {
    return false;
  }
}
