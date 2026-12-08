// SPDX-License-Identifier: Apache-2.0

// Where the nodes go. `d3-force` gives the forces — the charge, the links,
// the pulls to the middle — and nothing of its own keeps time: the
// integrator is ours, `tick()` written here and run to its end at once. No
// timer is started, not even one stopped in the same task; nothing is left
// on the main thread; and the same graph gives the same positions in a test
// and in the page (the source of chance is seeded here). The map derives
// the positions from the graph, so they are found again when it changes.
//
// The collision is ours, in place of d3's `forceCollide`: that one knows
// circles alone, and a node here is a circle with its NAME under it. Each
// node keeps a BOX — as wide as the wider of the two, as tall as both —
// and no two boxes meet: the labels never sit on a circle, never on one
// another. A plain pass over every pair, as `forceCollide` goes: a graph
// holds at most about a hundred and thirty nodes, so it is walked left to
// right and stops at the first node too far to meet the one in hand. On
// the largest walk — three depths of forty, a hundred and twenty-four
// nodes — the pass costs, in Node 24, 6.4 ms of the 33 the layout takes
// once the engine is warm, and 8 of 49 on the first, cold, call; over
// every pair, with no early-out, the same layout takes 38 — and gives the
// same positions (measured 2026-12-09). The count a bridge carries is a
// body too: a box that follows the middle of its thread and that the
// nodes keep off, so the count is written whole.
//
// The DOM is Svelte's: no d3-selection, no d3-zoom — this module knows
// numbers alone, and no language: the words a node shows are the page's,
// and their width is ESTIMATED here, never measured (a test has no
// metrics, and the same graph must give the same positions everywhere).
//
// A graph with a centre — a walk, an island opened — is drawn in BANDS,
// one a depth, ellipses as wide as the box. A band is as wide as what it
// holds: its area is the sum of the room its nodes take, boxes and all. A
// ring would not do — forty nodes of the first depth, names and all, ask
// for some six thousand pixels of it, and the ring the largest box offers
// has a thousand and six hundred: the surplus would be squeezed onto the
// next ring, that one onto the last, and the last against the walls. So
// each band has
// walls of its own, answering at every step, and a node two steps out is
// drawn smaller than its neighbour of the first step: the first step is
// the nearest, and the largest. A small walk makes thin bands: rings.
//
// A graph without a centre — the islands, the hits of a question — is a
// cluster, pulled to the middle hard enough to stay off the walls.
//
// THE BOX grows with what is drawn — the room the nodes take with their
// names, times a factor; for a walk, the room its bands ask for —, never
// below the box it always had (660 × 440) and never above 1590 × 1060: a
// memory of islands and a walk of three depths fit under it. The forces
// work in a room that fits; the view scales it to the frame.
//
// THE VIEW is what the page scales (`viewBox`): the smallest box of the
// page's ratio — 3 : 2, so the page never jumps when the graph changes —
// around everything drawn, the labels of the links included, and a
// margin. A link's label is written on its thread where no node's box
// is (`labelSpot`). It never grows past the box (nothing is zoomed OUT of), and
// never shrinks below 480 × 320: a focus and three neighbours would else
// fill the frame — a circle a hundred pixels wide, a name as large as a
// heading.
//
// The walls answer while the layout is still being found — a node pushed
// past one is put back inside before the next step, so the collision still
// has every step to part it from its neighbours — and they answer the box
// of a node, name and all: a label never leaves the view. When the run is
// over the boxes are parted for good, and a clamp stays as the last
// resort alone.

import {
  forceLink,
  forceManyBody,
  forceX,
  forceY,
  type Force,
  type SimulationLinkDatum,
  type SimulationNodeDatum,
} from 'd3-force';
import { graphemes, islandOf, shortName, type Graph, type GraphLink, type GraphNode, type NodeKind } from './graph';

/** The ratio of the map on the page, width over height: the box and the view keep it, so the page never jumps when the graph changes. */
export const RATIO = 1.5;
/** The box the layout works in, at its smallest: the box it always had. */
export const WIDTH = 660;
export const HEIGHT = 440;
/** And at its largest — the 1600 of the design at the exact ratio of the page: the largest graphs the API can answer are laid out under it, and the few that would ask for more are held by its walls. */
export const WIDEST = 1590;
/** The view at its smallest, width and height. Why not the 300 × 200 that was enough for a circle: a name is 12 units tall in the box, and on the canvas of the Search (about 700 pixels) a view of 480 draws it at 17 — 300 would draw it at 28, and the centre of a focus a hundred pixels wide. */
export const LEAST_VIEW = 480;

/** A band is an ellipse, as wide as the box is: a depth has more room beside than above. */
export const STRETCH = 1.35;
/** How far from the middle the first band begins. */
const FIRST_BAND = 80;

