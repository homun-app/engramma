// SPDX-License-Identifier: Apache-2.0

// The language of the app, one rune: every string read through `t`
// changes when `setLang` runs, with no reload. At the first start it is
// the system's — Italian for a system in Italian, English for every
// other — and from then on the choice the person kept in `localStorage`
// (Impostazioni changes it). What is kept says whether the language was
// chosen (`keptLang`); Aspetto offers the system again (`followSystem`),
// and the choice kept is forgotten.

/** The two languages of the app. */
export type Lang = 'en' | 'it';

/** The key the choice is kept under. */
export const LANG_KEY = 'engramma.lang';

/** The choice kept from before, when there is one that is a language. */
function kept(): Lang | null {
  try {
    const value = localStorage.getItem(LANG_KEY);
    return value === 'en' || value === 'it' ? value : null;
  } catch {
    // a page that may keep nothing keeps no choice: the system decides
    return null;
  }
}

/** The language of the system: Italian for `it…`, English for the rest. */
function system(): Lang {
  return (navigator.language ?? '').toLowerCase().startsWith('it') ? 'it' : 'en';
}

/** The language in use: read `current` where a string is shown, and it follows. */
export const lang = $state<{ current: Lang }>({ current: kept() ?? system() });

/** Tell the page, and keep the choice — when there is somewhere to keep it. */
function announce(next: Lang): void {
  document.documentElement.lang = next;
  try {
    localStorage.setItem(LANG_KEY, next);
  } catch {
    // nothing keeps it: the language lasts as long as the page
  }
}

/** Change the language: the strings follow, the page is told, the choice is kept. */
export function setLang(next: Lang): void {
  lang.current = next;
  announce(next);
}

/** The choice kept, when there is one. `null`: the language is the system's, and nothing was chosen. */
export function keptLang(): Lang | null {
  return kept();
}

/** Follow the system again: the strings follow, the page is told, and the choice kept is forgotten. */
export function followSystem(): void {
  const next = system();
  lang.current = next;
  try {
    localStorage.removeItem(LANG_KEY);
  } catch {
    // nothing keeps it: there was no choice to forget
  }
  document.documentElement.lang = next;
}

// the page declares `en` (the gate of the English surfaces reads it);
// from here on it says the language in use
document.documentElement.lang = lang.current;
