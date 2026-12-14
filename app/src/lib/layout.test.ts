// SPDX-License-Identifier: Apache-2.0

// @vitest-environment node

// Where the nodes go: `d3-force` for the forces, an integrator of ours
// that runs to its end at once — nothing keeps running after it, not a
// timer, not a frame — so the positions are numbers, the same graph gives
// the same positions, the centre of a focus is at the middle with its
// depths in rings around it, and nothing piles on the edge of the box:
// the wall answers while the layout is still being found.
//
// The box grows with what is drawn and the view fits it: every node with
// its label inside the view, with a margin, in the ratio of the page. And
// a label is outside its circle and over nothing: each node keeps a box
// — as wide as its name, as tall as its circle and its name — and no two
// boxes meet, on the graphs the API can answer at their largest.
//
// This file runs in node, not in jsdom: there `d3-timer` keeps time with
// `setTimeout` alone, and the clock of the test sees every callback — in
// jsdom it would hold the frame of the window from before the clock was
// faked, and nothing of it could be seen. The test of it comes first in
// the file: the clock of `d3-timer` is the state of its module, and it is
// only before any other layout that a timer started here would show.

import { afterEach, describe, expect, it, vi } from 'vitest';
import type { components } from '../api/schema';
import { BIG, DENSE, noteId } from './fixtures';
import {
  islandOf,
  islandsGraph,
  neighborsGraph,
  notesGraph,
  searchGraph,
  type Graph,
  type IslandsOut,
  type NodeKind,
} from './graph';
import {
  CLIP,
  clear,
  gaps,
  HEIGHT,
  labelSpot,
  labelled,
  layout,
  parts,
  radius,
  RATIO,
  shield,
  STRETCH,
  textWidth,
  THREAD_BASE,
  WIDEST,
  WIDTH,
  type Box,
  type Named,
  type PlacedLink,
  type PlacedNode,
} from './layout';

const NOW = Date.parse('2026-11-30T12:00:00Z');
/** The error of a position rounded to a decimal. */
const EPS = 0.051;

/** How far a node sits from the middle of ITS box, the way a band measures it: the ellipse before it is stretched. */
function fromTheMiddle(laid: ReturnType<typeof layout>, node: { x: number; y: number }): number {
  return Math.hypot((node.x - laid.box.width / 2) / STRETCH, node.y - laid.box.height / 2);
}

/** A node as the map draws it: its kind, its radius, where it is. */
interface Circle {
  id: string;
  kind: NodeKind;
  x: number;
  y: number;
  r: number;
}

/**
 * The graphs the API can answer at its largest: the islands, a search of
 * forty hits of ten tags, a walk of three depths of forty steps.
 */
function largest(): [string, Graph][] {
  const steps = [];
  for (let depth = 1; depth <= 3; depth++) {
    for (let at = 0; at < 40; at++) {
      steps.push({
        depth,
        entity: `E${depth}-${at}`,
        // each depth leaves the one before: the centre, then its first ring
        from: depth === 1 ? 'Centre' : `E${depth - 1}-0`,
        rel: 'r',
        direction: '->',
        note_id: at % 3 === 0 ? noteId(8) : undefined,
        title: at % 3 === 0 ? 'Gaia leads the Orione project' : undefined,
      });
    }
  }
  const focus = neighborsGraph(
    {
      entity: 'Centre',
      depth: 3,
      steps,
      more: [
        { depth: 1, omitted: 17 },
        { depth: 2, omitted: 9 },
        { depth: 3, omitted: 4 },
      ],
    },
    undefined,
    NOW,
  );
  const note = (at: number): components['schemas']['NoteOut'] => ({
    ...BIG.search.hits[0]!.note,
    id: noteId(300 + at),
    tags: Array.from({ length: 10 }, (_, k) => `tag-${String((at * 7 + k * 3) % 120).padStart(3, '0')}`),
  });
  const search = searchGraph(
    { query: 'x', hits: Array.from({ length: 40 }, (_, at) => ({ kind: 'note', cell: 'studio', score: 1, note: note(at) })) },
    NOW,
  );
  return [
    ['the islands', islandsGraph(BIG.islands)],
    ['a search of forty hits of ten tags', search],
    ['a walk of three depths of forty', focus],
  ];
}

/**
 * An island opened with eight notes around it: the memory of eight notes
 * a reviewer looked at in a browser, where the names sat on the circles.
 */
function eight(): Graph {
  const notes = [...BIG.notes.notes, ...BIG.search.hits.map((hit) => hit.note), BIG.timeline.notes[1]!].map((note) => ({
    ...note,
    tags: ['orione'],
  }));
  expect(nodesOf(notes)).toBe(8);
  return notesGraph({ kind: 'tag', key: 'orione' }, { notes, next_cursor: null }, NOW);
}
/** How many different notes a list holds. */
const nodesOf = (notes: { id: string }[]): number => new Set(notes.map((note) => note.id)).size;

/** The names of the seven types on an island, as the page says them (`typeGroup`). */
const TYPE_NAMES = {
  it: { fact: 'Fatti', note: 'Note', preference: 'Preferenze', person: 'Persone', place: 'Luoghi', project: 'Progetti', event: 'Eventi' },
  en: { fact: 'Facts', note: 'Notes', preference: 'Preferences', person: 'People', place: 'Places', project: 'Projects', event: 'Events' },
} as const;

/**
 * The islands as the PAGE hands them to the layout: an island by type
 * named by its type in the language in use, and every island carrying its
 * count on a second line (`Map`, `typeGroup` and `tCount`). The layout
 * measures these very strings, and «6 note» is wider than `6` — the graph
 * without them is another graph.
 */
function worded(islands: IslandsOut, lang: keyof typeof TYPE_NAMES = 'it'): Graph {
  const built = islandsGraph(islands);
  return {
    nodes: built.nodes.map((node) => {
      const island = islandOf(node.id)!;
      return {
        ...node,
        ...(island.kind === 'type' ? { label: TYPE_NAMES[lang][island.key as keyof (typeof TYPE_NAMES)['it']] } : {}),
        caption: lang === 'it' ? `${node.count} ${node.count === 1 ? 'nota' : 'note'}` : `${node.count} ${node.count === 1 ? 'note' : 'notes'}`,
      };
    }),
    links: built.links,
  };
}

/**
 * A walk too big for the largest box: three depths of forty steps, every
 * entity a name of the widest letters — what the walls cannot give room
 * to, and the view gives up zooming out of.
 */
function tooBig(): Graph {
  const steps = [];
  for (let depth = 1; depth <= 3; depth++) {
    for (let at = 0; at < 40; at++) {
      steps.push({
        depth,
        entity: `${'mw'.repeat(10)} ${at}`,
        from: depth === 1 ? 'Gaia' : `${'mw'.repeat(10)} 0`,
        rel: 'knows',
        direction: '->',
      });
    }
  }
  return neighborsGraph({ entity: 'Gaia', depth: 3, steps }, undefined, NOW);
}

