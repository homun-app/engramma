// SPDX-License-Identifier: Apache-2.0

// The form of the policy and what its Save sends: pure functions, with no
// page and no document — the page (`sections/settings/Policy.svelte`)
// draws the form and writes. A form holds the six fields of the policy as
// the inputs hold them (`Form`), filled from the reading of the engine
// (`formOf`): all six are there, and a field the reading does not hold is
// empty.
//
// THE TWO NUMBER FIELDS ARE TEXT. A number input of the browser reads a
// field it cannot read as EMPTY — so `1e` would have been a field to take
// away, with the way open — and refuses `2.5` in a field of whole numbers
// with its own bubble, in the language of the BROWSER, a string neither
// file of the app holds; and it shows its figure as the browser's locale
// writes it, not as the page's language does. So the person types text,
// the page reads it (`confidenceOf`, `autoPerHourOf`), refuses it in its
// own words when the engine would, and writes the reading as the language
// in use writes a number — `0,8` in Italian (`spell`, `numberInWords`).
// A COMMA IS THE DOT.
//
// The two ranges are the ENGINE's (`cell/policy.rs`): the confidence of
// the reviewer is from 0 to 1; the breaker is a whole number from 0 to
// 4 294 967 295 — a `u32`. Up to there a value is taken; past it the page
// refuses it in its own words, before anything is sent: the server would
// refuse it in its technical English — and past 2^53 − 1 the page could
// not carry it exact: it would go up the wire as another number.
// The breaker is read from DIGITS ALONE: a dot or a comma in a count is
// a thousands separator in one language or the other (`1.000`, `1,000`),
// and the page cannot tell it from a decimal — so it asks for digits,
// and never saves a thousand as one.
//
// Save sends ONLY THE FIELDS THAT CHANGED (`bodyOf`), compared with the
// reading the form shows: the route answers 400 to a body with nothing in
// it, and a field nobody touched would be written again all the same — an
// operation of the cell for nothing. A FIELD LEFT EMPTY IS `null`: it
// takes the field away, and the engine falls back to its default. The
// types are compared as a set: their order in a reading is no change. A
// number is a number however it was written — `0.80` is what the engine
// reads as `0.8`, and so are `0,80` and `8e-1`.
//
// What closes the way, with nothing sent (`invalid`): a number field that
// holds no number its range takes, and a choice that holds a word the
// document does not have. The server would refuse both — the page does
// not ask.

import type { components } from '../api/schema';

type Out = components['schemas'];

/** The words `write` takes, in the order the design reads them. */
export const WRITES = ['off', 'propose', 'confirm', 'auto'] as const satisfies readonly Out['WriteOut'][];
/** The words `allow_supersede` takes. */
export const SUPERSEDES = ['none', 'inferred', 'any'] as const satisfies readonly Out['AllowSupersedeOut'][];

/** The form of the policy, as the inputs hold it: a text for the reviewer, a word for the two choices, a list for the types — and a TEXT for the two number fields, as the person typed it, `null` when the reading holds nothing to fill them with. */
export interface Form {
  write: string;
  reviewer: string;
  min_confidence: string | null;
  kinds: string[];
  allow_supersede: string;
  max_auto_per_hour: string | null;
}

/**
 * How a number of the reading is written in a field: EXACT — every digit
 * stays, none is rounded away. The engine writes a dot; a language may
 * write the comma (`numberInWords`, in `i18n`). What a field is filled
 * with, its reader reads back as the same number.
 */
export type Spelling = (value: number) => string;

/** What Save has to send: the body — only the fields that changed —, and whether the form holds something the way refuses to send. */
export interface ToSend {
  body: Out['PolicyPutBody'];
  /** A number that is no number its range takes, a choice that is no word of the document: the way is closed. */
  invalid: boolean;
}

/** The form filled from a reading of the engine — or from nothing: a field the reading does not hold is empty. The numbers are written as `spell` writes them. */
export function formOf(policy: Out['PolicyDoc'] | undefined, spell: Spelling = String): Form {
  return {
    write: policy?.write ?? '',
    reviewer: policy?.reviewer ?? '',
    min_confidence: policy?.min_confidence == null ? null : spell(policy.min_confidence),
    kinds: [...(policy?.kinds ?? [])],
    allow_supersede: policy?.allow_supersede ?? '',
    max_auto_per_hour: policy?.max_auto_per_hour == null ? null : spell(policy.max_auto_per_hour),
  };
}

