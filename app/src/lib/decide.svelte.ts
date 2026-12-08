// SPDX-License-Identifier: Apache-2.0

// The one helper of a decision. The Home takes a few, on the first
// proposals that wait; the Queue takes them all, with the keyboard and the
// shortcuts — and both come through here, so a decision is written once.
// The three decisions of the document: accept, reject, and edit — an edit
// carries the text the note will have, a rejection may say why.
//
// The proposal's id is busy while its call is in flight; a refusal leaves
// the server's message beside the proposal, and the button comes back; and
// the list is read again after a decision — taken or refused. A page that
// stopped waiting (it moved, or it went: its signal says) is told nothing
// and reads nothing again, whatever came back.
//
// The decision signs `user@app` — the person's hand, from the app — and
// the client puts the csrf of the session on the write.

import { ApiError, api } from '../api/client';
import { cellPath } from '../api/cell';
import { paths, type Body } from '../api/paths';

/** What a person decides: the three decisions of the document. */
export type Decision = 'accept' | 'reject' | 'edit';

/** The body of a decision, as the document types it. */
type Written = Body<'post', typeof paths.decision>;

/**
 * What a call may carry, in any number and order: `text` with an edit —
 * the text the note will have; `reason`, for the story of the decision;
 * and `signal`, the page's — the request is aborted with it, and nothing
 * is shown or read again for a page that stopped waiting.
 */
export interface Options {
  text?: string;
  reason?: string;
  signal?: AbortSignal;
}

export class Decisions {
  /** The proposals whose decision is in flight: their buttons wait. */
  busy = $state<string[]>([]);
  /** The refusal of the server, by proposal: said beside it, in the server's English. */
  refused = $state<Readonly<Record<string, string>>>({});
  #again: () => void;

  /** `again` reads the list after a decision — taken, or refused. */
  constructor(again: () => void) {
    this.#again = again;
  }

  /** Whether the decision on a proposal is in flight. */
  isBusy(id: string): boolean {
    return this.busy.includes(id);
  }

  /**
   * Take a decision on a proposal: `options` in any order — `take(id, 'accept', { signal })`, `take(id, 'edit', { text })`.
   * While one is in flight on a proposal, another is refused here: it would abort the first on the road — and one
   * aborted on the road may have landed — and bring its buttons back in the middle of its write. Every page is safe
   * then, the shortcuts too, whatever asks.
   */
  async take(id: string, decision: Decision, { text, reason, signal }: Options = {}): Promise<void> {
    if (this.busy.includes(id)) return;
    this.refused = without(this.refused, id);
    this.busy = [...this.busy, id];
    const body: Written = { decision, text, reason };
    try {
      await api.send('POST', cellPath(paths.decision, { id }), body, { signal });
    } catch (error) {
      // the page went, or a newer decision superseded this one: nothing is shown, nothing is read again
      if (signal?.aborted) return;
      // what the client throws is always its one shape; anything else is a mistake of the app
      if (!(error instanceof ApiError)) throw error;
      this.refused = { ...this.refused, [id]: error.message };
    } finally {
      this.busy = this.busy.filter((waiting) => waiting !== id);
    }
    // the answer came to a page that went: nobody's now — a dead page sends no request
    if (signal?.aborted) return;
    this.#again();
  }
}

/** The refusals without the one of a proposal. */
function without(refused: Readonly<Record<string, string>>, id: string): Readonly<Record<string, string>> {
  return Object.fromEntries(Object.entries(refused).filter(([key]) => key !== id));
}
