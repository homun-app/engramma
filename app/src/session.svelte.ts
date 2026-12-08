// SPDX-License-Identifier: Apache-2.0

// The session of the person, one store: `loading` until the client came
// in and read the capabilities, `ready` with them, `expired` when the
// server answered 401 — the frame shows the way in again. The client
// ends the session (`expire`); `load` starts it. Anything else that goes
// wrong on the way in is not the session's end: the store stays
// `loading`, nothing is pretended, and the error goes back to the caller.
//
// The client knows nothing of the app. This is the one module that knows
// both: it loads the session through the client, and it is the one that
// tells the client what the end of a session is.

import { api } from './api/client';
import type { components } from './api/schema';

/** What `GET /capabilities` answers: the type is the document's. */
export type Capabilities = components['schemas']['CapabilitiesOut'];

export type SessionState = 'loading' | 'ready' | 'expired';

class Session {
  state = $state<SessionState>('loading');
  capabilities = $state<Capabilities | null>(null);

  /**
   * Come in and read what the server serves. A 401 ends the session —
   * the client did, before the answer was read — and is not handed back.
   */
  async load(): Promise<void> {
    this.state = 'loading';
    try {
      await api.start();
      const capabilities = await api.get<Capabilities>('/api/v1/capabilities');
      // the session may have ended while the answer was on its way
      if (!this.ended) {
        this.capabilities = capabilities;
        this.state = 'ready';
      }
    } catch (error) {
      this.capabilities = null;
      // the session ended — the state says so, whatever the answer's
      // body was, or whether it was one: nothing is left to report
      if (this.ended) return;
      throw error;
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
    this.capabilities = null;
  }
}

export const session = new Session();

api.onUnauthorized = () => session.expire();
