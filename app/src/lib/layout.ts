// SPDX-License-Identifier: Apache-2.0

// Where the nodes go. `d3-force` gives the forces — the charge, the links,
// the collision — and nothing of its own keeps time: the integrator is
// ours, `tick()` written here and run to its end at once, d3's own result
// to the last pixel (its nodes numbered as it numbers them). No timer is
// started, not even one stopped in the same task; nothing is left on the
// main thread; and the same graph gives the same positions in a test and
// in the page (the source of chance is seeded here). The map derives the
// positions from the graph, so they are found again when it changes.
//
// The DOM is Svelte's: no d3-selection, no d3-zoom — this module knows
// numbers alone.
//
// A graph with a centre — a walk, an island opened — is drawn in BANDS,
// one a depth, ellipses as wide as the box. A band is as wide as what it
// holds: its area is the count of its nodes times the room a circle
// takes. A ring would not do — forty circles of the first depth ask for
// some thirteen hundred pixels of it, and a ring of this box offers six
// hundred: the surplus would be squeezed onto the next ring, that one
// onto the last, and the last against the walls. So each band has walls
// of its own, answering at every step, and a node two steps out is drawn
// smaller than its neighbour of the first step: the first step is the
// nearest, and the largest. A small walk makes thin bands: rings.
//
// A graph without a centre — the islands, the hits of a question — is a
// cluster, pulled to the middle hard enough to stay off the walls.
//
// The box has walls too, answering while the layout is still being found:
// a node pushed past one is put back inside before the next step, so the
// collision still has every step to part it from its neighbours. A clamp
// after the run stays as the last resort alone.

import {
  forceCollide,
  forceLink,
  forceManyBody,
  forceX,
  forceY,
  type Force,
  type SimulationLinkDatum,
  type SimulationNodeDatum,
} from 'd3-force';
import type { Graph, GraphLink, GraphNode } from './graph';

/** The box the map is drawn in — its `viewBox`: the page scales it. */
export const WIDTH = 660;
export const HEIGHT = 440;

/** A band is an ellipse, as wide as the box is: a depth has more room beside than above. */
export const STRETCH = 1.35;
/** How far from the middle the first band begins. */
const FIRST_BAND = 80;

/** The walls of the box, and the room they leave for a name: beside a node, above it, below it. */
const SIDE = 4;
const TOP = 12;
const BOTTOM = 16;

/**
 * How much of a band its circles may fill, and the space left between two
 * bands. With these, the largest walk the API can answer — forty steps a
 * depth, three deep — ends its last band at 187 of the 196 the box leaves
 * below the middle.
 */
const PACKED = 0.75;
const GAP = 6;

/* d3-force's own numbers, written here because its simulation is not
   used: where the layout has settled (a tenth of a percent above, the next
   hundred ticks move a node by a fraction of a pixel and cost as much as
   all the ones before), how the steps shrink, how a velocity is damped. */
const ALPHA_MIN = 0.01;
const ALPHA_DECAY = 1 - 0.001 ** (1 / 300);
const VELOCITY_DECAY = 0.6;

/** The golden angle: two bands start a turn apart, so their nodes do not line up. */
const GOLDEN = Math.PI * (3 - Math.sqrt(5));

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

/** A node while the forces hold it: its place is theirs to move. */
type Held = GraphNode & SimulationNodeDatum;
type Thread = GraphLink & SimulationLinkDatum<Held>;
/** Any of the forces: the link's datum is the type's second argument, unused by the force itself. */
type AnyForce = Force<Held, SimulationLinkDatum<Held>>;

/** A band of a walk: between two rings, for the nodes of one depth. */
interface Band {
  inner: number;
  outer: number;
}

/**
 * The radius of a node, by what it is and how far it is. An island grows
 * with the notes in it; a node two steps out or more is smaller than its
 * neighbour of the first step.
 */
export function radius(node: GraphNode): number {
  const far = (node.depth ?? 0) >= 2;
  switch (node.kind) {
    case 'island':
      return 14 + 12 * Math.sqrt(Math.min(node.count ?? 0, 400) / 400);
    case 'center':
      return 22;
    case 'note':
      return node.depth === 0 ? 14 : far ? 7 : 9;
    default:
      return far ? 8 : 13;
  }
}

