// SPDX-License-Identifier: Apache-2.0

// The requests of a page. Every call a page makes carries a signal from
// here: begun again, a request supersedes the one before it of the same
// name — the older is aborted, and its answer never lands; `abort()` ends
// them all, or the one that is named, and the page ends them when it
// unmounts. A request the page no longer waits for ends `ABORTED`, and
// nothing is said of the server.
//
// `load` is the one shape of a read: `send` sends it with the request's
// signal, `land` receives the answer and `fail` the server's words — and
// neither is called when the request no longer counts, because the page
// moved or because it went.

import { ApiError } from '../api/client';

export class Requests {
  #live = new Map<string, AbortController>();

  /**
   * Begin a request called `name`: its controller carries the signal every
   * call of the page takes, and the one before it of that name is aborted.
   */
  begin(name: string): AbortController {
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
 * A read of the page, start to end: `send` sends it with the request's
 * signal, `land` receives the answer and `fail` the server's words — and
 * neither is called when the request no longer counts.
 */
export async function load<T>(
  request: AbortController,
  send: (signal: AbortSignal) => Promise<T>,
  land: (answer: T) => void,
  fail: (message: string) => void,
): Promise<void> {
  try {
    const answer = await send(request.signal);
    if (!request.signal.aborted) land(answer);
  } catch (error) {
    const why = failure(request.signal, error);
    if (why !== null) fail(why);
  }
}
