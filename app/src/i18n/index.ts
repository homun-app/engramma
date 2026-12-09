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
// note, which the server spells as it likes. THE RULE of the two names is
// said here alone: a type is named by its SINGULAR for ONE note —
// `typeName`, a label: the chip of a card, a row of the queue, the filter
// of the Notes, the page of a note, the list of the Search — and by its
// PLURAL for a GROUP, whatever the group holds — `typeGroup`: an island
// by type on the map, and wherever a page names an island as the map
// does («Note / 1 nota», «Persone / 2 note»: the count under the name
// says how many, the name does not bend to it). The seven the app knows
// (`TYPES`) are translated in the two languages; any other type is a
// free string from the server — a memory can hold one the app was not
// built around — and is given back as it came, for the page to print as
// text.
//
// `confidenceName` is a door of the same kind: how sure a note is, which
// the engine spells `stated`, `inferred` or `external` today — and may
// spell otherwise tomorrow. The page does not print the engine's word: it
// says what it MEANS in its own language («Confidenza: dedotta»; the
// eye read «Confidenza: inferred» on the Italian page). A confidence the
// app does not know is given back as it came, and the page keeps it in
// English, on its own side — the word is the engine's, not the page's.
//
// `sourceName` is a door of the kind, with a difference: who wrote a
// note is a WORD only when the engine names a kind of author (`user`,
// `cli`), and the page says what it MEANS («persona», «terminale»; the
// eye read «Fonte: user» on the Italian page). Everything else the
// field holds is an identity — `mcp:<label>`, `user@app`, `import:web`
// —: a NAME, which no table translates, given back as it came.
//
// `dayInWords`, `momentInWords` and `numberInWords` write what the server
// holds in the figures of the language in use; the number is EXACT — a
// field of the policy shows it, and reads it back as the same number.

import en from './en.json';
import italian from './it.json';
import { lang, type Lang } from './lang.svelte';

export { followSystem, keptLang, lang, setLang, LANG_KEY } from './lang.svelte';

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
 * The SINGULAR: the name of a type for ONE note, in the language in use —
 * capitalised for the seven the app knows, given back as it came for the
 * rest (the rule is at the head of the file).
 */
export function typeName(key: string): string {
  return typeWord(key, '');
}

/**
 * The PLURAL: the name of a type for a GROUP of notes, whatever the group
 * holds, in the language in use — as `typeName` for a type the app does
 * not know (the rule is at the head of the file).
 */
export function typeGroup(key: string): string {
  return typeWord(key, '.many');
}

/**
 * How sure a note can be, in the words the engine spells it: `stated` —
 * said by the person —, `inferred` — deduced by an assistant — and
 * `external` — from a third party, born in quarantine. The word is the
 * server's, and `confidence.<word>` what it means in the two languages;
 * a page asks whether a word is one of these before it says a language
 * over it.
 */
export const CONFIDENCES: readonly string[] = ['stated', 'inferred', 'external'];

/**
 * How sure a note is, in the language in use — the MEANING of the
 * engine's word («dedotta» in Italian), read among the language's own
 * keys, never among what an object inherits. English keeps the engine's
 * word. A confidence the app does not know is a free string from the
 * server, and is given back as it came.
 */
export function confidenceName(word: string): string {
  if (!CONFIDENCES.includes(word)) return word;
  const table: Record<string, string> = strings[lang.current];
  const key = `confidence.${word}`;
  return Object.hasOwn(table, key) ? table[key]! : word;
}

/**
 * Who wrote a note, in the words the engine spells a KIND of author:
 * `user` — a person at a keyboard — and `cli` — the terminal. The
 * engine names the two as its own, in the document of the API (who
 * wrote a note: `user`, `cli`, `mcp:<label>`…); a person types them at
 * `--source`, and no code of the engine stamps either. Everything else
 * the field holds is an IDENTITY, stamped by a surface: a note an
 * assistant proposed carries `mcp:<label>`, an imported one
 * `import:<where>`. The word is the server's, and `source.<word>` what
 * it means in the two languages; a page asks whether a word is one of
 * these before it says a language over it.
 *
 * The source of a TOOL in the Grants — `manual`, `oauth`, `stdio`: HOW
 * it was linked — is another vocabulary, and is not looked up here.
 */
export const SOURCES: readonly string[] = ['user', 'cli'];

/**
 * Who wrote a note, in the language in use — the MEANING of the
 * engine's word («persona» in Italian for `user`, «terminale» for
 * `cli`), read among the language's own keys, never among what an
 * object inherits. English keeps the engine's word. Any other value is
 * given back as it came: an identity is a name, not a word.
 */
export function sourceName(word: string): string {
  if (!SOURCES.includes(word)) return word;
  const table: Record<string, string> = strings[lang.current];
  const key = `source.${word}`;
  return Object.hasOwn(table, key) ? table[key]! : word;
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

/**
 * How long ago a moment of the server was, in days, in the language in
 * use — «today», «yesterday», «3 days ago» —, and its day past a month.
 * A value that is no date is given back as it is.
 */
export function agoInWords(value: string, now: number = Date.now()): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  const day = (time: number): number => Math.floor(time / 86_400_000);
  const days = day(now) - day(date.getTime());
  if (days < 0 || days > 30) return dayInWords(value);
  return new Intl.RelativeTimeFormat(lang.current, { numeric: 'auto' }).format(-days, 'day');
}

/**
 * The sign that parts a whole from its fraction, in the language in use —
 * a dot or a comma: read from the language itself (`Intl`), never written
 * here.
 */
function decimalSign(): string {
  return new Intl.NumberFormat(lang.current).format(1.1).replace(/\d/g, '');
}

/**
 * A number of the server in the figures of the language in use — EXACT:
 * every digit stays, nothing is rounded away (a count goes through
 * `toLocaleString`, which rounds a fourth decimal off: a value a person
 * is about to save does not). The engine writes the dot; a language that
 * writes the comma gets the comma — «0,8» in Italian, `0.8` in English —
 * and the field that shows it reads it back (`lib/policy.ts`).
 */
export function numberInWords(value: number): string {
  return String(value).replace('.', decimalSign());
}
