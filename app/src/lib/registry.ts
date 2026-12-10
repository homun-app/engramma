// SPDX-License-Identifier: Apache-2.0

// The registry of the decisions, read. A decision says which proposal it
// decided — `proposal`, and a proposal's id is its note's: the server
// says so —, and the registry comes the oldest first. It has no way to
// ask for the decisions of ONE note: the page of a note reads it whole
// and looks for its own here. A function over the types of the document
// alone, with no DOM, so it is tested with none.
//
// A proposal stands decided until its decision is cancelled, and only
// then can it be decided again — the engine refuses the second. So of
// the decisions on a note the newest is the one that says where the note
// stands, accepted or rejected; and when one of them still stands, it is
// that one, whatever order the registry came in: an older one, cancelled,
// does not speak over it.

import type { components } from '../api/schema';

type DecisionOut = components['schemas']['DecisionOut'];

/**
 * The decision that decided the note `note` — the one to speak of it —,
 * or null when the registry has none on it: among those on the note, a
 * decision that stands before one that was cancelled, and the newest
 * before the older. The id is compared whole, as the page read it from
 * the note: a prefix or a suffix names nothing here.
 */
export function decisionOn(note: string, registry: readonly DecisionOut[]): DecisionOut | null {
  let found: DecisionOut | null = null;
  for (const decision of registry) {
    if (decision.proposal !== note) continue;
    // the registry is the oldest first: the last on this note is the newest. One that stands is moved only by one that stands after it
    if (found === null || decision.state === 'active' || found.state !== 'active') found = decision;
  }
  return found;
}
