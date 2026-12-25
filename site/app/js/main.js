// Start of the page: builds the layout, opens files, handles keys.

import { app, live, travel } from './app.js';
import { h, toast, typing } from './dom.js';
import { ImageItem } from './image.js';
import { Live } from './live.js';
import { canvasIsHonest, TAMPERED } from './pixels.js';
import { side } from './side.js';
import { TextItem } from './text.js';
import { VideoItem } from './video.js';

const $ = (id) => document.getElementById(id);
const IMAGE = /\.(png|jpe?g|webp|bmp|gif|tiff?|avif|heic|heif)$/i;
const VIDEO = /\.(mp4|mov|m4v|mkv|webm|avi|ts)$/i;
const DEFAULT_PROFILE = 'ai_upload';

function missing() {
  if (!window.isSecureContext) return 'https:// で開いてください。';
  if (!window.crossOriginIsolated || !window.SharedArrayBuffer || !window.OffscreenCanvas) {
    return 'このブラウザは対応していません。Chrome・Edge・Firefox・Safari の新しい版でお試しください。アプリ内のブラウザや、別のページに埋め込まれた状態では動きません。';
  }
  return canvasIsHonest() ? null : TAMPERED;
}

async function boot() {
  const problem = missing();
  if (problem) {
    $('main').replaceChildren(h('p', { class: 'notice bad' }, problem));
    return;
  }
  const { backend } = app;
  const status = { device: null, share: 0 };
  const showStatus = () => {
    $('engine').textContent = status.device
      ? `文字の読み取り: ${status.device}`
      : `準備中… ${Math.round(status.share * 100)}%`;
  };
  backend.ondownload = (loaded, total) => {
    status.share = total ? loaded / total : 0;
    showStatus();
  };
  backend.ondevice = (device) => {
    status.device = device;
    showStatus();
  };
  backend.onbroken = (why) => {
    $('engine').textContent = '停止しました';
    toast(`処理が止まりました。ページを読み込み直してください: ${why}`, true);
  };
  showStatus();
  const { config, always } = app.settings;
  backend.rules = { config, always };
  try {
    app.catalog = await backend.start();
  } catch (e) {
    $('main').replaceChildren(h('p', { class: 'notice bad' }, `準備に失敗しました。読み込み直してください: ${e.message}`));
    return;
  }
  app.profile = structuredClone(app.catalog.profiles.find((p) => p.id === DEFAULT_PROFILE));
  app.render();
  document.documentElement.dataset.ready = 'editor';
  backend.ocrReady.then(
    async () => {
      app.ocrReady = true;
      app.render();
      document.documentElement.dataset.ready = 'ocr';
      await backend.tryGpu();
      document.documentElement.dataset.ready = 'all';
    },
    (e) => toast(`文字の読み取りを準備できませんでした: ${e.message}`, true),
  );
}

// ---------------------------------------------------------------- layout

app.renderSide = () => $('side').replaceChildren(...side());

app.render = () => {
  if (!app.catalog) return;
  app.renderSide();
  const { current } = app;
  const main = $('main');
  const view = current ? current.view() : welcome();
  // A view that is still there stays in place: moving it would take the
  // cursor out of its text.
  for (const old of [...main.children]) if (old !== view) old.remove();
  if (!view.isConnected) main.append(view);
  if (app.items.length || current) main.prepend(tabs());
};

const step = (direction, label, keys) =>
  h('button', { type: 'button', class: 'add', title: `${label} (${keys})`, onclick: () => travel(direction) }, label);
const undo = step('undo', '元に戻す', 'Ctrl+Z');
const redo = step('redo', 'やり直す', 'Ctrl+Y');

app.historyChanged = () => {
  undo.disabled = !app.history.past.length;
  redo.disabled = !app.history.future.length;
};

function tabs() {
  app.historyChanged();
  return h(
    'nav',
    { class: 'tabs', 'aria-label': '開いているファイル' },
    app.items.map((item) =>
      h(
        'span',
        { class: `tab ${item.kind}${item === app.current ? ' on' : ''}` },
        h('button', { type: 'button', class: 'name', title: item.name, 'aria-current': item === app.current ? 'true' : null, onclick: () => show(item) }, item.name),
        h('button', { type: 'button', class: 'close', 'aria-label': `${item.name} を閉じる`, onclick: () => close(item) }, '×'),
      ),
    ),
    app.liveView && h('span', { class: `tab live${app.liveView === app.current ? ' on' : ''}` }, h('button', { type: 'button', class: 'name', onclick: () => show(app.liveView) }, 'ライブマスク')),
    h('button', { type: 'button', class: 'add', onclick: pickFiles }, '＋ 追加'),
    h('button', { type: 'button', class: 'add', onclick: () => addText('') }, 'テキストを入力'),
    !app.liveView && h('button', { type: 'button', class: 'add', onclick: live.open }, 'ライブマスク'),
    h('span', { class: 'gap' }),
    undo,
    redo,
  );
}

