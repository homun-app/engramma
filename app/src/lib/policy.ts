// SPDX-License-Identifier: Apache-2.0

// The form of the policy and what its Save sends: pure functions, with no
// page and no document — the page (`sections/settings/Policy.svelte`)
// draws the form and writes. A form holds the six fields of the policy as
// the inputs hold them (`Form`), filled from the reading of the engine
// (`formOf`): all six are there, and a field the reading does not hold is
// empty. The two number fields are bound by the browser as numbers, and
// as `null` when emptied — the form says so, and a text is read as the
// engine would read it all the same.
//
// Save sends ONLY THE FIELDS THAT CHANGED (`bodyOf`), compared with the
// reading the form shows: the route answers 400 to a body with nothing in
// it, and a field nobody touched would be written again all the same — an
// operation of the cell for nothing. A FIELD LEFT EMPTY IS `null`: it
// takes the field away, and the engine falls back to its default. The
// types are compared as a set: their order in a reading is no change. A
// number is a number however it was written — `0.80` is what the engine
// reads as `0.8`.
//
// Two things close the way, and nothing is sent (`invalid`): a number
// field that holds no number, and a choice that holds a word the document
// does not have. The server would refuse both — the page does not ask.

import type { components } from '../api/schema';

type Out = components['schemas'];

/** The words `write` takes, in the order the design reads them. */
export const WRITES = ['off', 'propose', 'confirm', 'auto'] as const satisfies readonly Out['WriteOut'][];
/** The words `allow_supersede` takes. */
export const SUPERSEDES = ['none', 'inferred', 'any'] as const satisfies readonly Out['AllowSupersedeOut'][];

/** The form of the policy, as the inputs hold it: a text for the reviewer, a word for the two choices, a list for the types — and a NUMBER for the two number fields, `null` when left empty: that is how the browser's number input is bound. */
export interface Form {
  write: string;
  reviewer: string;
  min_confidence: string | number | null;
  kinds: string[];
  allow_supersede: string;
  max_auto_per_hour: string | number | null;
}

/** What Save has to send: the body — only the fields that changed —, and whether the form holds something the way refuses to send. */
export interface ToSend {
  body: Out['PolicyPutBody'];
  /** A number that is no number, a choice that is no word of the document: the way is closed. */
  invalid: boolean;
}

/** The form filled from a reading of the engine — or from nothing: a field the reading does not hold is empty. */
export function formOf(policy: Out['PolicyDoc'] | undefined): Form {
  return {
    write: policy?.write ?? '',
    reviewer: policy?.reviewer ?? '',
    min_confidence: policy?.min_confidence ?? null,
    kinds: [...(policy?.kinds ?? [])],
    allow_supersede: policy?.allow_supersede ?? '',
    max_auto_per_hour: policy?.max_auto_per_hour ?? null,
  };
}

/** What a number field holds: a number, `null` when left empty — or `undefined`, when it holds no number. A number comes as the input bound it; a text is read as the engine would. */
function number(text: string | number | null): number | null | undefined {
  if (text === null || (typeof text === 'string' && text.trim() === '')) return null;
  const value = typeof text === 'number' ? text : Number(text);
  return Number.isFinite(value) ? value : undefined;
}

/** What a choice holds: its word, `null` when left empty — or `undefined`, when it holds a word the document does not have. */
function word<T extends string>(text: string, among: readonly T[]): T | null | undefined {
  if (text === '') return null;
  return (among as readonly string[]).includes(text) ? (text as T) : undefined;
}

/** Whether two wire values are the same: the types as sets — both sorted, so only what they hold tells them apart. */
function same(value: unknown, was: unknown): boolean {
  if (Array.isArray(value) && Array.isArray(was)) {
    return value.length === was.length && value.every((one, at) => one === was[at]);
  }
  return value === was;
}

/**
 * What Save sends, given the form and the reading it was filled from:
 * the fields that differ from the reading, each as the document types it
 * — `null` for one left empty —, and whether the form holds something
 * the way refuses to send. Then nothing is sent, and the body is empty. A
 * body with nothing in it is one where nothing changed, too: the way is
 * closed either way.
 */
export function bodyOf(form: Form, held: Out['PolicyDoc'] | undefined): ToSend {
  const body: Out['PolicyPutBody'] = {};
  let invalid = false;
  const put = <K extends keyof Out['PolicyPutBody']>(field: K, value: Out['PolicyPutBody'][K] | undefined, was: unknown): void => {
    if (value === undefined) {
      invalid = true;
    } else if (!same(value, was ?? null)) {
      body[field] = value;
    }
  };

  put('write', word(form.write, WRITES), held?.write ?? null);
  put('reviewer', form.reviewer.trim() || null, held?.reviewer ?? null);
  put('min_confidence', number(form.min_confidence), held?.min_confidence ?? null);
  put('kinds', [...form.kinds].sort(), [...(held?.kinds ?? [])].sort());
  put('allow_supersede', word(form.allow_supersede, SUPERSEDES), held?.allow_supersede ?? null);
  put('max_auto_per_hour', number(form.max_auto_per_hour), held?.max_auto_per_hour ?? null);
  return invalid ? { body: {}, invalid: true } : { body, invalid: false };
}
