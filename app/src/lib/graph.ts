// SPDX-License-Identifier: Apache-2.0

// The shape of what the map draws, built from what the API answers. A
// page asks, and hands `Map` either the islands (its mode `islands`) or a
// graph built here (its mode `focus`): nodes — a centre, an entity, a
// note, an island, or the «+N» of what a depth left out — and the links
// between them. Nothing here looks at a page or at a server: functions
// over the types of the document alone, so the shape is tested with no
// DOM.
//
// The graph is never the whole memory. The API already cuts what it
// answers — forty steps a depth, the tags of a `limit` — and what the cut
// left out is ONE node, «+N», never the N nodes. The map caps the islands
// all the same, whatever it is given: the limit asked is the limit drawn.
//
// A limit of the API, not of the app: a step of the walk carries no
// source. For a depth above 1 the document does not say which node the
// step leaves, so an edge is drawn from the step's `note_id` when that
// note is a node of the graph — and a node whose source is not drawn
// floats in the ring of its depth.
//
// A name is hostile, whatever it names: it is kept as the string it is.
// The map shows it as text, whole to a reader, cut to its first
// characters to the eye.

import type { components } from '../api/schema';

type Out = components['schemas'];

export type IslandsOut = Out['IslandsOut'];
export type NeighborsOut = Out['NeighborsOut'];
export type SearchOut = Out['SearchOut'];
export type NotesOut = Out['NotesOut'];
export type NoteOut = Out['NoteOut'];

/** What a node is: the centre of a focus; an entity — a person, a tag, a place; a note; an island — a group; or «+N». */
export type NodeKind = 'center' | 'entity' | 'note' | 'island' | 'more';

export interface GraphNode {
  /**
   * What tells it from every other node, and what the page is handed
   * when it is clicked: a note's id, an entity's name, `tag:<key>` or
   * `type:<key>` for an island, `more:<depth>` for «+N».
   */
  id: string;
  /** Its whole name: shown as text — cut to the eye by the map, never here. */
  label: string;
  kind: NodeKind;
  /** How many steps from the centre — 0 is the centre; absent where there is none. */
  depth?: number;
  /** What no longer holds: `valid_to` is in the past. */
  faded?: boolean;
  /** The notes of an island; what a depth left out. */
  count?: number;
}

export interface GraphLink {
  from: string;
  to: string;
  faded?: boolean;
  /** What the link carries: the notes two islands share. */
  label?: string;
}

export interface Graph {
  nodes: GraphNode[];
  links: GraphLink[];
}

/** How many tag islands the map draws, whatever it was given: the `limit` the app asks of the islands. */
export const TAG_ISLANDS = 24;

/** The eight characters of an id the app shows. */
const SHORT_ID = 8;

const TAG = 'tag:';
const TYPE = 'type:';
const NOTE = 'note:';
const MORE = 'more:';

/** The id of an island: its kind and its key, so a tag and a type never share one. */
export function islandId(kind: 'tag' | 'type', key: string): string {
  return `${kind}:${key}`;
}

/** The island an id names, or null when it names none. */
export function islandOf(id: string): { kind: 'tag' | 'type'; key: string } | null {
  if (id.startsWith(TAG)) return { kind: 'tag', key: id.slice(TAG.length) };
  if (id.startsWith(TYPE)) return { kind: 'type', key: id.slice(TYPE.length) };
  return null;
}

/** Whether a day or an instant is in the past. A value that is no date is not. */
export function isPast(value: string | null | undefined): boolean {
  if (!value) return false;
  const at = Date.parse(value);
  return Number.isFinite(at) && at < Date.now();
}

/** The first line of a text, as it was written: the rest is the detail page's. */
export function firstLine(text: string): string {
  return (text.split(/\r\n|\r|\n/, 1)[0] ?? '').trim();
}

/**
 * The name of a note, as the map and the card give it: its title, else
 * the first line of its body, else the eight characters of its id — never
 * nothing, for a reader.
 */
export function noteName(note: NoteOut): string {
  return note.title?.trim() || firstLine(note.body) || note.id.slice(0, SHORT_ID);
}

/** The name of an entity as it is shown: a note's by the eight characters the app shows. */
export function entityName(entity: string): string {
  return entity.startsWith(NOTE) ? entity.slice(NOTE.length, NOTE.length + SHORT_ID) : entity;
}

/**
 * The islands as a graph: every type, and at most `TAG_ISLANDS` tags —
 * the first, the server lists them by count — with a link between two
 * drawn tags only, carrying what they share.
 */
