// SPDX-License-Identifier: Apache-2.0

// What every test file gets. Vitest runs without `globals: true` — every
// import is explicit, nothing is global — so Testing Library cannot
// unmount by itself (it looks for a global `afterEach`): this is the hook
// it looks for. And no fake outlives its test: a `fetch` of ours, stubbed
// in one file, never reaches the next.
//
// No network in the tests, by construction. Before every test `fetch` is
// a word that refuses: a test that speaks to the server installs the one
// fake server (`src/test/server.ts`, `stubServer`) or a `fetch` of its own
// over it. The `afterEach` unstubs everything, so the word is laid again
// before the next test — a test that has lost its server fails, on the
// spot, and never reaches a network. A refusal, not a throw: it is what a
// network that fails looks like to the client, so a page left without a
// server ends where a page without a server ends.

import { cleanup } from '@testing-library/svelte';
import { afterEach, beforeEach, vi } from 'vitest';

/** The `fetch` of a test that has not said otherwise: no request leaves, none is even tried. */
export function noNetwork(): void {
  vi.stubGlobal('fetch', () =>
    Promise.reject(new TypeError('no network in the tests: stub the server')),
  );
}

beforeEach(noNetwork);

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});
