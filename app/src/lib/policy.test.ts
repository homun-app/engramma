// SPDX-License-Identifier: Apache-2.0

// The form of the policy and what its Save sends (`lib/policy.ts`): the
// form is filled from the reading of the engine, a field the reading does
// not hold is empty; the two number fields are TEXT, as the person typed
// it — a comma is the dot —, and a reading is written into them as the
// language in use writes a number, and read back as the same number; Save
// sends only the fields that changed, `null` for one left empty, the types
// as a set, a number as a number; and a number that is no number of the
// range of its field, or a choice that is no word of the document, closes
// the way instead of being sent.

import { describe, expect, it } from 'vitest';
import type { components } from '../api/schema';
import { POLICY } from './fixtures';
import { autoPerHourOf, bodyOf, confidenceOf, formOf, type Form, type Spelling } from './policy';

type PolicyDoc = components['schemas']['PolicyDoc'];

/** The defaults of the engine, as a form holds them: the two number fields are a text. */
const DEFAULTS: Form = {
  write: 'off',
  reviewer: '',
  min_confidence: '0.8',
  kinds: [],
  allow_supersede: 'none',
  max_auto_per_hour: '20',
};

/** A form with what `of` says different. */
const form = (of: Partial<Form>): Form => ({ ...DEFAULTS, ...of });

/** A spelling that writes the comma, as the Italian page does (`numberInWords`). */
const comma: Spelling = (value) => String(value).replace('.', ',');

