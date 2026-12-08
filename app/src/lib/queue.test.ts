// SPDX-License-Identifier: Apache-2.0

// The row of a queue, built from what the API answers: a proposal in
// every shape becomes the same few fields — what it says, who asks and
// why, how sure, whether it corrects a thing and the text before, the
// words of an automatic review that did not decide — and nothing of the
// proposal is left in it. And the actions a page hands the component:
// the two of the Home, the three of the Queue.

import { describe, expect, it } from 'vitest';
import { noteId, SHAPES } from './fixtures';
import { ACCEPT, DECIDE, DECIDE_AND_EDIT, EDIT, queueItem, queueItems, REJECT } from './queue';

describe('a row of a queue', () => {
  it('a new fact: what it says, who asks and why, how sure, and what it is', () => {
    const [through] = SHAPES.proposals;

    expect(through && queueItem(through)).toEqual({
      id: noteId(111),
      text: 'Claudio takes the 8:05 train',
      title: 'Claudio takes the 8:05 train',
      who: 'mcp:codex',
      why: 'Claudio asked to remember it',
      confidence: 'external',
      correction: false,
      kind: 'fact',
    });
    // what the API says of its state, its client, its times and its note stays out of the row
    expect(through && queueItem(through)).not.toHaveProperty('state');
    expect(through && queueItem(through)).not.toHaveProperty('client');
  });

  it('a correction carries the text it would replace; one whose target is gone carries none, and says it corrects all the same', () => {
    const [, withText, withoutText] = SHAPES.proposals;

    expect(withText && queueItem(withText)).toMatchObject({
      correction: true,
      before: 'Gaia lives in Milan',
      why: 'Gaia moved',
    });
    expect(withoutText && queueItem(withoutText)).toMatchObject({ correction: true });
    expect(withoutText && queueItem(withoutText)).not.toHaveProperty('before');
  });

  it('a review that did not decide leaves its words; a note with no title has none, and a blank reason is no reason', () => {
    const [, , , failed, , untitled] = SHAPES.proposals;

    expect(failed && queueItem(failed)).toMatchObject({
      reviewError: 'the reviewer refused the write',
      confidence: 'inferred',
    });
    expect(untitled && queueItem(untitled)).not.toHaveProperty('title');
    expect(untitled && queueItem(untitled)).toMatchObject({
      text: 'The studio closes on the 24th of December.\nIt opens again on the 7th of January.',
      kind: 'note',
    });
    // a blank reason is no reason
    expect(untitled && queueItem({ ...untitled, reason: '   ' })).not.toHaveProperty('why');
    // and a title that is blank is none: the first line of the text names it
    expect(untitled && queueItem({ ...untitled, note: { ...untitled.note, title: ' ' } })).not.toHaveProperty(
      'title',
    );
  });

  it('the actions: the two of the Home and the three of the Queue, each with its tone and its name', () => {
    expect(DECIDE.map((action) => action.id)).toEqual(['accept', 'reject']);
    expect(DECIDE_AND_EDIT.map((action) => action.id)).toEqual(['accept', 'reject', 'edit']);
    expect([ACCEPT.tone, REJECT.tone, EDIT.tone]).toEqual(['ok', 'no', 'edit']);
    expect([ACCEPT.label, REJECT.label, EDIT.label]).toEqual([
      'proposal.accept',
      'proposal.reject',
      'proposal.edit',
    ]);
  });

  it('every proposal of the queue becomes a row, in its order', () => {
    expect(queueItems(SHAPES.proposals).map((item) => item.id)).toEqual(
      SHAPES.proposals.map((proposal) => proposal.id),
    );
  });
});
