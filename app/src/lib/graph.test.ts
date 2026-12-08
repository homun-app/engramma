// SPDX-License-Identifier: Apache-2.0

// The shape of the map, built from the API's answers with no DOM: the
// «+N» is one node a depth and sums what that depth left out; the islands
// are capped and a bridge is drawn only between two that are drawn; a step
// that no longer holds is faded, with its edge; and at depth two and three
// the edge leaves the step's note when that note is a node — otherwise the
// node floats. What is hostile stays a string.

import { describe, expect, it } from 'vitest';
import { BIG, FOCUS, HOSTILE, noteId } from './fixtures';
import {
  islandsGraph,
  islandOf,
  isPast,
  neighborsGraph,
  noteName,
  notesGraph,
  searchGraph,
  TAG_ISLANDS,
} from './graph';

describe('the graph of the islands', () => {
  it('keeps every type and at most the tag islands the app asked for, whatever it is given', () => {
    expect(BIG.islands.by_tag).toHaveLength(300);
    const { nodes } = islandsGraph(BIG.islands);

    const tags = nodes.filter((node) => islandOf(node.id)?.kind === 'tag');
    const types = nodes.filter((node) => islandOf(node.id)?.kind === 'type');
    expect(TAG_ISLANDS).toBe(24);
    expect(tags).toHaveLength(24);
    // the first by count: the order the server lists them in
    expect(tags.map((node) => node.label)).toEqual(
      BIG.islands.by_tag.slice(0, 24).map((tag) => tag.key),
    );
    expect(types.map((node) => node.label)).toEqual(['fact', 'note', 'preference', 'person']);
    // an island carries its count: the notes sitting in it
    const counts = new Map(nodes.map((node) => [node.label, node.count]));
    for (const { key, count } of [...BIG.islands.by_type, ...BIG.islands.by_tag.slice(0, 24)]) {
      expect(counts.get(key), key).toBe(count);
    }
  });

  it('draws a bridge only between two islands that are drawn, its shared as the label', () => {
    const { nodes, links } = islandsGraph(BIG.islands);
    const drawn = new Set(nodes.map((node) => node.id));

    expect(links).toEqual([
      { from: 'tag:orione', to: 'tag:milano', label: '38' },
      { from: 'tag:orione', to: 'tag:tea', label: '21' },
      { from: 'tag:preferences', to: 'tag:tea', label: '12' },
      { from: 'tag:orione', to: 'tag:torino', label: '9' },
    ]);
    for (const link of links) {
      expect(drawn.has(link.from), link.from).toBe(true);
      expect(drawn.has(link.to), link.to).toBe(true);
    }
    // a bridge to a tag beyond the cap is no link, nor is one between two beyond it
    const beyond = BIG.islands.by_tag.slice(24).map((tag) => `tag:${tag.key}`);
    expect(links.flatMap((link) => [link.from, link.to]).some((id) => beyond.includes(id))).toBe(false);
  });

  it('nothing given is nothing drawn, and the two kinds of island never share an id', () => {
    expect(islandsGraph(null)).toEqual({ nodes: [], links: [] });
    expect(islandsGraph(undefined)).toEqual({ nodes: [], links: [] });
    expect(islandOf('tag:orione')).toEqual({ kind: 'tag', key: 'orione' });
    expect(islandOf('type:fact')).toEqual({ kind: 'type', key: 'fact' });
    expect(islandOf('orione')).toBeNull();
    expect(islandOf('tag:')).toEqual({ kind: 'tag', key: '' });
  });
});

