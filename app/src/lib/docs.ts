// SPDX-License-Identifier: Apache-2.0

// The way to the documentation: the page of homun.app that explains the
// section in view, in the language in use. One table, here alone: the
// entry at the foot of the rail reads it, and a page of the site that is
// renamed is renamed here.
//
// The site serves every page in both languages — the English one is the
// root, the Italian one under `/it/`, and a page not yet translated is
// served there in English with a word that says so —, so the address is
// always a page that is there. A section the table does not know (a
// section to come) gets the overview: never an address that is not.

import type { Lang } from '../i18n/lang.svelte';
import type { SectionId } from '../sections';

/** The site of the documentation. Only `https:`, and only this host. */
export const DOCS_SITE = 'https://homun.app';

/** The page of the docs that explains each section: its slug under `docs/engramma/` — empty for the overview. */
const PAGES: Record<SectionId, string> = {
  home: 'quickstart',
  search: 'how-it-works',
  documents: 'documents',
  document: 'documents',
  queue: 'policies-and-reviewers',
  decisions: 'policies-and-reviewers',
  notes: 'concepts',
  note: 'concepts',
  assistants: 'connect',
  grants: 'connect',
  devices: 'sync',
  settings: 'policies-and-reviewers',
  updates: 'install',
};

/** The address of the docs page of `section` (the overview when there is none), in `lang`. */
export function docsAddress(section: SectionId | null, lang: Lang): string {
  const page = section === null ? '' : (PAGES[section] ?? '');
  const prefix = lang === 'en' ? '' : `/${lang}`;
  return `${DOCS_SITE}${prefix}/docs/engramma/${page ? `${page}/` : ''}`;
}
