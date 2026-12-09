// SPDX-License-Identifier: Apache-2.0

// The box and the view: pure arithmetic, no force. THE BOX is the room
// the nodes are laid out in. It grows with what is drawn — the room the
// nodes take with their names, times a factor; for a walk, the room its
// bands ask for —, never below the box it always had (660 × 440) and
// never above 1590 × 1060: a memory of islands and a walk of three
// depths fit under it. The forces work in a room that fits, in the ratio
// of the page.
//
// THE VIEW is what the page scales (`viewBox`): the smallest box of the
// page's ratio — 3 : 2, so the page never jumps when the graph changes —
// around everything drawn, the labels of the links included, and a
// margin. It never grows past the box (nothing is zoomed OUT of), and
// never shrinks below 480 × 320: a focus and three neighbours would else
// fill the frame — a circle a hundred pixels wide, a name as large as a
// heading. A link's label is written on its thread where no node's box
// is (`labelSpot`, in `index.ts`).

import type { Box, Measured } from './shape';

/** The ratio of the map on the page, width over height: the box and the view keep it, so the page never jumps when the graph changes. */
export const RATIO = 1.5;
/** The box the layout works in, at its smallest: the box it always had. */
export const WIDTH = 660;
export const HEIGHT = 440;
/**
 * And at its largest — the 1600 of the design at the exact ratio of the
 * page: the largest graphs the API can answer are laid out under it, and
 * the few that would ask for more are held by its walls.
 */
export const WIDEST = 1590;
/**
 * The view at its smallest, width and height. Why not the 300 × 200 that
 * was enough for a circle: a name is 12 units tall in the box, and on
 * the canvas of the Search (about 700 pixels) a view of 480 draws it at
 * 17 — 300 would draw it at 28, and the centre of a focus a hundred
 * pixels wide.
 */
export const LEAST_VIEW = 480;

/** A band is an ellipse, as wide as the box is: a depth has more room beside than above. */
export const STRETCH = 1.35;

/**
 * The margin the walls leave around what is drawn, and the view around
 * what it holds: 6 % of the larger side at least, 12 units at least. The
 * same share for both, so a drawing that spans the box from wall to wall
 * gets the box whole for its view — the margin it has is the margin it
 * asks — and one that needs less gets a view that holds it, margin and
 * all, with never a zoom out of the box.
 */
export const EDGE = 0.06;
export const EDGE_LEAST = 12;

/**
 * The room the box gives a cluster, over the area its nodes take with
 * their names: four times. The largest search (forty hits, forty tags) is
 * parted with room to spare in a box of 1452, and its view covers 86 % of
 * that width; at six the box would be the cap, and the view 78 % of it —
 * the same nodes, further from the walls they never reach (measured
 * 2026-12-09).
 */
export const ROOM = 4;

/** The view of the map — its `viewBox`: the page scales it to the frame. */
export interface View {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** A band of a walk: between two rings, for the nodes of one depth. */
export interface Band {
  inner: number;
  outer: number;
}

/** The margin the walls of a box leave: 6 % of its larger side at least, 12 units at least. */
export const edge = (width: number): number => Math.max(EDGE_LEAST, EDGE * width);

/**
 * The box the nodes are laid out in. A cluster asks for the room its
 * nodes take with their names, times `ROOM`; a walk for the room of its
 * bands — the outermost ring and the boxes that hang beyond it, the
 * margin inside —, by its height (the ellipse is taller than the box is
 * wide, at the page's ratio). Never below the box of today, never above
 * the cap; always the ratio of the page.
 */
export function theBox(nodes: Measured[], drawn: Map<number, Band> | null): { width: number; height: number } {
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

/** A position rounded to a decimal: the attribute carries no more. */
export const round = (value: number): number => Math.round(value * 10) / 10;

/** The view: the smallest box of the page's ratio around what is drawn and its margin, inside the box. */
export function theView(bounds: Box, box: { width: number; height: number }): View {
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
  // never past the box: what does not fit is not zoomed out of. What comes
  // within two units of it is the box: the walls kept it there, nobody sees
  // two units of zoom, and the page reads a whole number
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
