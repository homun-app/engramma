// SPDX-License-Identifier: Apache-2.0

// The requests of a page. Every call a page makes carries a signal from
// here: asked again, a request supersedes the one before it of the same
// name — the older is aborted, and its answer never lands; `abort()` ends
// them all, or the one that is named, and the page ends them when it
// unmounts. A request the page no longer waits for ends `ABORTED`, and
// nothing is said of the server.
//
// `load` is the one shape of a read: the answer lands, or the server's
// words do — and neither when the request no longer counts, because the
// page moved or because it went.

import { ApiError } from '../api/client';

export class Requests {
  #live = new Map<string, AbortController>();

  /** A new request called `name`: the one before it of that name is aborted. */
  ask(name: string): AbortController {
    this.#live.get(name)?.abort();
    const controller = new AbortController();
    this.#live.set(name, controller);
    return controller;
  }

  /**
   * End the request called `name`, or — without a name — every request
   * still in flight.
   */
  abort(name?: string): void {
    for (const [called, controller] of this.#live) {
      if (name === undefined || called === name) {
        controller.abort();
        this.#live.delete(called);
      }
    }
  }
}

/**
 * What a failed request leaves on the page: the server's message. Nothing
 * when the request no longer counts — it was aborted: the page moved, or
 * a newer request superseded it. And what the client throws that is not
 * its one shape is a mistake of the app: thrown back, never dressed as a
 * server that said something.
 */
export function failure(signal: AbortSignal, error: unknown): string | null {
  if (signal.aborted) return null;
  if (!(error instanceof ApiError)) throw error;
  return error.message;
}

/**
 * A read of the page, start to end: `ask` sends it with the request's
 * signal, `land` receives the answer and `fail` the server's words — and
 * neither is called when the request no longer counts.
 */
export async function load<T>(
  request: AbortController,
  ask: (signal: AbortSignal) => Promise<T>,
  land: (answer: T) => void,
  fail: (message: string) => void,
): Promise<void> {
  try {
    const answer = await ask(request.signal);
    if (!request.signal.aborted) land(answer);
  } catch (error) {
    const why = failure(request.signal, error);
    if (why !== null) fail(why);
  }
}
