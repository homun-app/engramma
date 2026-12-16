// SPDX-License-Identifier: Apache-2.0
import { expect, it } from 'vitest';
import { move, pixels, rectangle } from './region';

it('allows backwards drawing and clamps both corners to the sheet', () => {
  expect(rectangle([1.2,.7],[.3,-1])).toEqual([.3,0,1,.7]);
});
it('keeps the rectangle intact against a page boundary', () => {
  expect(move([.25,.25,.5,.75],-1,2)).toEqual([0,.5,.25,1]);
});
it('rounds outwards in the target raster, independent of display zoom', () => {
  expect(pixels([.3,.4,.7,1],4,3)).toEqual([1,1,3,3]);
});