/**
 * The margin the walls leave around what is drawn, and the view around
 * what it holds: 6 % of the larger side at least, 12 units at least. The
 * same share for both, so a drawing that spans the box from wall to wall
 * gets the box whole for its view — the margin it has is the margin it
 * asks — and one that needs less gets a view that holds it, margin and
 * all, with never a zoom out of the box.
 */
const EDGE = 0.06;
const EDGE_LEAST = 12;

/**
 * How much of a band its nodes may fill, boxes and all, and the space
 * left between two bands. At 0.6 the largest walk of the fixtures — forty
 * steps a depth, three deep, short names — asks for a box of 1261 and is
 * parted with room to spare. A walk of long names (every step a note of
 * its own, titled) asks for more than the cap, and is held by the walls
 * with no two names on one another — not with every name off every
 * circle: what the cap leaves no room for stays as it is (`part`).
 * (Measured 2026-12-09.)
 */
const PACKED = 0.6;
const GAP_BAND = 6;

/**
 * The room the box gives a cluster, over the area its nodes take with
 * their names: four times. The largest search (forty hits, forty tags) is
 * parted with room to spare in a box of 1452, and its view covers 86 % of
 * that width; at six the box would be the cap, and the view 78 % of it —
 * the same nodes, further from the walls they never reach (measured
 * 2026-12-09).
 */
const ROOM = 4;

/* d3-force's own numbers, written here because its simulation is not
   used: where the layout has settled (a tenth of a percent above, the next
   hundred ticks move a node by a fraction of a pixel and cost as much as
   all the ones before), how the steps shrink, how a velocity is damped. */
const ALPHA_MIN = 0.01;
const ALPHA_DECAY = 1 - 0.001 ** (1 / 300);
const VELOCITY_DECAY = 0.6;

/** The golden angle: two bands start a turn apart, so their nodes do not line up. */
const GOLDEN = Math.PI * (3 - Math.sqrt(5));

/* The name of a node as the page draws it (`Map`): 12 units in the box, a
   line of 14, its baseline 11 below the line's top; the count of an island
   under it, 11 units, a line of 13, its baseline 10 down; and 3 between
   the shape and the name. The numbers are the layout's own: the page draws
   by them (`nameY`, `countY`). */
const NAME_PX = 12;
const NAME_LINE = 14;
const NAME_BASE = 11;
const COUNT_PX = 11;
const COUNT_LINE = 13;
const COUNT_BASE = 10;
const LABEL_GAP = 3;
/**
 * The room on each side of a name, beyond the estimate of its text, and
 * the room a node keeps on every side of what it draws over the whole
 * run. Together they part two names on one line by eleven units: a word
 * space is three, and at a word's width apart «green tea» and
 * «programmazione» read as one name — the eye saw it. The hair is also
 * more than the rounding of a position to a decimal can take from the
 * room between two boxes, so no two meet once they are written, and no
 * name sits against a circle.
 */
const LABEL_PAD = 5;
const HAIR = 0.5;
/** The label of a link: 11 units, its baseline this much above the point of the thread it is written at. */
const THREAD_PX = 11;
export const THREAD_BASE = 5;
/** Where along its thread a link's label may be written, the middle first; and, when the thread is taken everywhere, where beside it. */
const ALONG = [0.5, 0.42, 0.58, 0.35, 0.65, 0.28, 0.72, 0.2, 0.8, 0.12, 0.88];
const BESIDE = [0.5, 0.42, 0.58, 0.35, 0.65];

/**
 * How many graphemes of a name the eye is given, by what the node is;
 * two steps out and further, the first step being the nearest and the
 * largest, twelve. The cut is `shortName`'s: by graphemes, and the mark of
 * what is left.
 */
const SHOWN: Record<NodeKind, number> = { island: 32, center: 24, note: 24, entity: 20, more: 8 };
const SHOWN_FAR = 12;

/**
 * An island's radius: 9 at the least, 34 at the most, and between the two
 * it grows with the square root of the count — from the least by the
 * share `sqrt(count / largest)` of the way to the most. The least is a
 * dot on the Home, where the map is 720 pixels wide whatever the box:
 * there 9 draws at 10 px, under a name 13 high, and it is seen (measured
 * 2026-12-09 on the islands of the fixtures, in a view of 643 units); the
 * most is one and a half times the centre of a focus, so the largest
 * island — the facts, in every memory — is the first thing the eye finds
 * and never a wall.
 */
export const ISLAND_LEAST = 9;
export const ISLAND_MOST = 34;
/** The centre of a focus — and of an island opened, which has no island to be larger or smaller than. */
const CENTRE = 22;
/** Half the side of the square of the area of a circle: a rounded square and a circle of one count take the same room. */
const SQUARE = Math.sqrt(Math.PI) / 2;
/** The corner of that square: two fifths of its half-side. */
export const CORNER = 0.4;

