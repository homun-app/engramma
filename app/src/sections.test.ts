// SPDX-License-Identifier: Apache-2.0

// The registry is the one place where a section exists: what it holds is
// the menu of the first version and nothing more, every section has a
// name in both languages, and what the rail shows follows the server.

import { describe, expect, it } from 'vitest';
import en from './i18n/en.json';
import italian from './i18n/it.json';
import { groupsOf, hasHeading, inTheMenu, inView, sections, takesParameters, visibleSections } from './sections';

const ALL = ['memory', 'documents', 'grants', 'devices', 'updates', 'settings'];

describe('the registry of the sections', () => {
  it('holds the sections of the first version, at the addresses of the plan', () => {
    expect(sections.map((section) => `${section.id} ${section.route}`)).toEqual([
      'home /',
      'search /search',
      'documents /documents',
      'document /documents/:id',
      'queue /queue',
      'notes /notes',
      'note /notes/:id',
      'decisions /decisions',
      'assistants /assistants',
      'grants /grants',
      'devices /devices',
      'settings /settings',
      'updates /updates',
    ]);
    expect([...new Set(sections.map((section) => section.group))]).toEqual([
      'memory',
      'access',
      'devices',
      'system',
    ]);
  });

  it('every section, and every group, has a name in both languages', () => {
    for (const section of sections) {
      expect(en[`nav.${section.id}`], `en · nav.${section.id}`).toBeTruthy();
      expect(italian[`nav.${section.id}`], `it · nav.${section.id}`).toBeTruthy();
      expect(en[`nav.group.${section.group}`], `en · ${section.group}`).toBeTruthy();
      expect(italian[`nav.group.${section.group}`], `it · ${section.group}`).toBeTruthy();
    }
  });

  it('visibleSections keeps what the server says it serves', () => {
    const only = visibleSections({ sections: ['memory'] });
    expect(only.map((section) => section.id)).toEqual([
      'home',
      'search',
      'queue',
      'notes',
      'note',
      'decisions',
    ]);
    expect(groupsOf(only)).toEqual(['memory']);

    const every = visibleSections({ sections: ALL });
    expect(every).toHaveLength(sections.length);
    expect(groupsOf(every)).toEqual(['memory', 'access', 'devices', 'system']);

    // a server that serves nothing shows nothing: no section is assumed
    expect(visibleSections({ sections: [] })).toEqual([]);
  });

  it('a page reached from a section is within it: the rail marks that entry while the person is on it', () => {
    const of = (id: string) => sections.find((section) => section.id === id)!;
    expect(of('note').within).toBe('notes');
    expect(of('document').within).toBe('documents');
    // the Decisions — the registry — are the second tab of the entry whose first page is the Queue
    expect(of('decisions').within).toBe('queue');

    // a note is of Notes — and of nothing else
    expect(inView(of('note'), of('notes'))).toBe(true);
    expect(inView(of('note'), of('note'))).toBe(true);
    expect(inView(of('note'), of('queue'))).toBe(false);
    // a document is of Documents
    expect(inView(of('document'), of('documents'))).toBe(true);
    expect(inView(of('document'), of('notes'))).toBe(false);
    // a section is its own page
    expect(inView(of('notes'), of('notes'))).toBe(true);
    expect(inView(of('notes'), of('decisions'))).toBe(false);
    // the Decisions are of the Queue — their entry, and a page of its own; the Queue is not of the Decisions
    expect(inView(of('decisions'), of('queue'))).toBe(true);
    expect(inView(of('decisions'), of('decisions'))).toBe(true);
    expect(inView(of('decisions'), of('notes'))).toBe(false);
    expect(inView(of('queue'), of('queue'))).toBe(true);
    expect(inView(of('queue'), of('decisions'))).toBe(false);
    // and no page is of none
    expect(inView(null, of('notes'))).toBe(false);
  });

  it('the rail heads every group but the first: the main entries stand under the mark, and are a group all the same', () => {
    expect(hasHeading('memory')).toBe(false);
    // the others keep their heading — in words, in both languages
    expect((['access', 'devices', 'system'] as const).every(hasHeading)).toBe(true);
    for (const group of ['access', 'devices', 'system'] as const) {
      expect(en[`nav.group.${group}`], `en · ${group}`).toBeTruthy();
      expect(italian[`nav.group.${group}`], `it · ${group}`).toBeTruthy();
    }
    // and the first is named too — for a reader, who has no heading to read: its list says its name
    expect(en['nav.group.memory']).not.toBe(en['nav.notes']);
    expect(italian['nav.group.memory']).not.toBe(italian['nav.notes']);
  });

  it('the rail lists the destinations: a page within a section, as one behind a parameter, is reached from it', () => {
    expect(takesParameters('/notes')).toBe(false);
    expect(takesParameters('/notes/:id')).toBe(true);
    const destinations = sections.filter(inTheMenu).map((section) => section.id);
    // neither a note nor the registry of the Decisions: the entry of the Notes is the way to the first, and the entry of the Decisions — the Queue — to the second
    expect(destinations).toEqual([
      'home',
      'search',
      'documents',
      'queue',
      'notes',
      'assistants',
      'grants',
      'devices',
      'settings',
      'updates',
    ]);
  });
});