function welcome() {
  const card = (title, text, label, action) =>
    h('li', {}, h('h2', {}, title), h('p', {}, text), h('button', { type: 'button', onclick: action }, label));
  return h(
    'section',
    { class: 'welcome' },
    h(
      'button',
      { type: 'button', class: 'zone', onclick: pickFiles },
      h('b', {}, '画像・動画・テキストを', h('wbr'), 'ここにドロップ'),
      h('span', {}, 'Ctrl+V での貼り付けもできます。押すとファイルを選べます。'),
    ),
    h(
      'ul',
      { class: 'cards' },
      card('ログや文章', 'API キーや個人情報を、ラベルや伏せ字に置き換えます。', 'テキストを貼り付ける', () => addText('')),
      card('スクリーンショット・録画', '写り込んだ機密を見つけて塗りつぶします。撮影場所などの情報も消します。', 'ファイルを選ぶ', pickFiles),
      card('会議の画面共有', '機密を隠した映像だけを別のウィンドウに出し、そちらを共有します。', 'ライブマスクを使う', () => live.open()),
    ),
    h('p', { class: 'note' }, '自動検出には見落としがあります。渡す前に必ず目で確認してください。'),
  );
}

function show(item) {
  app.current = item;
  app.highlight = null;
  app.render();
}

live.open = () => {
  app.liveView ??= new Live();
  show(app.liveView);
};

// ----------------------------------------------------------------- files

function pickFiles() {
  const input = h('input', { type: 'file', multiple: true });
  input.onchange = () => addFiles(input.files);
  input.click();
}

async function addFiles(files) {
  for (const file of files) {
    try {
      add(await kindOf(file).open(file));
    } catch (e) {
      toast(`${file.name}: ${e.message}`, true);
    }
  }
}

function kindOf(file) {
  if (file.type.startsWith('image/') && file.type !== 'image/svg+xml') return ImageItem;
  if (IMAGE.test(file.name)) return ImageItem;
  // A small .ts file is TypeScript, whatever type the system gives it.
  if (/\.ts$/i.test(file.name)) return file.size > 1e6 ? VideoItem : TextItem;
  return file.type.startsWith('video/') || VIDEO.test(file.name) ? VideoItem : TextItem;
}

let texts = 0;

async function addText(text) {
  const item = new TextItem(`テキスト ${++texts}.txt`, text);
  add(item);
  document.querySelector('.editor.text textarea')?.focus();
}

function add(item) {
  app.items.push(item);
  show(item);
  if (item.kind === 'text') item.rescan().then(app.renderSide);
}

function close(item) {
  if (app.running?.item === item) {
    toast('処理中の動画は閉じられません', true);
    return;
  }
  const i = app.items.indexOf(item);
  app.items.splice(i, 1);
  item.close();
  show(app.current === item ? (app.items[Math.min(i, app.items.length - 1)] ?? app.liveView ?? null) : app.current);
}

// ----------------------------------------------------- keys, drop, paste

document.addEventListener('keydown', (e) => {
  if (!app.catalog || e.isComposing) return;
  const mod = e.ctrlKey || e.metaKey;
  const key = e.key.toLowerCase();
  const { current } = app;
  if (mod && !e.altKey && key === 's') {
    e.preventDefault();
    current?.save?.();
    return;
  }
  if (typing(e.target)) return;
  if (mod && !e.altKey && (key === 'z' || key === 'y')) {
    e.preventDefault();
    travel(key === 'y' || e.shiftKey ? 'redo' : 'undo');
  } else if (mod && key === 'c' && current?.copy && getSelection().isCollapsed) {
    e.preventDefault();
    current.copy();
  } else if (!mod && e.target.type !== 'range' && current?.key?.(e)) {
    e.preventDefault();
  }
});

document.addEventListener('paste', (e) => {
  if (!app.catalog || typing(e.target)) return;
  const files = [...e.clipboardData.files];
  const text = e.clipboardData.getData('text/plain');
  if (files.length) addFiles(files);
  else if (text) addText(text);
  else return;
  e.preventDefault();
});

let drags = 0;
const dropping = (on) => ($('drop').hidden = !on);
const hasFiles = (e) => app.catalog && [...(e.dataTransfer?.types ?? [])].includes('Files');

document.addEventListener('dragenter', (e) => hasFiles(e) && dropping(++drags > 0));
document.addEventListener('dragleave', (e) => hasFiles(e) && dropping(--drags > 0));
document.addEventListener('dragover', (e) => hasFiles(e) && e.preventDefault());
document.addEventListener('drop', (e) => {
  drags = 0;
  dropping(false);
  if (!hasFiles(e)) return;
  e.preventDefault();
  addFiles([...e.dataTransfer.files]);
});

window.addEventListener('beforeunload', (e) => {
  const unsaved = app.items.some((i) => i.output && !i.saved);
  if (app.running || app.liveView?.media || unsaved) e.preventDefault();
});

boot();
