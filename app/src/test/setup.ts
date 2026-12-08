// SPDX-License-Identifier: Apache-2.0

// What every test file gets before its first test. Vitest runs without
// `globals: true` — every import is explicit, nothing is global — so
// Testing Library cannot unmount by itself (it looks for a global
// `afterEach`): this is the hook it looks for. And no fake outlives its
// test: a `fetch` of ours, stubbed in one file, never reaches the next.

import { cleanup } from '@testing-library/svelte';
import { afterEach, vi } from 'vitest';

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});
