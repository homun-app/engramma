// SPDX-License-Identifier: Apache-2.0

// The one helper of a decision. The Home takes a few, on the first
// proposals that wait; the Queue will take them all, with the keyboard
// and the shortcuts — and both come through here, so a decision is
// written once. The proposal's id is busy while its call is in flight; a
// refusal leaves the server's message beside the proposal, and the button
// comes back; and the list is read again after a decision — taken or
// refused. A request the page stopped waiting for says nothing, and reads
// nothing again: the page moved, or it went.
//
// The decision signs `user@app` — the person's hand, from the app — and
// the client puts the csrf of the session on the write. The body is the
// document's: `{ decision }`.

import { ApiError, api } from '../api/client';
import { cellPath } from '../api/cell';
import { paths } from '../api/paths';

/** What a person decides: the two decisions the Home takes. */
export type Decision = 'accept' | 'reject';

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

  /** Take a decision on a proposal. */
  async take(id: string, decision: Decision, signal?: AbortSignal): Promise<void> {
    this.refused = without(this.refused, id);
    this.busy = [...this.busy, id];
    try {
      await api.send('POST', cellPath(paths.decision, { id }), { decision }, { signal });
    } catch (error) {
      // the page went, or a newer decision superseded this one: nothing is shown, nothing is read again
      if (signal?.aborted) return;
      // what the client throws is always its one shape; anything else is a mistake of the app
      if (!(error instanceof ApiError)) throw error;
      this.refused = { ...this.refused, [id]: error.message };
    } finally {
      this.busy = this.busy.filter((waiting) => waiting !== id);
    }
    this.#again();
  }
}

/** The refusals without the one of a proposal. */
function without(refused: Readonly<Record<string, string>>, id: string): Readonly<Record<string, string>> {
  return Object.fromEntries(Object.entries(refused).filter(([key]) => key !== id));
}