/**
 * What a grapheme takes, in em of the size it is drawn at. The figures are
 * the ADVANCES of the font the page draws a name with on a Mac — SF Pro,
 * the `system-ui` of the stack, read in the browser at 12 px in its
 * semi-bold, the weight of an island's name and the widest the page
 * draws —, each class rounded UP to its widest letter, so every letter of
 * the font is met before the factor:
 *
 *   - a combining mark adds nothing: an accent over a letter (a grapheme
 *     of marks alone, or a mark cut loose where there is no segmenter);
 *   - an emoji is 1.25 (it is drawn larger than a letter), a grapheme of
 *     the wide scripts — Han, kana, Hangul, the fullwidth forms — and the
 *     ellipsis 1;
 *   - the widest letters: `W` 1.00, `m` 0.92, `M` 0.90, `w` 0.83;
 *   - `b d g p q` and the digits are 0.68 (0.64–0.68);
 *   - the rest of the lowercase of Latin is 0.63 (0.55–0.62);
 *   - `f t` are 0.40, `r` 0.42, `i j l I` 0.31;
 *   - an uppercase letter is 0.79 for the wide ones (D G H N O Q U),
 *     0.74 for the others but the narrow, 0.66 for E F J L T;
 *   - the points and the apostrophes 0.34, the brackets 0.42, the hyphen
 *     0.49, a space 0.28 (0.25); a letter with its accent is the letter;
 *   - a letter of another script — Greek and Cyrillic, the widest, at
 *     0.65 — is 0.68.
 *
 * All of it is then taken 1.08 times. SF is met before the factor, and so
 * are Segoe UI and Roboto, narrower than it; the factor is for the fonts
 * that come after them in the stack on a machine without those — DejaVu
 * Sans Bold, the sans of many a Linux, is wider still by a few per cent,
 * and there a long name may overrun its box by a hair, which the pad and
 * the hair around every name absorb. So the estimate is over the real
 * width in the common cases, never under: a name keeps more room than it
 * needs, and never less.
 */
const SAFETY = 1.08;
const MARK = /^\p{M}+$/u;
const EMOJI = /\p{Extended_Pictographic}/u;
const WIDE = /\p{Script=Han}|\p{Script=Hiragana}|\p{Script=Katakana}|\p{Script=Hangul}|[\uFF01-\uFF60\uFFE0-\uFFE6…]/u;
const UPPER = /\p{Uppercase}/u;
/** What a sign of the ASCII table takes: the rest of its characters fall back on `OTHER`. */
const SIGNS: Record<string, number> = {
  '|': 0.29,
  '/': 0.33,
  '\\': 0.33,
  '.': 0.34,
  ',': 0.34,
  ';': 0.34,
  ':': 0.34,
  "'": 0.34,
  '·': 0.34,
  '(': 0.42,
  ')': 0.42,
  '[': 0.42,
  ']': 0.42,
  '{': 0.42,
  '}': 0.42,
  '-': 0.49,
  '°': 0.49,
  '–': 0.62,
  '_': 0.62,
  '#': 0.66,
  '“': 0.53,
  '”': 0.53,
  '"': 0.54,
  '&': 0.74,
  '—': 0.9,
  '@': 1,
  '%': 1,
};
/**
 * A character nothing else names: a sign the table does not hold, a
 * letter of another script — Greek and Cyrillic, the widest, at 0.65.
 */
const OTHER = 0.68;
const SPACE = 0.28;
/** The table of the ASCII characters, by class: a letter of it is found here in one look. */
const ASCII: Record<string, number> = {};
for (const [letters, em] of [
  ['W', 1],
  ['m', 0.92],
  ['M', 0.9],
  ['w', 0.83],
  ['bdgpq0123456789', 0.68],
  ['acehknosuvxyz', 0.63],
  ['ft', 0.4],
  ['r', 0.42],
  ['ijlI', 0.31],
  ['GHNOQUD', 0.79],
  ['ABCKPRSVXYZ', 0.74],
  ['EFLTJ', 0.66],
] as const) {
  for (const letter of letters) ASCII[letter] = em;
}

