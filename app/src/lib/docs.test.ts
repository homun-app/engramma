// SPDX-License-Identifier: Apache-2.0

// The way to the docs: a page of homun.app for every section, in the
// language in use, and the overview where no section is.

import { describe, expect, it } from 'vitest';
import { sections } from '../sections';
import { docsAddress, DOCS_SITE } from './docs';

describe('the way to the docs', () => {
  it('every section has a page of its own on homun.app, under the docs of Engramma', () => {
    for (const { id } of sections) {
      const url = new URL(docsAddress(id, 'en'));
      expect(url.origin, id).toBe(DOCS_SITE);
      expect(url.protocol, id).toBe('https:');
      expect(url.pathname, id).toMatch(/^\/docs\/engramma\/[a-z-]+\/$/);
    }
  });

  it('the section says which page: the assistants are connected, the devices synced, the updates installed', () => {
    expect(docsAddress('assistants', 'en')).toBe('https://homun.app/docs/engramma/connect/');
    expect(docsAddress('grants', 'en')).toBe('https://homun.app/docs/engramma/connect/');
    expect(docsAddress('devices', 'en')).toBe('https://homun.app/docs/engramma/sync/');
    expect(docsAddress('search', 'en')).toBe('https://homun.app/docs/engramma/how-it-works/');
    expect(docsAddress('updates', 'en')).toBe('https://homun.app/docs/engramma/install/');
  });

  it('in Italian the page is the Italian one, under /it/', () => {
    expect(docsAddress('devices', 'it')).toBe('https://homun.app/it/docs/engramma/sync/');
    expect(docsAddress(null, 'it')).toBe('https://homun.app/it/docs/engramma/');
  });

  it('where no section is — an address that is no page — the overview', () => {
    expect(docsAddress(null, 'en')).toBe('https://homun.app/docs/engramma/');
  });
});
