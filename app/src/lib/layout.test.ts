// SPDX-License-Identifier: Apache-2.0

// @vitest-environment node

// Where the nodes go: `d3-force` for the forces, an integrator of ours
// that runs to its end at once — nothing keeps running after it, not a
// timer, not a frame — so the positions are numbers, the same graph gives
// the same positions, the centre of a focus is at the middle with its
// depths in rings around it, and nothing piles on the edge of the box:
// the wall answers while the layout is still being found.
//
// This file runs in node, not in jsdom: there `d3-timer` keeps time with
// `setTimeout` alone, and the clock of the test sees every callback — in
// jsdom it would hold the frame of the window from before the clock was
// faked, and nothing of it could be seen. The test of it comes first in
// the file: the clock of `d3-timer` is the state of its module, and it is
// only before any other layout that a timer started here would show.

import { afterEach, describe, expect, it, vi } from 'vitest';
import type { components } from '../api/schema';
import { BIG, noteId } from './fixtures';
import {
  islandsGraph,
  neighborsGraph,
  notesGraph,
  searchGraph,
  type Graph,
  type NodeKind,
} from './graph';
import { HEIGHT, layout, radius, STRETCH, WIDTH } from './layout';

const NOW = Date.parse('2026-11-30T12:00:00Z');

/** How far a node sits from the middle, the way a band measures it: the ellipse before it is stretched. */
function fromTheMiddle(node: { x: number; y: number }): number {
  return Math.hypot((node.x - WIDTH / 2) / STRETCH, node.y - HEIGHT / 2);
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
    { query: 'x', hits: Array.from({ length: 40 }, (_, at) => ({ score: 1, note: note(at) })) },
    NOW,
  );
  return [
    ['the islands', islandsGraph(BIG.islands)],
    ['a search of forty hits of ten tags', search],
    ['a walk of three depths of forty', focus],
  ];
}

const circles = (graph: Graph): Circle[] =>
  layout(graph).nodes.map(({ node, x, y, r }) => ({ id: node.id, kind: node.kind, x, y, r }));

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

  it('the same graph gives the same positions, and a node is never outside the box', () => {
    const graphs: [string, Graph][] = [
      ...largest(),
      ['an island opened', notesGraph({ kind: 'tag', key: 'orione' }, BIG.notes, NOW)],
    ];
    for (const [, graph] of graphs) {
      const first = layout(graph);
      expect(layout(graph)).toEqual(first);

      expect(first.nodes).toHaveLength(graph.nodes.length);
      for (const { node, x, y } of first.nodes) {
        expect(Number.isFinite(x) && Number.isFinite(y), node.id).toBe(true);
        expect(x, node.id).toBeGreaterThanOrEqual(radius(node));
        expect(x, node.id).toBeLessThanOrEqual(WIDTH - radius(node));
        expect(y, node.id).toBeGreaterThanOrEqual(radius(node));
        expect(y, node.id).toBeLessThanOrEqual(HEIGHT - radius(node));
      }
      // every link joins two nodes that are drawn
      const ids = new Set(first.nodes.map(({ node }) => node.id));
      for (const link of first.links) {
        expect(ids.has(link.from) && ids.has(link.to)).toBe(true);
      }
    }
  });

  it('a focus has its centre at the middle and each depth in a band of its own around it', () => {
    const { nodes } = layout(neighborsGraph(BIG.neighbors, undefined, NOW));
    const centre = nodes.find(({ node }) => node.depth === 0)!;
    expect([centre.x, centre.y]).toEqual([WIDTH / 2, HEIGHT / 2]);

    // the first step is nearer than the second, for every node
    const first = nodes.filter(({ node }) => node.depth === 1).map(fromTheMiddle);
    const second = nodes.filter(({ node }) => node.depth === 2).map(fromTheMiddle);
    expect(Math.max(...first)).toBeLessThan(Math.min(...second));
    // and the «+17» floats with its own depth
    const more = nodes.find(({ node }) => node.kind === 'more')!;
    expect(fromTheMiddle(more)).toBeGreaterThan(0);
    expect(fromTheMiddle(more)).toBeLessThanOrEqual(Math.max(...first));
  });

  it('the wall answers while the layout is found: nothing rests on it, on the three biggest graphs', () => {
    for (const [name, graph] of largest()) {
      const drawn = circles(graph);
      expect(drawn.length).toBeGreaterThanOrEqual(28);
      for (const { id, x, y, r } of drawn) {
        // the walls leave room for the name above or below: nobody reaches them
        expect(x, `${name}: ${id} against the left wall`).toBeGreaterThan(r + 4);
        expect(x, `${name}: ${id} against the right wall`).toBeLessThan(WIDTH - r - 4);
        expect(y, `${name}: ${id} against the top wall`).toBeGreaterThan(r + 12);
        expect(y, `${name}: ${id} against the bottom wall`).toBeLessThan(HEIGHT - r - 16);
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
    expect(layout(empty)).toEqual({ nodes: [], links: [] });
  });
});
