// SPDX-License-Identifier: Apache-2.0

// Where the nodes go. `layout()` is the map seen whole — a graph in, the
// positions and the view out — and the pieces it is made of are beside
// it, one subject a file:
//
//   - `estimate.ts` — the width of a text, estimated, never measured;
//   - `shape.ts` — a node measured: its shape, the name it shows, the box
//     it keeps;
//   - `collide.ts` — the collision of the boxes: on the velocities while
//     the forces run, for good after;
//   - `names.ts` — no thread through a name: a label moves, or the thread
//     is cut around it;
//   - `settle.ts` — the integrator: what d3's `tick()` does, to the end;
//   - `frame.ts` — the box the nodes are laid out in, and the view the
//     page scales.
//
// `d3-force` gives the forces — the charge, the links, the pulls to the
// middle — and nothing of its own keeps time: the integrator is ours, run
// to its end at once. No timer is started, not even one stopped in the
// same task; nothing is left on the main thread; and the same graph gives
// the same positions in a test and in the page — in every engine: the
// arithmetic here is `+ − × ÷` and `Math.sqrt`, which all give equal, and
// no trigonometry (`settle.ts`; a tripwire of `source.test.ts` holds the
// folder to it). The map derives the positions from the graph, so they are
// found again when it changes.
//
// A graph with a centre — a walk, an island opened — is drawn in BANDS,
// one a depth, ellipses as wide as the box. A band is as wide as what it
// holds: its area is the sum of the room its nodes take, boxes and all. A
// ring would not do — forty nodes of the first depth, names and all, ask
// for some six thousand pixels of it, and the ring the largest box offers
// has a thousand and six hundred: the surplus would be squeezed onto the
// next ring, that one onto the last, and the last against the walls. So
// each band has walls of its own, answering at every step, and a node two
// steps out is drawn smaller than its neighbour of the first step: the
// first step is the nearest, and the largest. A small walk makes thin
// bands: rings. The bands answer while the layout is being found; after
// the run the parting of the boxes may push a node a little out of its
// band, and nobody sees it — a label on a label everybody would (`part`,
// in `collide.ts`).
//
// A graph without a centre — the islands, the hits of a question — is a
// cluster, pulled to the middle hard enough to stay off the walls.
//
// The walls answer while the layout is still being found — a node pushed
// past one is put back inside before the next step, so the collision
// still has every step to part it from its neighbours — and they answer
// the box of a node, name and all: a label never leaves the view. When
// the run is over the boxes are parted for good, and a clamp stays as
// the last resort alone.
//
// And then the NAMES are set against the threads (`names.ts`): the
// collision parts the nodes, but a thread is no body, and one could pass
// under a name. After the boxes are parted and before the nodes are
// rounded, one pass moves a label whose place a thread crosses — above
// the shape, or beside it — and cuts the threads that cross a label
// which could not move: no thread is drawn through a name. The COUNT of
// a bridge is a label too: the threads of the other bridges are cut at
// its box, the same margin — its own is not, the count sits on it.
//
// The DOM is Svelte's: no d3-selection, no d3-zoom — this module knows
// numbers alone, and no language: the words a node shows are the page's.

import { forceLink, forceManyBody, forceX, forceY } from 'd3-force';
import type { Graph } from '../graph';
import { collide, ghosts, inside, part } from './collide';
import { textWidth } from './estimate';
import { HEIGHT, STRETCH, WIDTH, edge, round, theBox, theView, type Band, type View } from './frame';
import { clear, cutAt, gaps, labelled, type Segment } from './names';
import {
  COUNT_LINE,
  HAIR,
  NAME_LINE,
  THREAD_BASE,
  THREAD_PX,
  measure,
  type Box,
  type Measured,
  type PlacedNode,
} from './shape';
import { held, spiral, settle, type AnyForce, type Held, type Thread } from './settle';

// the door the callers go in by: what `Map.svelte` and the tests import from `lib/layout`, as they always did
export { textWidth } from './estimate';
export { HEIGHT, LEAST_VIEW, RATIO, STRETCH, WIDEST, WIDTH, type View } from './frame';
export { CORNER, ISLAND_LEAST, ISLAND_MOST, THREAD_BASE, radius, type Box, type PlacedNode, type Side } from './shape';
export { CLIP, clear, cutAt, gaps, labelled, parts, type Cleared, type Labelled, type Named, type Segment } from './names';

