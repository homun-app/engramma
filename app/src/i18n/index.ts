// SPDX-License-Identifier: Apache-2.0

// `t`: the strings of the app, by key, in the language in use. The two
// files hold the same keys — the type of the Italian file says so at
// compile time, `i18n_keys_match` at run time — and a key is typed, so a
// string that is not there does not compile. `t` reads the rune of the
// language: shown in a template, a string changes with `setLang`.
//
// The holes are not typed. The strings come from a JSON module, and
// TypeScript widens its values to `string`: a template-literal type
// built on them (`{${infer Name}}`) is `never` for every key. A hole
// without its parameter is left as it is — and, while the app runs in
// development, said on the console, naming the string and the hole.
// The keys are literals, though, so a count finds its two strings: a
// key that counts is written twice, `<key>.one` and `<key>.other`, and
// `tCount` picks one — each language with its own plural.

import en from './en.json';
import italian from './it.json';
import { lang, type Lang } from './lang.svelte';

export { lang, setLang, LANG_KEY } from './lang.svelte';

/** Every string of the app: the same key in the two languages. */
export type Key = keyof typeof en;

const strings: Record<Lang, Record<Key, string>> = { en, it: italian };

/** The string of `key`, its `{name}` holes filled from `params` — a hole nobody fills stays. */
export function t(key: Key, params?: Record<string, string | number>): string {
  const template = strings[lang.current][key];
  // a hole nobody fills is said, development only: the build drops the
  // branch, so the page the binary serves carries none of it
  if (import.meta.env.DEV) {
    for (const hole of new Set(template.match(/\{(\w+)\}/g) ?? [])) {
      if (!Object.hasOwn(params ?? {}, hole.slice(1, -1))) {
        console.warn(`t(${key}): no parameter for ${hole} — the string keeps it`);
      }
    }
  }
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (hole: string, name: string) =>
    Object.hasOwn(params, name) ? String(params[name]) : hole,
  );
}

/** A key that counts, stripped of its `.one`: read through a type parameter — a conditional distributes over a parameter alone, not over a name. */
type CountOf<K> = K extends `${infer Prefix}.one` ? Prefix : never;

/** The keys that count: a `<key>.one` stands beside a `<key>.other`. */
type Count = CountOf<Key>;

/**
 * The string of a count: `<key>.one` when it is exactly one, `<key>.other`
 * for every other number, and `{n}` filled with the count in the figures
 * of the language in use.
 */
export function tCount(n: number, key: Count): string {
  return t(n === 1 ? `${key}.one` : `${key}.other`, { n: n.toLocaleString(lang.current) });
}

/**
 * A day of the server in words, in the language in use. A day
 * (`YYYY-MM-DD`) is given back as it was written — the server's own; an
 * instant, as the UTC day it names; a value that is neither, as it is.
 */
export function dayInWords(value: string): string {
  if (/^\d{4}-\d{2}-\d{2}$/.test(value)) return value;
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(lang.current, {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
    timeZone: 'UTC',
  }).format(date);
}
