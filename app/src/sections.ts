// SPDX-License-Identifier: Apache-2.0

// The registry of the sections: the one place where a section exists. An
// entry is a page of the app — `id` names it (`nav.<id>` in the strings),
// `group` is the part of the menu it sits in, `route` is its address,
// `component` is what the frame draws — and the rail shows it only when
// the server says it serves its `capability`. A route with a parameter
// (`/notes/:id`) is a page reached from a section, not a destination: the
// rail has no entry for it.
//
// The modules look at each other one way: the registry imports its
// pages, the router imports the registry, and a page is handed where it
// is (`PageProps`) — it imports neither of the two to know that. A page
// takes of `PageProps` what it needs: the Home its section, to name its
// ids; the Search the query of its address; a note its `id`.
//
// Two pages are built, Home and Search; the other nine are the same
// placeholder: the sections arrive one line at a time, each with its
// component. Documents, Sharing, Organization and Cluster have no entry:
// they are not of this version.

import type { Component } from 'svelte';
import Placeholder from './components/Placeholder.svelte';
import type { Query } from './lib/address';
import type { Key } from './i18n';
import type { IconName } from './icons';
import Home from './sections/Home.svelte';
import Search from './sections/Search.svelte';

export type SectionId =
  | 'home'
  | 'search'
  | 'queue'
  | 'notes'
  | 'note'
  | 'decisions'
  | 'assistants'
  | 'grants'
  | 'devices'
  | 'settings'
  | 'updates';

export type Group = 'memory' | 'access' | 'devices' | 'system';

/** What the frame hands a page: where it is — its section, the parameters of its route, the query of its address. */
export interface PageProps {
  section: Section;
  params: Record<string, string>;
  /** The `?…` of the address, each key once: written by the router alone, read by the page. */
  query: Query;
}

export interface Section {
  id: SectionId;
  /** What the server has to serve (`capabilities.sections`) for the section to be shown. */
  capability: string;
  group: Group;
  icon: IconName;
  route: string;
  /** The page the frame draws for the route. It takes `PageProps`; it may use a part of them. */
  component: Component<PageProps>;
  /** The key of the name a reader hears on the orange dot, when something waits here. */
  badge?: Key;
}

export const sections: Section[] = [
  { id: 'home', capability: 'memory', group: 'memory', icon: 'home', route: '/', component: Home },
  { id: 'search', capability: 'memory', group: 'memory', icon: 'search', route: '/search', component: Search },
  { id: 'queue', capability: 'memory', group: 'memory', icon: 'queue', route: '/queue', component: Placeholder },
  { id: 'notes', capability: 'memory', group: 'memory', icon: 'notes', route: '/notes', component: Placeholder },
  { id: 'note', capability: 'memory', group: 'memory', icon: 'note', route: '/notes/:id', component: Placeholder },
  { id: 'decisions', capability: 'memory', group: 'memory', icon: 'decisions', route: '/decisions', component: Placeholder },
  { id: 'assistants', capability: 'grants', group: 'access', icon: 'assistants', route: '/assistants', component: Placeholder },
  { id: 'grants', capability: 'grants', group: 'access', icon: 'grants', route: '/grants', component: Placeholder },
  { id: 'devices', capability: 'devices', group: 'devices', icon: 'devices', route: '/devices', component: Placeholder },
  { id: 'settings', capability: 'settings', group: 'system', icon: 'settings', route: '/settings', component: Placeholder },
  { id: 'updates', capability: 'updates', group: 'system', icon: 'updates', route: '/updates', component: Placeholder },
];

/** The sections the server serves: those whose `capability` is among the ones it names. */
export function visibleSections(capabilities: { sections: string[] } | null): Section[] {
  if (!capabilities) return [];
  return sections.filter((section) => capabilities.sections.includes(section.capability));
}

/** The groups of these sections, each once, in the order of the registry. */
export function groupsOf(list: Section[]): Group[] {
  return [...new Set(list.map((section) => section.group))];
}

/**
 * Whether a route takes a parameter: a segment that starts with `:`.
 * The router reads it to match, the rail to know what is a destination.
 */
export function takesParameters(route: string): boolean {
  return route.split('/').some((segment) => segment.startsWith(':'));
}

/** Whether a section is a destination of the rail. */
export function inTheMenu(section: Section): boolean {
  return !takesParameters(section.route);
}