/** The room a node keeps around its circle: for its name. */
function padding(node: GraphNode): number {
  if (node.kind === 'island') return 10;
  return (node.depth ?? 0) >= 2 ? 2 : 4;
}

/**
 * The source of chance the forces are given, the same at every run: only
 * the nudge of two nodes on one point depends on it (Park–Miller).
 */
function chance(): () => number {
  let state = 20261207;
  return () => {
    state = (state * 48271) % 2147483647;
    return state / 2147483647;
  };
}

/**
 * The integrator: what d3's `tick()` does, to the end, without d3's
 * simulation — its timer and its events. d3's own start and d3's own
 * order, so d3's own result: every node numbered (its forces keep their
 * arrays by that number), a held node where it is held; then the forces on
 * the velocities, the velocities — damped — on the positions.
 */
function settle(nodes: Held[], forces: AnyForce[], random: () => number): void {
  for (const [index, node] of nodes.entries()) {
    node.index = index;
    if (node.fx !== null && node.fx !== undefined) node.x = node.fx;
    if (node.fy !== null && node.fy !== undefined) node.y = node.fy;
    // a node nobody placed: d3's spiral, the same at every index
    node.x ??= 10 * Math.sqrt(0.5 + index) * Math.cos(index * GOLDEN);
    node.y ??= 10 * Math.sqrt(0.5 + index) * Math.sin(index * GOLDEN);
    node.vx ??= 0;
    node.vy ??= 0;
  }
  for (const force of forces) force.initialize?.(nodes, random);

  let alpha = 1;
  while (alpha >= ALPHA_MIN) {
    alpha *= 1 - ALPHA_DECAY;
    for (const force of forces) force(alpha);
    for (const node of nodes) {
      if (node.fx === null || node.fx === undefined) node.x = (node.x ?? 0) + (node.vx = (node.vx ?? 0) * VELOCITY_DECAY);
      else {
        node.x = node.fx;
        node.vx = 0;
      }
      if (node.fy === null || node.fy === undefined) node.y = (node.y ?? 0) + (node.vy = (node.vy ?? 0) * VELOCITY_DECAY);
      else {
        node.y = node.fy;
        node.vy = 0;
      }
    }
  }
}

/**
 * The bands of a walk, from the first outwards, each as wide as what it
 * holds: the count of the depth times the room one of its circles takes,
 * over the part of the band the circles may fill. Measured on the ellipse
 * before it is stretched — the radius a node sits at is read the same way.
 */
function bands(nodes: Held[]): Map<number, Band> {
  const depths = new Map<number, { count: number; side: number }>();
  for (const node of nodes) {
    const depth = node.depth ?? 0;
    if (depth === 0) continue;
    const soFar = depths.get(depth);
    depths.set(depth, {
      count: (soFar?.count ?? 0) + 1,
      side: Math.max(soFar?.side ?? 0, 2 * radius(node) + 2 * padding(node)),
    });
  }
  const drawn = new Map<number, Band>();
  let inner = FIRST_BAND;
  for (const [depth, { count, side }] of [...depths].sort(([a], [b]) => a - b)) {
    const outer = Math.sqrt(inner ** 2 + (count * side ** 2) / (PACKED * Math.PI * STRETCH));
    drawn.set(depth, { inner, outer });
    inner = outer + GAP;
  }
  return drawn;
}

/**
 * The bands as a force. Every node is drawn softly to the middle of its
 * band, so the depth spreads over its width; and the walls of the band
 * answer at every step: a node past one is put back inside, the speed it
 * had toward the wall turned and halved, the rest of its speed kept.
 */
