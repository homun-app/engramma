// SPDX-License-Identifier: Apache-2.0

// A thread never crosses a name. A thread is a segment from the centre
// of a node to the centre of another, drawn under the shapes
// (`PlacedLink`); the collision (`collide.ts`) parts the boxes of the
// nodes — shape and name —, but a thread is no body: it could pass under
// the name of a third node, or under the name of its own (a node whose
// neighbour lay under its name). The halo of the wash interrupted it
// around the letters, and the eye still read «tè» and «fotografia» cut
// through.
//
// THE PASS (`clear`) runs once the forces have settled and the boxes are
// parted, and before the nodes are rounded: nothing moves but the NAMES,
// and the same graph gives the same places. Each node in turn — the
// centre first, its name being the one the eye looks for, then by id —
// counts the threads that meet its label where it stands, under the
// shape. If none, it stays. Else the other places are tried in a fixed
// order — above the shape; beside it on the right, its middle at the
// centre; beside it on the left — and a place is CLEAN when its label is
// inside the walls, on no shape but its own, on no other label (those
// already placed, and those still under their shape) and under no
// thread: the first clean place is taken.
//
// A node HEMMED IN — no place is clean — keeps, among the places that are
// free of shapes and labels, the one its threads cross the least; and
// what crosses it is not drawn through it (`gaps`): every thread that
// enters its label is cut at the label, `CLIP` units around its box, and
// starts again where it leaves it — the name sits in a gap of the thread,
// never under it. `parts` hands the page what is left to draw.
//
// The pass judges every box a HAIR larger than it is drawn. It reads the
// positions as the forces left them, and the page draws them rounded to a
// decimal — an edge moves by less than a tenth of a unit between the two
// —: a hair is more than that, so what was clean stays clean once written.
//
// What it costs (Node 24, measured 2026-12-09, under `nice`): half a
// millisecond on the largest walk — three depths of forty, a hundred and
// twenty-four nodes and as many threads —, 1.6 ms on a search of forty,
// and under a quarter of a millisecond on the islands of thirty-one. The
// layouts themselves take 43, 53 and 21 ms there (measured again with the
// arithmetic of `settle.ts`, which moved them). A place is asked of at
// most four sides, each against every shape, every label and every
// thread — segments times boxes.

import { edge } from './frame';
import { HAIR, LABEL_GAP, NAME_BASE, type Box, type Side } from './shape';