/** Every graph the boxes are checked on: the three biggest, the eight-note one, the dense islands, and the small ones. */
function every(): [string, Graph][] {
  const graphs: [string, Graph][] = [
    ['an island opened with eight notes', eight()],
    ['the islands of a small, dense memory', islandsGraph(DENSE)],
    ['the islands of a small, dense memory as the page words them, in Italian', worded(DENSE)],
    ['the islands of a small, dense memory as the page words them, in English', worded(DENSE, 'en')],
    ['an island opened', notesGraph({ kind: 'tag', key: 'orione' }, BIG.notes, NOW)],
    ['a focus', neighborsGraph(BIG.neighbors, undefined, NOW)],
    ['a type island opened', notesGraph({ kind: 'type', key: 'fact' }, BIG.notes, NOW)],
  ];
  return [...largest(), ...graphs];
}

/** The graphs of the labels: the three biggest, the eight-note one, and the dense islands. */
function crowded(): [string, Graph][] {
  const graphs: [string, Graph][] = [
    ['an island opened with eight notes', eight()],
    ['the islands of a small, dense memory', islandsGraph(DENSE)],
    ['the islands of a small, dense memory as the page words them, in Italian', worded(DENSE)],
    ['the islands of a small, dense memory as the page words them, in English', worded(DENSE, 'en')],
  ];
  return [...largest(), ...graphs];
}

const circles = (graph: Graph): Circle[] =>
  layout(graph).nodes.map(({ node, x, y, r }) => ({ id: node.id, kind: node.kind, x, y, r }));

/** Whether two boxes meet — a shared edge is not meeting. */
const meet = (a: Box, b: Box): boolean => a.x1 < b.x2 && b.x1 < a.x2 && a.y1 < b.y2 && b.y1 < a.y2;

/** Whether a circle meets a box. */
const touches = (circle: { x: number; y: number; r: number }, box: Box): boolean => {
  const near = Math.hypot(Math.max(box.x1 - circle.x, 0, circle.x - box.x2), Math.max(box.y1 - circle.y, 0, circle.y - box.y2));
  return near < circle.r;
};

/** The margin the view leaves around what it holds: 6 % of its larger side at least, 12 units at least. */
function margin(view: { width: number }): number {
  return Math.max(12, 0.06 * view.width);
}

describe('the layout of the map', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('nothing is left running: no timer, no frame, no callback after it returned', async () => {
    vi.useFakeTimers();
    // the two ways d3-timer keeps time where there is no window: neither may be asked
    const timeouts = vi.spyOn(globalThis, 'setTimeout');
    const intervals = vi.spyOn(globalThis, 'setInterval');

    for (const [, graph] of largest()) layout(graph);

    expect(timeouts).not.toHaveBeenCalled();
    expect(intervals).not.toHaveBeenCalled();
    // and no timer of any kind is pending — an immediate included
    expect(vi.getTimerCount()).toBe(0);
    // a minute later nothing wakes: nothing was told to
    await vi.advanceTimersByTimeAsync(60_000);
    expect(timeouts).not.toHaveBeenCalled();
    expect(intervals).not.toHaveBeenCalled();
    expect(vi.getTimerCount()).toBe(0);
  });

  it('the same graph gives the same positions, and a node is never outside its box', () => {
    for (const [, graph] of every()) {
      const first = layout(graph);
      expect(layout(graph)).toEqual(first);

      expect(first.nodes).toHaveLength(graph.nodes.length);
      const { width, height } = first.box;
      for (const { node, x, y } of first.nodes) {
        expect(Number.isFinite(x) && Number.isFinite(y), node.id).toBe(true);
        expect(x, node.id).toBeGreaterThanOrEqual(radius(node));
        expect(x, node.id).toBeLessThanOrEqual(width - radius(node));
        expect(y, node.id).toBeGreaterThanOrEqual(radius(node));
        expect(y, node.id).toBeLessThanOrEqual(height - radius(node));
      }
      // every link joins two nodes that are drawn
      const ids = new Set(first.nodes.map(({ node }) => node.id));
      for (const link of first.links) {
        expect(ids.has(link.from) && ids.has(link.to)).toBe(true);
      }
    }
  });

  it('a focus has its centre at the middle and each depth in a band of its own around it', () => {
    const laid = layout(neighborsGraph(BIG.neighbors, undefined, NOW));
    const { nodes } = laid;
    const centre = nodes.find(({ node }) => node.depth === 0)!;
    expect([centre.x, centre.y]).toEqual([laid.box.width / 2, laid.box.height / 2]);

    // the first step is nearer than the second, for every node
    const first = nodes.filter(({ node }) => node.depth === 1).map((spot) => fromTheMiddle(laid, spot));
    const second = nodes.filter(({ node }) => node.depth === 2).map((spot) => fromTheMiddle(laid, spot));
    expect(Math.max(...first)).toBeLessThan(Math.min(...second));
    // and the «+17» floats with its own depth
    const more = nodes.find(({ node }) => node.kind === 'more')!;
    expect(fromTheMiddle(laid, more)).toBeGreaterThan(0);
    expect(fromTheMiddle(laid, more)).toBeLessThanOrEqual(Math.max(...first));
  });

  it('the wall answers while the layout is found: nothing rests on it, on the three biggest graphs', () => {
    for (const [name, graph] of largest()) {
      const laid = layout(graph);
      const drawn = circles(graph);
      expect(drawn.length).toBeGreaterThanOrEqual(28);
      for (const { id, x, y, r } of drawn) {
        // the walls leave room for the name below: nobody reaches them
        expect(x, `${name}: ${id} against the left wall`).toBeGreaterThan(r + 4);
        expect(x, `${name}: ${id} against the right wall`).toBeLessThan(laid.box.width - r - 4);
        expect(y, `${name}: ${id} against the top wall`).toBeGreaterThan(r + 12);
        expect(y, `${name}: ${id} against the bottom wall`).toBeLessThan(laid.box.height - r - 16);
      }
    }
  });

  it('no two circles overlap by more than half the smaller one, on the three biggest graphs', () => {
    for (const [name, graph] of largest()) {
      const drawn = circles(graph);
      for (const [at, a] of drawn.entries()) {
        for (const b of drawn.slice(at + 1)) {
          const overlap = a.r + b.r - Math.hypot(a.x - b.x, a.y - b.y);
          // the positions are rounded to a decimal: a fifth of a pixel is the rounding
          expect(overlap, `${name}: ${a.id} over ${b.id}`).toBeLessThanOrEqual(0.5 * Math.min(a.r, b.r) + 0.2);
        }
      }
    }
  });

  it('nothing is nothing', () => {
    const empty: Graph = { nodes: [], links: [] };
    expect(layout(empty)).toEqual({
      nodes: [],
      links: [],
      box: { width: WIDTH, height: HEIGHT },
      bounds: { x1: WIDTH / 2, y1: HEIGHT / 2, x2: WIDTH / 2, y2: HEIGHT / 2 },
      view: { x: 0, y: 0, width: WIDTH, height: HEIGHT },
    });
  });
});

