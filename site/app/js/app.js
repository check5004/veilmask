// What all parts of the page share: the settings, the open files, undo.

import { Backend } from './backend.js';
import { toast } from './dom.js';
import { History } from './history.js';

const KEY = 'veilmask.settings';
/** `padding` is in percent of the height of a line. */
const DEFAULTS = { padding: 0, showHints: true, always: '', config: '' };

export const app = {
  backend: new Backend(),
  settings: load(),
  /** Classes, profiles and rules of the engine. */
  catalog: null,
  /** The profile in use, with the user's changes. */
  profile: null,
  items: [],
  current: null,
  history: new History(),
  /** What is pointed at in the panel: `{ mode }`, `{ cls }` or null. */
  highlight: null,
  running: null,
  /** Set by main.js. */
  render() {},
  historyChanged() {},
};

function load() {
  try {
    return { ...DEFAULTS, ...JSON.parse(localStorage.getItem(KEY)) };
  } catch {
    return { ...DEFAULTS };
  }
}

export function saveSettings() {
  try {
    localStorage.setItem(KEY, JSON.stringify(app.settings));
  } catch (e) {
    toast(`設定を保存できませんでした: ${e.message}`, true);
  }
}

export function className(id) {
  // "シークレット (最重要)" → "シークレット"
  return app.catalog.classes.find((c) => c.id === id).name.replace(/ ?\(.*/, '');
}

export function isActive(profile, rule) {
  if (profile.disable_rules?.includes(rule.id)) return false;
  if (profile.enable_rules?.includes(rule.id) || rule.id === 'always_mask') return true;
  return rule.default_enabled && profile.classes.includes(rule.class);
}

/** Everything that undo brings back. */
function snapshot() {
  return {
    profile: structuredClone(app.profile),
    items: new Map(app.items.map((i) => [i, i.snapshot()])),
  };
}

/** Call this before a change. Changes of one `kind` in a row are one step. */
export function remember(kind = null) {
  app.history.push(snapshot(), kind);
  app.historyChanged();
}

export async function travel(direction) {
  const state = app.history[direction](snapshot());
  if (!state) return;
  const profile = JSON.stringify(state.profile) !== JSON.stringify(app.profile);
  app.profile = state.profile;
  for (const [item, s] of state.items) if (app.items.includes(item)) item.restore(s);
  if (profile) await profileChanged({ keepMasks: state.items });
  app.render();
  toast(direction === 'undo' ? '元に戻しました' : 'やり直しました');
}

/** Change the profile with `change(profile)`, and apply it to all files. */
export async function changeProfile(change, kind) {
  remember(kind);
  change(app.profile);
  await profileChanged();
}

/** `keepMasks`: the state of files that has already been restored. */
export async function profileChanged({ keepMasks } = {}) {
  app.render();
  await Promise.all(app.items.map((i) => i.rescan().then(() => keepMasks?.get(i) && i.restore(keepMasks.get(i)))));
  live.rulesChanged();
  app.render();
}

/** Also hide what the hints of a class show. */
export async function enableClass(cls, rules) {
  const profile = await app.backend.editor.call('enable', { profile: app.profile, cls, rules });
  if (profile) {
    await changeProfile((p) => Object.assign(p, profile));
    toast(`${className(cls)}も隠すようにしました (Ctrl+Z で戻せます)`);
    return true;
  }
  return false;
}

/** The live mask, if it is open (see live.js). */
export const live = { rulesChanged() {}, open() {} };

/** How the outlines and the legend name a place. */
export function title(place, hint) {
  const name = `${className(place.class)} / ${place.label}`;
  if (!hint) return name;
  const modes = place.modes.map((m) => `・${app.catalog.profiles[m].name}`);
  return [name, '今の設定では隠しません。次のモードなら隠れます:', ...modes].join('\n');
}

/** Numbers for the legend and the list of modes. */
export function summarize(masked, hints) {
  const classes = new Map();
  const modes = new Map();
  for (const h of hints) {
    const c = classes.get(h.class) ?? { n: 0, rules: new Set() };
    c.n++;
    h.rules?.forEach((r) => c.rules.add(r));
    classes.set(h.class, c);
    h.modes?.forEach((m) => modes.set(m, (modes.get(m) ?? 0) + 1));
  }
  return { masked, classes, modes };
}
