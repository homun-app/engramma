// SPDX-License-Identifier: Apache-2.0
// Normalized visible page, after the PDF's own rotation and CropBox.
export type Region = [number, number, number, number];
export type Point = [number, number];

const clamp = (v: number, min = 0, max = 1) => Math.min(max, Math.max(min, v));

export function rectangle([x,y]: Point, [u,v]: Point): Region {
  return [clamp(Math.min(x,u)), clamp(Math.min(y,v)), clamp(Math.max(x,u)), clamp(Math.max(y,v))];
}

export function move([x,y,r,b]: Region, dx: number, dy: number): Region {
  dx = clamp(dx, -x, 1-r);
  dy = clamp(dy, -y, 1-b);
  return [x+dx,y+dy,r+dx,b+dy];
}

export function pixels([x,y,r,b]: Region, w: number, h: number): Region {
  return [Math.floor(x*w), Math.floor(y*h), Math.ceil(r*w), Math.ceil(b*h)];
}
