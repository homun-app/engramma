// SPDX-License-Identifier: Apache-2.0

// The form of the policy and what its Save sends (`lib/policy.ts`): the
// form is filled from the reading of the engine, a field the reading does
// not hold is empty; Save sends only the fields that changed, `null` for
// one left empty, the types as a set, a number as a number; and a number
// that is no number, or a choice that is no word of the document, closes
// the way instead of being sent.

import { describe, expect, it } from 'vitest';
import type { components } from '../api/schema';
import { POLICY } from './fixtures';
import { bodyOf, formOf, type Form } from './policy';

type PolicyDoc = components['schemas']['PolicyDoc'];

/** The defaults of the engine, as a form holds them: the two number fields are numbers. */
const DEFAULTS: Form = {
  write: 'off',
  reviewer: '',
  min_confidence: 0.8,
  kinds: [],
  allow_supersede: 'none',
  max_auto_per_hour: 20,
};

/** A form with what `of` says different. */
const form = (of: Partial<Form>): Form => ({ ...DEFAULTS, ...of });

describe('the form of the policy', () => {
  it('is filled from the reading of the engine — and from nothing: every field is there, one the reading does not hold is empty', () => {
    expect(formOf(POLICY.policy)).toEqual(DEFAULTS);

    const whole: PolicyDoc = {
      write: 'auto',
      reviewer: 'local',
      min_confidence: 0.85,
      kinds: ['fact', 'person'],
      allow_supersede: 'inferred',
      max_auto_per_hour: 0,
    };
    expect(formOf(whole)).toEqual(whole);
    // the reading of a document written a field at a time: the rest is empty — a number field left empty is `null`, as the browser's input binds it
    expect(formOf({ write: 'propose' })).toEqual({ ...formOf(undefined), write: 'propose' });
    expect(formOf({ reviewer: null, kinds: null })).toEqual({ ...formOf(undefined), kinds: [] });
    expect(formOf(undefined)).toEqual({
      write: '',
      reviewer: '',
      min_confidence: null,
      kinds: [],
      allow_supersede: '',
      max_auto_per_hour: null,
    });
  });

  it('Save sends only the fields that changed — and nothing when none did', () => {
    // nothing changed: an empty body, which the page never sends (the route answers 400)
    expect(bodyOf(formOf(POLICY.policy), POLICY.policy)).toEqual({ body: {}, invalid: false });

    // two fields changed: two go, in the order of the document
    expect(bodyOf(form({ write: 'auto', reviewer: 'local' }), POLICY.policy)).toEqual({
      body: { write: 'auto', reviewer: 'local' },
      invalid: false,
    });
    expect(bodyOf(form({ min_confidence: '0.9', allow_supersede: 'any' }), POLICY.policy)).toEqual({
      body: { min_confidence: 0.9, allow_supersede: 'any' },
      invalid: false,
    });
    expect(bodyOf(form({ max_auto_per_hour: '5' }), POLICY.policy)).toEqual({ body: { max_auto_per_hour: 5 }, invalid: false });
    // the fields nobody touched stay out — a field written again would be an operation for nothing
    expect(bodyOf(form({ kinds: ['fact'] }), POLICY.policy)).toEqual({ body: { kinds: ['fact'] }, invalid: false });
  });

  it('a field left empty is null: it takes the field away, back to the default', () => {
    // a document written a field at a time: the form is filled from it, and one field is emptied
    const written: PolicyDoc = { write: 'auto', reviewer: 'local', min_confidence: 0.9, max_auto_per_hour: 5 };
    const filled = formOf(written);

    expect(bodyOf({ ...filled, reviewer: '  ' }, written)).toEqual({ body: { reviewer: null }, invalid: false });
    expect(bodyOf({ ...filled, min_confidence: null }, written)).toEqual({ body: { min_confidence: null }, invalid: false });
    expect(bodyOf({ ...filled, max_auto_per_hour: null }, written)).toEqual({ body: { max_auto_per_hour: null }, invalid: false });
    // a number field bound empty, or a text emptied: one thing
    expect(bodyOf({ ...filled, min_confidence: '' }, written)).toEqual({ body: { min_confidence: null }, invalid: false });
    // what was already empty, left empty, is no change
    expect(bodyOf({ ...formOf({ write: 'propose' }), reviewer: '' }, { write: 'propose' })).toEqual({ body: {}, invalid: false });
    // the types with none chosen is the empty list — a value of the field, not its absence: every kind
    expect(bodyOf({ ...formOf({ kinds: ['fact'] }), kinds: [] }, { kinds: ['fact'] })).toEqual({ body: { kinds: [] }, invalid: false });
  });

  it('the types are compared as a set: their order in a reading is no change; a number is a number however it is written', () => {
    const read: PolicyDoc = { kinds: ['person', 'fact'], min_confidence: 0.8, max_auto_per_hour: 20 };
    const filled = formOf(read);

    expect(bodyOf({ ...filled, kinds: ['fact', 'person'] }, read)).toEqual({ body: {}, invalid: false });
    expect(bodyOf({ ...filled, kinds: ['fact', 'person', 'event'] }, read)).toEqual({
      body: { kinds: ['event', 'fact', 'person'] },
      invalid: false,
    });
    // 0.80 is what the engine reads as 0.8 — and so are 8e-1 and `.8`; and a number is itself
    for (const written of ['0.80', '8e-1', '.8', ' 0.8 ', 0.8]) {
      expect(bodyOf({ ...filled, min_confidence: written }, read), String(written)).toEqual({ body: {}, invalid: false });
    }
    expect(bodyOf({ ...filled, max_auto_per_hour: '20.0' }, read)).toEqual({ body: {}, invalid: false });
    expect(bodyOf({ ...filled, max_auto_per_hour: 20 }, read)).toEqual({ body: {}, invalid: false });
  });

  it('a number that is no number closes the way, and so does a choice that is no word of the document — then nothing is sent', () => {
    // the form of the defaults, against the reading of the defaults: one field wrong at a time
    const filled = formOf(POLICY.policy);

    expect(bodyOf({ ...filled, min_confidence: 'high' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    expect(bodyOf({ ...filled, max_auto_per_hour: 'many' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    expect(bodyOf({ ...filled, min_confidence: 'Infinity' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    // a word on every object is no word of the document
    expect(bodyOf({ ...filled, write: 'constructor' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    expect(bodyOf({ ...filled, allow_supersede: 'sometimes' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    // one field that cannot be sent closes the way for all: the others are not sent either
    expect(bodyOf({ ...filled, write: 'auto', min_confidence: 'high' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    // a choice left empty takes its field away — it is a value the document takes
    expect(bodyOf({ ...formOf({ write: 'auto' }), write: '' }, { write: 'auto' })).toEqual({ body: { write: null }, invalid: false });
  });
});
