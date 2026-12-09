// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from 'vitest';
import { hueOf, nameAlpha, noteGraph, pointAt, radiusOf } from './notegraph';
import type { components } from '../api/schema';

type NoteOut = components['schemas']['NoteOut'];

function note(id: string, tags: string[], extra: Partial<NoteOut> = {}): NoteOut {
  return {
    id,
    body: `body of ${id}\nsecond line`,
    title: null,
    tags,
    supersedes: [],
    status: 'active',
    type: 'fact',
    source: 'user',
    confidence: 'stated',
    created_at: '2026-12-01T10:00:00Z',
    updated_at: '2026-12-01T10:00:00Z',
    ...extra,
  } as NoteOut;
}

describe('the graph of the notes', () => {
  it('a note is a point, a tag is a point its notes hang from, and a tag is one point however many notes carry it', () => {
    const graph = noteGraph([note('a', ['gaia', 'cibo']), note('b', ['gaia']), note('c', [])]);
    expect(graph.points.map((point) => point.id)).toEqual(['a', '#gaia', '#cibo', 'b', 'c']);
    expect(graph.threads).toEqual([
      { source: 'a', target: '#gaia' },
      { source: 'a', target: '#cibo' },
      { source: 'b', target: '#gaia' },
    ]);
    const degree = Object.fromEntries(graph.points.map((point) => [point.id, point.degree]));
    expect(degree).toEqual({ a: 2, '#gaia': 2, '#cibo': 1, b: 1, c: 0 });
    expect([...graph.near.get('#gaia')!]).toEqual(['a', 'b']);
  });

  it('a note takes the colour of its first tag, a note with none the ink, and a tag twice on a note is one thread', () => {
    const graph = noteGraph([note('a', ['Gaia', 'gaia']), note('b', [])]);
    const [a, gaia, , b] = graph.points;
    expect(a!.hue).toBe(hueOf('Gaia'));
    expect(gaia!.hue).toBe(hueOf('gaia'));
    // the colour of a tag does not hang on its case
    expect(hueOf('Gaia')).toBe(hueOf('gaia'));
    expect(b!.hue).toBe(0);
    expect(hueOf('orione')).toBeGreaterThanOrEqual(1);
    expect(hueOf('orione')).toBeLessThanOrEqual(6);
  });

  it('a note is named by its title, else by the first line of its text; a correction is a dashed thread to a note on the page', () => {
    const graph = noteGraph([
      note('new', [], { title: 'Gaia drinks matcha', supersedes: ['old', 'gone'] }),
      note('old', [], { status: 'superseded' }),
    ]);
    expect(graph.points.map((point) => point.name)).toEqual(['Gaia drinks matcha', 'body of old']);
    // the note it corrects is drawn faded; one that is not on the page has no thread
    expect(graph.points[1]!.faded).toBe(true);
    expect(graph.threads).toEqual([{ source: 'new', target: 'old', corrects: true }]);
  });

  it('a tag is larger than a note of as many threads, and both grow with them', () => {
    expect(radiusOf({ kind: 'tag', degree: 4 })).toBeGreaterThan(radiusOf({ kind: 'note', degree: 4 }));
    expect(radiusOf({ kind: 'note', degree: 9 })).toBeGreaterThan(radiusOf({ kind: 'note', degree: 1 }));
  });

  it('the names show with the zoom — a tag sooner than a note —, and a point lit shows its own and its neighbours’ alone', () => {
    expect(nameAlpha('note', 0.8, 'none')).toBe(0);
    expect(nameAlpha('tag', 0.8, 'none')).toBeGreaterThan(0);
    expect(nameAlpha('note', 2, 'none')).toBe(1);
    expect(nameAlpha('note', 0.3, 'near')).toBe(1);
    expect(nameAlpha('tag', 3, 'other')).toBe(0);
  });

  it('the point under the pointer is the nearest within reach, and nothing far from every point', () => {
    const points = [
      { id: 'a', kind: 'note' as const, degree: 1, x: 0, y: 0 },
      { id: 'b', kind: 'note' as const, degree: 1, x: 8, y: 0 },
    ];
    expect(pointAt(points, 1, 0, 1)?.id).toBe('a');
    expect(pointAt(points, 6, 0, 1)?.id).toBe('b');
    expect(pointAt(points, 40, 40, 1)).toBeNull();
    // the margin is the screen's: zoomed in, the same place of the sky is farther from the point
    expect(pointAt(points, 0, 9, 1)?.id).toBe('a');
    expect(pointAt(points, 0, 9, 4)).toBeNull();
  });
});
