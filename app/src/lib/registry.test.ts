// SPDX-License-Identifier: Apache-2.0

// The registry of the decisions, read for one note: which decision
// speaks for it — the newest on the note, and one that stands before one
// that was cancelled —, and none when the registry has none on it.

import { describe, expect, it } from 'vitest';
import type { components } from '../api/schema';
import { DECISIONS, MARCH, noteId } from './fixtures';
import { decisionOn } from './registry';

type DecisionOut = components['schemas']['DecisionOut'];

/** The operations of the decisions built below, each its own. */
let operations = 300;

/** A decision on a note — accepted, standing, unless said otherwise: the first of the fixtures, on another proposal. */
function on(proposal: string, more: Partial<DecisionOut> = {}): DecisionOut {
  operations += 1;
  return { ...DECISIONS.decisions[0]!, op_id: noteId(operations), proposal, ...more };
}

describe('the decision that decided a note', () => {
  it('is none when the registry has none on the note — and none at all in a registry that is empty', () => {
    expect(decisionOn(MARCH.id, [])).toBeNull();
    // the fixtures decide other notes: on their own note, the first of them is the one
    expect(decisionOn(MARCH.id, DECISIONS.decisions)).toBeNull();
    expect(decisionOn(noteId(104), DECISIONS.decisions)).toEqual(DECISIONS.decisions[0]);
  });

  it('is the one on the note, among the others', () => {
    const mine = on(MARCH.id);
    expect(decisionOn(MARCH.id, [DECISIONS.decisions[1]!, mine, DECISIONS.decisions[2]!])).toEqual(mine);
  });

  it('is the newest on the note: the registry comes the oldest first', () => {
    // rejected, then cancelled, then accepted: the acceptance says where the note stands
    const rejected = on(MARCH.id, { decision: 'reject', state: 'reverted', decided_at: '2026-12-04T14:30:00Z' });
    const accepted = on(MARCH.id, { decided_at: '2026-12-06T09:41:02Z' });
    expect(decisionOn(MARCH.id, [rejected, accepted])).toEqual(accepted);

    // nothing stands: the newest is the one to speak of it all the same — a cancellation
    const later = on(MARCH.id, { state: 'reverted', reverted_by: noteId(402), decided_at: '2026-12-06T09:41:02Z' });
    expect(decisionOn(MARCH.id, [rejected, later])).toEqual(later);
  });

  it('is one that stands before one cancelled, whatever order the registry came in', () => {
    const accepted = on(MARCH.id);
    const cancelled = on(MARCH.id, { state: 'reverted', reverted_by: noteId(402) });
    expect(decisionOn(MARCH.id, [cancelled, accepted])).toEqual(accepted);
    expect(decisionOn(MARCH.id, [accepted, cancelled])).toEqual(accepted);
  });

  it('compares the id whole: a prefix or a suffix of it names nothing', () => {
    const short = MARCH.id.slice(-8);
    expect(decisionOn(short, DECISIONS.decisions)).toBeNull();
    expect(decisionOn(MARCH.id, [on(short)])).toBeNull();
  });
});
