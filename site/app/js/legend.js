// The line above an editor: how many places are hidden, and which ones only
// another mode would hide.

import { app, className, enableClass, saveSettings } from './app.js';
import { h, toast } from './dom.js';

/** `hide(cls)` hides the places one by one if no rule can be turned on. */
export function legend(summary, hide) {
  const show = app.settings.showHints;
  return h(
    'div',
    { class: 'legend' },
    h('span', { class: 'count' }, `隠す ${summary.masked} 箇所`),
    h(
      'label',
      { class: 'check' },
      h('input', {
        type: 'checkbox',
        checked: show,
        onchange: (e) => {
          app.settings.showHints = e.target.checked;
          saveSettings();
          app.render();
        },
      }),
      h('span', {}, '隠れていない候補を破線で表示'),
    ),
    show &&
      [...summary.classes].map(([cls, { n, rules }]) =>
        h(
          'button',
          {
            type: 'button',
            class: `chip c-${cls}`,
            title: '今は隠していません。押すと隠します',
            onclick: async () => {
              if (await enableClass(cls, [...rules])) return;
              hide?.(cls);
              if (hide) toast(`${className(cls)}の候補を個別に隠しました (Ctrl+Z で戻せます)`);
            },
          },
          `${className(cls)} ${n}`,
        ),
      ),
  );
}
