// SPDX-License-Identifier: Apache-2.0

// The strings of the app: the two languages hold the same keys, `t`
// interpolates, and the language follows the system at the first start
// and the person's choice from then on.

import { afterEach, describe, expect, it, vi } from 'vitest';
import en from './en.json';
import italian from './it.json';
import { t } from './index';
import { LANG_KEY, lang, setLang } from './lang.svelte';

describe('the strings of the app', () => {
  afterEach(() => {
    setLang('en');
    localStorage.clear();
  });

  it('i18n_keys_match', () => {
    expect(Object.keys(italian).sort()).toEqual(Object.keys(en).sort());
    for (const [key, value] of Object.entries(en)) {
      expect(value.trim(), `en · ${key}`).not.toBe('');
    }
    for (const [key, value] of Object.entries(italian)) {
      expect(value.trim(), `it · ${key}`).not.toBe('');
    }
  });

  it('t gives the string, and fills its {name} holes', () => {
    expect(t('nav.home')).toBe('Home');
    expect(t('placeholder.body', { name: 'Queue' })).toBe(
      'Queue is not built in this version yet.',
    );
    expect(t('notFound.body', { path: '/nowhere' })).toBe(
      'No page of the app lives at /nowhere.',
    );
  });

  it('setLang changes every string at once, keeps the choice and tells the page', () => {
    expect(lang.current).toBe('en');
    expect(document.documentElement.lang).toBe('en');

    setLang('it');

    expect(lang.current).toBe('it');
    expect(t('nav.queue')).toBe('Coda');
    expect(t('placeholder.body', { name: 'Coda' })).toBe(
      'La sezione Coda non è ancora costruita in questa versione.',
    );
    expect(document.documentElement.lang).toBe('it');
    expect(localStorage.getItem(LANG_KEY)).toBe('it');
  });

  it('a hole without its parameter is left as it is', () => {
    expect(t('placeholder.body')).toBe('{name} is not built in this version yet.');
    expect(t('notFound.body', { name: 'a hole of another string' })).toBe(
      'No page of the app lives at {path}.',
    );
    // an inherited parameter is no parameter
    expect(t('placeholder.body', Object.create({ name: 'inherited' }))).toBe(
      '{name} is not built in this version yet.',
    );
  });

  it('a kept value that is no language is no choice: the system decides', async () => {
    localStorage.setItem(LANG_KEY, 'xx');
    vi.resetModules();
    vi.stubGlobal('navigator', { language: 'it-IT' });

    const fresh = await import('./lang.svelte');

    expect(fresh.lang.current).toBe('it');
  });

  it('a storage that cannot keep the choice still lets the language change', () => {
    const setItem = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new DOMException('QuotaExceededError');
    });

    expect(() => setLang('it')).not.toThrow();
    expect(lang.current).toBe('it');
    expect(document.documentElement.lang).toBe('it');

    setItem.mockRestore();
  });

  it("the language at the first start is the system's", async () => {
    // a fresh module: the language is read once, when the app starts
    vi.resetModules();
    vi.stubGlobal('navigator', { language: 'it-IT' });
    const started = await import('./lang.svelte');
    expect(started.lang.current).toBe('it');

    // a system in another language gets English
    vi.resetModules();
    vi.stubGlobal('navigator', { language: 'fr-FR' });
    const french = await import('./lang.svelte');
    expect(french.lang.current).toBe('en');

    // and the choice the person kept wins over the system
    localStorage.setItem(LANG_KEY, 'en');
    vi.resetModules();
    vi.stubGlobal('navigator', { language: 'it-IT' });
    const kept = await import('./lang.svelte');
    expect(kept.lang.current).toBe('en');
  });
});
