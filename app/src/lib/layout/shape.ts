// SPDX-License-Identifier: Apache-2.0

// A node measured: the shape it draws, the name as the eye reads it, and
// the BOX it keeps — what it draws and a hair on every side. The
// collision (`collide.ts`) knows no circle with a name under it: it parts
// boxes, and this is where a node becomes one — as wide as the wider of
// its shape and its name, as tall as both.
//
// The measures are the layout's own, and the page draws by them
// (`nameX`, `nameY`, `countY`): a name 12 units tall on a line of 14 under
// the shape — or where a thread made it move (`names.ts`): above the
// shape, or beside it —, the count of an island on a line of 13 under the
// name. The name is cut to what the eye is given — shorter two steps out
// — before it is measured, so the room it takes is the room of what is
// drawn. Its width is `estimate.ts`'s. The radius of an island grows with
// its notes; a node two steps out is the smaller. Nothing here moves a node.

import { islandOf, shortName, type GraphNode, type NodeKind } from '../graph';
import { textWidth } from './estimate';
import type { Held } from './settle';

/* The name of a node as the page draws it (`Map`): 12 units in the box, a
   line of 14, its baseline 11 below the line's top; the count of an island
   under it, 11 units, a line of 13, its baseline 10 down; and 3 between
   the shape and the name. The numbers are the layout's own: the page draws
   by them (`nameY`, `countY`). */
const NAME_PX = 12;
export const NAME_LINE = 14;
export const NAME_BASE = 11;
const COUNT_PX = 11;
export const COUNT_LINE = 13;
export const COUNT_BASE = 10;
export const LABEL_GAP = 3;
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
export const HAIR = 0.5;
/** The label of a link: 11 units, its baseline this much above the point of the thread it is written at. */
export const THREAD_PX = 11;
export const THREAD_BASE = 5;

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

/** A box of the map: its corners, from the top left to the bottom right. */
export interface Box {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

/** Where the label of a node is written: under its shape — where the collision measured it —, or moved from a thread (`names.ts`). */
export type Side = 'below' | 'above' | 'right' | 'left';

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
  /** Where its label is: under the shape, or moved from a thread that crossed it — above the shape, or beside it. */
  side: Side;
  /**
   * Where its name is written, from the centre of the node: the text is
   * centred at `nameX`, its baseline `nameY` down. Under the shape, and
   * above it, the name is on the axis of the node; beside it, it is
   * centred between the shape and the edge of its box.
   */
  nameX: number;
  nameY: number;
  /** The count of an island, as the page worded it; nothing for the rest. */
  caption?: string;
  /** Where the count is written, under the name. */
  countY?: number;
  /**
   * The box it KEEPS: as wide as the wider of its shape and its name, as
   * tall as both — what the collision parted, the name under the shape.
   * No two meet while the box has room for them; past its cap, what could
   * not be parted stays (`part`). A name moved from a thread stands
   * outside it: `label` is where the name is drawn, in the box or out.
   */
  box: Box;
  /** The box of its label (and of its count): outside its shape — under it, above it, or beside it —, never inside it. */
  label: Box;
}

/** A node measured: what it draws, and the box it KEEPS — what it draws and a hair on every side. */
export interface Measured {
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

/** How the eye reads a name: its first graphemes by what the node is, shorter two steps out. */
function shown(node: GraphNode): string {
  const far = (node.depth ?? 0) >= 2;
  return shortName(node.label, far ? Math.min(SHOWN[node.kind], SHOWN_FAR) : SHOWN[node.kind]);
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
export function measure(node: Held, largest: number): Measured {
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
