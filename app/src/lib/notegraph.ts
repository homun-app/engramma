// SPDX-License-Identifier: Apache-2.0

// The graph of the notes, the way Obsidian draws a vault: every note a
// point, every tag a larger point its notes hang from, and a note that
// corrects another tied to it by a dashed thread. What is here is the
// graph and its numbers — who is a node, how large, of which colour, when
// its name shows —: no drawing, no physics. `NoteGraph.svelte` draws it
// on a canvas and moves it with d3-force.

import type { components } from '../api/schema';
import { isPast, type Graph } from './graph';

type NoteOut = components['schemas']['NoteOut'];

export interface GraphPoint {
  /** The note's id, or `#` and the tag. */
  id: string;
  /** A note; a tag its notes hang from; any other hub — an entity of a walk, an island by type, «+N». */
  kind: 'note' | 'tag' | 'hub';
  /** What the map writes beside it: the title of a note, `#tag` for a tag. */
  name: string;
  /** The tag itself, for a tag: the key of the island the Search opens. */
  tag?: string;
  /** How many threads it has: its size. */
  degree: number;
  /** One of six colours, by the tag — a note takes the colour of its first tag; 0 is the ink of a note with none. */
  hue: number;
  /** A note that no longer holds: drawn hollow. */
  faded: boolean;
  /** The centre of the view — the island opened, the entity walked from —: larger, ringed. */
  centre?: boolean;
  /** Named for a reader, and nothing to open: «+N», and the centre of a walk. */
  inert?: boolean;
  /** Of a «+N»: how many it leaves out, and of what — the page says it in words. */
  more?: { count: number; what: 'neighbours' | 'tags' };
}

export interface GraphThread {
  source: string;
  target: string;
  /** Dashed: from a note to the one it corrects, or a tie that no longer holds. */
  dashed?: boolean;
}

export interface NoteGraph {
  points: GraphPoint[];
  threads: GraphThread[];
  /** Who is tied to whom, both ways: the neighbours a hover lights. */
  near: Map<string, Set<string>>;
}

/** The colour of a tag, one of six, by its name: the same tag the same colour, on every page and every visit. */
export function hueOf(tag: string): number {
  let hash = 2166136261;
  for (const unit of tag.toLowerCase()) hash = Math.imul(hash ^ unit.codePointAt(0)!, 16777619);
  return (Math.abs(hash) % 6) + 1;
}

/**
 * The graph of a list of notes: the notes, their tags, the threads between
 * them. A note that no longer holds — superseded, or its `valid_to` behind
 * the day viewed — is faded; the tag named `centre` is the centre.
 */
export function noteGraph(
  notes: readonly NoteOut[],
  options: { now?: number; centre?: string; hub?: { id: string; name: string } } = {},
): NoteGraph {
  const now = options.now ?? Date.now();
  const points: GraphPoint[] = [];
  const threads: GraphThread[] = [];
  const known = new Set(notes.map((note) => note.id));
  const tags = new Map<string, GraphPoint>();
  for (const note of notes) {
    const first = note.tags[0];
    points.push({
      id: note.id,
      kind: 'note',
      name: note.title || note.body.split('\n')[0]!.slice(0, 60),
      degree: 0,
      hue: first === undefined ? 0 : hueOf(first),
      faded: isPast(note.valid_to, now),
    });
    for (const tag of new Set(note.tags)) {
      if (!tags.has(tag)) {
        const point: GraphPoint = { id: `#${tag}`, kind: 'tag', name: `#${tag}`, tag, degree: 0, hue: hueOf(tag), faded: false };
        if (tag === options.centre) Object.assign(point, { centre: true, inert: true });
        tags.set(tag, point);
        points.push(point);
      }
      threads.push({ source: note.id, target: `#${tag}` });
    }
    for (const old of note.supersedes) {
      if (known.has(old)) threads.push({ source: note.id, target: old, dashed: true });
    }
  }
  // the centre named and not among the tags of the notes — an island whose notes are not there —: drawn alone
  if (options.centre !== undefined && !tags.has(options.centre)) {
    const tag = options.centre;
    points.unshift({ id: `#${tag}`, kind: 'tag', name: `#${tag}`, tag, degree: 0, hue: hueOf(tag), faded: false, centre: true, inert: true });
  }
  // a hub of the page — an island by type —: at the centre, every note around it
  if (options.hub !== undefined) {
    points.unshift({ id: options.hub.id, kind: 'hub', name: options.hub.name, degree: 0, hue: 0, faded: false, centre: true, inert: true });
    for (const note of notes) threads.push({ source: options.hub.id, target: note.id });
  }
  return tied(points, threads);
}

/** The neighbours of every point, and its degree: what a hover lights, and its size. */
function tied(points: GraphPoint[], threads: GraphThread[]): NoteGraph {
  const near = new Map(points.map((point) => [point.id, new Set<string>()]));
  for (const { source, target } of threads) {
    near.get(source)!.add(target);
    near.get(target)!.add(source);
  }
  for (const point of points) point.degree = near.get(point.id)!.size;
  return { points, threads, near };
}

