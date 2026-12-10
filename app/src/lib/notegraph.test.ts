// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from 'vitest';
import { fromGraph, hueOf, nameAlpha, noteGraph, placeNames, pointAt, radiusOf, rankOf } from './notegraph';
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
      note('old', [], { status: 'superseded', valid_to: '2020-01-01' } as Partial<NoteOut>),
    ]);
    expect(graph.points.map((point) => point.name)).toEqual(['Gaia drinks matcha', 'body of old']);
    // the note it corrects, ended before today, is drawn faded; one that is not on the page has no thread
    expect(graph.points[1]!.faded).toBe(true);
    expect(graph.threads).toEqual([{ source: 'new', target: 'old', dashed: true }]);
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

  it('a note no longer valid at the day viewed is faded, and the tag named the centre is the centre — and larger', () => {
    const graph = noteGraph([note('a', ['gaia'], { valid_to: '2026-06-01' } as Partial<NoteOut>), note('b', ['gaia'])], {
      now: Date.parse('2026-12-01'),
      centre: 'gaia',
    });
    expect(graph.points.find((point) => point.id === 'a')!.faded).toBe(true);
    expect(graph.points.find((point) => point.id === 'b')!.faded).toBe(false);
    const gaia = graph.points.find((point) => point.id === '#gaia')!;
    expect(gaia.centre).toBe(true);
    expect(radiusOf(gaia)).toBeGreaterThan(radiusOf({ kind: 'tag', degree: gaia.degree }));
  });

  it('a walk of the map becomes points: an entity a hub, an island by tag a tag, «+N» named and inert; a note takes the colour of its hub', () => {
    const graph = fromGraph({
      nodes: [
        { id: 'Gaia', label: 'Gaia', kind: 'center', depth: 0 },
        { id: 'n1', label: 'Gaia works in Milan', kind: 'note', depth: 1 },
        { id: 'tag:cibo', label: 'cibo', kind: 'island' },
        { id: 'more:2', label: '+3', kind: 'more', count: 3, what: 'neighbours' },
      ],
      links: [
        { from: 'Gaia', to: 'n1' },
        { from: 'tag:cibo', to: 'n1', faded: true },
      ],
    });
    const [gaia, n1, cibo, more] = graph.points;
    expect(gaia).toMatchObject({ kind: 'hub', name: 'Gaia', centre: true, inert: true, hue: hueOf('Gaia'), degree: 1 });
    expect(n1).toMatchObject({ kind: 'note', hue: hueOf('Gaia'), degree: 2 });
    expect(cibo).toMatchObject({ kind: 'tag', name: '#cibo', tag: 'cibo' });
    expect(more).toMatchObject({ kind: 'hub', name: '+3', inert: true, hue: 0, more: { count: 3, what: 'neighbours' } });
    expect(graph.threads[1]).toEqual({ source: 'tag:cibo', target: 'n1', dashed: true });
  });

  it('an island with no notes on the page is its centre alone; an island by type is a hub at the centre of its notes', () => {
    expect(noteGraph([], { centre: 'orione' }).points).toEqual([
      { id: '#orione', kind: 'tag', name: '#orione', tag: 'orione', degree: 0, hue: hueOf('orione'), faded: false, centre: true, inert: true },
    ]);
    const typed = noteGraph([note('a', [])], { hub: { id: 'type:project', name: 'Projects' } });
    expect(typed.points[0]).toMatchObject({ id: 'type:project', kind: 'hub', name: 'Projects', centre: true, inert: true, degree: 1 });
    expect(typed.threads).toEqual([{ source: 'type:project', target: 'a' }]);
  });

  it('the names are written the most important first, and one that would cross a name written is left out', () => {
    const at = (id: string, x: number, y: number, rank: number) => ({ id, x, y, width: 40, height: 14, rank });
    // b crosses a, which matters more; c is far
    expect([...placeNames([at('b', 10, 4, 3001), at('a', 0, 0, 2000), at('c', 200, 0, 4000)])].sort()).toEqual(['a', 'c']);
    // apart, both are written
    expect(placeNames([at('a', 0, 0, 1), at('b', 100, 0, 2)]).size).toBe(2);
  });

  it('the point lit and its neighbours come first, then the centre, the tags, the notes — the larger before', () => {
    const note = { kind: 'note' as const, degree: 3 };
    const tag = { kind: 'tag' as const, degree: 2 };
    expect(rankOf(note, 'self')).toBeLessThan(rankOf(tag, 'near'));
    expect(rankOf(tag, 'near')).toBeLessThan(rankOf({ ...tag, centre: true }, 'none'));
    expect(rankOf({ ...tag, centre: true }, 'none')).toBeLessThan(rankOf(tag, 'none'));
    expect(rankOf(tag, 'none')).toBeLessThan(rankOf(note, 'none'));
    expect(rankOf({ kind: 'note', degree: 9 }, 'none')).toBeLessThan(rankOf({ kind: 'note', degree: 1 }, 'none'));
  });

  it('the point under the pointer is found by the radius the map draws, when the map draws it larger', () => {
    const points = [{ id: 'a', kind: 'note' as const, degree: 1, x: 0, y: 0 }];
    expect(pointAt(points, 15, 0, 1)).toBeNull();
    expect(pointAt(points, 15, 0, 1, () => 10)?.id).toBe('a');
  });
});
