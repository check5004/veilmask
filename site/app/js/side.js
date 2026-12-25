// The panel on the left: what to hide, and how.

import { app, changeProfile, isActive, live, profileChanged, saveSettings } from './app.js';
import { h, toast } from './dom.js';

const MAX_PADDING = 150;

export function side() {
  const { catalog, profile } = app;
  const summary = app.current?.summary();
  return [
    h('h2', {}, '隠し方'),
    h(
      'fieldset',
      { class: 'modes' },
      h('legend', {}, 'モード'),
      catalog.profiles.map((p, i) => mode(p, i, summary?.modes.get(i))),
    ),
    h(
      'fieldset',
      { class: 'classes' },
      h('legend', {}, '隠す種類'),
      catalog.classes.map((c) =>
        check(c.name, profile.classes.includes(c.id), (on) => setClass(c.id, on), {
          class: `c-${c.id}`,
          ...pointing({ cls: c.id }),
        }),
      ),
      check('すべての文字を隠す', !!profile.mask_all_text, (on) =>
        changeProfile((p) => (p.mask_all_text = on)),
        {
          class: 'all',
          title: '見つかった文字をすべて隠します。チャットやメール一覧のように、名前やメッセージをルールでは見分けられない画面向けです。',
          ...pointing({ all: true }),
        },
      ),
    ),
    padding(),
    h(
      'details',
      { open: opened.has('looks'), ontoggle: (e) => toggle('looks', e) },
      h('summary', {}, '隠した場所の見た目'),
      select('テキスト', profile.text_style, [
        ['label', 'ラベル [SECRET:種類]'],
        ['fill', '伏せ字 ****'],
        ['pseudonym', '仮名 <PERSONAL:email#1>'],
      ], (v) => changeProfile((p) => (p.text_style = v))),
      select('画像・動画', profile.image_style, [
        ['solid', '塗りつぶし (推奨)'],
        ['mosaic', '粗いモザイク'],
      ], (v) => changeProfile((p) => (p.image_style = v))),
      profile.image_style === 'mosaic' && h('p', { class: 'note' }, 'シークレットは常に塗りつぶします。'),
    ),
    words(),
    rules(),
  ];
}

/** Which sections are open. They are built anew on every change. */
const opened = new Set();

function toggle(name, e) {
  if (e.target.open) opened.add(name);
  else opened.delete(name);
}

function mode(p, i, more) {
  return h(
    'label',
    { ...pointing({ mode: i }) },
    h('input', {
      type: 'radio',
      name: 'mode',
      checked: app.profile.id === p.id,
      onchange: () =>
        changeProfile((current) => {
          for (const k of Object.keys(current)) delete current[k];
          Object.assign(current, structuredClone(p));
        }),
    }),
    h('span', {}, h('b', {}, p.name), more ? h('i', {}, `+${more} 箇所`) : null, h('small', {}, p.description)),
  );
}

function setClass(id, on) {
  return changeProfile((p) => {
    p.classes = app.catalog.classes
      .map((c) => c.id)
      .filter((c) => (c === id ? on : p.classes.includes(c)));
  });
}

/** Pointing at something shows which hints it would hide. */
function pointing(highlight) {
  const set = (value) => () => {
    app.highlight = value;
    app.current?.mark?.();
  };
  return { onpointerenter: set(highlight), onpointerleave: set(null) };
}

function check(label, on, onchange, props = {}) {
  return h(
    'label',
    { ...props, class: `check ${props.class ?? ''}` },
    h('input', { type: 'checkbox', checked: on, onchange: (e) => onchange(e.target.checked) }),
    h('span', {}, label),
  );
}

function select(label, value, options, onchange) {
  return h(
    'label',
    { class: 'field' },
    h('span', {}, label),
    h(
      'select',
      { onchange: (e) => onchange(e.target.value) },
      options.map(([v, l]) => h('option', { value: v, selected: v === value }, l)),
    ),
  );
}

function padding() {
  const out = h('output', {}, `${app.settings.padding}%`);
  return h(
    'label',
    {
      class: 'field padding',
      title: '見つけた文字とマスクの縁の間隔です。文字の高さに対する割合で、画像にはすぐに、動画には次の書き出しから反映されます。',
    },
    h('span', {}, 'マスクの余白 ', out),
    h('input', {
      type: 'range',
      min: 0,
      max: MAX_PADDING,
      step: 5,
      value: app.settings.padding,
      oninput: (e) => {
        app.settings.padding = Number(e.target.value);
        out.textContent = `${app.settings.padding}%`;
        saveSettings();
        for (const i of app.items) i.repad();
        live.rulesChanged();
      },
    }),
  );
}

function words() {
  const text = h('textarea', {
    rows: 4,
    spellcheck: 'false',
    placeholder: '山田 太郎\nヤマダ タロウ\n○○市△△町',
  });
  text.value = drafts.always ?? app.settings.always;
  text.oninput = () => (drafts.always = text.value);
  const apply = () => configure({ always: text.value }, 'always');
  return h(
    'details',
    { open: opened.has('words'), ontoggle: (e) => toggle('words', e) },
    h('summary', {}, '常に隠す語句'),
    h('p', { class: 'note' }, '1 行に 1 つ。自分の名前・フリガナ・住所・会社名など。どのモードでも隠します。このブラウザの中にだけ保存されます。'),
    text,
    h('button', { type: 'button', onclick: apply }, '保存して反映'),
  );
}

/** Text that has been typed but not applied. */
const drafts = {};

async function configure(change, draft) {
  const next = { config: app.settings.config, always: app.settings.always, ...change };
  try {
    app.catalog = await app.backend.configure(next);
  } catch (e) {
    toast(`反映できませんでした: ${e.message}`, true);
    return;
  }
  Object.assign(app.settings, next);
  delete drafts[draft];
  saveSettings();
  await profileChanged();
  toast('保存して反映しました');
}

function rules() {
  const { catalog, profile } = app;
  const own = h('textarea', {
    rows: 7,
    spellcheck: 'false',
    placeholder: "[[rules]]\nid = \"member_id\"\nname = \"会員ID\"\nclass = \"system\"\npattern = '\\bM\\d{8}\\b'",
  });
  own.value = drafts.config ?? app.settings.config;
  own.oninput = () => (drafts.config = own.value);
  return h(
    'details',
    { open: opened.has('rules'), ontoggle: (e) => toggle('rules', e) },
    h('summary', {}, '検出ルール'),
    catalog.classes.map((c) => [
      h('h3', { class: `c-${c.id}` }, c.name),
      catalog.rules
        .filter((r) => r.class === c.id)
        .map((r) => check(r.name, isActive(profile, r), (on) => setRule(r, on), { title: r.id })),
    ]),
    h('h3', {}, '独自のルール (TOML)'),
    h('p', { class: 'note' }, 'アプリ版の config.toml と同じ書き方です。class は secret / personal / system / infra / context。'),
    own,
    h('button', { type: 'button', onclick: () => configure({ config: own.value }, 'config') }, '保存して反映'),
  );
}

function setRule(rule, on) {
  return changeProfile((p) => {
    const without = (list) => (list ?? []).filter((id) => id !== rule.id);
    p.enable_rules = without(p.enable_rules);
    p.disable_rules = without(p.disable_rules);
    if (isActive(p, rule) !== on) p[on ? 'enable_rules' : 'disable_rules'].push(rule.id);
  });
}