/** A segment of the map: a thread, a part of one, or the part of one that is not drawn. */
export interface Segment {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

/** How much of a thread is not drawn around a label it crosses: the thread stops this far from the label's box. */
export const CLIP = 2;

/** A part of a thread shorter than this, in units, is a point: it is not given to the page, and not taken from it. */
const TINY = 0.05;

/** What a node's label is measured by: its shape, its width, its lines (`shape.ts`). */
export interface Size {
  /** Half the side of the shape. */
  half: number;
  /** Half the width of the label — its text, and the room on each side of it. */
  wide: number;
  /** How many lines the label writes: the name, and the count of an island. */
  lines: number;
}

/** A label placed: its side, its box, and where its name is written. */
export interface Labelled {
  side: Side;
  /** The box of the label: the name, and the count of an island under it. */
  label: Box;
  /** Where the name is written, from the centre of the node: the text is centred on `nameX`, its baseline at `nameY`. */
  nameX: number;
  nameY: number;
}

/** The places a label may take, in the order they are tried: under the shape first — where it stands. */
const SIDES: readonly Side[] = ['below', 'above', 'right', 'left'];

/**
 * The label of a node at (x, y) on a side: its box, and where its name is
 * written from. Under the shape is the place the collision measured
 * (`shape.ts`); above keeps the same gap between the shape and the label,
 * and a label beside the shape is centred on the middle of the node, the
 * same gap from it. The count of an island is the line under the name,
 * wherever the name is (`countY` is `nameY` and a line more).
 */
export function labelled(size: Size, x: number, y: number, side: Side): Labelled {
  const { half, wide, lines } = size;
  const middle = -lines / 2 + NAME_BASE;
  switch (side) {
    case 'below':
      return {
        side,
        label: { x1: x - wide, y1: y + half + LABEL_GAP, x2: x + wide, y2: y + half + LABEL_GAP + lines },
        nameX: 0,
        nameY: half + LABEL_GAP + NAME_BASE,
      };
    case 'above':
      return {
        side,
        label: { x1: x - wide, y1: y - half - LABEL_GAP - lines, x2: x + wide, y2: y - half - LABEL_GAP },
        nameX: 0,
        nameY: -half - LABEL_GAP - lines + NAME_BASE,
      };
    case 'right':
      return {
        side,
        label: { x1: x + half + LABEL_GAP, y1: y - lines / 2, x2: x + half + LABEL_GAP + 2 * wide, y2: y + lines / 2 },
        nameX: half + LABEL_GAP + wide,
        nameY: middle,
      };
    case 'left':
      return {
        side,
        label: { x1: x - half - LABEL_GAP - 2 * wide, y1: y - lines / 2, x2: x - half - LABEL_GAP, y2: y + lines / 2 },
        nameX: -(half + LABEL_GAP + wide),
        nameY: middle,
      };
  }
}

/**
 * The part of a thread that is inside a box grown by `around`, as its
 * shares of the thread from its first end — or null when the thread
 * misses the box. Each side of the box cuts the share of the thread that
 * may still be inside (Liang–Barsky); a thread that lies along a side of
 * the box, or only touches it, is a share of no length.
 */
function through(thread: Segment, box: Box, around: number): [number, number] | null {
  let from = 0;
  let to = 1;
  const sides: [number, number, number, number][] = [
    [thread.x1, thread.x2 - thread.x1, box.x1 - around, box.x2 + around],
    [thread.y1, thread.y2 - thread.y1, box.y1 - around, box.y2 + around],
  ];
  for (const [at, along, low, high] of sides) {
    if (along === 0) {
      if (at < low || at > high) return null;
      continue;
    }
    const enter = (low - at) / along;
    const leave = (high - at) / along;
    from = Math.max(from, Math.min(enter, leave));
    to = Math.min(to, Math.max(enter, leave));
    if (from > to) return null;
  }
  return [from, to];
}

/** Whether two boxes meet, each grown by `hair` — with none, a shared edge is not meeting. */
function overlap(a: Box, b: Box, hair: number): boolean {
  return a.x1 - hair < b.x2 + hair && b.x1 - hair < a.x2 + hair && a.y1 - hair < b.y2 + hair && b.y1 - hair < a.y2 + hair;
}

/**
 * Whether a thread is CUT at a box — the one rule, for the pass and for
 * `gaps`: the part of it inside the box grown by `CLIP` is more than a
 * point. A thread that only grazes the margin is not cut, and is no
 * reason to move a count.
 */
export function cutAt(thread: Segment, box: Box): boolean {
  const within = through(thread, box, CLIP);
  if (within === null) return false;
  const along = thread.x2 - thread.x1;
  const down = thread.y2 - thread.y1;
  return (within[1] - within[0]) * Math.sqrt(along * along + down * down) >= TINY;
}

/** Whether the shape of a node meets a box: the distance from the node's centre to the box is under its half-side, the hair over it. */
function over(x: number, y: number, half: number, box: Box, hair: number): boolean {
  const dx = Math.max(box.x1 - x, 0, x - box.x2);
  const dy = Math.max(box.y1 - y, 0, y - box.y2);
  return Math.sqrt(dx * dx + dy * dy) < half + hair;
}

/** A node as the pass reads it: where the forces left it, and what its shape and its label take. */
export interface Named extends Size {
  /** What tells it from every other node. */
  id: string;
  x: number;
  y: number;
  /** The centre of a focus: its name chooses its place before every other. */
  centre: boolean;
}

/** What the pass decided of the label of a node. */
export interface Cleared {
  side: Side;
  /** No place was clean: no thread is drawn through its label (`gaps`). */
  hemmed: boolean;
}

/**
 * The pass — «no thread through a name»: where the label of each node is
 * written, on the nodes as the forces left them and the threads between
 * their centres, inside the box of the layout. The nodes are walked the
 * centre first, then by id; a label that moves is had by the nodes after
 * it, as a label still under its shape is. Pure: the same nodes and the
 * same threads give the same answer, in a test and in the page.
 */
export function clear(nodes: Named[], threads: Segment[], box: { width: number; height: number }): Map<string, Cleared> {
  const room = edge(box.width);
  /** The label of each node as it stands now: under its shape, until it moves. */
  const standing = new Map<string, Labelled>();
  for (const node of nodes) standing.set(node.id, labelled(node, node.x, node.y, 'below'));
  /** Whether a label may stand there: inside the walls the nodes answer, on no shape but its own, on no other label. */
  const free = (node: Named, label: Box): boolean => {
    if (label.x1 < room || label.x2 > box.width - room || label.y1 < room || label.y2 > box.height - room) return false;
    for (const other of nodes) {
      if (other.id === node.id) continue;
      if (over(other.x, other.y, other.half, label, HAIR)) return false;
      if (overlap(label, standing.get(other.id)!.label, HAIR)) return false;
    }
    return true;
  };
  /** How many threads cross a label, a hair around it. */
  const crossing = (label: Box): number => {
    let count = 0;
    for (const thread of threads) if (through(thread, label, HAIR) !== null) count += 1;
    return count;
  };
  const order = [...nodes].sort((a, b) => Number(b.centre) - Number(a.centre) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  const cleared = new Map<string, Cleared>();
  for (const node of order) {
    const here = standing.get(node.id)!;
    // no thread under it: it stays
    if (crossing(here.label) === 0) {
      cleared.set(node.id, { side: 'below', hemmed: false });
      continue;
    }
    let keep = here;
    let fewest = Infinity;
    let clean: Labelled | undefined;
    for (const side of SIDES) {
      const tried = labelled(node, node.x, node.y, side);
      if (!free(node, tried.label)) continue;
      const crossed = crossing(tried.label);
      // the first clean place is taken
      if (crossed === 0) {
        clean = tried;
        break;
      }
      if (crossed < fewest) {
        keep = tried;
        fewest = crossed;
      }
    }
    // hemmed in: the place its threads cross the least, and they are cut around it
    cleared.set(node.id, { side: (clean ?? keep).side, hemmed: clean === undefined });
    standing.set(node.id, clean ?? keep);
  }
  return cleared;
}

/**
 * What is NOT drawn of a thread: the parts of it inside the boxes it is
 * cut at — the labels that could not move, and the counts of the other
 * bridges —, `CLIP` units around each, in the order of the thread, from
 * its first end. Two boxes close together on one thread leave one gap,
 * not two with a hair of thread between them. A thread that only grazes
 * the margin of a box is not cut (`cutAt`).
 */
export function gaps(thread: Segment, labels: readonly Box[]): Segment[] {
  const cuts: [number, number][] = [];
  for (const label of labels) {
    if (!cutAt(thread, label)) continue;
    cuts.push(through(thread, label, CLIP)!);
  }
  if (cuts.length === 0) return [];
  cuts.sort((a, b) => a[0] - b[0]);
  const joined: [number, number][] = [];
  for (const cut of cuts) {
    const last = joined.at(-1);
    if (last !== undefined && cut[0] <= last[1]) last[1] = Math.max(last[1], cut[1]);
    else joined.push([cut[0], cut[1]]);
  }
  return joined.map(([from, to]) => ({
    x1: thread.x1 + (thread.x2 - thread.x1) * from,
    y1: thread.y1 + (thread.y2 - thread.y1) * from,
    x2: thread.x1 + (thread.x2 - thread.x1) * to,
    y2: thread.y1 + (thread.y2 - thread.y1) * to,
  }));
}

/**
 * What the page draws of a thread: the whole of it, or the parts its gaps
 * leave — from its first end to the first gap, from the end of each gap
 * to the start of the next, and from the last to its second end. A part
 * of no length is not given.
 */
export function parts(thread: Segment, cut: readonly Segment[] = []): Segment[] {
  if (cut.length === 0) return [{ x1: thread.x1, y1: thread.y1, x2: thread.x2, y2: thread.y2 }];
  const drawn: Segment[] = [];
  let x = thread.x1;
  let y = thread.y1;
  for (const gap of cut) {
    drawn.push({ x1: x, y1: y, x2: gap.x1, y2: gap.y1 });
    x = gap.x2;
    y = gap.y2;
  }
  drawn.push({ x1: x, y1: y, x2: thread.x2, y2: thread.y2 });
  return drawn.filter(({ x1, y1, x2, y2 }) => Math.sqrt((x2 - x1) * (x2 - x1) + (y2 - y1) * (y2 - y1)) >= TINY);
}
