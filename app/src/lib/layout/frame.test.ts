// SPDX-License-Identifier: Apache-2.0

// @vitest-environment node

// The view of the map, by itself: pure arithmetic, asked directly —
// nothing of the forces, nothing of the page. It is the smallest box of
// the page's ratio around what is drawn and a margin, under three
// limits: never past the box, never under 480 × 320, the ratio always.
// The figures of the table are worked by hand from the rule, never read
// from the function. The margin is 12 units at least, and 6 % of the
// view's larger side — its width, in the page's ratio: so a drawing of
// w × h asks a view of the largest of 480, w + 24, 1.5 (h + 24), w / 0.88
// and 1.5 h / 0.82; what comes within two units of the box is the box.

import { describe, expect, it } from 'vitest';
import { RATIO, theView } from './frame';
import type { Box } from './shape';

/** A view, as the table writes it. */
interface Place {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** What is drawn, the box it is laid out in, and the view the page scales. */
const TABLE: [string, Box, { width: number; height: number }, Place][] = [
  [
    'a point at the middle of the smallest box: the least view, about it',
    { x1: 330, y1: 220, x2: 330, y2: 220 },
    { width: 660, height: 440 },
    { x: 90, y: 60, width: 480, height: 320 },
  ],
  [
    'a small drawing about the middle: still the least view',
    { x1: 318, y1: 208, x2: 342, y2: 232 },
    { width: 660, height: 440 },
    { x: 90, y: 60, width: 480, height: 320 },
  ],
  [
    'a wide drawing, 540 by 300: the share of the width decides — 540 over 0.88',
    { x1: 60, y1: 0, x2: 600, y2: 300 },
    { width: 660, height: 440 },
    { x: 23.2, y: 0, width: 613.65, height: 409.1 },
  ],
  [
    'a tall drawing, 100 by 340: the height decides — 1.5 times 340 over 0.82',
    { x1: 280, y1: 20, x2: 380, y2: 360 },
    { width: 660, height: 440 },
    { x: 19, y: 0, width: 622.05, height: 414.7 },
  ],
  [
    'a drawing against the walls of the box: the box is the view',
    { x1: 0, y1: 12, x2: 660, y2: 428 },
    { width: 660, height: 440 },
    { x: 0, y: 0, width: 660, height: 440 },
  ],
  [
    'a small drawing near the top left of the largest box: the least view, held inside',
    { x1: 12, y1: 12, x2: 24, y2: 24 },
    { width: 1590, height: 1060 },
    { x: 0, y: 0, width: 480, height: 320 },
  ],
  [
    'a small drawing in the far corner of the largest box: the least view, against the two walls',
    { x1: 1578, y1: 1048, x2: 1590, y2: 1060 },
    { width: 1590, height: 1060 },
    { x: 1110, y: 740, width: 480, height: 320 },
  ],
];

describe('the view of the map, by itself', () => {
  it('a few bounds, in their box, give the view the page scales: the three limits and the ratio, every time', () => {
    for (const [name, bounds, box, view] of TABLE) {
      expect(theView(bounds, box), name).toEqual(view);

      // the ratio of the page, always
      expect(view.width / view.height, name).toBeCloseTo(RATIO, 9);
      // never past the box, and never under the least view
      expect(view.x, name).toBeGreaterThanOrEqual(0);
      expect(view.y, name).toBeGreaterThanOrEqual(0);
      expect(view.x + view.width, name).toBeLessThanOrEqual(box.width + 1e-9);
      expect(view.y + view.height, name).toBeLessThanOrEqual(box.height + 1e-9);
      expect(view.width, name).toBeGreaterThanOrEqual(480);
      expect(view.height, name).toBeGreaterThanOrEqual(320);
    }
  });
});