function bandForce(nodes: Held[], bands: ReadonlyMap<number, Band>): AnyForce {
  return (alpha) => {
    for (const node of nodes) {
      const band = bands.get(node.depth ?? 0);
      if (!band) continue;
      const ux = ((node.x ?? 0) - WIDTH / 2) / STRETCH;
      const uy = (node.y ?? 0) - HEIGHT / 2;
      const at = Math.hypot(ux, uy) || 1;
      const nx = ux / at;
      const ny = uy / at;
      const vx = node.vx ?? 0;
      const vy = node.vy ?? 0;

      const pull = ((band.inner + band.outer) / 2 - at) * 0.3 * alpha;
      const toward = at > band.outer ? band.outer : at < band.inner ? band.inner : null;
      if (toward === null) {
        node.vx = vx + nx * pull * STRETCH;
        node.vy = vy + ny * pull;
        continue;
      }
      node.x = WIDTH / 2 + nx * toward * STRETCH;
      node.y = HEIGHT / 2 + ny * toward;
      const radial = vx * nx + vy * ny;
      const wanted = toward === band.outer ? -Math.abs(radial) / 2 : Math.abs(radial) / 2;
      node.vx = vx + (wanted - radial) * nx;
      node.vy = vy + (wanted - radial) * ny;
    }
  };
}

/** The walls of the box, answering at every step: a node past one comes back inside, its velocity turned and halved. */
function walls(nodes: Held[]): AnyForce {
  return () => {
    for (const node of nodes) {
      const r = radius(node);
      const x = node.x ?? 0;
      const y = node.y ?? 0;
      const vx = node.vx ?? 0;
      const vy = node.vy ?? 0;
      if (x < r + SIDE) {
        node.x = r + SIDE;
        node.vx = Math.abs(vx) / 2;
      } else if (x > WIDTH - r - SIDE) {
        node.x = WIDTH - r - SIDE;
        node.vx = -(Math.abs(vx) / 2);
      }
      if (y < r + TOP) {
        node.y = r + TOP;
        node.vy = Math.abs(vy) / 2;
      } else if (y > HEIGHT - r - BOTTOM) {
        node.y = HEIGHT - r - BOTTOM;
        node.vy = -(Math.abs(vy) / 2);
      }
    }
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
  const walk = nodes.some((node) => node.depth === 0);
  const drawn = walk ? bands(nodes) : null;

  const forces: AnyForce[] = [
    forceManyBody<Held>().strength(walk ? -200 : -420),
    forceLink<Held, Thread>(links).distance(walk ? 75 : 90).strength(walk ? 0.2 : 0.5),
    forceCollide<Held>((node) => radius(node) + padding(node)).iterations(3),
    // a cluster is pulled to the middle, hard enough to stay off the walls; a walk is held by its bands
    forceX<Held>(cx).strength(walk ? 0 : 0.4),
    forceY<Held>(cy).strength(walk ? 0 : 0.8),
  ];
  if (drawn) {
    forces.push(bandForce(nodes, drawn));
    // every depth starts where it will stay: on its band, its nodes a space apart
    const ofDepth = new Map<number, number>();
    for (const node of nodes) ofDepth.set(node.depth ?? 0, (ofDepth.get(node.depth ?? 0) ?? 0) + 1);
    const started = new Map<number, number>();
    for (const node of nodes) {
      const depth = node.depth ?? 0;
      const band = drawn.get(depth);
      if (!band) continue;
      const at = started.get(depth) ?? 0;
      started.set(depth, at + 1);
      const angle = (at / (ofDepth.get(depth) ?? 1)) * 2 * Math.PI + depth * GOLDEN;
      const middle = (band.inner + band.outer) / 2;
      node.x = cx + Math.cos(angle) * middle * STRETCH;
      node.y = cy + Math.sin(angle) * middle;
    }
  }
  // the walls answer last, after every force has pushed
  forces.push(walls(nodes));
  // the centre is the middle, held there
  for (const node of nodes) {
    if (node.depth === 0) {
      node.fx = cx;
      node.fy = cy;
    }
  }
  settle(nodes, forces, chance());

  /** Where the forces left a node. */
  const place = (node: Held, axis: 'x' | 'y'): number => node[axis] ?? (axis === 'x' ? cx : cy);
  const placed = new Map(
    nodes.map((node) => {
      const r = radius(node);
      return [
        node.id,
        {
          node,
          r,
          // held inside the box, with room for the name above or below: the last resort
          x: round(Math.max(r + SIDE, Math.min(WIDTH - r - SIDE, place(node, 'x')))),
          y: round(Math.max(r + TOP, Math.min(HEIGHT - r - BOTTOM, place(node, 'y')))),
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
