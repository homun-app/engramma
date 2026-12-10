// SPDX-License-Identifier: Apache-2.0

// The collision of the boxes, in place of d3's `forceCollide`: that one
// knows circles alone, and a node here is a circle with its NAME under
// it. Each node keeps a box — as wide as the wider of the two, as tall
// as both (`shape.ts`) — and no two boxes meet while the box has room
// for them: the labels never sit on a circle, never on one another. Past
// the cap, what could not be parted stays (`part`); and under the cap a
// crowd that stays is JAMMED, which `part` has two rounds for.
//
// Two moments. While the forces run (`collide`) the boxes are parted on
// the velocities — where each node is heading —, a few times a tick, the
// way `forceCollide` works; after the run (`part`) they are parted for
// good, on the positions, pair by pair until no two meet. Both walk the
// pairs left to right: a graph holds at most about a hundred and thirty
// nodes, so the pass stops at the first node too far to meet the one in
// hand — a node meets its near neighbours, not the whole graph. What the
// pass costs, in Node 24 (measured 2026-12-09): on the largest walk —
// three depths of forty, a hundred and twenty-four nodes — 6.4 ms of the
// 33 the layout takes once the engine is warm, and 8 of 49 on the first,
// cold, call; on a search of forty, whose nodes are closer, 14 to 15 of
// 43 to 44; on the long walk — every step a note of its own, titled — 16
// of 59 to 61, the most of the graphs the fixtures hold. The early-out
// is what keeps it there: over every pair, the walk's pass costs 11.6
// and its layout 38 — and gives the same positions. The rounds for a
// jammed graph are paid by that graph alone: on the islands of a small,
// dense memory — thirty-one nodes and twenty counts, the one graph of
// the fixtures that jams — they add 0.9 ms to the 9 of its layout (the
// same day, under `nice`).
//
// The count a bridge carries is a body too: a box that follows the
// middle of its thread and that the nodes keep off, so the count is
// written whole — a ghost, which no force moves. And the walls are
// answered from here (`inside`): a node's box is kept inside the box of
// the layout, its margin included.