export function islandsGraph(islands: IslandsOut | null | undefined): Graph {
  const nodes = new Map<string, GraphNode>();
  for (const { key, count } of islands?.by_type ?? []) {
    nodes.set(islandId('type', key), { id: islandId('type', key), label: key, kind: 'island', count });
  }
  for (const { key, count } of islands?.by_tag.slice(0, TAG_ISLANDS) ?? []) {
    nodes.set(islandId('tag', key), { id: islandId('tag', key), label: key, kind: 'island', count });
  }

  const links: GraphLink[] = [];
  for (const { a, b, shared } of islands?.bridges ?? []) {
    const from = islandId('tag', a);
    const to = islandId('tag', b);
    if (nodes.has(from) && nodes.has(to)) links.push({ from, to, label: String(shared) });
  }
  return { nodes: [...nodes.values()], links };
}

/**
 * A walk as a graph: the entity at the centre, one node an entity however
 * many steps reach it, and a «+N» a depth that was cut — the sum of what
 * it left out. An edge of the first depth leaves the centre; above it, it
 * leaves the step's note when that note is a node, and otherwise is not
 * drawn: the node floats. A step that no longer holds fades with its
 * edge; an entity fades only when every step that reaches it does.
 */
export function neighborsGraph(walk: NeighborsOut): Graph {
  /** The id of a node: the note's, when the entity is `note:<id>`. */
  const idOf = (entity: string): string => (entity.startsWith(NOTE) ? entity.slice(NOTE.length) : entity);
  const centreId = idOf(walk.entity);
  const centre: GraphNode =
    walk.entity.startsWith(NOTE)
      ? { id: centreId, label: entityName(walk.entity), kind: 'note', depth: 0 }
      : { id: centreId, label: walk.entity, kind: 'center', depth: 0 };

  // one node an entity: the walk lists an entity once per relation
  const nodes = new Map<string, GraphNode>([[centre.id, centre]]);
  for (const step of walk.steps) {
    const id = idOf(step.entity);
    // the start of the walk is no neighbour of itself
    if (id === centre.id) continue;
    const faded = isPast(step.valid_to);
    const node = nodes.get(id);
    if (node) {
      node.faded = node.faded && faded;
    } else {
      nodes.set(id, {
        id,
        label: entityName(step.entity),
        kind: id === step.entity ? 'entity' : 'note',
        depth: step.depth,
        faded,
      });
    }
  }

  const links: GraphLink[] = [];
  for (const step of walk.steps) {
    const to = idOf(step.entity);
    if (to === centre.id) continue;
    const faded = isPast(step.valid_to);
    if (step.depth <= 1) {
      links.push({ from: centre.id, to, faded });
    } else if (step.note_id && step.note_id !== to && nodes.has(step.note_id)) {
      links.push({ from: step.note_id, to, faded });
    }
  }

  // «+N» a depth shown: the sum of what that depth left out
  const omitted = new Map<number, number>();
  for (const { depth, omitted: left } of walk.more ?? []) {
    if (depth >= 1 && depth <= walk.depth) omitted.set(depth, (omitted.get(depth) ?? 0) + left);
  }
  for (const [depth, count] of omitted) {
    if (count > 0) {
      nodes.set(`${MORE}${depth}`, { id: `${MORE}${depth}`, label: `+${count}`, kind: 'more', depth, count });
    }
  }
  return { nodes: [...nodes.values()], links };
}

/**
 * A search as a graph: a note a hit, an entity a tag of the hits — a tag
 * is a name the focus can start from — and a link for each. A hit that no
 * longer holds fades with its links.
 */
export function searchGraph(answer: SearchOut): Graph {
  const nodes = new Map<string, GraphNode>();
  const links = new Map<string, GraphLink>();
  for (const { note } of answer.hits) {
    if (nodes.has(note.id)) continue;
    const faded = isPast(note.valid_to);
    nodes.set(note.id, { id: note.id, label: noteName(note), kind: 'note', faded });
    for (const tag of note.tags) {
      if (!nodes.has(tag)) nodes.set(tag, { id: tag, label: tag, kind: 'entity' });
      links.set(`${tag}\n${note.id}`, { from: tag, to: note.id, faded });
    }
  }
  return { nodes: [...nodes.values()], links: [...links.values()] };
}

/**
 * An island opened as a graph: the island at the centre, a note a node
 * around it — the notes the server lists for its tag or its type.
 */
export function notesGraph(island: { kind: 'tag' | 'type'; key: string }, page: NotesOut): Graph {
  const centre = islandId(island.kind, island.key);
  const nodes: GraphNode[] = [{ id: centre, label: island.key, kind: 'island', depth: 0, count: page.notes.length }];
  const links: GraphLink[] = [];
  for (const note of page.notes) {
    if (nodes.some((node) => node.id === note.id)) continue;
    const faded = isPast(note.valid_to);
    nodes.push({ id: note.id, label: noteName(note), kind: 'note', depth: 1, faded });
    links.push({ from: centre, to: note.id, faded });
  }
  return { nodes, links };
}
