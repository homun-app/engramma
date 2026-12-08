// SPDX-License-Identifier: Apache-2.0

// `t`: the strings of the app, by key, in the language in use. The two
// files hold the same keys — the type of the Italian file says so at
// compile time, `i18n_keys_match` at run time — and a key is typed, so a
// string that is not there does not compile. `t` reads the rune of the
// language: shown in a template, a string changes with `setLang`.

import en from './en.json';
import italian from './it.json';
import { lang, type Lang } from './lang.svelte';

export { lang, setLang, LANG_KEY } from './lang.svelte';

/** Every string of the app: the same key in the two languages. */
export type Key = keyof typeof en;

const strings: Record<Lang, Record<Key, string>> = { en, it: italian };

/** The string of `key`, its `{name}` holes filled from `params`. */
export function t(key: Key, params?: Record<string, string | number>): string {
  const template = strings[lang.current][key];
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (hole: string, name: string) =>
    name in params ? String(params[name]) : hole,
  );
}