/** A box of the map: its corners, from the top left to the bottom right. */
export interface Box {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

/** The view of the map — its `viewBox`: the page scales it to the frame. */
export interface View {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface PlacedNode {
  node: GraphNode;
  x: number;
  y: number;
  /** The radius of its circle — or, for an island by type, of the circle of the area of its rounded square. */
  r: number;
  /** Half the side of what is drawn: the circle's radius, or the rounded square's half-side. */
  half: number;
  /** An island by type: a rounded square (`<rect rx>`). Everything else, a circle. */
  square: boolean;
  /** The name as the eye reads it: its first graphemes and «…» when it is long — shorter two steps out. */
  name: string;
  /** Where its name is written: the baseline, from the centre of the node — under the shape, never inside it. */
  nameY: number;
  /** The count of an island, as the page worded it; nothing for the rest. */
  caption?: string;
  /** Where the count is written, under the name. */
  countY?: number;
  /** The box it keeps: as wide as the wider of its shape and its name, as tall as both. No two meet. */
  box: Box;
  /** The box of its name (and of its count): under the shape, never inside it. */
  label: Box;
}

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

/** A node while the forces hold it: its place is theirs to move. */
type Held = GraphNode & SimulationNodeDatum;
/** Whether a place is held: the centre, by `fx` and `fy` — and the place of a count, which only follows its thread. */
const held = (node: SimulationNodeDatum): boolean => node.fx !== undefined && node.fx !== null;
/** A link while the forces hold its ends: both are nodes of the graph, never the id of one. */
type Thread = GraphLink & { source: Held; target: Held };
/** Any of the forces: the link's datum is the type's second argument, unused by the force itself. */
type AnyForce = Force<Held, SimulationLinkDatum<Held>>;

/** A node measured: what it draws, and the box it KEEPS — what it draws and a hair on every side. */
interface Measured {
  node: Held;
  r: number;
  half: number;
  square: boolean;
  name: string;
  caption?: string;
  /** Half the width of its name — the wider line of the two. */
  wide: number;
  /** Half the width of the box it keeps. */
  hw: number;
  /** How far the box reaches above the node's centre, and below. */
  up: number;
  down: number;
  /** The box read as a circle is: its centre below the node's, its half-height. */
  off: number;
  hh: number;
}

/** A band of a walk: between two rings, for the nodes of one depth. */
interface Band {
  inner: number;
  outer: number;
}

/** What collides — a node measured, or the place a link's count is written at: its box, around a place the forces may hold. */
interface Body {
  node: SimulationNodeDatum;
  hw: number;
  up: number;
  down: number;
  off: number;
  hh: number;
}

/**
 * The place a link's count is written at: a box without a force of its
 * own, following the middle of its thread, that the nodes keep off as
 * they keep off one another. Nothing else reserved that room — three
 * islands' names could close around the middle of a bridge, and the
 * count had nowhere to go but over them —; the count is written over it,
 * whole, and `labelSpot` has only to confirm the middle.
 */
interface Ghost extends Body {
  /** The ends of the thread it follows, both drawn. */
  thread: { source: Held; target: Held };
}

/** The box of a count: 11 units, from nine above its baseline to three below, and the halo around it. */
const GHOST_HALF = 7;
/** Where the box of a count sits against the point of its thread: its baseline is `THREAD_BASE` above the point, its middle three more. */
const GHOST_OFF = -(THREAD_BASE + 3);

/**
 * The ghosts of the links that carry a count. Their places are found by
 * `follow`: a ghost is never a force's to move, only the middle of its
 * thread's to follow.
 */
function ghosts(links: Thread[]): Ghost[] {
  return links.flatMap(({ label, source, target }) => {
    if (label === undefined) return [];
    // held (`fx`, `fy`): the collision moves the nodes away from it, never it
    const node: SimulationNodeDatum = { x: 0, y: 0, vx: 0, vy: 0, fx: 0, fy: 0 };
    return [
      {
        node,
        thread: { source, target },
        hw: textWidth(label, THREAD_PX) / 2 + 3,
        hh: GHOST_HALF,
        up: GHOST_HALF - GHOST_OFF,
        down: GHOST_HALF + GHOST_OFF,
        off: GHOST_OFF,
      },
    ];
  });
}

/** The ghosts to the middles of their threads — where each node is heading, or where it is. */
function follow(ghosts: Ghost[], heading: boolean): void {
  for (const { node, thread } of ghosts) {
    const { source, target } = thread;
    node.x = ((source.x ?? 0) + (target.x ?? 0) + (heading ? (source.vx ?? 0) + (target.vx ?? 0) : 0)) / 2;
    node.y = ((source.y ?? 0) + (target.y ?? 0) + (heading ? (source.vy ?? 0) + (target.vy ?? 0) : 0)) / 2;
    node.fx = node.x;
    node.fy = node.y;
  }
}

/** How the eye reads a name: its first graphemes by what the node is, shorter two steps out. */
function shown(node: GraphNode): string {
  const far = (node.depth ?? 0) >= 2;
  return shortName(node.label, far ? Math.min(SHOWN[node.kind], SHOWN_FAR) : SHOWN[node.kind]);
}

/** What one grapheme takes, in em: its class in the table above. */
function taken(grapheme: string): number {
  if (MARK.test(grapheme)) return 0;
  if (EMOJI.test(grapheme)) return 1.25;
  if (WIDE.test(grapheme)) return 1;
  if (/\s/u.test(grapheme)) return SPACE;
  // the letter under its accent, however it was typed: `è` is an `e`
  for (const char of grapheme.normalize('NFD')) {
    if (MARK.test(char)) continue;
    const em = ASCII[char] ?? SIGNS[char];
    if (em !== undefined) return em;
    return UPPER.test(char) ? 0.79 : OTHER;
  }
  return 0;
}

/** The width a text takes, in units of the box, ESTIMATED: the numbers and their origin are at `SAFETY`. */
export function textWidth(text: string, px: number): number {
  let em = 0;
  for (const grapheme of graphemes(text)) em += taken(grapheme);
  return em * SAFETY * px;
}

/**
 * The radius of a node, by what it is and how far it is. An island grows
 * with the notes in it — from `ISLAND_LEAST` to `ISLAND_MOST`, by the
 * square root of its share of `largest`, the greatest count among the
 * islands drawn (without it an island is the largest); a node two steps
 * out or more is smaller than its neighbour of the first step.
 */
export function radius(node: GraphNode, largest = node.count ?? 0): number {
  const far = (node.depth ?? 0) >= 2;
  switch (node.kind) {
    case 'island':
      if (node.depth === 0) return CENTRE;
      return ISLAND_LEAST + (ISLAND_MOST - ISLAND_LEAST) * Math.sqrt(largest > 0 ? Math.min(node.count ?? 0, largest) / largest : 0);
    case 'center':
      return CENTRE;
    case 'note':
      return node.depth === 0 ? 14 : far ? 7 : 9;
    default:
      return far ? 8 : 13;
  }
}

/** A node measured: its shape, the name it shows, and the box it keeps. */
function measure(node: Held, largest: number): Measured {
  const r = radius(node, largest);
  const square = node.kind === 'island' && islandOf(node.id)?.kind === 'type';
  const half = square ? r * SQUARE : r;
  const name = shown(node);
  const caption = node.kind === 'island' && node.count !== undefined ? (node.caption ?? String(node.count)) : undefined;
  const lines = NAME_LINE + (caption === undefined ? 0 : COUNT_LINE);
  const wide = Math.max(textWidth(name, NAME_PX), caption === undefined ? 0 : textWidth(caption, COUNT_PX)) + 2 * LABEL_PAD;
  const up = half + HAIR;
  const down = half + LABEL_GAP + lines + HAIR;
  return {
    node,
    r,
    half,
    square,
    name,
    ...(caption === undefined ? {} : { caption }),
    wide: wide / 2,
    hw: Math.max(half, wide / 2) + HAIR,
    up,
    down,
    off: (down - up) / 2,
    hh: (down + up) / 2,
  };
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
 * order, so every force sees what it would see there: every node numbered
 * (its forces keep their arrays by that number), a held node where it is
 * held; then the forces on the velocities, the velocities — damped — on
 * the positions.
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
    const outer = Math.sqrt(inner ** 2 + room / (PACKED * Math.PI * STRETCH));
    drawn.set(depth, { inner, outer });
    inner = outer + GAP_BAND;
  }
  return drawn;
}

/** The margin the walls of a box leave: 6 % of its larger side at least, 12 units at least. */
const edge = (width: number): number => Math.max(EDGE_LEAST, EDGE * width);

/**
 * The box the nodes are laid out in. A cluster asks for the room its
 * nodes take with their names, times `ROOM`; a walk for the room of its
 * bands — the outermost ring and the boxes that hang beyond it, the
 * margin inside —, by its height (the ellipse is taller than the box is
 * wide, at the page's ratio). Never below the box of today, never above
 * the cap; always the ratio of the page.
 */
function theBox(nodes: Measured[], drawn: Map<number, Band> | null): { width: number; height: number } {
  const room = nodes.reduce((sum, { hw, up, down }) => sum + 2 * hw * (up + down), 0);
  let width = Math.max(WIDTH, Math.sqrt(room * ROOM * RATIO));
  // a walk with a centre and nothing around it has no band to make room for
  if (drawn !== null && drawn.size > 0) {
    const last = Math.max(...drawn.keys());
    const outer = drawn.get(last)!.outer;
    const beyond = nodes.filter(({ node }) => node.depth === last);
    const hangLow = Math.max(...beyond.map(({ up, down }) => Math.max(up, down)));
    const hangWide = Math.max(...beyond.map(({ hw }) => hw));
    // with the margin inside: 6 % of the width on each side is 9 % of the height
    const byHeight = (2 * (outer + hangLow)) / (1 - 3 * EDGE);
    const byWidth = (2 * (outer * STRETCH + hangWide)) / (1 - 2 * EDGE);
    width = Math.max(width, byHeight * RATIO, byWidth);
  }
  width = Math.min(WIDEST, width);
  return { width, height: width / RATIO };
}

/**
 * The order the pairs are walked in: the nodes by their place on the
 * axis, left to right — and by their number when two share it, so the
 * same graph is walked the same way at every run. Sorted anew at each
 * pass: the nodes move.
 */
function byX(at: Float64Array, order: number[]): void {
  order.sort((p, q) => at[p]! - at[q]! || p - q);
}

/**
 * The collision of the boxes, the way d3's `forceCollide` works: on the
 * velocities, where each node is heading (`x + vx`), a few times a tick,
 * every pair once — and undone on the axis where the overlap is smaller.
 * The lighter box takes the larger share (by area, as d3 weighs a circle
 * by its square), and a held node none. The pass is plain, over every
 * pair — but walked left to right, so it stops at the first node too far
 * right to meet the one in hand: a node meets its near neighbours, not
 * the whole graph.
 */
function collide(nodes: Measured[], ghosts: Ghost[], iterations: number, random: () => number): AnyForce {
  const bodies: Body[] = [...nodes, ...ghosts];
  const order = bodies.map((_, at) => at);
  const headed = new Float64Array(bodies.length);
  const widest = Math.max(...bodies.map(({ hw }) => hw));
  return () => {
    for (let pass = 0; pass < iterations; pass++) {
      follow(ghosts, true);
      bodies.forEach(({ node }, at) => (headed[at] = (node.x ?? 0) + (node.vx ?? 0)));
      byX(headed, order);
      for (let at = 0; at < order.length; at++) {
        const a = bodies[order[at]!]!;
        const ax = headed[order[at]!]!;
        const ay = (a.node.y ?? 0) + (a.node.vy ?? 0) + a.off;
        for (let ahead = at + 1; ahead < order.length; ahead++) {
          const b = bodies[order[ahead]!]!;
          const dx = headed[order[ahead]!]! - ax;
          if (dx >= a.hw + widest) break;
          const overX = a.hw + b.hw - dx;
          if (overX <= 0) continue;
          const dy = (b.node.y ?? 0) + (b.node.vy ?? 0) + b.off - ay;
          const overY = a.hh + b.hh - Math.abs(dy);
          if (overY <= 0) continue;
          const share = held(a.node) ? 0 : held(b.node) ? 1 : (b.hw * b.hh) / (a.hw * a.hh + b.hw * b.hh);
          if (overX < overY) {
            const way = dx < 0 ? -1 : dx > 0 ? 1 : random() < 0.5 ? -1 : 1;
            a.node.vx = (a.node.vx ?? 0) - way * overX * share;
            b.node.vx = (b.node.vx ?? 0) + way * overX * (1 - share);
          } else {
            const way = dy < 0 ? -1 : dy > 0 ? 1 : random() < 0.5 ? -1 : 1;
            a.node.vy = (a.node.vy ?? 0) - way * overY * share;
            b.node.vy = (b.node.vy ?? 0) + way * overY * (1 - share);
          }
        }
      }
    }
  };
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
      node.x = box.width / 2 + nx * toward * STRETCH;
      node.y = box.height / 2 + ny * toward;
      const radial = vx * nx + vy * ny;
      const wanted = toward === band.outer ? -Math.abs(radial) / 2 : Math.abs(radial) / 2;
      node.vx = vx + (wanted - radial) * nx;
      node.vy = vy + (wanted - radial) * ny;
    }
  };
}


