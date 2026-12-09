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
const ALPHA_DECAY = 1 - 0.001 ** (1 / 300);
const VELOCITY_DECAY = 0.6;

/** The golden angle: two bands start a turn apart, so their nodes do not line up. */
export const GOLDEN = Math.PI * (3 - Math.sqrt(5));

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