/** How far from the middle the first band begins. */
const FIRST_BAND = 80;


/**
 * How much of a band its nodes may fill, boxes and all, and the space
 * left between two bands. At 0.6 the largest walk of the fixtures — forty
 * steps a depth, three deep, short names — asks for a box of 1261 and is
 * parted with room to spare. A walk of long names (every step a note of
 * its own, titled) asks for more than the cap, and is held by the walls:
 * there names sit on circles, and names as wide as `m` on one another —
 * what the cap leaves no room for stays as it is (`part`). (Measured
 * 2026-12-09.)
 */
const PACKED = 0.6;
const GAP_BAND = 6;

/** Where along its thread a link's label may be written, the middle first; and, when the thread is taken everywhere, where beside it. */
const ALONG = [0.5, 0.42, 0.58, 0.35, 0.65, 0.28, 0.72, 0.2, 0.8, 0.12, 0.88];
const BESIDE = [0.5, 0.42, 0.58, 0.35, 0.65];

export interface PlacedLink {
  from: string;
  to: string;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  faded?: boolean;
  /** What the link carries — the notes two islands share —, and where it is written. */
  label?: { text: string; x: number; y: number };
  /**
   * What is NOT drawn of the thread: the parts of it inside the labels
   * that could not move and inside the counts of the OTHER bridges, a
   * margin around each (`names.ts`), in the order of the thread. The
   * thread is whole in `x1…y2`; `parts` says what the page draws.
   */
  gaps?: Segment[];
}