/** Keep a node's box inside the box of the layout, its margin included: whether it had to be moved. */
function inside(node: Measured, box: { width: number; height: number }): boolean {
  const { node: at } = node;
  const x = at.x ?? 0;
  const y = at.y ?? 0;
  const vx = at.vx ?? 0;
  const vy = at.vy ?? 0;
  const room = edge(box.width);
  let kept = false;
  if (x - node.hw < room) {
    at.x = room + node.hw;
    at.vx = Math.abs(vx) / 2;
    kept = true;
  } else if (x + node.hw > box.width - room) {
    at.x = box.width - room - node.hw;
    at.vx = -(Math.abs(vx) / 2);
    kept = true;
  }
  if (y - node.up < room) {
    at.y = room + node.up;
    at.vy = Math.abs(vy) / 2;
    kept = true;
  } else if (y + node.down > box.height - room) {
    at.y = box.height - room - node.down;
    at.vy = -(Math.abs(vy) / 2);
    kept = true;
  }
  return kept;
}

/** The walls of the box, answering at every step: a node past one comes back inside, its velocity turned and halved. */
function walls(nodes: Measured[], box: { width: number; height: number }): AnyForce {
  return () => {
    for (const node of nodes) {
      if (!held(node.node)) inside(node, box);
    }
  };
}

