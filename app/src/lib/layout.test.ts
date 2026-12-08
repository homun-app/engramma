// SPDX-License-Identifier: Apache-2.0

// Where the nodes go: `d3-force` run to its end at once, so the positions
// are numbers and nothing keeps running — the same graph gives the same
// positions, every node stays inside the box, and the centre of a focus is
// at the middle with its depths in rings around it.

import { describe, expect, it } from 'vitest';
import { BIG, FOCUS } from './fixtures';
import { islandsGraph, neighborsGraph, notesGraph, searchGraph, type Graph } from './graph';
import { HEIGHT, layout, radius, WIDTH } from './layout';

/** How far a node is from the middle of the box. */
function fromTheMiddle(node: { x: number; y: number }): number {
  return Math.hypot(node.x - WIDTH / 2, node.y - HEIGHT / 2);
}

describe('the layout of the map', () => {
  it('the same graph gives the same positions, and a node is never outside the box', () => {
    for (const graph of [
      islandsGraph(BIG.islands),
      neighborsGraph(FOCUS),
      searchGraph(BIG.search),
      notesGraph({ kind: 'tag', key: 'orione' }, BIG.notes),
    ]) {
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

  it('a focus has its centre at the middle and each depth in a ring around it', () => {
    const { nodes } = layout(neighborsGraph(FOCUS));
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

  it('nothing is nothing', () => {
    const empty: Graph = { nodes: [], links: [] };
    expect(layout(empty)).toEqual({ nodes: [], links: [] });
  });
});
