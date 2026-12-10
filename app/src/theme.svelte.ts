// SPDX-License-Identifier: Apache-2.0

// The theme of the app, one rune — the shape of the language
// (`i18n/lang.svelte.ts`). The choice is the system's at the first start,
// and from then on the one the person kept in `localStorage` (Aspetto, in
// Impostazioni, changes it).
//
// It is WORN, not resolved: the page carries the choice as `data-theme`
// on <html>, and `theme.css` reads it — `light` and `dark` set the
// `color-scheme` in force, and no attribute at all is the system's
// preference (`:root` is `light dark`). So the store holds the choice,
// `system` included, and never the theme in use: that, only a browser
// knows, and it changes under the page when the person turns the system
// over. Nothing in the script knows a colour: a page that changes theme
// repaints through the stylesheet alone.

/** The two themes of the app. */
export type Theme = 'light' | 'dark';

/** What the person chose: one of the two, or the system's. */
export type ThemeChoice = 'system' | Theme;

/** The key the choice is kept under. */
export const THEME_KEY = 'engramma.theme';

/** The choice kept from before, when there is one that is a choice. */
function kept(): ThemeChoice | null {
  try {
    const value = localStorage.getItem(THEME_KEY);
    return value === 'system' || value === 'light' || value === 'dark' ? value : null;
  } catch {
    // a page that may keep nothing keeps no choice: the system decides
    return null;
  }
}

/** The choice in use: read `current` where a choice is shown, and it follows. */
export const theme = $state<{ current: ThemeChoice }>({ current: kept() ?? 'system' });

/** Wear the choice on the page: no attribute is the system's. */
function wear(next: ThemeChoice): void {
  if (next === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.dataset.theme = next;
}

/** Tell the page, and keep the choice — when there is somewhere to keep it. */
function announce(next: ThemeChoice): void {
  wear(next);
  try {
    localStorage.setItem(THEME_KEY, next);
  } catch {
    // nothing keeps it: the theme lasts as long as the page
  }
}

/** Change the theme: the page follows at once, and the choice is kept. */
export function setTheme(next: ThemeChoice): void {
  theme.current = next;
  announce(next);
}

// the page wears its theme as soon as it loads: nothing is kept that the person did not choose
wear(theme.current);