/**
 * After the run, the boxes are parted for good: on the positions, pair by
 * pair, until no two meet — the velocities had done most of it, and what
 * is left is undone in a few dozen passes; the pass is walked left to
 * right, as the collision's. The boxes are a hair wider than what is
 * drawn, so two that merely touch here are apart on the page. The centre
 * is held; the bands are not enforced here: a node pushed a little out of
 * its band is seen by nobody, a label on a label by everybody. A box the
 * cap made too small for what it holds is left with what could not be
 * parted.
 */
function part(nodes: Measured[], ghosts: Ghost[], box: { width: number; height: number }, random: () => number): void {
  const PASSES = 120;
  const bodies: Body[] = [...nodes, ...ghosts];
  const order = bodies.map((_, at) => at);
  const placed = new Float64Array(bodies.length);
  const widest = Math.max(...bodies.map(({ hw }) => hw));
  /** The nodes by their place, left to right, as they are now. */
  const lineUp = (): void => {
    follow(ghosts, false);
    bodies.forEach(({ node }, at) => (placed[at] = node.x ?? 0));
    byX(placed, order);
  };
  /**
   * Whether two boxes meet: the smaller of their two overlaps is above
   * zero when they meet on both axes.
   */
  const meets = (a: Body, b: Body): boolean =>
    Math.min(
      a.hw + b.hw - Math.abs((b.node.x ?? 0) - (a.node.x ?? 0)),
      a.hh + b.hh - Math.abs((b.node.y ?? 0) + b.off - (a.node.y ?? 0) - a.off),
    ) > 0;
  /** Whether any two meet. */
  const crowded = (): boolean => {
    lineUp();
    for (let at = 0; at < order.length; at++) {
      const a = bodies[order[at]!]!;
      for (let ahead = at + 1; ahead < order.length; ahead++) {
        const b = bodies[order[ahead]!]!;
        // within a pass nothing moves; the first too far right ends the row
        if ((b.node.x ?? 0) - (a.node.x ?? 0) >= a.hw + widest) break;
        if (meets(a, b)) return true;
      }
    }
    return false;
  };
  for (let pass = 0; pass < PASSES && crowded(); pass++) {
    lineUp();
    for (let at = 0; at < order.length; at++) {
      const a = bodies[order[at]!]!;
      for (let ahead = at + 1; ahead < order.length; ahead++) {
        const b = bodies[order[ahead]!]!;
        const dx = (b.node.x ?? 0) - (a.node.x ?? 0);
        // within the pass a node only moves away from the ones on either side, so the first too far right ends the row
        if (dx >= a.hw + widest) break;
        const overX = a.hw + b.hw - Math.abs(dx);
        if (overX <= 0) continue;
        const dy = (b.node.y ?? 0) + b.off - (a.node.y ?? 0) - a.off;
        const overY = a.hh + b.hh - Math.abs(dy);
        if (overY <= 0) continue;
        const share = held(a.node) ? 0 : held(b.node) ? 1 : 0.5;
        if (overX < overY) {
          const way = dx < 0 ? -1 : dx > 0 ? 1 : random() < 0.5 ? -1 : 1;
          a.node.x = (a.node.x ?? 0) - way * overX * share;
          b.node.x = (b.node.x ?? 0) + way * overX * (1 - share);
        } else {
          const way = dy < 0 ? -1 : dy > 0 ? 1 : random() < 0.5 ? -1 : 1;
          a.node.y = (a.node.y ?? 0) - way * overY * share;
          b.node.y = (b.node.y ?? 0) + way * overY * (1 - share);
        }
      }
    }
    // and inside the walls, where a push may have sent a node
    for (const node of nodes) {
      if (!held(node.node)) inside(node, box);
    }
  }
}

