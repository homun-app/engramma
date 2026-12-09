// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from 'vitest';
import { allNotes, PAGE } from './allnotes';
import type { components } from '../api/schema';

type NoteOut = components['schemas']['NoteOut'];

const notes = (from: number, count: number): NoteOut[] => Array.from({ length: count }, (_, at) => ({ id: `n${from + at}` }) as NoteOut);

describe('every note, page after page', () => {
  it('reads the pages after the first until one is not full', async () => {
    const asked: (string | undefined)[] = [];
    const got = await allNotes(async (cursor) => {
      asked.push(cursor);
      return cursor === undefined ? { notes: notes(0, PAGE), next_cursor: 'a' } : { notes: notes(PAGE, 3), next_cursor: 'b' };
    }, 1000);
    expect(asked).toEqual([undefined, 'a']);
    expect(got).toHaveLength(PAGE + 3);
  });

  it('stops at the number asked, and at a cursor given twice', async () => {
    let calls = 0;
    const most = await allNotes(async () => ({ notes: notes(calls++ * PAGE, PAGE), next_cursor: `c${calls}` }), 300);
    expect(most).toHaveLength(300);
    expect(calls).toBe(2);
    calls = 0;
    await allNotes(async (cursor) => {
      calls += 1;
      return { notes: notes(0, PAGE), next_cursor: cursor ?? 'same' };
    }, 5000);
    expect(calls).toBe(2);
  });
});
