// SPDX-License-Identifier: Apache-2.0

// The session of the person, one store: `loading` until the client came
// in and read the capabilities, `ready` with them, `expired` when the
// server answered 401 — the frame shows the way in again — and
// `unreachable` when the server does not answer: it is not there, or it
// is not there in time. The client ends the session (`expire`) and says
// when the server falls silent (`fail`); `load` starts it again. A load
// that fails for any other reason is the server's silence too — a 500 on
// the way in says so with the server's own message — and is not handed
// back: the screen says what went wrong, and offers to try again.
//
// The client knows nothing of the app. This is the one module that knows
// both: it loads the session through the client, and it is the one that
// tells the client what the end of a session is, and what a server that
// does not answer is. What the session read is dropped when it ends, the
// count of what waits with it (`waiting`): nothing of a session is shown
// under the next.

import { ApiError, api } from './api/client';
import { apiPath, paths } from './api/paths';
import type { components } from './api/schema';
import { waiting } from './waiting.svelte';

/** What `GET /capabilities` answers: the type is the document's. */
export type Capabilities = components['schemas']['CapabilitiesOut'];

/** The server does not answer: it is not there — the network fails — or not in time. */
export type SessionState = 'loading' | 'ready' | 'expired' | 'unreachable';

class Session {
  state = $state<SessionState>('loading');
  capabilities = $state<Capabilities | null>(null);
  /** Why the server does not answer: kept with `unreachable`, and only then. */
  error = $state<ApiError | null>(null);
  /**
   * The number of the last request sent before the load began. The
   * silence of an older request speaks of a server that was — of a page
   * the screen already replaced — and is not listened to.
   */
  private since = 0;

  /**
   * Come in and read what the server serves. A 401 ends the session —
   * the client did, before the answer was read — and is not handed back;
   * nor is the server's silence: the state says so, with the error.
   */
  async load(): Promise<void> {
    this.since = api.requests;
    this.state = 'loading';
    this.error = null;
    try {
      await api.start();
      const capabilities = await api.get(apiPath(paths.capabilities));
      // the session may have ended while the answer was on its way
      if (!this.ended) {
        this.capabilities = capabilities;
        this.error = null;
        this.state = 'ready';
      }
    } catch (error) {
      this.forget();
      // the session ended on the way in — the state says so, whatever
      // the answer's body was, or whether it was one: nothing is left to report
      if (this.ended) return;
      // what the client throws is always its one shape; anything else
      // is a mistake of the app, and goes back to the caller as it is
      if (!(error instanceof ApiError)) throw error;
      this.fail(error);
    }
  }

  /**
   * Whether the session ended. A getter, because after `state` was set
   * to `loading` an `await` lets it change without TypeScript seeing it.
   */
  private get ended(): boolean {
    return this.state === 'expired';
  }

  /** The session is over: nothing it read is shown any more. */
  expire(): void {
    this.state = 'expired';
    this.forget();
    this.error = null;
  }

  /**
   * The session shows nothing any more: what it read is gone, and what
   * waited with it — the counts of the Queue, of the requests and of the
   * update were read under this session, and would lie under the next one
   * until a page read again.
   */
  private forget(): void {
    this.capabilities = null;
    waiting.queue = null;
    waiting.asks = null;
    waiting.update = null;
  }

  /**
   * The server does not answer — on any request, in session or not:
   * nothing it read is shown any more, and the error says why. `id` is
   * the number of the request that kept the silence; one sent before the
   * last load began is not listened to, and a silence with no number is
   * now's. A session that ended stays ended: the server answered then,
   * and only coming in again changes it.
   */
  fail(error: ApiError, id?: number): void {
    if (id !== undefined && id <= this.since) return;
    if (this.ended) return;
    this.state = 'unreachable';
    this.error = error;
    this.forget();
  }
}

export const session = new Session();

api.onUnauthorized = () => session.expire();
api.onUnreachable = (error, id) => session.fail(error, id);