/** The spellings a page fills the two number fields with: the engine's dot, and the Italian comma. */
const SPELLINGS: readonly [string, Spelling][] = [
  ['the dot', String],
  ['the comma', comma],
];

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
    // a number is a text in the form: as JSON writes it
    expect(formOf(whole)).toEqual({
      write: 'auto',
      reviewer: 'local',
      min_confidence: '0.85',
      kinds: ['fact', 'person'],
      allow_supersede: 'inferred',
      max_auto_per_hour: '0',
    });
    // the reading of a document written a field at a time: the rest is empty — a number field the reading does not hold is `null`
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

  it('a number is written into a field as the spelling of the page writes it — exact, and read back as the same number', () => {
    // the default spelling writes as the engine does; a page that spells the comma has the comma in the field
    expect(formOf(POLICY.policy)).toEqual(DEFAULTS);
    expect(formOf(POLICY.policy, comma)).toEqual({ ...DEFAULTS, min_confidence: '0,8' });
    expect(formOf({ min_confidence: 0.1234567890123 }, comma)).toEqual({
      ...formOf(undefined),
      min_confidence: '0,1234567890123',
    });

    // exact: no digit is rounded away, as a count formatted for the eye would be
    expect(formOf({ min_confidence: 0.1234567890123 })).toEqual({ ...formOf(undefined), min_confidence: '0.1234567890123' });

    // and what a field is filled with is no change to send: its reader reads the same number the reading holds
    const read: PolicyDoc = { min_confidence: 0.85, max_auto_per_hour: 120 };
    for (const [said, spell] of SPELLINGS) {
      expect(bodyOf(formOf(read, spell), read), said).toEqual({ body: {}, invalid: false });
    }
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
    // a comma is the dot: typed either way, a number is the number — on the wire a number is a number
    expect(bodyOf(form({ min_confidence: '0,9' }), POLICY.policy)).toEqual({ body: { min_confidence: 0.9 }, invalid: false });
    expect(bodyOf(form({ max_auto_per_hour: '+5' }), POLICY.policy)).toEqual({ body: { max_auto_per_hour: 5 }, invalid: false });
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
    // a number field emptied, or one that holds spaces alone: one thing
    expect(bodyOf({ ...filled, min_confidence: '' }, written)).toEqual({ body: { min_confidence: null }, invalid: false });
    expect(bodyOf({ ...filled, max_auto_per_hour: '  ' }, written)).toEqual({ body: { max_auto_per_hour: null }, invalid: false });
    // what was already empty, left empty, is no change
    expect(bodyOf({ ...formOf({ write: 'propose' }), reviewer: '' }, { write: 'propose' })).toEqual({ body: {}, invalid: false });
    expect(bodyOf({ ...formOf({ write: 'propose' }), min_confidence: '' }, { write: 'propose' })).toEqual({ body: {}, invalid: false });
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
    // 0.80 is what the engine reads as 0.8 — and so are `0,80`, `8e-1` and `.8`
    for (const written of ['0.80', '0,80', '8e-1', '8E-1', '.8', '.80', '+0.8', ' 0.8 ']) {
      expect(bodyOf({ ...filled, min_confidence: written }, read), String(written)).toEqual({ body: {}, invalid: false });
    }
    // the breaker is digits alone: `20` is the twenty the reading holds, and `020` is too
    for (const written of ['20', '020', '+20', ' 20 ']) {
      expect(bodyOf({ ...filled, max_auto_per_hour: written }, read), String(written)).toEqual({ body: {}, invalid: false });
    }
  });

  it('the confidence of the reviewer is a number from 0 to 1, both ends taken — a comma is the dot; the breaker a whole number from 0 to 4 294 967 295, in digits alone', () => {
    // an empty field — nothing, or spaces alone — takes its field away
    for (const empty of [null, '', '  ']) {
      expect(confidenceOf(empty), String(empty)).toBeNull();
      expect(autoPerHourOf(empty), String(empty)).toBeNull();
    }

    // the confidence: the range of the engine, a comma or a dot, an exponent, spaces around
    expect(confidenceOf('0')).toBe(0);
    expect(confidenceOf('1')).toBe(1);
    expect(confidenceOf('0.5')).toBe(0.5);
    expect(confidenceOf('0,5')).toBe(0.5);
    expect(confidenceOf(' 0.5 ')).toBe(0.5);
    expect(confidenceOf('.5')).toBe(0.5);
    expect(confidenceOf('5e-1')).toBe(0.5);
    // past the range the engine refuses it: `policy \`min_confidence\` must be within [0, 1]`
    for (const out of ['1.5', '1,5', '-0.1', '2', '1e1']) {
      expect(confidenceOf(out), out).toBeUndefined();
    }
    // and what is no number at all — to the document, whatever JavaScript reads in it
    for (const notANumber of ['high', '1e', 'Infinity', 'NaN', '0x10', '0b1', '0.8.5', '0,5,5', '50%', '0,5.5']) {
      expect(confidenceOf(notANumber), notANumber).toBeUndefined();
    }

    // the breaker: digits alone, and a count is sent as it was typed
    expect(autoPerHourOf('0')).toBe(0);
    expect(autoPerHourOf('20')).toBe(20);
    expect(autoPerHourOf('120')).toBe(120);
    expect(autoPerHourOf('+5')).toBe(5);
    expect(autoPerHourOf('020')).toBe(20);
    expect(autoPerHourOf(' 5 ')).toBe(5);
    // the ceiling is the ENGINE's — a `u32`: its last value is taken, and the one after it is refused in the page's words, before anything is sent
    expect(autoPerHourOf('4294967295')).toBe(4_294_967_295);
    expect(autoPerHourOf('04294967295')).toBe(4_294_967_295);
    for (const past of ['4294967296', '99999999999', String(Number.MAX_SAFE_INTEGER)]) {
      expect(autoPerHourOf(past), past).toBeUndefined();
    }
    // a sign of decimals or of thousands is refused: `2.5` is no whole number to the engine, and `1.000`, `1,000` may be a thousand
    for (const notWhole of ['2.5', '2,5', '20.0', '20,0', '-1', '1.000', '1,000', '1e3', 'many', 'Infinity', 'NaN']) {
      expect(autoPerHourOf(notWhole), notWhole).toBeUndefined();
    }
    // and a count too long for a number of the page is refused too — never sent as another, nor as `null`
    expect(autoPerHourOf(`${Number.MAX_SAFE_INTEGER}0`)).toBeUndefined();
    expect(autoPerHourOf('9'.repeat(400))).toBeUndefined();
  });

  it('a number that is no number of its range closes the way, and so does a choice that is no word of the document — then nothing is sent', () => {
    // the form of the defaults, against the reading of the defaults: one field wrong at a time
    const filled = formOf(POLICY.policy);

    expect(bodyOf({ ...filled, min_confidence: 'high' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    expect(bodyOf({ ...filled, max_auto_per_hour: 'many' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    expect(bodyOf({ ...filled, min_confidence: 'Infinity' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    // a number out of the range of its field closes the way as well: the engine would refuse it — the breaker past the engine's `u32` too, in the page's words
    expect(bodyOf({ ...filled, min_confidence: '1.5' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    expect(bodyOf({ ...filled, max_auto_per_hour: '2.5' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    expect(bodyOf({ ...filled, max_auto_per_hour: '4294967296' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    // a word on every object is no word of the document
    expect(bodyOf({ ...filled, write: 'constructor' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    expect(bodyOf({ ...filled, allow_supersede: 'sometimes' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    // one field that cannot be sent closes the way for all: the others are not sent either
    expect(bodyOf({ ...filled, write: 'auto', min_confidence: 'high' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    expect(bodyOf({ ...filled, reviewer: 'local', max_auto_per_hour: '2.5' }, POLICY.policy)).toEqual({ body: {}, invalid: true });
    // a choice left empty takes its field away — it is a value the document takes
    expect(bodyOf({ ...formOf({ write: 'auto' }), write: '' }, { write: 'auto' })).toEqual({ body: { write: null }, invalid: false });
  });
});
