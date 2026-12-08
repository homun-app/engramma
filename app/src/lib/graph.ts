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
// left out is ONE node, «+N», never the N nodes. A search caps itself: the
// tags two hits at least share, forty at most, and one «+N» for the rest.
// The map caps the islands all the same, whatever it is given: the limit
// asked is the limit drawn.
//
// What no longer holds is judged at the day viewed — `now`, and the page
// says which — and a day is whole: the engine holds a note to the end of
// the last day it names.
//
// A walk says where each step starts (`from`) and, when a note declares
// the edge, that note's `title`: an edge is drawn from the one to the
// other at every depth, and a note the page knows no note of is named by
// its title. What the walk still does not say is the type of an entity.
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
   * `type:<key>` for an island, `more:<depth>` or `more:tags` for «+N».
   */
  id: string;
  /** Its whole name: shown as text — cut to the eye by the map, never here. */
  label: string;
  kind: NodeKind;
  /** How many steps from the centre — 0 is the centre; absent where there is none. */
  depth?: number;
  /** What no longer holds at the day viewed: `valid_to` is behind it. */
  faded?: boolean;
  /** The notes of an island; what a «+N» left out. */
  count?: number;
  /** Of a «+N»: the neighbours a depth left out, or the tags a search did. */
  what?: 'neighbours' | 'tags';
  /**
   * A second line under the name, when the node has one: the count of an
   * island in the words of the page. Nothing here writes it — the page
   * does (`Map`), in the language in use — and the layout measures what
   * it is given.
   */
  caption?: string;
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
/** How many tags the map of a search draws: those the most hits share. */
export const TAGS_DRAWN = 40;

/** The characters of an id the app shows. */
const SHORT_ID = 8;

/** How many characters a name is given where a reader meets it short: the name of a link in a queue, the title of the tab. */
export const NAME_AT_MOST = 80;

/**
 * A text in graphemes — one is never cut inside —, or, where
 * `Intl.Segmenter` is not there, in code points: a browser before it
 * (Firefox before 125) gets a sign and its skin tone as two, and a cut may
 * fall between them. The lesser evil, and asked for at each call: this
 * module is loaded by the frame, and the page must not die of a segmenter.
 */
export function graphemes(text: string): string[] {
  if (typeof Intl.Segmenter !== 'function') return Array.from(text);
  return [...new Intl.Segmenter(undefined, { granularity: 'grapheme' }).segment(text)].map((part) => part.segment);
}

/** A day, in milliseconds: the engine holds a note to the end of the last day it names. */
const DAY = 86_400_000;

const TAG = 'tag:';
const TYPE = 'type:';
const NOTE = 'note:';
const MORE = 'more:';
const TAGS = 'more:tags';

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

/**
 * An id as the app shows it short: its LAST eight characters — the
 * engine's way, and what the API takes as a unique suffix. A ULID is ten
 * characters of time and sixteen of chance: the first eight are the same
 * for every id born in one 256 ms — a burst of proposals, an import —, and
 * the last tell them apart.
 */
export function shortId(id: string): string {
  return id.slice(-SHORT_ID);
}

/**
 * A name as a reader gets it where it must be short: its first `atMost`
 * characters — graphemes, whatever the script: one is never cut inside —,
 * and «…» when there were more. A name is kept whole wherever it is read;
 * ten thousand characters are no name to hear.
 */
export function shortName(name: string, atMost = NAME_AT_MOST): string {
  const parts = graphemes(name);
  return parts.length <= atMost ? name : `${parts.slice(0, atMost - 1).join('')}…`;
}

/**
 * The instant from which a note no longer holds — the one calendar rule,
 * for the fade and for the sentence alike. A day is whole, as the engine
 * holds it: `2026-12-08` holds to the end of that day, and the note stops
 * holding from `2026-12-09T00:00Z`. A datetime says the instant itself.
 * Nothing, or a value that is no date: null — it never stops.
 */
export function noLongerHoldsFrom(value: string | null | undefined): number | null {
  if (!value) return null;
  const at = Date.parse(value);
  if (!Number.isFinite(at)) return null;
  return at + (isDay(value) ? DAY : 0);
}