describe('the graph of a focus', () => {
  const graph = neighborsGraph(FOCUS);

  it('has the centre, one node an entity though the walk lists it twice, and the depth of each', () => {
    expect(graph.nodes[0]).toEqual({ id: 'Gaia', label: 'Gaia', kind: 'center', depth: 0 });
    expect(graph.nodes.filter((node) => node.kind === 'entity').map((node) => node.label)).toEqual([
      'Orione',
      'Claudio',
      'Milano',
      'Roma',
      'Torino',
      'Bologna',
      'Sprint 12',
    ]);
    // a note is an entity too: its id is the note's, its name the eight characters the app shows
    expect(graph.nodes.find((node) => node.kind === 'note')).toEqual({
      id: noteId(8),
      label: '01M96HRA',
      kind: 'note',
      depth: 1,
      faded: false,
    });
    // one node for Claudio, two edges to it
    expect(graph.links.filter((link) => link.to === 'Claudio')).toHaveLength(2);
    expect(graph.links.filter((link) => link.from === 'Gaia')).toHaveLength(6);
  });

  it('the «+N» of a depth is one node, the sum of what that depth left out', () => {
    const more = graph.nodes.filter((node) => node.kind === 'more');
    expect(more).toEqual([{ id: 'more:1', label: '+17', kind: 'more', depth: 1, count: 17 }]);

    // two entries of one depth are summed; a depth the walk does not show is not drawn
    const summed = neighborsGraph({
      ...FOCUS,
      more: [
        { depth: 1, omitted: 17 },
        { depth: 2, omitted: 5 },
        { depth: 2, omitted: 3 },
        { depth: 3, omitted: 9 },
      ],
    });
    expect(summed.nodes.filter((node) => node.kind === 'more')).toEqual([
      { id: 'more:1', label: '+17', kind: 'more', depth: 1, count: 17 },
      { id: 'more:2', label: '+8', kind: 'more', depth: 2, count: 8 },
    ]);
    expect(neighborsGraph({ ...FOCUS, more: [] }).nodes.some((node) => node.kind === 'more')).toBe(false);
  });

  it('fades a step whose valid_to is past, and its edge — not one that still holds', () => {
    const roma = graph.nodes.find((node) => node.id === 'Roma');
    expect(roma).toMatchObject({ faded: true });
    expect(graph.links.find((link) => link.to === 'Roma')).toMatchObject({ from: 'Gaia', faded: true });
    expect(graph.nodes.find((node) => node.id === 'Milano')?.faded).toBe(false);
    expect(graph.links.find((link) => link.to === 'Milano')?.faded).toBe(false);

    // the edge that no longer holds fades; the entity it reaches does not, reached as it is by one that holds
    const both = neighborsGraph({
      entity: 'Claudio',
      depth: 1,
      steps: [
        { depth: 1, entity: 'Bologna', rel: 'lives in', direction: '->', note_id: noteId(1), valid_to: '2020-01-01' },
        { depth: 1, entity: 'Bologna', rel: 'born in', direction: '->', note_id: noteId(2) },
      ],
    });
    expect(both.nodes.find((node) => node.id === 'Bologna')?.faded).toBe(false);
    expect(both.links.map((link) => link.faded)).toEqual([true, false]);
    expect(isPast('not a day')).toBe(false);
    expect(isPast(null)).toBe(false);
    expect(isPast('2999-01-01')).toBe(false);
  });

  it("draws the edge of a depth above one from the step's note when that note is a node; else the node floats", () => {
    // Torino leaves the note that is a node of the graph
    expect(graph.links.find((link) => link.to === 'Torino')).toEqual({
      from: noteId(8),
      to: 'Torino',
      faded: false,
    });
    // Bologna's note is no node, and Sprint 12 has none: no edge, and they keep their depth
    expect(graph.links.some((link) => link.to === 'Bologna' || link.to === 'Sprint 12')).toBe(false);
    expect(graph.nodes.find((node) => node.id === 'Bologna')).toMatchObject({ depth: 2 });
    expect(graph.nodes.find((node) => node.id === 'Sprint 12')).toMatchObject({ depth: 2 });
    expect(graph.links).toHaveLength(7);
  });

  it('a focus that is a note is a note at the centre, and the walk never draws its own start as a neighbour', () => {
    const onNote = neighborsGraph({
      entity: `note:${noteId(8)}`,
      depth: 1,
      steps: [
        { depth: 1, entity: `note:${noteId(8)}`, rel: 'itself', direction: '->' },
        { depth: 1, entity: 'Orione', rel: 'about', direction: '->', note_id: noteId(8) },
      ],
    });
    expect(onNote.nodes).toEqual([
      { id: noteId(8), label: '01M96HRA', kind: 'note', depth: 0 },
      { id: 'Orione', label: 'Orione', kind: 'entity', depth: 1, faded: false },
    ]);
    expect(onNote.links).toEqual([{ from: noteId(8), to: 'Orione', faded: false }]);
  });

  it('a hostile name is a node like any other: its string is kept whole', () => {
    const hostile = neighborsGraph({
      entity: HOSTILE.tag,
      depth: 1,
      steps: [{ depth: 1, entity: HOSTILE.long, rel: HOSTILE.braces, direction: '->' }],
    });
    expect(hostile.nodes.map((node) => node.label)).toEqual([HOSTILE.tag, HOSTILE.long]);
  });
});