/** What a field of text holds, trimmed: nothing when the field is the empty one — nothing, or spaces only. */
function typed(text: string | null): string | undefined {
  const held = text?.trim();
  return held === undefined || held === '' ? undefined : held;
}

/**
 * A number as JSON writes one — digits, a dot, an exponent — with the
 * COMMA read as the dot; the text of a field, already trimmed. Nothing
 * when it is no number at all: `high`, `1e`, `Infinity`, `0x10` (a
 * number it is to JavaScript, and to no document of the policy).
 */
function decimal(held: string): string | undefined {
  const written = held.replace(',', '.');
  return /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(written) ? written : undefined;
}

/**
 * What the confidence of the reviewer holds: `null` when the field is
 * empty — the field goes away —, a number from 0 to 1 (the engine's
 * range, both ends taken), or `undefined` when it holds something else:
 * no number, or one out of the range. The way is closed then, and the
 * page says so beside the field.
 */
export function confidenceOf(text: string | null): number | null | undefined {
  const held = typed(text);
  if (held === undefined) return null;
  const written = decimal(held);
  if (written === undefined) return undefined;
  const value = Number(written);
  return value >= 0 && value <= 1 ? value : undefined;
}

/** The most automatic decisions an hour the ENGINE takes: its field is a `u32`. */
const BREAKER_MOST = 4_294_967_295;

/**
 * What the breaker holds: `null` when the field is empty, a whole number
 * from 0 to 4 294 967 295 — the engine's range, a `u32` —, or `undefined`
 * when it holds something else: `2.5`, `-1`, or a sign of decimals or of
 * thousands — DIGITS ALONE, for a dot or a comma in a count is a thousands
 * separator in one language or the other —, and a count PAST THE CEILING:
 * refused in the page's words before anything is sent, for the server would
 * refuse it in its own, and a count too long for a number of the page would
 * go up the wire as another — never as `null`, which takes the field away.
 */
export function autoPerHourOf(text: string | null): number | null | undefined {
  const held = typed(text);
  if (held === undefined) return null;
  if (!/^\+?\d+$/.test(held)) return undefined;
  const value = Number(held);
  return value <= BREAKER_MOST ? value : undefined;
}

/** What a choice holds: its word, `null` when left empty — or `undefined`, when it holds a word the document does not have. */
function word<T extends string>(text: string, among: readonly T[]): T | null | undefined {
  if (text === '') return null;
  return (among as readonly string[]).includes(text) ? (text as T) : undefined;
}

/**
 * Whether two wire values are the same. Two lists are the same when they
 * hold the same items one for one — the caller has put the types in
 * order, so their order in a reading is no change.
 */
function same(value: unknown, shown: unknown): boolean {
  if (Array.isArray(value) && Array.isArray(shown)) {
    return value.length === shown.length && value.every((one, at) => one === shown[at]);
  }
  return value === shown;
}

/**
 * What Save sends, given the form and the reading it shows: the fields
 * that differ from that reading, each as the document types it — `null`
 * for one left empty —, and whether the form holds something the way
 * refuses to send. Then nothing is sent, and the body is empty. A body
 * with nothing in it is one where nothing changed, too: the way is closed
 * either way.
 */
export function bodyOf(form: Form, shown: Out['PolicyDoc'] | undefined): ToSend {
  const body: Out['PolicyPutBody'] = {};
  let invalid = false;
  const put = <K extends keyof Out['PolicyPutBody']>(field: K, value: Out['PolicyPutBody'][K] | undefined, was: unknown): void => {
    if (value === undefined) {
      invalid = true;
    } else if (!same(value, was ?? null)) {
      body[field] = value;
    }
  };

  put('write', word(form.write, WRITES), shown?.write ?? null);
  put('reviewer', form.reviewer.trim() || null, shown?.reviewer ?? null);
  put('min_confidence', confidenceOf(form.min_confidence), shown?.min_confidence ?? null);
  put('kinds', [...form.kinds].sort(), [...(shown?.kinds ?? [])].sort());
  put('allow_supersede', word(form.allow_supersede, SUPERSEDES), shown?.allow_supersede ?? null);
  put('max_auto_per_hour', autoPerHourOf(form.max_auto_per_hour), shown?.max_auto_per_hour ?? null);
  return invalid ? { body: {}, invalid: true } : { body, invalid: false };
}