/**
 * Whether a day or an instant is behind `now` — the day viewed, not
 * today: the caller says. Asked against `noLongerHoldsFrom` alone, so the
 * sentence that says since when can never drift from the fade.
 */
export function isPast(value: string | null | undefined, now: number): boolean {
  const from = noLongerHoldsFrom(value);
  return from !== null && now >= from;
}

/** Whether the server wrote a day (`YYYY-MM-DD`) and not an instant. */
function isDay(value: string): boolean {
  return value.length === 10 && value[4] === '-' && value[7] === '-';
}

/** The first line of a text, as it was written: the rest is the detail page's. */
export function firstLine(text: string): string {
  return (text.split(/\r\n|\r|\n/, 1)[0] ?? '').trim();
}

/**
 * The name of a note, as the map and the card give it: its title, else
 * the first line of its body, else the last eight characters of its id —
 * never nothing, for a reader.
 */
export function noteName(note: NoteOut): string {
  return note.title?.trim() || firstLine(note.body) || shortId(note.id);
}

/** The name of an entity as it is shown: a note's by the last eight characters of its id. */
export function entityName(entity: string): string {
  return entity.startsWith(NOTE) ? shortId(entity.slice(NOTE.length)) : entity;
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
 * it left out.
 *
 * An edge is drawn from `step.from` to `step.entity` at EVERY depth, when
 * both ends are nodes of the graph. The first depth is the entity's own
 * neighbours by definition, so its steps are linked to the centre
 * whatever `from` spells: the API echoes the address it was asked in
 * `entity` while `from` is the display name of the graph — asked
 * `?entity=gaia`, a step says `from: "Gaia"` — and an address typed by
 * hand must still draw its first ring. From the second depth on, `from`
 * is matched to a drawn node by id, the centre included (a step that
 * comes back); a step whose `from` is no drawn node draws nothing, and
 * the node floats in the band of its depth.
 *
 * A step that no longer holds at `now` fades with its edge; an entity
 * fades only when every step that reaches it does.
 *
 * A note is an entity too (`note:<id>`). It is named by the step's
 * `title` when the note that declares the edge is that very note — a
 * conflict copy or a correction declares an edge to ANOTHER note, and its
 * title would name that one wrong —, else by its note when the page knows
 * it (`named`: the notes about the entity, from its timeline), else by
 * the eight characters of its id: never nothing, for a reader.
 */
/** `named` may be `undefined` — a page that knows no note — and `now` is always said: the builder reads no clock. */
export function neighborsGraph(
  walk: NeighborsOut,
  named: ReadonlyMap<string, NoteOut> | undefined,
  now: number,
): Graph {
  /** The id of a node: the note's, when the entity is `note:<id>`. */
  const idOf = (entity: string): string => (entity.startsWith(NOTE) ? entity.slice(NOTE.length) : entity);
  /** The name of a note the walk reaches, by the step that reaches it. */
  const nameOfNote = (step: Pick<Out['NeighborOut'], 'entity' | 'note_id' | 'title'>): string => {
    const id = idOf(step.entity);
    const title = step.title?.trim();
    if (title && (step.note_id === undefined || step.note_id === null || step.note_id === id)) return title;
    const note = named?.get(id);
    return note ? noteName(note) : shortId(id);
  };
  const centreId = idOf(walk.entity);
  const centre: GraphNode = walk.entity.startsWith(NOTE)
    ? { id: centreId, label: nameOfNote({ entity: walk.entity }), kind: 'note', depth: 0 }
    : { id: centreId, label: walk.entity, kind: 'center', depth: 0 };

  // one node an entity: the walk lists an entity once per relation
  const nodes = new Map<string, GraphNode>([[centre.id, centre]]);
  for (const step of walk.steps) {
    const id = idOf(step.entity);
    // the start of the walk is no neighbour of itself
    if (id === centre.id) continue;
    const faded = isPast(step.valid_to, now);
    const node = nodes.get(id);
    if (node) {
      node.faded = node.faded && faded;
    } else {
      nodes.set(id, {
        id,
        label: id === step.entity ? step.entity : nameOfNote(step),
        kind: id === step.entity ? 'entity' : 'note',
        depth: step.depth,
        faded,
      });
    }
  }

  const links: GraphLink[] = [];
  for (const step of walk.steps) {
    const to = idOf(step.entity);
    // the start of the walk is no neighbour of itself, and no node links to itself
    if (to === centre.id) continue;
    const faded = isPast(step.valid_to, now);
    const from = step.depth <= 1 ? centre.id : idOf(step.from);
    if (from !== to && nodes.has(from)) links.push({ from, to, faded });
  }

  // «+N» a depth shown: the sum of what that depth left out
  const omitted = new Map<number, number>();
  for (const { depth, omitted: left } of walk.more ?? []) {
    if (depth >= 1 && depth <= walk.depth) omitted.set(depth, (omitted.get(depth) ?? 0) + left);
  }
  for (const [depth, count] of omitted) {
    if (count > 0) {
      const id = `${MORE}${depth}`;
      nodes.set(id, { id, label: `+${count}`, kind: 'more', depth, count, what: 'neighbours' });
    }
  }
  return { nodes: [...nodes.values()], links };
}

/**
 * A search as a graph: a note a hit, an entity a tag the hits share — a
 * tag is a name the focus can start from — and a link for each. The tags
 * drawn are those two hits at least share, the most shared first and
 * `TAGS_DRAWN` at most: forty hits of ten tags would be three hundred
 * nodes, on the main thread at every pause of the box. Every other tag —
 * one hit alone carrying it, or beyond the cap — is counted in one «+N»
 * node. A hit that no longer holds at `now` fades with its links.
 */
export function searchGraph(answer: SearchOut, now: number): Graph {
  const shared = new Map<string, number>();
  for (const { note } of answer.hits) {
    for (const tag of new Set(note.tags)) shared.set(tag, (shared.get(tag) ?? 0) + 1);
  }
  const together = [...shared].filter(([, hits]) => hits >= 2).sort(byShares);
  const drawn = new Set(together.slice(0, TAGS_DRAWN).map(([tag]) => tag));

  const nodes = new Map<string, GraphNode>();
  const links = new Map<string, GraphLink>();
  for (const [tag] of together.slice(0, TAGS_DRAWN)) {
    nodes.set(tag, { id: tag, label: tag, kind: 'entity' });
  }
  for (const { note } of answer.hits) {
    if (nodes.has(note.id)) continue;
    const faded = isPast(note.valid_to, now);
    nodes.set(note.id, { id: note.id, label: noteName(note), kind: 'note', faded });
    for (const tag of note.tags) {
      if (!drawn.has(tag)) continue;
      links.set(`${tag}\n${note.id}`, { from: tag, to: note.id, faded });
    }
  }
  const left = shared.size - drawn.size;
  if (left > 0) nodes.set(TAGS, { id: TAGS, label: `+${left}`, kind: 'more', count: left, what: 'tags' });
  return { nodes: [...nodes.values()], links: [...links.values()] };
}

/** The most shared first, then by name: the order is the same at every run. */
function byShares([a, x]: [string, number], [b, y]: [string, number]): number {
  return y - x || (a < b ? -1 : a > b ? 1 : 0);
}

/**
 * An island opened as a graph: the island at the centre, a note a node
 * around it — the notes the server lists for its tag or its type. A note
 * that no longer holds at `now` fades.
 */
export function notesGraph(island: { kind: 'tag' | 'type'; key: string }, page: NotesOut, now: number): Graph {
  const centre = islandId(island.kind, island.key);
  const nodes: GraphNode[] = [{ id: centre, label: island.key, kind: 'island', depth: 0, count: page.notes.length }];
  const links: GraphLink[] = [];
  for (const note of page.notes) {
    if (nodes.some((node) => node.id === note.id)) continue;
    const faded = isPast(note.valid_to, now);
    nodes.push({ id: note.id, label: noteName(note), kind: 'note', depth: 1, faded });
    links.push({ from: centre, to: note.id, faded });
  }
  return { nodes, links };
}
