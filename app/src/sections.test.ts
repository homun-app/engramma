// SPDX-License-Identifier: Apache-2.0

// The registry is the one place where a section exists: what it holds is
// the menu of the first version and nothing more, every section has a
// name in both languages, and what the rail shows follows the server.

import { describe, expect, it } from 'vitest';
import en from './i18n/en.json';
import italian from './i18n/it.json';
import { groupsOf, inTheMenu, sections, takesParameters, visibleSections } from './sections';

const ALL = ['memory', 'grants', 'devices', 'updates', 'settings'];

describe('the registry of the sections', () => {
  it('holds the sections of the first version, at the addresses of the plan', () => {
    expect(sections.map((section) => `${section.id} ${section.route}`)).toEqual([
      'home /',
      'search /search',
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

  it('the rail lists the destinations: a route with a parameter is reached from a section', () => {
    expect(takesParameters('/notes')).toBe(false);
    expect(takesParameters('/notes/:id')).toBe(true);
    const destinations = sections.filter(inTheMenu).map((section) => section.id);
    expect(destinations).toEqual([
      'home',
      'search',
      'queue',
      'notes',
      'decisions',
      'assistants',
      'grants',
      'devices',
      'settings',
      'updates',
    ]);
  });
});
