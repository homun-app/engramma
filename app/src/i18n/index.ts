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
//
// `typeName` and `typeGroup` are the other door in: the name of a type of
// note — the type of ONE note, and the name of a GROUP of them —, which
// the server spells as it likes: the seven the app knows are translated,
// the rest is given back as it came.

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

/** The seven types of note the app knows, in the order of the design: the key is the word the server spells, and `type.<key>` its name in the two languages. */
export const TYPES = ['fact', 'person', 'place', 'project', 'event', 'preference', 'note'] as const;

/** A type the app knows is one lowercase word. */
const A_TYPE = /^[a-z]+$/;

/**
 * The word of a type in the language in use — its label, or its plural
 * (`.many`) —, read among the language's own keys, never among what an
 * object inherits. A type the app knows is one lowercase word: nothing
 * else is looked up at all, and a type the table does not have is given
 * back as it came. A type known by its label and not by its plural falls
 * back on the label.
 */
function typeWord(key: string, many: '' | '.many'): string {
  if (!A_TYPE.test(key)) return key;
  const table: Record<string, string> = strings[lang.current];
  const label = `type.${key}`;
  const word = `${label}${many}`;
  if (Object.hasOwn(table, word)) return table[word]!;
  return Object.hasOwn(table, label) ? table[label]! : key;
}

/**
 * The name of a type of note, in the language in use: the word of the
 * page for the seven the app knows (`type.fact`, `type.person`…), as a
 * label — capitalised. It is the SINGULAR, the type of ONE note: the
 * chip of a card, a row of the queue, the filter of the Notes, the page
 * of a note, the list of the Search. Any other type is a free string
 * from the server — a memory can hold one the app was not built around
 * — and is given back as it came, for the page to print as text.
 */
export function typeName(key: string): string {
  return typeWord(key, '');
}

/**
 * The name of a type as a GROUP of notes — its plural, `type.fact.many`
 * —, in the language in use. An island by type is a group, and is named
 * by its plural WHATEVER it holds («Note / 1 nota», «Persone / 2 note»):
 * on the map, and wherever a page names an island as the map does. The
 * count under the name says how many; the name does not bend to it. A
 * type the app does not know is given back as it came, as `typeName` does.
 */
export function typeGroup(key: string): string {
  return typeWord(key, '.many');
}

/**
 * The string of a count: `<key>.one` when it is exactly one, `<key>.other`
 * for every other number, and `{n}` filled with the count in the figures
 * of the language in use. `params` are the other holes of the string; a
 * number among them is a count too — «8 nodes to open of 10 drawn» — and
 * is written in the same figures, never bare as `t` would write it.
 */
export function tCount(n: number, key: Count, params: Record<string, string | number> = {}): string {
  const inFigures = (value: string | number): string =>
    typeof value === 'number' ? value.toLocaleString(lang.current) : value;
  const holes: Record<string, string> = { n: inFigures(n) };
  for (const [name, value] of Object.entries(params)) holes[name] = inFigures(value);
  return t(n === 1 ? `${key}.one` : `${key}.other`, holes);
}

/**
 * A day of the server in words, in the language in use: a day
 * (`YYYY-MM-DD`) as that very day, an instant as the UTC day it names — one
 * way for both. A value that is no date is given back as it is.
 */
export function dayInWords(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(lang.current, {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
    timeZone: 'UTC',
  }).format(date);
}

/** Whether the server wrote a day (`YYYY-MM-DD`) and not an instant. */
function isADay(value: string): boolean {
  return value.length === 10 && value[4] === '-' && value[7] === '-';
}

/**
 * A moment of the server in words, in the language in use — and a day
 * stays a day: a `YYYY-MM-DD` is that very day (`dayInWords`), never an
 * instant moved to another clock. Anything else is an instant: its day and
 * its time, on the clock of the person. A value that is no date is given
 * back as it is.
 */
export function momentInWords(value: string): string {
  if (isADay(value)) return dayInWords(value);
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(lang.current, {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  }).format(date);
}