import type { SimulationNodeDatum } from 'd3-force';
import { textWidth } from './estimate';
import { edge } from './frame';
import { HAIR, THREAD_BASE, THREAD_PX, type Measured } from './shape';
import { held, type AnyForce, type Held, type Thread } from './settle';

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
export interface Ghost extends Body {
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
export function ghosts(links: Thread[]): Ghost[] {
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
export function collide(nodes: Measured[], ghosts: Ghost[], iterations: number, random: () => number): AnyForce {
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


/** Keep a node's box inside the box of the layout, its margin included: whether it had to be moved. */
export function inside(node: Measured, box: { width: number; height: number }): boolean {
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
 *
 * Two counts that meet are no crowd: neither is a force's to move, and a
 * pass would find them where they were.
 *
 * THE JAMMED. Boxes can still meet after the passes, under the cap,
 * where there is room. The eye saw it on the islands of a small, dense
 * memory — the circle of an island on the count of another —, and more
 * passes did nothing: three thousand leave the same pairs. A pass undoes
 * a pair on the axis where the overlap is the SMALLER. A chain of boxes
 * wedged between a count — which only follows its thread, and comes to
 * stand inside a box — and another chain or a wall is pushed back on
 * that axis at every pass, as far as it moved, and nothing ever moves it
 * sideways. So, still jammed, two more rounds, each one passes that
 * slide and plain passes after them:
 *
 *   - the passes SLIDE: every box takes a share of the overlap on its
 *     other axis too, away from its neighbour — that overlap shrinks
 *     pass after pass until it is the smaller one, and the push undoes
 *     the pair;
 *   - and the counts let go: the nodes are parted as if no count had
 *     reserved a place. A count is written where no ink is when the
 *     layout writes it (`labelSpot`), a hair along its thread or beside
 *     it; a name wedged on a circle is the worse.
 *
 * A round that slid counts two boxes apart while they overlap by no more
 * than the hair — they are apart on the page —, for boxes that slid sit
 * pressed on every side, and a pass would move one by a hundredth of a
 * unit into the next forever. A graph that parts within the first passes
 * never comes to any of this: its positions are what they were.
 */
export function part(nodes: Measured[], ghosts: Ghost[], box: { width: number; height: number }, random: () => number): void {
  const PASSES = 120;
  /** The passes of a round that slides, at the most. */
  const SLIDES = 40;
  /** How much of the overlap on its other axis a sliding pass takes from a box. */
  const SLIDE = 0.25;
  /**
   * Part these bodies — pair by pair, until no two meets by more than
   * `slack` or `passes` went — and say whether none does. `sliding`: each
   * push comes with a share of the overlap on the other axis.
   */
  const untile = (taking: Body[], passes: number, sliding: boolean, slack: number): boolean => {
    const order = taking.map((_, at) => at);
    const placed = new Float64Array(taking.length);
    const widest = Math.max(...taking.map(({ hw }) => hw));
    /** The bodies by their place, left to right, as they are now. */
    const lineUp = (): void => {
      follow(ghosts, false);
      taking.forEach(({ node }, at) => (placed[at] = node.x ?? 0));
      byX(placed, order);
    };
    /**
     * Whether two boxes meet by more than the slack: the smaller of their
     * two overlaps. Two that are both held — two counts — do not meet
     * here: nobody parts them.
     */
    const meets = (a: Body, b: Body): boolean =>
      !(held(a.node) && held(b.node)) &&
      Math.min(
        a.hw + b.hw - Math.abs((b.node.x ?? 0) - (a.node.x ?? 0)),
        a.hh + b.hh - Math.abs((b.node.y ?? 0) + b.off - (a.node.y ?? 0) - a.off),
      ) >
        slack;
    /** Whether any two meet. */
    const crowded = (): boolean => {
      lineUp();
      for (let at = 0; at < order.length; at++) {
        const a = taking[order[at]!]!;
        for (let ahead = at + 1; ahead < order.length; ahead++) {
          const b = taking[order[ahead]!]!;
          // within a pass nothing moves; the first too far right ends the row
          if ((b.node.x ?? 0) - (a.node.x ?? 0) >= a.hw + widest) break;
          if (meets(a, b)) return true;
        }
      }
      return false;
    };
    /** The way of a push: away from the other box — a draw of the source of chance when the two are even. */
    const way = (toward: number): number => (toward < 0 ? -1 : toward > 0 ? 1 : random() < 0.5 ? -1 : 1);
    for (let pass = 0; pass < passes && crowded(); pass++) {
      lineUp();
      for (let at = 0; at < order.length; at++) {
        const a = taking[order[at]!]!;
        for (let ahead = at + 1; ahead < order.length; ahead++) {
          const b = taking[order[ahead]!]!;
          const dx = (b.node.x ?? 0) - (a.node.x ?? 0);
          // within a pass a node only moves away from the ones on either side, so the first too far right ends the row
          if (dx >= a.hw + widest) break;
          const overX = a.hw + b.hw - Math.abs(dx);
          if (overX <= slack || !meets(a, b)) continue;
          const dy = (b.node.y ?? 0) + b.off - (a.node.y ?? 0) - a.off;
          const overY = a.hh + b.hh - Math.abs(dy);
          const share = held(a.node) ? 0 : held(b.node) ? 1 : 0.5;
          if (overX < overY) {
            const push = way(dx);
            a.node.x = (a.node.x ?? 0) - push * overX * share;
            b.node.x = (b.node.x ?? 0) + push * overX * (1 - share);
            if (sliding) {
              const slide = way(dy) * overY * SLIDE;
              a.node.y = (a.node.y ?? 0) - slide * share;
              b.node.y = (b.node.y ?? 0) + slide * (1 - share);
            }
          } else {
            const push = way(dy);
            a.node.y = (a.node.y ?? 0) - push * overY * share;
            b.node.y = (b.node.y ?? 0) + push * overY * (1 - share);
            if (sliding) {
              const slide = way(dx) * overX * SLIDE;
              a.node.x = (a.node.x ?? 0) - slide * share;
              b.node.x = (b.node.x ?? 0) + slide * (1 - share);
            }
          }
        }
      }
      // and inside the walls, where a push may have sent a node
      for (const node of nodes) {
        if (!held(node.node)) inside(node, box);
      }
    }
    return !crowded();
  };
  const every = [...nodes, ...ghosts];
  /** A round for boxes still jammed: passes that slide, and plain passes after them; the hair is room enough. */
  const round = (taking: Body[]): boolean => {
    untile(taking, SLIDES, true, HAIR);
    return untile(taking, PASSES, false, HAIR);
  };
  if (untile(every, PASSES, false, 0)) return;
  if (round(every)) return;
  round(nodes);
}
