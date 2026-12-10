// SPDX-License-Identifier: Apache-2.0

// What every test file gets: before each test `fetch` is a word that
// throws. No test reaches a network, by construction — one that speaks to
// the server installs the one fake server (`stubServer`) or a `fetch` of
// its own over it, and the word is laid again before the next test.

import { expect, it, vi } from 'vitest';
import { stubServer } from './server';
import { noNetwork } from './setup';

it('a bare call throws: no network in the tests, by construction', async () => {
  // a relative address: it could never leave the machine, even if the word were the browser's own
  await expect(fetch('/nowhere')).rejects.toThrow('no network in the tests: stub the server');
});

it('a test that installs a server speaks to it alone — and once a test is over, the word is back', async () => {
  const server = stubServer([]);
  expect((await fetch('/nowhere')).status).toBe(404);
  expect(server.asked).toEqual(['/nowhere']);

  // what the afterEach of every test does, and what its beforeEach does again
  vi.unstubAllGlobals();
  noNetwork();
  await expect(fetch('/nowhere')).rejects.toThrow('no network in the tests: stub the server');
});
