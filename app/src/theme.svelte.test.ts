// SPDX-License-Identifier: Apache-2.0

// The theme of the app, one rune — the shape of the language
// (`i18n/i18n.test.ts`): the choice is the system's at the first start,
// and from then on the one kept in `localStorage`. It is worn, not
// resolved: no attribute on <html> is the system's preference, a theme of
// the two is `data-theme`, and `theme.css` reads it — nothing in the
// script knows a colour. A kept value that is no choice is none, a storage
// that cannot keep still lets the theme change, and back to the system the
// attribute goes.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { THEME_KEY, theme } from './theme.svelte';
import { setTheme } from './theme.svelte';

/** The attribute the page wears: null — the system's. */
const worn = (): string | null => document.documentElement.getAttribute('data-theme');

describe('the theme of the app', () => {
  beforeEach(() => {
    localStorage.clear();
    setTheme('system');
    expect(worn()).toBeNull();
    // nothing kept: the choice the line above kept is dropped — each test says what was kept before
    localStorage.clear();
  });

  afterEach(() => {
    localStorage.clear();
    document.documentElement.removeAttribute('data-theme');
  });

  it('at the first start the theme is the system’s: nothing is kept, and <html> wears no attribute', async () => {
    // a fresh module: the choice is read once, when the app starts
    vi.resetModules();
    const started = await import('./theme.svelte');

    expect(started.theme.current).toBe('system');
    expect(worn()).toBeNull();
    expect(localStorage.getItem(THEME_KEY)).toBeNull();
  });

  it('a choice kept from before is worn as soon as the module loads — and kept across a new mount', async () => {
    localStorage.setItem(THEME_KEY, 'dark');
    vi.resetModules();
    const kept = await import('./theme.svelte');

    expect(kept.theme.current).toBe('dark');
    expect(worn()).toBe('dark');
    // the choice stays where it was: the next start reads it again
    expect(localStorage.getItem(THEME_KEY)).toBe('dark');

    localStorage.setItem(THEME_KEY, 'light');
    vi.resetModules();
    const other = await import('./theme.svelte');

    expect(other.theme.current).toBe('light');
    expect(worn()).toBe('light');
  });

  it('a kept value that is no choice is no choice: the system decides', async () => {
    for (const value of ['xx', '', 'LIGHT', 'auto']) {
      localStorage.setItem(THEME_KEY, value);
      vi.resetModules();
      const fresh = await import('./theme.svelte');

      expect(fresh.theme.current, JSON.stringify(value)).toBe('system');
      expect(worn(), JSON.stringify(value)).toBeNull();
    }
  });

  it('setTheme wears the choice at once, and keeps it', () => {
    setTheme('dark');

    expect(theme.current).toBe('dark');
    expect(worn()).toBe('dark');
    expect(localStorage.getItem(THEME_KEY)).toBe('dark');

    setTheme('light');

    expect(theme.current).toBe('light');
    expect(worn()).toBe('light');
    expect(localStorage.getItem(THEME_KEY)).toBe('light');

    // back to the system: no attribute — `theme.css` reads its preference again
    setTheme('system');

    expect(theme.current).toBe('system');
    expect(worn()).toBeNull();
    expect(localStorage.getItem(THEME_KEY)).toBe('system');
  });

  it('a storage that cannot keep the choice still lets the theme change', () => {
    const setItem = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new DOMException('QuotaExceededError');
    });

    expect(() => setTheme('dark')).not.toThrow();
    expect(theme.current).toBe('dark');
    expect(worn()).toBe('dark');

    setItem.mockRestore();
  });
});