describe('the box and the view of the map', () => {
  it('the box grows with what is drawn — never below the box of today, never above its cap — and keeps the ratio of the page', () => {
    // a small graph keeps the box of today
    const small = layout(notesGraph({ kind: 'tag', key: 'orione' }, BIG.notes, NOW));
    expect(small.box).toEqual({ width: WIDTH, height: HEIGHT });
    expect([WIDTH, HEIGHT]).toEqual([660, 440]);

    // the biggest graphs ask for more, and are capped
    for (const [name, graph] of largest()) {
      const { box } = layout(graph);
      expect(box.width, name).toBeGreaterThan(WIDTH);
      expect(box.width, name).toBeLessThanOrEqual(WIDEST);
      expect(box.width / box.height, name).toBeCloseTo(RATIO, 9);
    }
    expect(layout(tooBig()).box.width).toBe(WIDEST);
    // and the islands of a small, dense memory ask for less than the cap: what could not be parted there is not the cap's doing
    expect(layout(islandsGraph(DENSE)).box.width).toBeGreaterThan(WIDTH);
    expect(layout(islandsGraph(DENSE)).box.width).toBeLessThan(WIDEST);
  });

  it('a small graph gets a view smaller than the box, that holds every node with its label and the margin', () => {
    const laid = layout(notesGraph({ kind: 'tag', key: 'orione' }, BIG.notes, NOW));
    expect(laid.view.width).toBeLessThan(laid.box.width);
    for (const { node, box } of laid.nodes) {
      const m = margin(laid.view);
      expect(box.x1, node.id).toBeGreaterThanOrEqual(laid.view.x + m - EPS);
      expect(box.x2, node.id).toBeLessThanOrEqual(laid.view.x + laid.view.width - m + EPS);
      expect(box.y1, node.id).toBeGreaterThanOrEqual(laid.view.y + m - EPS);
      expect(box.y2, node.id).toBeLessThanOrEqual(laid.view.y + laid.view.height - m + EPS);
    }
    // and it is not a wall: one node and a few around it stay a drawing — the view keeps an extent of its own
    const alone = layout({ nodes: [{ id: 'Gaia', label: 'Gaia', kind: 'center', depth: 0 }], links: [] });
    expect(alone.view.width).toBeGreaterThanOrEqual(480);
    expect(alone.view.height).toBeGreaterThanOrEqual(320);
  });

  it('the view keeps the ratio of the page, stays inside the box, and holds every box with the margin — on every graph', () => {
    const graphs: [string, Graph][] = [['a walk too big for the largest box', tooBig()]];
    for (const [name, graph] of [...every(), ...graphs]) {
      const laid = layout(graph);
      const { view, box } = laid;
      expect(view.width / view.height, name).toBeCloseTo(RATIO, 9);
      expect(view.x, name).toBeGreaterThanOrEqual(0);
      expect(view.y, name).toBeGreaterThanOrEqual(0);
      expect(view.x + view.width, name).toBeLessThanOrEqual(box.width + EPS);
      expect(view.y + view.height, name).toBeLessThanOrEqual(box.height + EPS);
      // the view is the smallest box of that ratio around what is drawn and its margin: one unit narrower would not hold it
      expect(view.width, name).toBeGreaterThanOrEqual(holds(laid, view.width) - EPS);
      if (view.width < box.width - 1) expect(view.width - 1, name).toBeLessThan(holds(laid, view.width - 1));
      const m = margin(view);
      for (const { node, box: kept } of laid.nodes) {
        expect(kept.x1, `${name}: ${node.id} left`).toBeGreaterThanOrEqual(view.x + m - EPS);
        expect(kept.x2, `${name}: ${node.id} right`).toBeLessThanOrEqual(view.x + view.width - m + EPS);
        expect(kept.y1, `${name}: ${node.id} top`).toBeGreaterThanOrEqual(view.y + m - EPS);
        expect(kept.y2, `${name}: ${node.id} bottom`).toBeLessThanOrEqual(view.y + view.height - m + EPS);
      }
    }
  });

  it('the biggest graphs get the whole box: what does not fit is not zoomed out of', () => {
    const { view, box } = layout(tooBig());
    expect(box.width).toBe(WIDEST);
    expect(view).toEqual({ x: 0, y: 0, width: box.width, height: box.height });
  });

  it('the radius of an island follows its count, between a least and a most: the island with more notes is never the smaller', () => {
    const { nodes } = layout(islandsGraph(BIG.islands));
    const islands = nodes.filter(({ node }) => node.kind === 'island');
    expect(islands).toHaveLength(BIG.islands.by_type.length + 24);
    // the largest is the most, the least is near the least
    const most = islands.reduce((a, b) => ((a.node.count ?? 0) > (b.node.count ?? 0) ? a : b));
    const least = islands.reduce((a, b) => ((a.node.count ?? 0) < (b.node.count ?? 0) ? a : b));
    expect(most.r).toBeCloseTo(34, 6);
    // the least of those drawn is the last of the twenty-four tags the app asks for
    expect(least.node.count).toBe(42);
    expect(least.r).toBeGreaterThan(13);
    expect(least.r).toBeLessThan(14);
    for (const a of islands) {
      for (const b of islands) {
        if (a === b) continue;
        if ((a.node.count ?? 0) > (b.node.count ?? 0)) expect(a.r, `${a.node.id} / ${b.node.id}`).toBeGreaterThan(b.r);
      }
    }
    // the growth follows the square root of the count's share of the largest: the share of the way from the least to the most
    const grown = (spot: (typeof islands)[number]): number => (spot.r - 9) / (34 - 9);
    expect(grown(most)).toBeCloseTo(1, 9);
    for (const a of islands) {
      for (const b of islands) {
        expect(grown(a) / grown(b), `${a.node.id} / ${b.node.id}`).toBeCloseTo(Math.sqrt((a.node.count ?? 1) / (b.node.count ?? 1)), 9);
      }
    }
    // an island alone — the default of the function — is the largest; a node that is no island keeps its size by kind and depth
    expect(radius(most.node)).toBeCloseTo(34, 6);
    expect(radius({ id: 'x', label: 'x', kind: 'center', depth: 0 })).toBe(22);
    expect(radius({ id: 'x', label: 'x', kind: 'entity', depth: 2 })).toBe(8);
  });
});

/**
 * The least width a view of the page's ratio needs to hold what is drawn with its margin — the margin a view of `width` has: 6 % of it at least, 12 at least —, above the view's own floor.
 */