/** The area two boxes share: zero when they are apart. */
const shared = (a: Box, b: Box): number =>
  Math.max(0, Math.min(a.x2, b.x2) - Math.max(a.x1, b.x1)) * Math.max(0, Math.min(a.y2, b.y2) - Math.max(a.y1, b.y1));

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
 * for it.
 */
export function labelSpot(
  thread: { x1: number; y1: number; x2: number; y2: number },
  text: string,
  ink: Box[],
): { x: number; y: number } {
  const half = textWidth(text, THREAD_PX) / 2 + 1;
  const at = (share: number): { x: number; y: number } => ({
    x: thread.x1 + (thread.x2 - thread.x1) * share,
    y: thread.y1 + (thread.y2 - thread.y1) * share - THREAD_BASE,
  });
  // the way beside the thread: its normal, and how far — the count's near edge a hair off the thread
  const length = Math.hypot(thread.x2 - thread.x1, thread.y2 - thread.y1) || 1;
  const beside = { x: -(thread.y2 - thread.y1) / length, y: (thread.x2 - thread.x1) / length };
  const off = half + 3;
  const places = [
    ...ALONG.map((share) => ({ share, side: 0 })),
    ...BESIDE.flatMap((share) => [1, -1].map((side) => ({ share, side }))),
  ];
  let best = { spot: at(ALONG[0]!), over: Infinity };
  for (const { share, side } of places) {
    const on = at(share);
    const spot = side === 0 ? on : { x: on.x + beside.x * side * off, y: on.y + beside.y * side * off };
    const written: Box = { x1: spot.x - half, y1: spot.y - 9, x2: spot.x + half, y2: spot.y + 3 };
    const over = ink.reduce((sum, box) => sum + shared(written, box), 0);
    if (over === 0) return { x: round(spot.x), y: round(spot.y) };
    if (over < best.over) best = { spot, over };
  }
  return { x: round(best.spot.x), y: round(best.spot.y) };
}