describe('the graph of a search', () => {
  const graph = searchGraph(BIG.search);

  it('lights the hits and their tags: a note a hit, an entity a tag, an edge each', () => {
    expect(graph.nodes.filter((node) => node.kind === 'note').map((node) => node.label)).toEqual([
      'Gaia prefers green tea',
      'Claudio drinks coffee, not tea',
      'Gaia drank black tea',
    ]);
    expect(graph.nodes.filter((node) => node.kind === 'entity').map((node) => node.id)).toEqual([
      'tea',
      'preferences',
      'coffee',
    ]);
    // an edge a tag of a hit: two, two and one
    expect(graph.links).toHaveLength(5);
    // a tag is an entity the focus can start from: its id is the tag itself
    expect(graph.links[0]).toEqual({ from: 'tea', to: noteId(1), faded: false });
  });

  it('fades the hit that no longer holds, and its edges', () => {
    expect(graph.nodes.find((node) => node.id === noteId(3))?.faded).toBe(true);
    expect(graph.links.find((link) => link.to === noteId(3))).toEqual({ from: 'tea', to: noteId(3), faded: true });
    expect(graph.nodes.find((node) => node.id === noteId(1))?.faded).toBe(false);
  });

  it('an answer with no hit is an empty graph', () => {
    expect(searchGraph({ query: 'nothing', hits: [] })).toEqual({ nodes: [], links: [] });
  });
});

describe('the graph of an island opened', () => {
  it('is the island at the centre and a note a node around it', () => {
    const graph = notesGraph({ kind: 'tag', key: 'orione' }, BIG.notes);
    expect(graph.nodes[0]).toEqual({ id: 'tag:orione', label: 'orione', kind: 'island', depth: 0, count: 4 });
    expect(graph.nodes.slice(1).map((node) => [node.kind, node.depth])).toEqual([
      ['note', 1],
      ['note', 1],
      ['note', 1],
      ['note', 1],
    ]);
    expect(graph.links).toEqual([
      { from: 'tag:orione', to: noteId(8), faded: false },
      { from: 'tag:orione', to: noteId(5), faded: false },
      { from: 'tag:orione', to: noteId(9), faded: true },
      { from: 'tag:orione', to: noteId(10), faded: false },
    ]);
    expect(notesGraph({ kind: 'type', key: 'fact' }, { notes: [], next_cursor: null }).nodes).toHaveLength(1);
  });
});

describe('the name of a note', () => {
  it('is the title, else the first line of the body, else the eight characters of its id', () => {
    expect(noteName(BIG.search.hits[0]!.note)).toBe('Gaia prefers green tea');
    expect(noteName({ ...BIG.search.hits[0]!.note, title: null, body: '  First line\r\nSecond line' })).toBe('First line');
    expect(noteName({ ...BIG.search.hits[0]!.note, title: '  ', body: '' })).toBe('01M96HRA');
    expect(noteName({ ...BIG.search.hits[0]!.note, title: HOSTILE.tag })).toBe(HOSTILE.tag);
  });
});