function holds(laid: ReturnType<typeof layout>, width: number): number {
  const m = margin({ width });
  return Math.max(480, laid.bounds.x2 - laid.bounds.x1 + 2 * m, (laid.bounds.y2 - laid.bounds.y1 + 2 * m) * RATIO);
}

describe('the labels of the map', () => {
  it('no two labels meet, no label meets a circle but its own, and no box leaves the view — on the three biggest graphs, the eight-note one and the dense islands', () => {
    for (const [name, graph] of crowded()) {
      const laid = layout(graph);
      expect(laid.nodes.length).toBeGreaterThanOrEqual(9);
      const { view } = laid;
      const m = margin(view);
      for (const [at, a] of laid.nodes.entries()) {
        // its label is outside its circle, never inside — under it, or moved from a thread: above it, beside it —
        // and, under it, inside its box (a label that moved stands outside the box: `label` is where it is drawn)
        expect(outside(a), `${name}: ${a.node.id} (${a.side})`).toBe(true);
        if (a.side === 'below') {
          expect(a.label.y1 - a.box.y1).toBeGreaterThanOrEqual(-1e-9);
          expect(a.label.x1 - a.box.x1).toBeGreaterThanOrEqual(-1e-9);
          expect(a.box.x2 - a.label.x2).toBeGreaterThanOrEqual(-1e-9);
          expect(a.box.y2 - a.label.y2).toBeGreaterThanOrEqual(-1e-9);
        }
        // inside the view, with the margin: the box, and the label wherever it is
        for (const kept of [a.box, a.label]) {
          expect(kept.x1, `${name}: ${a.node.id}`).toBeGreaterThanOrEqual(view.x + m - EPS);
          expect(kept.x2, `${name}: ${a.node.id}`).toBeLessThanOrEqual(view.x + view.width - m + EPS);
          expect(kept.y1, `${name}: ${a.node.id}`).toBeGreaterThanOrEqual(view.y + m - EPS);
          expect(kept.y2, `${name}: ${a.node.id}`).toBeLessThanOrEqual(view.y + view.height - m + EPS);
        }
        for (const b of laid.nodes.slice(at + 1)) {
          expect(meet(a.label, b.label), `${name}: ${a.node.id} over ${b.node.id}`).toBe(false);
          expect(meet(a.box, b.box), `${name}: the box of ${a.node.id} over the box of ${b.node.id}`).toBe(false);
          expect(touches({ ...b, r: b.half }, a.label), `${name}: the circle of ${b.node.id} over the label of ${a.node.id}`).toBe(false);
          expect(touches({ ...a, r: a.half }, b.label), `${name}: the circle of ${a.node.id} over the label of ${b.node.id}`).toBe(false);
        }
      }
    }
  });

  it('on the islands of a small, dense memory — twenty-four tags, the seven types, twenty-six bridges — the boxes are parted: no two labels meet, and no label meets a circle but its own', () => {
    for (const [name, graph] of [
      ['as the page words them, in Italian', worded(DENSE)],
      ['as the page words them, in English', worded(DENSE, 'en')],
      ['as the graph builds them', islandsGraph(DENSE)],
    ] as const) {
      const laid = layout(graph);
      expect(laid.nodes, name).toHaveLength(DENSE.by_type.length + DENSE.by_tag.length);
      expect(laid.links, name).toHaveLength(DENSE.bridges.length);
      for (const [at, a] of laid.nodes.entries()) {
        for (const b of laid.nodes.slice(at + 1)) {
          expect(meet(a.label, b.label), `${name}: ${a.node.id} over ${b.node.id}`).toBe(false);
          expect(meet(a.box, b.box), `${name}: the box of ${a.node.id} over the box of ${b.node.id}`).toBe(false);
          expect(touches({ ...b, r: b.half }, a.label), `${name}: the circle of ${b.node.id} over the label of ${a.node.id}`).toBe(false);
          expect(touches({ ...a, r: a.half }, b.label), `${name}: the circle of ${a.node.id} over the label of ${b.node.id}`).toBe(false);
        }
      }
    }
  });

  it('the width of a text is estimated, never measured: by its graphemes and their class, with a safety factor', () => {
    // the figures are in em of the size asked — the advances of SF Pro semi-bold, by class — and 1.08 over all
    const em = (text: string): number => textWidth(text, 12) / 12;
    expect(em('mmmmmmmmmm')).toBeCloseTo(0.92 * 10 * 1.08, 6);
    expect(em('wwwwwwwwww')).toBeCloseTo(0.83 * 10 * 1.08, 6);
    expect(em('WWWWWWWWWW')).toBeCloseTo(10 * 1.08, 6);
    expect(em('aaaaaaaaaa')).toBeCloseTo(0.63 * 10 * 1.08, 6);
    expect(em('dddddddddd')).toBeCloseTo(0.68 * 10 * 1.08, 6);
    expect(em('1111111111')).toBeCloseTo(0.68 * 10 * 1.08, 6);
    expect(em('GGGGGGGGGG')).toBeCloseTo(0.79 * 10 * 1.08, 6);
    expect(em('AAAAAAAAAA')).toBeCloseTo(0.74 * 10 * 1.08, 6);
    expect(em('EEEEEEEEEE')).toBeCloseTo(0.66 * 10 * 1.08, 6);
    expect(em('tttttttttt')).toBeCloseTo(0.4 * 10 * 1.08, 6);
    expect(em('rrrrrrrrrr')).toBeCloseTo(0.42 * 10 * 1.08, 6);
    expect(em('iiiiiiiiii')).toBeCloseTo(0.31 * 10 * 1.08, 6);
    expect(em('          ')).toBeCloseTo(0.28 * 10 * 1.08, 6);
    expect(em('----------')).toBeCloseTo(0.49 * 10 * 1.08, 6);
    expect(em('東京都')).toBeCloseTo(3 * 1.08, 6);
    expect(em('…')).toBeCloseTo(1.08, 9);
    // a combining mark adds nothing: an e with an acute accent is as wide as an e, typed either way
    expect(em('e\u0301')).toBeCloseTo(em('e'), 9);
    expect(em('é')).toBeCloseTo(em('e'), 9);
    expect(em('È')).toBeCloseTo(em('E'), 9);
    expect(em('👍🏽')).toBeGreaterThan(1);
    expect(em('👍🏽👍🏽👍🏽')).toBeCloseTo(3 * em('👍🏽'), 9);
    // an empty text is nothing, and the size scales it
    expect(textWidth('', 12)).toBe(0);
    expect(textWidth('Claudio', 11)).toBeCloseTo((textWidth('Claudio', 12) * 11) / 12, 9);

    // never under the real width in the common cases. The font the page draws with on a Mac, SF Pro, read in the
    // browser at 12 px — semi-bold, the weight of an island's name (the eye found «tè» 4 % over the first table):
    const semibold: Record<string, number> = { treni: 2.293, tè: 0.988, caffè: 2.534, Progetti: 3.982, Orione: 3.288, Persona: 4.023, Milano: 3.253, Claudio: 3.731, 'green tea': 4.662, Fatti: 2.235 };
    for (const [name, real] of Object.entries(semibold)) {
      expect(em(name), name).toBeGreaterThanOrEqual(real);
      // and never by a fifth: the classes are the font's own letters, the factor is the only slack
      expect(em(name) / real, name).toBeLessThan(1.2);
    }
    // Helvetica, narrower, for these names (in em)
    const helvetica: Record<string, number> = { Milan: 2.389, Orione: 3.001, 'SPRINT 12': 5.057, Claudio: 3.39, 'The Orione project starts in March': 15.116 };
    for (const [name, real] of Object.entries(helvetica)) {
      expect(em(name), name).toBeGreaterThanOrEqual(real);
    }
  });

  it('the count a bridge carries is written on its thread where no ink is, beside it when the thread is taken, at the middle when everywhere is', () => {
    // a thread from top to bottom, a node on its middle: the count is written at the first place off it
    const thread = { x1: 0, y1: 0, x2: 0, y2: 200 };
    const spot = labelSpot(thread, '38', [{ x1: -10, y1: 90, x2: 10, y2: 110 }]);
    expect(spot.x).toBe(0);
    expect(spot.y + THREAD_BASE).toBe(84);
    // the thread taken from end to end by something two units wide: the count goes beside its middle, its near edge three units off
    const beside = labelSpot(thread, '38', [{ x1: -2, y1: 0, x2: 2, y2: 200 }]);
    expect(beside.y).toBe(100 - THREAD_BASE);
    expect(Math.abs(beside.x)).toBeCloseTo(textWidth('38', 11) / 2 + 1 + 3, 1);
    // and everything around it taken: the middle, over what is there
    const everywhere = labelSpot(thread, '38', [{ x1: -30, y1: 0, x2: 30, y2: 200 }]);
    expect(everywhere).toEqual({ x: 0, y: 100 - THREAD_BASE });
    // and nothing under it: the middle too
    expect(labelSpot(thread, '38', [])).toEqual({ x: 0, y: 100 - THREAD_BASE });
  });

  it('a count moves along its own thread from a thread of another bridge: the first place none is cut at — and, hemmed in, where the fewest are', () => {
    // a thread from top to bottom, and another crossing it at its middle
    const thread = { x1: 0, y1: 0, x2: 0, y2: 200 };
    const across = (y: number): Line => ({ x1: -100, y1: y, x2: 100, y2: y });
    // alone, its middle
    expect(labelSpot(thread, '38', [])).toEqual({ x: 0, y: 100 - THREAD_BASE });
    // crossed there — the other thread two units under the count, inside its margin: the first place after the middle that it is not cut at, 0.42 of the way down
    expect(labelSpot(thread, '38', [], [across(98)])).toEqual({ x: 0, y: 84 - THREAD_BASE });
    // a thread that only comes near — forty units below the middle — is no reason to move
    expect(labelSpot(thread, '38', [], [across(140)])).toEqual({ x: 0, y: 100 - THREAD_BASE });
    // every place met — a thread every four units, from side to side, none on the edge of a box: as many cut at each, so the middle, over no ink, and the threads are cut around it
    const everywhere = Array.from({ length: 51 }, (_, k) => across(k * 4 + 1));
    expect(labelSpot(thread, '38', [], everywhere)).toEqual({ x: 0, y: 100 - THREAD_BASE });
    // hemmed in, where they are cut the least — a thread the whole length of ours on either side, ten and a half units off: two would be cut on the thread, one beside it
    const flanks = [{ x1: -10.5, y1: 0, x2: -10.5, y2: 200 }, { x1: 10.5, y1: 0, x2: 10.5, y2: 200 }];
    const beside = labelSpot(thread, '38', [], flanks);
    expect(beside.y).toBe(100 - THREAD_BASE);
    expect(Math.abs(beside.x)).toBeCloseTo(textWidth('38', 11) / 2 + 1 + 3, 1);
    // a thread that passes clear of every place is no thread: the middle
    expect(labelSpot(thread, '38', [], [{ x1: 60, y1: 0, x2: 60, y2: 200 }])).toEqual({ x: 0, y: 100 - THREAD_BASE });
    // and ink comes first: a name under the middle sends the count to the next place over nothing — met by a thread or not
    const named = [{ x1: -10, y1: 84, x2: 10, y2: 100 }];
    expect(labelSpot(thread, '38', named)).toEqual({ x: 0, y: 84 - THREAD_BASE });
    expect(labelSpot(thread, '38', named, everywhere)).toEqual({ x: 0, y: 84 - THREAD_BASE });
  });

  it('on the islands, every count a bridge carries is written over no ink, and on — or a hair beside — its own thread', () => {
    const laid = layout(islandsGraph(BIG.islands));
    const bridges = laid.links.filter((link) => link.label !== undefined);
    expect(bridges).toHaveLength(4);
    // what a node draws: its shape and its written name
    const ink = laid.nodes.flatMap(({ node, x, y, half, label }) => [
      { node, x1: x - half, y1: y - half, x2: x + half, y2: y + half },
      { node, x1: label.x1, y1: label.y1, x2: label.x2, y2: label.y2 },
    ]);
    for (const { label, x1, y1, x2, y2 } of bridges) {
      const half = textWidth(label!.text, 11) / 2 + 1;
      const written: Box = { x1: label!.x - half, y1: label!.y - 9, x2: label!.x + half, y2: label!.y + 3 };
      for (const box of ink) {
        expect(meet(written, box), `${label!.text} over ${box.node.id}`).toBe(false);
      }
      // on its thread, or a hair beside it: the distance of its point from the line
      const off = ((label!.y + THREAD_BASE - y1) * (x2 - x1) - (label!.x - x1) * (y2 - y1)) / Math.hypot(x2 - x1, y2 - y1);
      const near = Math.abs(off) < 0.08 ? 0 : Math.abs(Math.abs(off) - (half + 3));
      expect(near, `${label!.text}: ${off.toFixed(1)} off its thread`).toBeLessThan(0.08);
    }
  });

  it('every count a bridge carries is written over no other count — two counts never share a place, on the islands large and dense', () => {
    for (const [name, islands, lang] of [
      ['the islands, as the page words them in English', BIG.islands, 'en'],
      ['the islands of a small, dense memory, as the page words them in Italian', DENSE, 'it'],
      ['the islands of a small, dense memory, as the page words them in English', DENSE, 'en'],
    ] as const) {
      const laid = layout(worded(islands, lang));
      expect(laid.links.length).toBeGreaterThan(1);
      const written = laid.links.flatMap(({ label }) =>
        label === undefined
          ? []
          : [
              {
                text: label.text,
                box: { x1: label.x - textWidth(label.text, 11) / 2 - 1, y1: label.y - 9, x2: label.x + textWidth(label.text, 11) / 2 + 1, y2: label.y + 3 },
              },
            ],
      );
      for (const [at, a] of written.entries()) {
        for (const b of written.slice(at + 1)) {
          expect(meet(a.box, b.box), `${name}: ${a.text} over ${b.text}`).toBe(false);
        }
      }
    }
  });

  it('a name is cut to the eye as the map always cut it, and the box is as wide as what is shown', () => {
    const laid = layout({
      nodes: [
        { id: 'Gaia', label: 'x'.repeat(400), kind: 'center', depth: 0 },
        { id: 'far', label: 'y'.repeat(400), kind: 'entity', depth: 1 },
      ],
      links: [],
    });
    const [centre, far] = laid.nodes;
    // the centre shows 24 graphemes, an entity one step out 20: the first ones and the mark of the rest
    expect(centre?.name).toBe(`${'x'.repeat(23)}…`);
    expect(far?.name).toBe(`${'y'.repeat(19)}…`);
    // and the box is bounded by that, never by the ten thousand characters
    expect(centre!.box.x2 - centre!.box.x1).toBeLessThan(400);
    expect(far!.box.x2 - far!.box.x1).toBeLessThan(centre!.box.x2 - centre!.box.x1);
  });
});