/** A position rounded to a decimal: the attribute carries no more. */
const round = (value: number): number => Math.round(value * 10) / 10;

/** The view: the smallest box of the page's ratio around what is drawn and its margin, inside the box. */
function theView(bounds: Box, box: { width: number; height: number }): View {
  const width = bounds.x2 - bounds.x1;
  const height = bounds.y2 - bounds.y1;
  // the margin is 6 % of the view's own larger side, 12 units at least. With 12, the view
  // holds what is drawn and 24 more; with 6 %, the view is what is drawn over (1 − 2 × 6 %)
  // — and the height, three margins of it: the larger of the two answers is the one that holds
  const asked = Math.max(
    LEAST_VIEW,
    width + 2 * EDGE_LEAST,
    (height + 2 * EDGE_LEAST) * RATIO,
    width / (1 - 2 * EDGE),
    (height * RATIO) / (1 - 3 * EDGE),
  );
  // never past the box: what does not fit is not zoomed out of. What comes within two units of it is the box: the walls kept it there, nobody sees two units of zoom, and the page reads a whole number
  if (asked >= box.width - 2) return { x: 0, y: 0, width: box.width, height: box.height };
  // the height is rounded UP to a decimal, and the width follows it: the ratio is kept exactly, and nothing is cut by a rounding
  const viewHeight = Math.ceil((asked / RATIO) * 10) / 10;
  const viewWidth = Math.round(viewHeight * RATIO * 100) / 100;
  const within = (at: number, size: number, whole: number): number => round(Math.max(0, Math.min(whole - size, at)));
  return {
    x: within((bounds.x1 + bounds.x2) / 2 - viewWidth / 2, viewWidth, box.width),
    y: within((bounds.y1 + bounds.y2) / 2 - viewHeight / 2, viewHeight, box.height),
    width: viewWidth,
    height: viewHeight,
  };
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
    // every depth starts where it will stay: on its band, its nodes a space apart
    const ofDepth = new Map<number, number>();
    for (const node of heldNodes) ofDepth.set(node.depth ?? 0, (ofDepth.get(node.depth ?? 0) ?? 0) + 1);
    const started = new Map<number, number>();
    for (const node of heldNodes) {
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

  const placed: PlacedNode[] = nodes.map((measured) => {
    const { node, r, half, square, name, caption, wide, hw, up, down } = measured;
    // the last resort: held inside the box, with room for the name
    const x = round(Math.max(hw + edge(box.width), Math.min(box.width - hw - edge(box.width), node.x ?? cx)));
    const y = round(Math.max(up + edge(box.width), Math.min(box.height - down - edge(box.width), node.y ?? cy)));
    const lines = NAME_LINE + (caption === undefined ? 0 : COUNT_LINE);
    return {
      node,
      x,
      y,
      r,
      half,
      square,
      name,
      nameY: half + LABEL_GAP + NAME_BASE,
      ...(caption === undefined ? {} : { caption, countY: half + LABEL_GAP + NAME_LINE + COUNT_BASE }),
      // what it draws: the box it keeps, less the hair
      box: { x1: x - (hw - HAIR), y1: y - (up - HAIR), x2: x + (hw - HAIR), y2: y + (down - HAIR) },
      label: { x1: x - wide, y1: y + half + LABEL_GAP, x2: x + wide, y2: y + half + LABEL_GAP + lines },
    };
  });
  const spots = new Map(placed.map((spot) => [spot.node.id, spot]));
  // what a node draws — its shape and its written name, a unit around each for the halo: what a link's label keeps off
  const ink: Box[] = placed.flatMap(({ x, y, half, label }) => [
    { x1: x - half - 1, y1: y - half - 1, x2: x + half + 1, y2: y + half + 1 },
    { x1: label.x1 - 1, y1: label.y1 - 1, x2: label.x2 + 1, y2: label.y2 + 1 },
  ]);
  const threads = links.map(({ from, to, faded, label }) => {
    const source = spots.get(from)!;
    const target = spots.get(to)!;
    const line = { x1: source.x, y1: source.y, x2: target.x, y2: target.y };
    return {
      from,
      to,
      ...line,
      ...(faded === undefined ? {} : { faded }),
      ...(label === undefined ? {} : { label: { text: label, ...labelSpot(line, label, ink) } }),
    };
  });

  // everything drawn: the boxes of the nodes, and the labels of the links where they are written
  const bounds: Box = {
    x1: Math.min(...placed.map(({ box }) => box.x1)),
    y1: Math.min(...placed.map(({ box }) => box.y1)),
    x2: Math.max(...placed.map(({ box }) => box.x2)),
    y2: Math.max(...placed.map(({ box }) => box.y2)),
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
