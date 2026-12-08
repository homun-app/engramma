// SPDX-License-Identifier: Apache-2.0

// Where the nodes go. `d3-force` gives the positions, run to its end at
// once: `tick()` until `alpha` is under `alphaMin`, then `stop()` — no
// animation, no timer, nothing left running on the main thread, and the
// same graph gives the same positions in a test and in the page (the
// simulation's source of chance is seeded here). The map derives the
// positions from the graph, so they are found again when it changes.
//
// The DOM is Svelte's: no d3-selection, no d3-zoom — this module knows
// numbers alone. A graph with a centre is drawn in rings, one a depth; a
// node whose source the API does not tell floats in the ring of its depth
// all the same. The others — the islands, the hits of a question — are a
// cluster, held inside the box.

import {
  forceCollide,
  forceLink,
  forceManyBody,
  forceRadial,
  forceSimulation,
  forceX,
  forceY,
  type SimulationLinkDatum,
  type SimulationNodeDatum,
} from 'd3-force';
import type { Graph, GraphLink, GraphNode } from './graph';

/** The box the map is drawn in — its `viewBox`: the page scales it. */
export const WIDTH = 660;
export const HEIGHT = 440;

/** How far from the middle the ring of a depth lies: the centre is 0. */
const RING = [0, 85, 145, 185] as const;

export interface PlacedNode {
  node: GraphNode;
  x: number;
  y: number;
  r: number;
}

export interface PlacedLink {
  from: string;
  to: string;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  faded?: boolean;
  label?: string;
}

export interface Layout {
  nodes: PlacedNode[];
  links: PlacedLink[];
}

/** A node while the simulation holds it: its place is the simulation's to move. */
type Held = GraphNode & SimulationNodeDatum;
type Thread = GraphLink & SimulationLinkDatum<Held>;

/** The radius of a node, by what it is: an island grows with the notes in it. */
export function radius(node: GraphNode): number {
  switch (node.kind) {
    case 'island':
      return node.depth === 0 ? 22 : 14 + 12 * Math.sqrt(Math.min(node.count ?? 0, 400) / 400);
    case 'center':
      return 22;
    case 'note':
      return 9;
    default:
      return 13;
  }
}

/**
 * The simulation's source of chance, the same at every run: only the
 * nudge of two nodes on one point depends on it (Park–Miller).
 */
function chance(): () => number {
  let state = 20261207;
  return () => {
    state = (state * 48271) % 2147483647;
    return state / 2147483647;
  };
}

/** A position rounded to a decimal: the attribute carries no more. */
const round = (value: number): number => Math.round(value * 10) / 10;

/** The positions of a graph: where each node and each end of each link goes. */
export function layout(graph: Graph): Layout {
  if (graph.nodes.length === 0) return { nodes: [], links: [] };

  const cx = WIDTH / 2;
  const cy = HEIGHT / 2;
  const nodes: Held[] = graph.nodes.map((node) => ({ ...node }));
  const byId = new Map(nodes.map((node) => [node.id, node]));
  // a link joins two nodes that are drawn, and never a node to itself
  const links: Thread[] = [];
  for (const { from, to, faded, label } of graph.links) {
    const source = byId.get(from);
    const target = byId.get(to);
    if (source && target && source !== target) links.push({ from, to, faded, label, source, target });
  }
  const rings = nodes.some((node) => node.depth === 0);
  const space = (node: Held): number => radius(node) + (node.kind === 'island' ? 10 : 4);

  const simulation = forceSimulation<Held>(nodes)
    .randomSource(chance())
    // where the layout has settled: below a hundredth, the next hundred
    // ticks of the default move a node by a fraction of a pixel, and cost
    // as much as all the ones before — a walk of a hundred and twenty
    // nodes is laid out in fifty milliseconds instead of ninety
    .alphaMin(0.01)
    .force('charge', forceManyBody<Held>().strength(rings ? -200 : -420))
    .force('link', forceLink<Held, Thread>(links).distance(rings ? 75 : 90).strength(rings ? 0.2 : 0.5))
    .force('collide', forceCollide<Held>(space).iterations(3))
    .force('pull-x', forceX<Held>(cx).strength(rings ? 0 : 0.05))
    .force('pull-y', forceY<Held>(cy).strength(rings ? 0 : 0.1));
  if (rings) {
    simulation.force(
      'ring',
      forceRadial<Held>((node) => RING[Math.min(node.depth ?? 0, RING.length - 1)] ?? 0, cx, cy).strength(0.9),
    );
  }
  // the centre is the middle, held there
  for (const node of nodes) {
    if (node.depth === 0) {
      node.fx = cx;
      node.fy = cy;
    }
  }

  // to the end, at once: ticked until the layout has settled, then stopped — no timer started
  for (let ticks = 0; simulation.alpha() >= simulation.alphaMin() && ticks < 1_000; ticks++) {
    simulation.tick();
  }
  simulation.stop();

  /** Where the simulation left a node: a node it never moved sits at the middle of its axis. */
  const place = (node: Held, axis: 'x' | 'y'): number => node[axis] ?? (axis === 'x' ? cx : cy);
  const placed = new Map(
    nodes.map((node) => {
      const r = radius(node);
      return [
        node.id,
        {
          node,
          r,
          // held inside the box, with room for the name above or below
          x: round(Math.max(r + 4, Math.min(WIDTH - r - 4, place(node, 'x')))),
          y: round(Math.max(r + 12, Math.min(HEIGHT - r - 16, place(node, 'y')))),
        },
      ] as const;
    }),
  );

  return {
    nodes: [...placed.values()],
    links: links.flatMap(({ from, to, faded, label }) => {
      const source = placed.get(from);
      const target = placed.get(to);
      // both ends are drawn: a thread joins what is
      return source && target
        ? [{ from, to, x1: source.x, y1: source.y, x2: target.x, y2: target.y, faded, label }]
        : [];
    }),
  };
}
