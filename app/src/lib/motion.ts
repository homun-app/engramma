// SPDX-License-Identifier: Apache-2.0

import { graph } from './still.svelte';

// The map in motion: the feel of a graph that lives — a node taken by the
// pointer and dragged, its neighbours following on their threads, and
// everything going back where it was when it is let go; the map opening
// from its middle. The layout (`lib/layout`) says where every node BELONGS
// — the place where no name sits on another —; the motion only ever
// leaves it for a while: every node is pulled home by a spring, and when
// the forces are spent the positions ARE the layout's again (`onRest`),
// with every guarantee the layout gave.
//
// The forces are d3's, run live by its timer: a spring to the home of
// each node (`forceX`, `forceY`), and the threads, each as long as it is
// at home (`forceLink`). A node held by the pointer is fixed where the
// pointer is (`fx`, `fy`). Nothing here draws: the page is told the
// positions at every tick (`onTick`).

import { forceLink, forceSimulation, forceX, forceY, type Simulation, type SimulationNodeDatum } from 'd3-force';

/** Where a node belongs: the layout's place for it. */
export interface Home {
  id: string;
  x: number;
  y: number;
}

/** A position the page draws a node at, while the map moves. */
export type Spots = Map<string, { x: number; y: number }>;

interface Body extends SimulationNodeDatum {
  id: string;
  homeX: number;
  homeY: number;
}

/** How strongly a node is pulled home: enough that a map let go is home in about a second, soft enough that a neighbour follows a drag. */
export const SPRING = 0.12;
/** How strongly a thread keeps its length while a node is dragged. */
export const THREAD = 0.35;
/** Where the map opens from: every node starts at this share of its way from the middle. */
export const BLOOM = 0.35;

export interface Motion {
  /** Open the map: every node from near the middle, to its home. */
  bloom(): void;
  /** The pointer took a node: it is held where the pointer is. */
  grab(id: string, x: number, y: number): void;
  /** The pointer moved the node it holds. */
  drag(id: string, x: number, y: number): void;
  /** The pointer let it go: it goes home with the rest. */
  release(id: string): void;
  /** Stop every force: nothing moves after it, nothing is told. */
  stop(): void;
}

/**
 * The motion of a map whose nodes belong at `homes`, joined by `links`.
 * `onTick` is told where every node is while anything moves; `onRest`
 * once the forces are spent — the page draws the layout again.
 */
export function motion(
  homes: readonly Home[],
  links: readonly { from: string; to: string }[],
  onTick: (spots: Spots) => void,
  onRest: () => void,
  /** How fast the forces are spent: d3's of the map: about 140 ticks, two seconds and a half; a test spends them sooner. */
  decay?: number,
): Motion {
  const bodies: Body[] = homes.map(({ id, x, y }) => ({ id, x, y, homeX: x, homeY: y }));
  const byId = new Map(bodies.map((body) => [body.id, body]));
  const threads = links
    .filter(({ from, to }) => byId.has(from) && byId.has(to) && from !== to)
    .map(({ from, to }) => {
      const a = byId.get(from)!;
      const b = byId.get(to)!;
      return { source: from, target: to, length: Math.hypot(a.homeX - b.homeX, a.homeY - b.homeY) };
    });
  let simulation: Simulation<Body, undefined> | null = null;

  function told(): void {
    onTick(new Map(bodies.map(({ id, x, y }) => [id, { x: x ?? 0, y: y ?? 0 }])));
  }

  function rested(): void {
    simulation = null;
    for (const body of bodies) {
      body.x = body.homeX;
      body.y = body.homeY;
      body.vx = 0;
      body.vy = 0;
      body.fx = null;
      body.fy = null;
    }
    onRest();
  }

  /** The forces, started once and woken again: a map at rest runs nothing. */
  function wake(alpha: number): Simulation<Body, undefined> {
    if (simulation === null) {
      simulation = forceSimulation<Body>(bodies)
        .velocityDecay(0.35)
        .alphaDecay(decay ?? 1 - Math.pow(0.001, 1 / 140))
        .force('home-x', forceX<Body>((body) => body.homeX).strength(SPRING))
        .force('home-y', forceY<Body>((body) => body.homeY).strength(SPRING))
        .force(
          'threads',
          forceLink<Body, (typeof threads)[number] & { source: string | Body; target: string | Body }>(threads)
            .id((body) => body.id)
            .distance((thread) => thread.length)
            .strength(THREAD),
        )
        .on('tick', told)
        .on('end', rested);
    }
    return simulation.alpha(Math.max(simulation.alpha(), alpha)).restart();
  }

  return {
    bloom() {
      if (bodies.length === 0) return;
      const cx = bodies.reduce((sum, body) => sum + body.homeX, 0) / bodies.length;
      const cy = bodies.reduce((sum, body) => sum + body.homeY, 0) / bodies.length;
      for (const body of bodies) {
        body.x = cx + (body.homeX - cx) * BLOOM;
        body.y = cy + (body.homeY - cy) * BLOOM;
      }
      told();
      wake(1);
    },
    grab(id, x, y) {
      const body = byId.get(id);
      if (!body) return;
      body.fx = x;
      body.fy = y;
      wake(0.3).alphaTarget(0.3);
    },
    drag(id, x, y) {
      const body = byId.get(id);
      if (!body) return;
      body.fx = x;
      body.fy = y;
    },
    release(id) {
      const body = byId.get(id);
      if (body) {
        body.fx = null;
        body.fy = null;
      }
      simulation?.alphaTarget(0);
    },
    stop() {
      simulation?.stop();
      simulation = null;
    },
  };
}

/** Whether the person asked the system for less motion — or the page cannot tell: then nothing moves of itself. */
export function stillness(): boolean {
  return graph.reduced || typeof window.matchMedia !== 'function' || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}