/** A segment of the map: a thread, or a part of one. */
interface Line {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

interface Point {
  x: number;
  y: number;
}

/** The turn of `a b c`: on which side of the line `a b` the point `c` lies — zero when the three are on a line. */
const turn = (a: Point, b: Point, c: Point): number => (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);

/** Whether `p` lies on the segment `a b`, the three being on a line. */
const between = (a: Point, b: Point, p: Point): boolean =>
  Math.min(a.x, b.x) - 1e-7 <= p.x &&
  p.x <= Math.max(a.x, b.x) + 1e-7 &&
  Math.min(a.y, b.y) - 1e-7 <= p.y &&
  p.y <= Math.max(a.y, b.y) + 1e-7;

/** Whether two segments meet — an end on the other counts, as a shared stretch does. */
function hit(a: Point, b: Point, c: Point, d: Point): boolean {
  const t1 = turn(a, b, c);
  const t2 = turn(a, b, d);
  const t3 = turn(c, d, a);
  const t4 = turn(c, d, b);
  if (((t1 > 0 && t2 < 0) || (t1 < 0 && t2 > 0)) && ((t3 > 0 && t4 < 0) || (t3 < 0 && t4 > 0))) return true;
  return (
    (Math.abs(t1) <= 1e-7 && between(a, b, c)) ||
    (Math.abs(t2) <= 1e-7 && between(a, b, d)) ||
    (Math.abs(t3) <= 1e-7 && between(c, d, a)) ||
    (Math.abs(t4) <= 1e-7 && between(c, d, b))
  );
}

/** How far two segments are that do not meet. */
function apart(a: Point, b: Point, c: Point, d: Point): number {
  const toSegment = (p: Point, u: Point, v: Point): number => {
    const along = (v.x - u.x) ** 2 + (v.y - u.y) ** 2;
    if (along === 0) return Math.hypot(p.x - u.x, p.y - u.y);
    const share = Math.max(0, Math.min(1, ((p.x - u.x) * (v.x - u.x) + (p.y - u.y) * (v.y - u.y)) / along));
    return Math.hypot(p.x - (u.x + (v.x - u.x) * share), p.y - (u.y + (v.y - u.y) * share));
  };
  return Math.min(toSegment(a, c, d), toSegment(b, c, d), toSegment(c, a, b), toSegment(d, a, b));
}

/**
 * Whether a segment meets a box, its edges included — asked another way
 * than the layout asks it (there: the shares of the thread that the sides
 * of the box leave): an end inside, or one of the four sides met.
 */
function crosses(line: Line, box: Box): boolean {
  const a = { x: line.x1, y: line.y1 };
  const b = { x: line.x2, y: line.y2 };
  const inside = (p: Point): boolean => p.x >= box.x1 && p.x <= box.x2 && p.y >= box.y1 && p.y <= box.y2;
  if (inside(a) || inside(b)) return true;
  const corners = [
    { x: box.x1, y: box.y1 },
    { x: box.x2, y: box.y1 },
    { x: box.x2, y: box.y2 },
    { x: box.x1, y: box.y2 },
  ];
  return corners.some((corner, at) => hit(a, b, corner, corners[(at + 1) % 4]!));
}

/** How far a segment is from a box: nothing when it meets it, else the least of its distances from the four sides. */
function clearance(line: Line, box: Box): number {
  if (crosses(line, box)) return 0;
  const a = { x: line.x1, y: line.y1 };
  const b = { x: line.x2, y: line.y2 };
  const corners = [
    { x: box.x1, y: box.y1 },
    { x: box.x2, y: box.y1 },
    { x: box.x2, y: box.y2 },
    { x: box.x1, y: box.y2 },
  ];
  return Math.min(...corners.map((corner, at) => apart(a, b, corner, corners[(at + 1) % 4]!)));
}

/** Whether the label of a node is outside its shape, on the side the layout says — under it, above it, or beside it —, never inside. */
function outside(spot: PlacedNode): boolean {
  const { x, y, half, label, side, nameX } = spot;
  const centred = label.x1 <= x && x <= label.x2;
  const level = label.y1 <= y && y <= label.y2;
  switch (side) {
    case 'below':
      return label.y1 >= y + half && centred && nameX === 0;
    case 'above':
      return label.y2 <= y - half && centred && nameX === 0;
    case 'right':
      return label.x1 >= x + half && level && nameX >= half;
    case 'left':
      return label.x2 <= x - half && level && nameX <= -half;
  }
}

/** Segments with their figures cut to what a page writes: the arithmetic of a cut leaves a hair over the last digit. */
const tidy = (lines: Line[]): Line[] =>
  lines.map((line) => ({
    x1: Number(line.x1.toFixed(6)),
    y1: Number(line.y1.toFixed(6)),
    x2: Number(line.x2.toFixed(6)),
    y2: Number(line.y2.toFixed(6)),
  }));

/** The graphs a thread is drawn on: the fixtures at their largest and at their smallest, and the walk of one step. */
function threaded(): [string, Graph][] {
  return [
    ...every(),
    [
      'a focus of one step',
      neighborsGraph(
        {
          ...BIG.neighbors,
          depth: 1,
          steps: BIG.neighbors.steps.filter((step) => step.depth === 1),
          more: [{ depth: 1, omitted: 17 }],
        },
        undefined,
        NOW,
      ),
    ],
    ['a search of three hits', searchGraph(BIG.search, NOW)],
  ];
}

describe('no thread through a name', () => {
  /** The box the maps made on purpose are laid out in: the smallest there is. */
  const BOX = { width: WIDTH, height: HEIGHT };
  /** A node as the pass reads it, on a map made on purpose: a shape of 10, a name one line of 14 tall and 40 wide. */
  const named = (id: string, x: number, y: number, centre = false): Named => ({ id, x, y, centre, half: 10, wide: 20, lines: 14 });

  it('no thread — part by part — meets any label, on every graph the tests hold', () => {
    let moved = 0;
    let cut = 0;
    for (const [name, graph] of threaded()) {
      const laid = layout(graph);
      const through: string[] = [];
      for (const link of laid.links) {
        for (const part of parts(link, link.gaps)) {
          for (const { label, node } of laid.nodes) {
            if (crosses(part, label)) through.push(`${link.from} → ${link.to} over ${node.id}`);
          }
        }
      }
      expect(through.slice(0, 5), `${name}: ${through.length} threads through a label`).toEqual([]);
      moved += laid.nodes.filter((spot) => spot.side !== 'below').length;
      cut += laid.links.filter((link) => link.gaps !== undefined).length;
    }
    // and the graphs make the pass work: names moved, and threads were cut
    expect(moved).toBeGreaterThan(0);
    expect(cut).toBeGreaterThan(0);
  });

  it('the pass, by itself: a node whose neighbour lies under its name takes its label above it, the same gap from the shape — and the neighbour, that no thread crosses, stays', () => {
    const top = named('top', 330, 150);
    const bottom = named('bottom', 330, 290);
    const down = { x1: 330, y1: 150, x2: 330, y2: 290 };

    expect(clear([top, bottom], [down], BOX)).toEqual(
      new Map([
        ['top', { side: 'above', hemmed: false }],
        ['bottom', { side: 'below', hemmed: false }],
      ]),
    );
    // above the shape, the same gap from it as under it: the box of the name, and where the name is written
    expect(labelled(top, top.x, top.y, 'above')).toEqual({
      side: 'above',
      label: { x1: 310, y1: 123, x2: 350, y2: 137 },
      nameX: 0,
      nameY: -16,
    });
    expect(labelled(top, top.x, top.y, 'below').label).toEqual({ x1: 310, y1: 163, x2: 350, y2: 177 });
    // and beside it, on either side, the middle of the name at the centre of the shape, the same gap from it
    expect(labelled(top, top.x, top.y, 'right')).toEqual({
      side: 'right',
      label: { x1: 343, y1: 143, x2: 383, y2: 157 },
      nameX: 33,
      nameY: 4,
    });
    expect(labelled(top, top.x, top.y, 'left')).toEqual({
      side: 'left',
      label: { x1: 277, y1: 143, x2: 317, y2: 157 },
      nameX: -33,
      nameY: 4,
    });
  });

  it('the centre chooses first, then the nodes by their id — and a label that moved is had by the ones after it', () => {
    // four shapes in a row near the top wall — no label fits above them —, and two threads fall from the middle two.
    // One place is free for each of the two: right of the one, left of the other — the same place.
    const thin = (id: string, x: number, centre = false): Named => ({ id, x, y: 60, centre, half: 10, wide: 10, lines: 14 });
    const map = [thin('f', 262), thin('a', 285), thin('z', 330), thin('e', 365)];
    const threads = [
      { x1: 285, y1: 60, x2: 285, y2: 300 },
      { x1: 330, y1: 60, x2: 330, y2: 300 },
    ];

    // by id: a is asked first and takes the place; z finds it taken, and is hemmed in
    expect(clear(map, threads, BOX)).toEqual(
      new Map([
        ['a', { side: 'right', hemmed: false }],
        ['e', { side: 'below', hemmed: false }],
        ['f', { side: 'below', hemmed: false }],
        ['z', { side: 'below', hemmed: true }],
      ]),
    );
    // the centre is asked before every other, whatever its id
    const centred = map.map((node) => (node.id === 'z' ? { ...node, centre: true } : node));
    expect(clear(centred, threads, BOX)).toEqual(
      new Map([
        ['a', { side: 'below', hemmed: true }],
        ['e', { side: 'below', hemmed: false }],
        ['f', { side: 'below', hemmed: false }],
        ['z', { side: 'left', hemmed: false }],
      ]),
    );
  });

  it('a node hemmed in keeps the place its threads cross the least — under its shape — and no thread is drawn through it: each is cut at its label, and its parts are given', () => {
    // a hub with a thread on each of its four sides: every place is crossed
    const hub = named('hub', 330, 220, true);
    const north = named('north', 330, 100);
    const south = named('south', 330, 340);
    const east = named('east', 450, 220);
    const west = named('west', 210, 220);
    const to = (other: Named): Line => ({ x1: hub.x, y1: hub.y, x2: other.x, y2: other.y });
    const threads = [north, south, east, west].map(to);

    const cleared = clear([hub, north, south, east, west], threads, BOX);

    expect(cleared.get('hub')).toEqual({ side: 'below', hemmed: true });
    // the one whose own thread falls under its name has a clean place above, and takes it
    expect(cleared.get('north')).toEqual({ side: 'above', hemmed: false });
    for (const other of [south, east, west]) expect(cleared.get(other.id), other.id).toEqual({ side: 'below', hemmed: false });

    // the thread to the south stops CLIP units before the label, and starts again CLIP units after it
    const kept = labelled(hub, hub.x, hub.y, 'below').label;
    const cut = gaps(to(south), [kept]);
    expect(tidy(cut)).toEqual([{ x1: 330, y1: 231, x2: 330, y2: 249 }]);
    expect(tidy(parts(to(south), cut))).toEqual([
      { x1: 330, y1: 220, x2: 330, y2: 231 },
      { x1: 330, y1: 249, x2: 330, y2: 340 },
    ]);
    // what is left is the thread, a margin off the label
    for (const part of parts(to(south), cut)) expect(clearance(part, kept)).toBeGreaterThanOrEqual(CLIP);
    // a thread that misses the label is not cut, and is given whole
    expect(gaps(to(north), [kept])).toEqual([]);
    expect(parts(to(north))).toEqual([to(north)]);
    // two labels on one thread leave two gaps, and three parts
    const other = { x1: 310, y1: 300, x2: 350, y2: 314 };
    const both = gaps(to(south), [kept, other]);
    expect(tidy(both)).toEqual([
      { x1: 330, y1: 231, x2: 330, y2: 249 },
      { x1: 330, y1: 298, x2: 330, y2: 316 },
    ]);
    expect(tidy(parts(to(south), both))).toEqual([
      { x1: 330, y1: 220, x2: 330, y2: 231 },
      { x1: 330, y1: 249, x2: 330, y2: 298 },
      { x1: 330, y1: 316, x2: 330, y2: 340 },
    ]);
    // and a thread that begins inside a label has no first part
    const within = { x1: 330, y1: 236, x2: 330, y2: 340 };
    expect(tidy(parts(within, gaps(within, [kept])))).toEqual([{ x1: 330, y1: 249, x2: 330, y2: 340 }]);
  });

  it('through the layout: a label that moved is outside its shape with no thread through it, and a thread that is cut is given in parts — on its line, in its order, a margin off every label', () => {
    // the graph the eye looked at, where names sat under threads: names moved, and threads were cut
    const eightNotes = layout(eight());
    expect(eightNotes.nodes.filter((spot) => spot.side !== 'below').length).toBeGreaterThan(0);
    expect(eightNotes.links.filter((link) => link.gaps !== undefined).length).toBeGreaterThan(0);

    for (const [name, graph] of threaded()) {
      const laid = layout(graph);
      const at = new Map(laid.nodes.map((spot) => [spot.node.id, spot]));
      for (const link of laid.links) {
        const whole = { x1: link.x1, y1: link.y1, x2: link.x2, y2: link.y2 };
        // the thread is whole in its ends: the centre of a node to the centre of another
        expect([whole.x1, whole.y1, whole.x2, whole.y2], `${name}: ${link.from} → ${link.to}`).toEqual([
          at.get(link.from)!.x,
          at.get(link.from)!.y,
          at.get(link.to)!.x,
          at.get(link.to)!.y,
        ]);
        const length = Math.hypot(whole.x2 - whole.x1, whole.y2 - whole.y1);
        const drawn = parts(link, link.gaps);
        // the parts and the gaps, one after the other, are the thread
        const lost = (link.gaps ?? []).reduce((sum, gap) => sum + Math.hypot(gap.x2 - gap.x1, gap.y2 - gap.y1), 0);
        const kept = drawn.reduce((sum, part) => sum + Math.hypot(part.x2 - part.x1, part.y2 - part.y1), 0);
        // the ends of a gap are written to a decimal: a part and the hair of a unit it lost
        expect(Math.abs(kept + lost - length), `${name}: ${link.from} → ${link.to}`).toBeLessThan(0.2);
        let share = 0;
        for (const part of drawn) {
          const from = Number((((part.x1 - whole.x1) * (whole.x2 - whole.x1) + (part.y1 - whole.y1) * (whole.y2 - whole.y1)) / length ** 2).toFixed(4));
          const to = Number((((part.x2 - whole.x1) * (whole.x2 - whole.x1) + (part.y2 - whole.y1) * (whole.y2 - whole.y1)) / length ** 2).toFixed(4));
          // each part is on the thread, after the one before, from its first end to its last
          expect(from, `${name}: ${link.from} → ${link.to}`).toBeGreaterThanOrEqual(share);
          expect(to).toBeGreaterThan(from);
          expect(to).toBeLessThanOrEqual(1);
          share = to;
        }
      }
    }
  });

  it('no thread but its own meets the box of a count a bridge carries, on the islands large and dense — and a thread that does, whole, is cut', () => {
    for (const [name, islands, lang] of [
      ['the islands, as the page words them in English', BIG.islands, 'en'],
      ['the islands of a small, dense memory, as the page words them in Italian', DENSE, 'it'],
      ['the islands of a small, dense memory, as the page words them in English', DENSE, 'en'],
    ] as const) {
      const laid = layout(worded(islands, lang));
      expect(laid.links.length).toBeGreaterThan(1);
      // what each count covers where it is written: its text, from nine above its baseline to three under it
      const counts = laid.links.flatMap(({ label }, at) =>
        label === undefined
          ? []
          : [
              {
                at,
                text: label.text,
                box: { x1: label.x - textWidth(label.text, 11) / 2 - 1, y1: label.y - 9, x2: label.x + textWidth(label.text, 11) / 2 + 1, y2: label.y + 3 },
              },
            ],
      );
      expect(counts.length).toBeGreaterThan(1);
      for (const [at, link] of laid.links.entries()) {
        const whole = { x1: link.x1, y1: link.y1, x2: link.x2, y2: link.y2 };
        for (const { at: own, text, box } of counts) {
          if (own === at) continue;
          // what the page draws of another bridge — part by part — comes nowhere near the count
          for (const part of parts(link, link.gaps)) {
            expect(crosses(part, box), `${name}: ${link.from} → ${link.to} through «${text}»`).toBe(false);
          }
          // so a thread that meets it, whole as the layout holds it, is cut
          if (crosses(whole, box)) expect(link.gaps, `${name}: ${link.from} → ${link.to} under «${text}»`).toBeDefined();
        }
      }
    }
  });

  it('the last step: a thread under the count of another bridge is cut at its box, the same margin — the count’s own thread is not, and a thread that misses it stays whole', () => {
    // a bridge from top to bottom, its count where another bridge crosses it; a third that passes clear
    const half = textWidth('5', 11) / 2 + 1;
    const down: PlacedLink = { from: 'a', to: 'b', x1: 100, y1: 0, x2: 100, y2: 200, label: { text: '5', x: 100, y: 100 } };
    const across: PlacedLink = { from: 'c', to: 'd', x1: 0, y1: 103, x2: 200, y2: 103 };
    const clear: PlacedLink = { from: 'e', to: 'f', x1: 0, y1: 160, x2: 200, y2: 160 };
    const kept: Box = { x1: 100 - half, y1: 91, x2: 100 + half, y2: 103 };

    shield([down, across, clear], []);

    // the count's own thread is whole, and so is a thread that passes clear of its box
    expect(down.gaps).toBeUndefined();
    expect(clear.gaps).toBeUndefined();
    expect(parts(down)).toEqual([{ x1: 100, y1: 0, x2: 100, y2: 200 }]);
    // the other stops CLIP units short of the box, and starts again CLIP units past it — its ends written to a decimal
    expect(tidy(across.gaps!)).toEqual([{ x1: 93, y1: 103, x2: 107, y2: 103 }]);
    for (const part of parts(across, across.gaps)) expect(clearance(part, kept)).toBeGreaterThan(CLIP - EPS);
    // and with the label of a node that could not move on the way: both cuts, in the order of the thread
    const hemmed: Box = { x1: 30, y1: 95, x2: 50, y2: 115 };
    shield([down, across], [hemmed]);
    expect(tidy(across.gaps!)).toEqual([
      { x1: 28, y1: 103, x2: 52, y2: 103 },
      { x1: 93, y1: 103, x2: 107, y2: 103 },
    ]);
    // a bridge that carries no count is not shielded
    const bare: PlacedLink = { from: 'g', to: 'h', x1: 0, y1: 0, x2: 200, y2: 0 };
    shield([bare], [hemmed]);
    expect(bare.gaps).toBeUndefined();
  });
});
