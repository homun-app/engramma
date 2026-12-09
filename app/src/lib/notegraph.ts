// SPDX-License-Identifier: Apache-2.0

// The graph of the notes, the way Obsidian draws a vault: every note a
// point, every tag a larger point its notes hang from, and a note that
// corrects another tied to it by a dashed thread. What is here is the
// graph and its numbers — who is a node, how large, of which colour, when
// its name shows —: no drawing, no physics. `NoteGraph.svelte` draws it
// on a canvas and moves it with d3-force.

import type { components } from '../api/schema';

type NoteOut = components['schemas']['NoteOut'];

export interface GraphPoint {
  /** The note's id, or `#` and the tag. */
  id: string;
  kind: 'note' | 'tag';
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
}

export interface GraphThread {
  source: string;
  target: string;
  /** From a note to the one it corrects: dashed. */
  corrects?: boolean;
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

/** The graph of a list of notes: the notes, their tags, the threads between them. */
export function noteGraph(notes: readonly NoteOut[]): NoteGraph {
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
      faded: note.status !== 'active',
    });
    for (const tag of new Set(note.tags)) {
      if (!tags.has(tag)) {
        const point: GraphPoint = { id: `#${tag}`, kind: 'tag', name: `#${tag}`, tag, degree: 0, hue: hueOf(tag), faded: false };
        tags.set(tag, point);
        points.push(point);
      }
      threads.push({ source: note.id, target: `#${tag}` });
    }
    for (const old of note.supersedes) {
      if (known.has(old)) threads.push({ source: note.id, target: old, corrects: true });
    }
  }
  const near = new Map(points.map((point) => [point.id, new Set<string>()]));
  for (const { source, target } of threads) {
    near.get(source)!.add(target);
    near.get(target)!.add(source);
  }
  for (const point of points) point.degree = near.get(point.id)!.size;
  return { points, threads, near };
}

/** The radius of a point, in the units of the sky: a tag larger than a note, and both grow with their threads — slowly, as a root does. */
export function radiusOf(point: Pick<GraphPoint, 'kind' | 'degree'>): number {
  const grown = Math.sqrt(point.degree);
  return point.kind === 'tag' ? 3.5 + 1.5 * grown : 2.6 + 1.1 * grown;
}

/**
 * How much of a name shows at a zoom: none from far, all from near — a
 * tag sooner than a note, as Obsidian does. A point lit, and its
 * neighbours, always show theirs, and while one is lit the others none.
 */
export function nameAlpha(kind: GraphPoint['kind'], scale: number, lit: 'self' | 'near' | 'other' | 'none'): number {
  if (lit === 'self' || lit === 'near') return 1;
  if (lit === 'other') return 0;
  const from = kind === 'tag' ? 0.65 : 1.1;
  return Math.max(0, Math.min(1, (scale - from) / 0.45));
}

/** The point under a place of the sky, if one is near enough: the nearest, within its radius and a margin that stays the same on the screen. */
export function pointAt<P extends { x?: number; y?: number; kind: GraphPoint['kind']; degree: number }>(
  points: readonly P[],
  x: number,
  y: number,
  scale: number,
): P | null {
  let best: P | null = null;
  let distance = Infinity;
  for (const point of points) {
    const d = Math.sqrt(((point.x ?? 0) - x) ** 2 + ((point.y ?? 0) - y) ** 2);
    if (d <= radiusOf(point) + 6 / scale && d < distance) {
      best = point;
      distance = d;
    }
  }
  return best;
}
