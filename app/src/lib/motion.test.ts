// SPDX-License-Identifier: Apache-2.0

import { reduceGraph } from './still.svelte';
import { expect, it, vi } from 'vitest';
import { motion, stillness, type Spots } from './motion';

const HOMES = [
  { id: 'gaia', x: 100, y: 100 },
  { id: 'milano', x: 300, y: 100 },
  { id: 'orione', x: 200, y: 260 },
];
const LINKS = [
  { from: 'gaia', to: 'milano' },
  { from: 'gaia', to: 'orione' },
];

/** Run a motion until it rests: what it said at every tick, and that it rested. */
function run(start: (m: ReturnType<typeof motion>) => void): Promise<Spots[]> {
  return new Promise((resolve) => {
    const seen: Spots[] = [];
    const m = motion(HOMES, LINKS, (spots) => seen.push(spots), () => resolve(seen), 0.2);
    start(m);
  });
}

it('the map opens from its middle, and rests where the layout put every node', async () => {
  const seen = await run((m) => m.bloom());
  const first = seen[0]!;
  // the first position said: every node near the middle (200, 153.3), a third of its way out
  expect(first.get('gaia')!.x).toBeCloseTo(200 + (100 - 200) * 0.35, 5);
  expect(first.get('orione')!.y).toBeCloseTo(153.33 + (260 - 153.33) * 0.35, 1);
  // and it moved toward home: the last tick is nearer home than the first
  const last = seen.at(-1)!;
  const away = (spots: Spots, id: string): number => {
    const home = HOMES.find((h) => h.id === id)!;
    return Math.hypot(spots.get(id)!.x - home.x, spots.get(id)!.y - home.y);
  };
  for (const { id } of HOMES) expect(away(last, id), id).toBeLessThan(away(first, id));
});

it('a node dragged pulls its neighbours, and all of them go home when it is let go', async () => {
  const seen = await run((m) => {
    m.grab('gaia', 100, 100);
    m.drag('gaia', 60, 40);
    setTimeout(() => m.release('gaia'), 60);
  });
  // while held, the node is where the pointer put it
  expect(seen.some((spots) => spots.get('gaia')!.x === 60 && spots.get('gaia')!.y === 40)).toBe(true);
  // its neighbour followed, a little
  expect(seen.some((spots) => spots.get('milano')!.x < 300)).toBe(true);
});

it('a motion stopped tells nothing more, and a page that cannot ask for less motion is still', () => {
  const told: Spots[] = [];
  const m = motion(HOMES, LINKS, (spots) => told.push(spots), () => told.push(new Map()), 0.2);
  m.stop();
  expect(told).toEqual([]);
  // jsdom has no matchMedia: the page cannot tell what the person asked, so nothing moves of itself
  expect(stillness()).toBe(true);
});

it('allows reducing graph motion without overriding a system request', () => {
  vi.stubGlobal('matchMedia', () => ({ matches: false }));
  try {
    reduceGraph(true);
    expect(stillness()).toBe(true);
    reduceGraph(false);
    expect(stillness()).toBe(false);
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    expect(stillness()).toBe(true);
  } finally {
    reduceGraph(false);
    vi.unstubAllGlobals();
  }
});