/**
 * A graph of the map's model (`lib/graph.ts`) — the walk around an entity —
 * as points: a note a note, an island by tag a tag, every other node a
 * hub; «+N» is named and opens nothing. A note takes the colour of the
 * first tag tied to it; an entity its own.
 */
export function fromGraph(graph: Graph): NoteGraph {
  const points: GraphPoint[] = graph.nodes.map((node) => {
    const centre = node.kind === 'center' || node.depth === 0 ? { centre: true, inert: true } : {};
    if (node.kind === 'note') return { id: node.id, kind: 'note', name: node.label, degree: 0, hue: 0, faded: node.faded === true, ...centre };
    const tag = node.kind === 'island' && node.id.startsWith('tag:') ? node.id.slice(4) : undefined;
    if (tag !== undefined) return { id: node.id, kind: 'tag', name: `#${tag}`, tag, degree: 0, hue: hueOf(tag), faded: false, ...centre };
    return {
      id: node.id,
      kind: 'hub',
      name: node.kind === 'more' ? `+${node.count ?? 0}` : node.label,
      degree: 0,
      hue: node.kind === 'more' || node.id.startsWith('type:') ? 0 : hueOf(node.label),
      faded: node.faded === true,
      ...(node.kind === 'more' ? { inert: true, more: { count: node.count ?? 0, what: node.what ?? 'neighbours' } } : {}),
      ...centre,
    };
  });
  const threads: GraphThread[] = graph.links.map((link) => ({ source: link.from, target: link.to, ...(link.faded ? { dashed: true } : {}) }));
  const out = tied(points, threads);
  // a note takes the colour of the first hub tied to it
  const byId = new Map(points.map((point) => [point.id, point]));
  for (const point of points) {
    if (point.kind !== 'note') continue;
    const hub = [...out.near.get(point.id)!].map((id) => byId.get(id)!).find((other) => other.kind !== 'note' && other.hue !== 0);
    if (hub) point.hue = hub.hue;
  }
  return out;
}

/** The radius of a point, in the units of the sky: a tag larger than a note, and both grow with their threads — slowly, as a root does. */
export function radiusOf(point: Pick<GraphPoint, 'kind' | 'degree'> & { centre?: boolean }): number {
  const grown = Math.sqrt(point.degree);
  const r = point.kind === 'note' ? 2.6 + 1.1 * grown : 3.5 + 1.5 * grown;
  return point.centre ? r + 3 : r;
}

/**
 * How much of a name shows at a zoom: none from far, all from near — a
 * tag sooner than a note, as Obsidian does. A point lit, and its
 * neighbours, always show theirs, and while one is lit the others none.
 */
export function nameAlpha(kind: GraphPoint['kind'], scale: number, lit: 'self' | 'near' | 'other' | 'none'): number {
  if (lit === 'self' || lit === 'near') return 1;
  if (lit === 'other') return 0;
  const from = kind === 'note' ? 1.1 : 0.65;
  return Math.max(0, Math.min(1, (scale - from) / 0.45));
}

/** The point under a place of the sky, if one is near enough: the nearest, within its radius and a margin that stays the same on the screen. */
export function pointAt<P extends { x?: number; y?: number; kind: GraphPoint['kind']; degree: number }>(
  points: readonly P[],
  x: number,
  y: number,
  scale: number,
  radius: (point: P) => number = radiusOf,
): P | null {
  let best: P | null = null;
  let distance = Infinity;
  for (const point of points) {
    const d = Math.sqrt(((point.x ?? 0) - x) ** 2 + ((point.y ?? 0) - y) ** 2);
    if (d <= radius(point) + 6 / scale && d < distance) {
      best = point;
      distance = d;
    }
  }
  return best;
}

/** A name the map would write: where, how wide, and how much it matters — the lower the rank, the sooner it is written. */
export interface Name {
  id: string;
  /** The middle of its top edge, on the screen. */
  x: number;
  y: number;
  width: number;
  height: number;
  rank: number;
}

/**
 * The names that are written: the most important first, and a name that
 * would cross one already written is left out — the way a map of a
 * country writes its capitals before its villages. Zooming in parts them,
 * and the left out come back.
 */
export function placeNames(names: readonly Name[], gap = 2): Set<string> {
  const kept = new Set<string>();
  const boxes: { x1: number; y1: number; x2: number; y2: number }[] = [];
  for (const name of [...names].sort((a, b) => a.rank - b.rank)) {
    const box = { x1: name.x - name.width / 2 - gap, y1: name.y - gap, x2: name.x + name.width / 2 + gap, y2: name.y + name.height + gap };
    if (boxes.some((other) => box.x1 < other.x2 && other.x1 < box.x2 && box.y1 < other.y2 && other.y1 < box.y2)) continue;
    boxes.push(box);
    kept.add(name.id);
  }
  return kept;
}

/** How much a name matters: the point lit, its neighbours, the centre, a tag or a hub, then the notes — the larger first. */
export function rankOf(point: Pick<GraphPoint, 'kind' | 'degree' | 'centre'>, lit: 'self' | 'near' | 'other' | 'none'): number {
  const tier = lit === 'self' ? 0 : lit === 'near' ? 1 : point.centre ? 2 : point.kind === 'note' ? 4 : 3;
  return tier * 1000 - Math.min(999, point.degree);
}
