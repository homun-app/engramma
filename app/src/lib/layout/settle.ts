// SPDX-License-Identifier: Apache-2.0

// The integrator: what d3's `tick()` does, to the end, without d3's
// simulation — its timer and its events. `d3-force` gives the forces and
// nothing of its own keeps time: nothing is left running on the main
// thread after `layout()` returns, not a timer and not a frame, and the
// same graph gives the same positions in a test and in the page.
//
// The words of the forces are here too: a node WHILE THE FORCES HOLD IT
// (`Held`), a link whose two ends are such nodes (`Thread`), and any of
// the forces (`AnyForce`). The collision (`collide.ts`), the bands and
// the walls (`index.ts`) are forces like those of d3, and the one loop
// below runs them all.

import type { Force, SimulationLinkDatum, SimulationNodeDatum } from 'd3-force';
import type { GraphLink, GraphNode } from '../graph';

/* d3-force's own numbers, written here because its simulation is not
   used: where the layout has settled (a tenth of a percent above, the next
   hundred ticks move a node by a fraction of a pixel and cost as much as
   all the ones before), how the steps shrink, how a velocity is damped. */
const ALPHA_MIN = 0.01;
/** d3's: `1 - 0.001 ** (1 / 300)`, written as the number it is — a power is not promised equal from one engine to the next. */
const ALPHA_DECAY = 0.02276277904418933;
const VELOCITY_DECAY = 0.6;

/** The golden angle: two bands start a turn apart, so their nodes do not line up. */
export const GOLDEN = Math.PI * (3 - Math.sqrt(5));
/** Its cosine and its sine, as numbers: a turn of the golden angle is a multiplication by these. */
const TURN_X = -0.73736887807831974;
const TURN_Y = 0.67549029426152385;

/**
 * The spiral of the first positions, a unit vector at a time: the first
 * is `(1, 0)`, each after it a golden turn further. A multiplication and
 * no trigonometry — `Math.cos` and `Math.sin` do not give the same bits
 * in every engine (measured: Node 24 and Chrome 159 differ), and the
 * first place of one node is enough to give two layouts of one graph.
 * The arithmetic here is the kind every engine gives equal: `+ − × ÷`
 * and `Math.sqrt`.
 */
export function spiral(): () => [number, number] {
  let x = 1;
  let y = 0;
  return () => {
    const now: [number, number] = [x, y];
    x = now[0] * TURN_X - now[1] * TURN_Y;
    y = now[0] * TURN_Y + now[1] * TURN_X;
    return now;
  };
}

/** A node while the forces hold it: its place is theirs to move. */
export type Held = GraphNode & SimulationNodeDatum;
/** Whether a place is held: the centre, by `fx` and `fy` — and the place of a count, which only follows its thread. */
export const held = (node: SimulationNodeDatum): boolean => node.fx !== undefined && node.fx !== null;
/** A link while the forces hold its ends: both are nodes of the graph, never the id of one. */
export type Thread = GraphLink & { source: Held; target: Held };
/** Any of the forces: the link's datum is the type's second argument, unused by the force itself. */
export type AnyForce = Force<Held, SimulationLinkDatum<Held>>;

/**
 * The integrator: what d3's `tick()` does, to the end, without d3's
 * simulation — its timer and its events. d3's own start and d3's own
 * order, so every force sees what it would see there: every node numbered
 * (its forces keep their arrays by that number), a held node where it is
 * held; then the forces on the velocities, the velocities — damped — on
 * the positions.
 */
export function settle(nodes: Held[], forces: AnyForce[], random: () => number): void {
  // a node nobody placed: d3's spiral, the same at every index — a golden turn an index, placed or not
  const turn = spiral();
  for (const [index, node] of nodes.entries()) {
    const [dx, dy] = turn();
    node.index = index;
    if (node.fx !== null && node.fx !== undefined) node.x = node.fx;
    if (node.fy !== null && node.fy !== undefined) node.y = node.fy;
    node.x ??= 10 * Math.sqrt(0.5 + index) * dx;
    node.y ??= 10 * Math.sqrt(0.5 + index) * dy;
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
