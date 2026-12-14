// SPDX-License-Identifier: Apache-2.0

// The registry of the sections: the one place where a section exists. An
// entry is a page of the app — `id` names it (`nav.<id>` in the strings),
// `group` is the part of the menu it sits in, `route` is its address,
// `component` is what the frame draws — and the rail shows it only when
// the server says it serves its `capability`. A page reached from a
// section is no destination: a route with a parameter (`/notes/:id`), or
// a page that is within another (`/decisions`, the second tab of the
// Decisions — the entry of the Decisions is the Queue, their first).
// The rail has no entry for either, but `within` says of which section
// each is, so the rail knows where the person is — and marks the entry of
// that section while the person is on the page.
//
// The modules look at each other one way: the registry imports its
// pages, the router imports the registry, and a page is handed where it
// is (`PageProps`) — it imports neither of the two to know that. A page
// takes of `PageProps` what it needs: the Home its section, to name its
// ids; the Search and the Notes the query of their address; a note its
// `id`.
//
// Every page of the first version is built — eleven: Home, Search, Queue,
// Notes, the page of a note, Decisions, Assistants, Grants, Devices,
// Settings and Updates. A page is its own component, in `sections/`: a
// section to come brings the one it was built around, and points its line
// at it. Documents, Sharing, Organization and Cluster have no entry: they
// are not of this version.

import type { Component } from 'svelte';
import type { Query } from './lib/address';
import type { IconName } from './icons';
import Assistants from './sections/Assistants.svelte';
import Decisions from './sections/Decisions.svelte';
import Devices from './sections/Devices.svelte';
import DocumentViewer from './sections/DocumentViewer.svelte';
import Documents from './sections/Documents.svelte';
import Grants from './sections/Grants.svelte';
import Home from './sections/Home.svelte';
import NoteDetail from './sections/NoteDetail.svelte';
import Notes from './sections/Notes.svelte';
import Queue from './sections/Queue.svelte';
import Search from './sections/Search.svelte';
import Settings from './sections/Settings.svelte';
import Updates from './sections/Updates.svelte';
export type SectionId =
  | 'home'
  | 'search'
  | 'documents'
  | 'document'
  | 'queue'
  | 'notes'
  | 'note'
  | 'decisions'
  | 'assistants'
  | 'grants'
  | 'devices'
  | 'settings'
  | 'updates';

/** The parts of the menu. The first, `memory` — the capability every page of it is served under —, is that of the main entries: it stands in the rail with no heading of its own (`hasHeading`). */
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
  /** A page reached from a section — a note is of Notes, and the Decisions are the second tab of the entry whose first page is the Queue: the rail has no entry of its own for it, and marks the entry of that section while the person is on it. */
  within?: SectionId;
}

export const sections: Section[] = [
  { id: 'home', capability: 'memory', group: 'memory', icon: 'home', route: '/', component: Home },
  { id: 'search', capability: 'memory', group: 'memory', icon: 'search', route: '/search', component: Search },
  { id: 'documents', capability: 'documents', group: 'memory', icon: 'documents', route: '/documents', component: Documents },
  { id: 'document', capability: 'documents', group: 'memory', icon: 'documents', route: '/documents/:id', component: DocumentViewer, within: 'documents' },
  { id: 'queue', capability: 'memory', group: 'memory', icon: 'decisions', route: '/queue', component: Queue },
  { id: 'notes', capability: 'memory', group: 'memory', icon: 'notes', route: '/notes', component: Notes },
  { id: 'note', capability: 'memory', group: 'memory', icon: 'note', route: '/notes/:id', component: NoteDetail, within: 'notes' },
  { id: 'decisions', capability: 'memory', group: 'memory', icon: 'decisions', route: '/decisions', component: Decisions, within: 'queue' },
  { id: 'assistants', capability: 'grants', group: 'access', icon: 'assistants', route: '/assistants', component: Assistants },
  { id: 'grants', capability: 'grants', group: 'access', icon: 'grants', route: '/grants', component: Grants },
  { id: 'devices', capability: 'devices', group: 'devices', icon: 'devices', route: '/devices', component: Devices },
  { id: 'settings', capability: 'settings', group: 'system', icon: 'settings', route: '/settings', component: Settings },
  { id: 'updates', capability: 'updates', group: 'system', icon: 'updates', route: '/updates', component: Updates },
];

/** Whether the page shown is of this section — its own route, or a route that is within it. The rail marks that entry as the one in view. */
export function inView(shown: Section | null, section: Section): boolean {
  return shown !== null && (shown === section || shown.within === section.id);
}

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
 * Whether the rail heads a group in words. The main entries stand under
 * the mark of the brand with no heading of their own. They are a group
 * for a reader all the same: the list is named by `nav.group.<group>`,
 * as every list is.
 */
export function hasHeading(group: Group): boolean {
  return group !== 'memory';
}

/**
 * Whether a route takes a parameter: a segment that starts with `:`.
 * The router reads it to match, the rail to know what is a destination.
 */
export function takesParameters(route: string): boolean {
  return route.split('/').some((segment) => segment.startsWith(':'));
}

/**
 * Whether a section is a destination of the rail: a page of its own, at
 * a plain address. One reached from a section is no entry — a route that
 * takes a parameter, or a page that is within another: the entry is the
 * section it is of, which stays in view while the person is on it.
 */
export function inTheMenu(section: Section): boolean {
  return section.within === undefined && !takesParameters(section.route);
}