export interface Layout {
  nodes: PlacedNode[];
  links: PlacedLink[];
  /** The box the nodes were laid out in. */
  box: { width: number; height: number };
  /** Everything drawn, the labels of the links included: the view is the box of the page's ratio around it. */
  bounds: Box;
  /** What the page scales: the smallest box of the page's ratio around `bounds` and a margin — never past `box`. */
  view: View;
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
 * The bands of a walk, from the first outwards, each as wide as what it
 * holds: the room its nodes take with their names — the area of a box
 * each —, over the part of the band they may fill. Measured on the
 * ellipse before it is stretched — the radius a node sits at is read the
 * same way.
 */
function bands(nodes: Measured[]): Map<number, Band> {
  const depths = new Map<number, number>();
  for (const { node, hw, up, down } of nodes) {
    const depth = node.depth ?? 0;
    if (depth === 0) continue;
    depths.set(depth, (depths.get(depth) ?? 0) + 2 * hw * (up + down));
  }
  const drawn = new Map<number, Band>();
  let inner = FIRST_BAND;
  for (const [depth, room] of [...depths].sort(([a], [b]) => a - b)) {
    const outer = Math.sqrt(inner * inner + room / (PACKED * Math.PI * STRETCH));
    drawn.set(depth, { inner, outer });
    inner = outer + GAP_BAND;
  }
  return drawn;
}

/**
 * The bands as a force. Every node is drawn softly to the middle of its
 * band, so the depth spreads over its width; and the walls of the band
 * answer at every step: a node past one is put back inside, the speed it
 * had toward the wall turned and halved, the rest of its speed kept.
 */
function bandForce(nodes: Held[], bands: ReadonlyMap<number, Band>, box: { width: number; height: number }): AnyForce {
  return (alpha) => {
    for (const node of nodes) {
      const band = bands.get(node.depth ?? 0);
      if (!band) continue;
      const ux = ((node.x ?? 0) - box.width / 2) / STRETCH;
      const uy = (node.y ?? 0) - box.height / 2;
      const at = Math.sqrt(ux * ux + uy * uy) || 1;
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
      node.x = box.width / 2 + nx * toward * STRETCH;
      node.y = box.height / 2 + ny * toward;
      const radial = vx * nx + vy * ny;
      const wanted = toward === band.outer ? -Math.abs(radial) / 2 : Math.abs(radial) / 2;
      node.vx = vx + (wanted - radial) * nx;
      node.vy = vy + (wanted - radial) * ny;
    }
  };
}

/** The walls of the box, answering at every step: a node past one comes back inside, its velocity turned and halved. */
function walls(nodes: Measured[], box: { width: number; height: number }): AnyForce {
  return () => {
    for (const node of nodes) {
      if (!held(node.node)) inside(node, box);
    }
  };
}

/** The area two boxes share: zero when they are apart. */
const shared = (a: Box, b: Box): number =>
  Math.max(0, Math.min(a.x2, b.x2) - Math.max(a.x1, b.x1)) * Math.max(0, Math.min(a.y2, b.y2) - Math.max(a.y1, b.y1));

/**
 * What a link's count covers where it is written — its text, 11 units,
 * from nine above its baseline to three under it: what the counts written
 * after it keep off, as they keep off the ink of the nodes — and what the
 * threads of the other bridges are cut at (`gaps`).
 */
const covers = (spot: { x: number; y: number }, text: string): Box => {
  const half = textWidth(text, THREAD_PX) / 2 + 1;
  return { x1: spot.x - half, y1: spot.y - 9, x2: spot.x + half, y2: spot.y + 3 };
};

/**
 * Where the label of a link is written (`x`, `y`: its baseline): on its
 * thread, at the first of `ALONG` where it is over no INK — the shapes
 * and the written names of the nodes (`ink`), not their whole boxes,
 * whose corners beside a circle hold nothing. The thread of a bridge ends
 * on an island whose name and count hang below it, and the middle of a
 * short thread falls on them — the eye read «3» on «3 note» as «33
 * note». A thread taken from end to end gets its count a hair BESIDE it,
 * on either side; and when every place is over something, the one over
 * the least: a link's label is not a node, and nobody parts the nodes
 * for it. And a count already written is ink to the ones after it: two
 * bridges whose threads cross had their counts on one place, and «1»
 * over «1» read as one.
 *
 * A place is FREE when no thread of ANOTHER bridge (`others`) is cut at
 * it too (`cutAt`): a count in the gap of a thread reads as that
 * thread's — the eye took «1» for the count of the bridge it did not
 * belong to. So the count moves along its own thread to the first place
 * free of both. HEMMED IN — every place over nothing is met, as where two
 * bridges leave one island side by side —, it keeps, among those places,
 * the one where the fewest threads are cut, as a name keeps the place
 * its threads cross the least (`names.ts`); and there the threads are cut
 * around it (`gaps`). A place over ink is never taken for a free one:
 * «3» on «3 note» is the worse reading.
 */
export function labelSpot(
  thread: { x1: number; y1: number; x2: number; y2: number },
  text: string,
  ink: Box[],
  others: Segment[] = [],
): { x: number; y: number } {
  const half = textWidth(text, THREAD_PX) / 2 + 1;
  const at = (share: number): { x: number; y: number } => ({
    x: thread.x1 + (thread.x2 - thread.x1) * share,
    y: thread.y1 + (thread.y2 - thread.y1) * share - THREAD_BASE,
  });
  const along = thread.x2 - thread.x1;
  const down = thread.y2 - thread.y1;
  const length = Math.sqrt(along * along + down * down) || 1;
  // the way beside the thread: its normal, and how far — the count's near edge a hair off the thread
  const beside = { x: -down / length, y: along / length };
  const off = half + 3;
  const places = [
    ...ALONG.map((share) => ({ share, side: 0 })),
    ...BESIDE.flatMap((share) => [1, -1].map((side) => ({ share, side }))),
  ];
  // over no ink and met — hemmed in: the place where the fewest threads of other bridges are cut, the first of equals
  let met: { spot: { x: number; y: number }; cuts: number } | undefined;
  // the place over the least ink, when every place is over something
  let best = { spot: at(ALONG[0]!), over: Infinity };
  for (const { share, side } of places) {
    const on = at(share);
    const spot = side === 0 ? on : { x: on.x + beside.x * side * off, y: on.y + beside.y * side * off };
    const written = covers(spot, text);
    const over = ink.reduce((sum, box) => sum + shared(written, box), 0);
    if (over > 0) {
      if (over < best.over) best = { spot, over };
      continue;
    }
    const cuts = others.reduce((sum, other) => sum + Number(cutAt(other, written)), 0);
    if (cuts === 0) return { x: round(spot.x), y: round(spot.y) };
    if (met === undefined || cuts < met.cuts) met = { spot, cuts };
  }
  const taken = (met ?? best).spot;
  return { x: round(taken.x), y: round(taken.y) };
}

/**
 * The last step of the layout: no thread is drawn through a label that
 * could not move (`hemmed`), nor through the count of ANOTHER bridge —
 * the gaps of each thread are written on it (`gaps`). A count sits on
 * its own thread, which is not cut at it. The ends of a gap are rounded
 * to a decimal, as every position the page draws: the margin loses less
 * than a tenth of a unit.
 */
export function shield(threads: PlacedLink[], hemmed: readonly Box[]): void {
  const written = threads.flatMap((own) => (own.label === undefined ? [] : [{ of: own, box: covers(own.label, own.label.text) }]));
  for (const thread of threads) {
    const cut = gaps(thread, [...hemmed, ...written.filter((count) => count.of !== thread).map(({ box }) => box)]);
    if (cut.length > 0) thread.gaps = cut.map((gap) => ({ x1: round(gap.x1), y1: round(gap.y1), x2: round(gap.x2), y2: round(gap.y2) }));
  }
}

/** The positions of a graph: where each node and each end of each link goes, in a box that fits, and the view that holds them. */
export function layout(graph: Graph): Layout {
  if (graph.nodes.length === 0) {
    const nothing = { x1: WIDTH / 2, y1: HEIGHT / 2, x2: WIDTH / 2, y2: HEIGHT / 2 };
    return {
      nodes: [],
      links: [],
      box: { width: WIDTH, height: HEIGHT },
      bounds: nothing,
      view: { x: 0, y: 0, width: WIDTH, height: HEIGHT },
    };
  }

  const heldNodes: Held[] = graph.nodes.map((node) => ({ ...node }));
  // the largest island drawn — the one at the middle of an opened view is no island to measure against
  const largest = Math.max(0, ...heldNodes.filter((node) => node.kind === 'island' && node.depth !== 0).map((node) => node.count ?? 0));
  const nodes: Measured[] = heldNodes.map((node) => measure(node, largest));
  const byId = new Map(nodes.map((measured) => [measured.node.id, measured]));
  // a link joins two nodes that are drawn, and never a node to itself
  const links: Thread[] = [];
  for (const { from, to, faded, label } of graph.links) {
    const source = byId.get(from)?.node;
    const target = byId.get(to)?.node;
    if (source && target && source !== target) links.push({ from, to, faded, label, source, target });
  }
  const walk = nodes.some(({ node }) => node.depth === 0);
  const drawn = walk ? bands(nodes) : null;
  const box = theBox(nodes, drawn);
  const cx = box.width / 2;
  const cy = box.height / 2;
  const random = chance();
  // the places the counts of the links are written at: the nodes keep off them
  const counts = ghosts(links);

  const forces: AnyForce[] = [
    forceManyBody<Held>().strength(walk ? -200 : -420),
    forceLink<Held, Thread>(links).distance(walk ? 75 : 90).strength(walk ? 0.2 : 0.5),
    collide(nodes, counts, 3, random),
    // a cluster is pulled to the middle, hard enough to stay off the walls; a walk is held by its bands
    forceX<Held>(cx).strength(walk ? 0 : 0.4),
    forceY<Held>(cy).strength(walk ? 0 : 0.8),
  ];
  if (drawn) {
    forces.push(bandForce(heldNodes, drawn, box));
    // every depth starts where it will stay: on its band, its nodes a golden turn apart; and a depth starts a turn after the one before, so two bands do not line up
    const facing = new Map<number, () => [number, number]>();
    for (const depth of drawn.keys()) {
      const turn = spiral();
      for (let k = 0; k < depth; k++) turn();
      facing.set(depth, turn);
    }
    for (const node of heldNodes) {
      const band = drawn.get(node.depth ?? 0);
      if (!band) continue;
      const [dx, dy] = facing.get(node.depth ?? 0)!();
      const middle = (band.inner + band.outer) / 2;
      node.x = cx + dx * middle * STRETCH;
      node.y = cy + dy * middle;
    }
  }
  // the walls answer last, after every force has pushed
  forces.push(walls(nodes, box));
  // the centre is the middle, held there
  for (const { node } of nodes) {
    if (node.depth === 0) {
      node.fx = cx;
      node.fy = cy;
    }
  }
  settle(heldNodes, forces, random);
  part(nodes, counts, box, random);
  // the names against the threads: a label moves, or the threads are cut around it — before the nodes are rounded
  const cleared = clear(
    nodes.map(({ node, half, wide, caption }) => ({
      id: node.id,
      x: node.x ?? cx,
      y: node.y ?? cy,
      centre: node.depth === 0,
      half,
      wide,
      lines: NAME_LINE + (caption === undefined ? 0 : COUNT_LINE),
    })),
    links.map(({ source, target }) => ({ x1: source.x ?? cx, y1: source.y ?? cy, x2: target.x ?? cx, y2: target.y ?? cy })),
    box,
  );

  const placed: PlacedNode[] = nodes.map((measured) => {
    const { node, r, half, square, name, caption, hw, up, down, wide } = measured;
    // the last resort: held inside the box, with room for the name
    const x = round(Math.max(hw + edge(box.width), Math.min(box.width - hw - edge(box.width), node.x ?? cx)));
    const y = round(Math.max(up + edge(box.width), Math.min(box.height - down - edge(box.width), node.y ?? cy)));
    const lines = NAME_LINE + (caption === undefined ? 0 : COUNT_LINE);
    // where the pass put the label, on the node as it is written — a decimal
    const { side, label, nameX, nameY } = labelled({ half, wide, lines }, x, y, cleared.get(node.id)!.side);
    return {
      node,
      x,
      y,
      r,
      half,
      square,
      name,
      side,
      nameX,
      nameY,
      ...(caption === undefined ? {} : { caption, countY: nameY + COUNT_LINE }),
      // the box the collision kept: the shape and the name under it, less the hair
      box: { x1: x - (hw - HAIR), y1: y - (up - HAIR), x2: x + (hw - HAIR), y2: y + (down - HAIR) },
      label,
    };
  });
  const spots = new Map(placed.map((spot) => [spot.node.id, spot]));
  // what a node draws — its shape and its written name, a unit around each for the halo: what a link's label keeps off
  const ink: Box[] = placed.flatMap(({ x, y, half, label }) => [
    { x1: x - half - 1, y1: y - half - 1, x2: x + half + 1, y2: y + half + 1 },
    { x1: label.x1 - 1, y1: label.y1 - 1, x2: label.x2 + 1, y2: label.y2 + 1 },
  ]);
  // the threads, from the centre of a node to the centre of another: what a count keeps off — the threads of the OTHER bridges
  const lines: Segment[] = links.map(({ from, to }) => {
    const source = spots.get(from)!;
    const target = spots.get(to)!;
    return { x1: source.x, y1: source.y, x2: target.x, y2: target.y };
  });
  const threads: PlacedLink[] = links.map(({ from, to, faded, label }, at) => {
    const line = lines[at]!;
    if (label === undefined) return { from, to, ...line, ...(faded === undefined ? {} : { faded }) };
    const count = { text: label, ...labelSpot(line, label, ink, lines.filter((other) => other !== line)) };
    // written: ink to the counts of the bridges after it
    ink.push(covers(count, label));
    return { from, to, ...line, ...(faded === undefined ? {} : { faded }), label: count };
  });
  // the labels that could not move: no thread is drawn through them, nor through the count of another bridge
  const hemmed = placed.filter(({ node }) => cleared.get(node.id)!.hemmed).map(({ label }) => label);
  shield(threads, hemmed);

  // everything drawn: the boxes of the nodes — a label moved out of its box included —, and the labels of the links where they are written
  const bounds: Box = {
    x1: Math.min(...placed.map(({ box, label }) => Math.min(box.x1, label.x1))),
    y1: Math.min(...placed.map(({ box, label }) => Math.min(box.y1, label.y1))),
    x2: Math.max(...placed.map(({ box, label }) => Math.max(box.x2, label.x2))),
    y2: Math.max(...placed.map(({ box, label }) => Math.max(box.y2, label.y2))),
  };
  for (const { label } of threads) {
    if (label === undefined) continue;
    const half = textWidth(label.text, THREAD_PX) / 2;
    bounds.x1 = Math.min(bounds.x1, label.x - half);
    bounds.x2 = Math.max(bounds.x2, label.x + half);
    bounds.y1 = Math.min(bounds.y1, label.y - 9);
    bounds.y2 = Math.max(bounds.y2, label.y + 3);
  }

  return { nodes: placed, links: threads, box, bounds, view: theView(bounds, box) };
}
