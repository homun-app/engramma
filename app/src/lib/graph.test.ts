// SPDX-License-Identifier: Apache-2.0

// The shape of the map, built from the API's answers with no DOM: the
// «+N» is one node a depth and sums what that depth left out; the islands
// are capped and a bridge is drawn only between two that are drawn; a step
// that no longer holds is faded, with its edge; an edge is drawn from where
// its step starts — the centre at the first depth, whatever `from` spells —
// and a step that starts where no node is draws nothing: the node floats.
// A note is named by the title of its step, by the note the page knows, by
// the last eight characters of its id. What is hostile stays a string.

import { describe, expect, it, vi } from 'vitest';
import type { components } from '../api/schema';
import { BIG, FOCUS, HOSTILE, noteId } from './fixtures';
import {
  entityName,
  islandsGraph,
  islandOf,
  isPast,
  neighborsGraph,
  noLongerHoldsFrom,
  noteName,
  notesGraph,
  searchGraph,
  shortId,
  shortName,
  TAG_ISLANDS,
} from './graph';

type Out = components['schemas'];

/** The day every builder is asked at: nothing in them reads the clock. */
const NOW = Date.parse('2026-11-30T12:00:00Z');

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
  const graph = neighborsGraph(FOCUS, undefined, NOW);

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
    // a note is an entity too: its id is the note's, its name the LAST eight characters the app shows
    expect(graph.nodes.find((node) => node.kind === 'note')).toEqual({
      id: noteId(8),
      label: 'HPX00008',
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
    expect(more).toEqual([
      { id: 'more:1', label: '+17', kind: 'more', depth: 1, count: 17, what: 'neighbours' },
    ]);

    // two entries of one depth are summed; a depth the walk does not show is not drawn
    const summed = neighborsGraph({
      ...FOCUS,
      more: [
        { depth: 1, omitted: 17 },
        { depth: 2, omitted: 5 },
        { depth: 2, omitted: 3 },
        { depth: 3, omitted: 9 },
      ],
    }, undefined, NOW);
    expect(summed.nodes.filter((node) => node.kind === 'more')).toEqual([
      { id: 'more:1', label: '+17', kind: 'more', depth: 1, count: 17, what: 'neighbours' },
      { id: 'more:2', label: '+8', kind: 'more', depth: 2, count: 8, what: 'neighbours' },
    ]);
    expect(
      neighborsGraph({ ...FOCUS, more: [] }, undefined, NOW).nodes.some((node) => node.kind === 'more'),
    ).toBe(false);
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
        {
          depth: 1,
          entity: 'Bologna',
          from: 'Claudio',
          rel: 'lives in',
          direction: '->',
          note_id: noteId(1),
          title: 'Gaia prefers green tea',
          valid_to: '2020-01-01',
        },
        {
          depth: 1,
          entity: 'Bologna',
          from: 'Claudio',
          rel: 'born in',
          direction: '->',
          note_id: noteId(2),
          title: 'Claudio drinks coffee, not tea',
        },
      ],
    }, undefined, NOW);
    expect(both.nodes.find((node) => node.id === 'Bologna')?.faded).toBe(false);
    expect(both.links.map((link) => link.faded)).toEqual([true, false]);
  });

  it("isPast is asked about a day: a day is whole — the engine holds it to its end — and an instant ends where it says", () => {
    const evening = Date.parse('2026-12-08T23:59:59Z');
    const midnight = Date.parse('2026-12-09T00:00:00Z');

    expect(isPast('2026-12-08', evening)).toBe(false);
    expect(isPast('2026-12-08', midnight)).toBe(true);
    expect(isPast('2026-12-08T10:00:00Z', Date.parse('2026-12-08T10:00:00Z'))).toBe(true);
    expect(isPast('2026-12-08T10:00:00Z', Date.parse('2026-12-08T09:59:59Z'))).toBe(false);
    expect(isPast('2026-12-09', midnight)).toBe(false);
    // what is no date is not past
    expect(isPast('not a day', midnight)).toBe(false);
    expect(isPast(null, midnight)).toBe(false);
    expect(isPast('', midnight)).toBe(false);
    expect(isPast('2999-01-01', midnight)).toBe(false);
  });

  it('noLongerHoldsFrom is the instant a note stops holding — the day after a day, the instant itself for a datetime — and isPast asks now against nothing else', () => {
    // a day is whole: it holds to the end of the 30th, and not from the 1st
    expect(noLongerHoldsFrom('2024-11-30')).toBe(Date.parse('2024-12-01T00:00:00Z'));
    // a datetime says the instant
    expect(noLongerHoldsFrom('2024-11-30T10:30:00Z')).toBe(Date.parse('2024-11-30T10:30:00Z'));
    // nothing, or no date
    for (const none of [null, undefined, '', 'not a day']) {
      expect(noLongerHoldsFrom(none), String(none)).toBeNull();
    }

    // so the fade is this instant and nothing else: the sentence and it can never drift apart
    const days = [0, Date.parse('2024-11-30T23:59:59Z'), Date.parse('2024-11-30T10:29:59Z'), Date.parse('2024-11-30T10:30:00Z'), Date.parse('2024-12-01T00:00:00Z'), Date.now()];
    for (const value of ['2024-11-30', '2024-11-30T10:30:00Z', '2999-01-01', 'not a day', null]) {
      for (const now of days) {
        const from = noLongerHoldsFrom(value);
        expect(isPast(value, now), `${value} at ${now}`).toBe(from !== null && now >= from);
      }
    }
  });

  it('is judged at the day viewed, not at today: alive on that day, it is not faded', () => {
    // Roma held until the 30th of June 2023: it holds all that day, and not the one after
    const held = neighborsGraph(FOCUS, undefined, Date.parse('2023-06-30T12:00:00Z'));
    expect(held.nodes.find((node) => node.id === 'Roma')?.faded).toBe(false);
    expect(held.links.find((link) => link.to === 'Roma')?.faded).toBe(false);
    const ended = neighborsGraph(FOCUS, undefined, Date.parse('2023-07-01T00:00:00Z'));
    expect(ended.nodes.find((node) => node.id === 'Roma')?.faded).toBe(true);
    expect(ended.links.find((link) => link.to === 'Roma')?.faded).toBe(true);
  });

  it('a_step_is_drawn_from_where_it_starts', () => {
    // two steps out, Torino leaves the note that declares it — a node of the graph — and not the centre
    expect(graph.links.find((link) => link.to === 'Torino')).toEqual({
      from: noteId(8),
      to: 'Torino',
      faded: false,
    });
    // Sprint 12 leaves Orione, the entity of the first depth that reached it: a manual edge, drawn like any other
    expect(graph.links.find((link) => link.to === 'Sprint 12')).toEqual({ from: 'Orione', to: 'Sprint 12', faded: false });
    // Bologna's step leaves Padova, which is no node: no edge, and it keeps its depth
    expect(graph.links.some((link) => link.to === 'Bologna')).toBe(false);
    expect(graph.nodes.find((node) => node.id === 'Bologna')).toMatchObject({ depth: 2 });
    // the first depth leaves the centre
    expect(graph.links.filter((link) => link.from === 'Gaia').map((link) => link.to)).toEqual([
      'Orione',
      'Claudio',
      'Milano',
      noteId(8),
      'Roma',
      'Claudio',
    ]);
    // nine edges: the six of the first depth, and three of the second — Bologna's is not drawn
    expect(graph.links).toHaveLength(9);
  });

  it('a_first_step_is_linked_to_the_centre_whatever_its_from_spells', () => {
    // asked for `gaia`, the walk echoes it while its steps say `from: "Gaia"` — the display name of the graph:
    // the first ring is the entity's own neighbours by definition, and is drawn from the centre all the same
    const asked = neighborsGraph(
      {
        entity: 'gaia',
        depth: 2,
        steps: [
          { depth: 1, entity: 'Orione', from: 'Gaia', rel: 'leads', direction: '->' },
          { depth: 1, entity: 'Milano', from: `note:${noteId(4)}`, rel: 'lives in', direction: '->' },
          { depth: 2, entity: 'Torino', from: 'Orione', rel: 'works in', direction: '->' },
          // a step that comes back to the start: linked to the centre
          { depth: 2, entity: 'Roma', from: 'gaia', rel: 'lived in', direction: '->' },
          // and one that leaves an entity the walk spells otherwise: nothing names that node, it floats
          { depth: 2, entity: 'Padova', from: 'GAIA', rel: 'lived in', direction: '->' },
        ],
      },
      undefined,
      NOW,
    );
    expect(asked.nodes[0]).toEqual({ id: 'gaia', label: 'gaia', kind: 'center', depth: 0 });
    expect(asked.links).toEqual([
      { from: 'gaia', to: 'Orione', faded: false },
      { from: 'gaia', to: 'Milano', faded: false },
      { from: 'Orione', to: 'Torino', faded: false },
      { from: 'gaia', to: 'Roma', faded: false },
    ]);
  });

  it('a note of the walk is named by its note when the page knows it: the notes about the entity', () => {
    const leads = BIG.timeline.notes[0]!;
    const named = new Map([[leads.id, leads]]);
    const graph = neighborsGraph(FOCUS, named, NOW);

    expect(graph.nodes.find((node) => node.id === noteId(8))).toMatchObject({
      kind: 'note',
      label: 'Gaia leads the Orione project',
    });
    // a note nobody names stays the eight characters of its id — the API gives no more
    const stranger = neighborsGraph(
      {
        entity: 'Gaia',
        depth: 1,
        steps: [{ depth: 1, entity: `note:${noteId(77)}`, from: 'Gaia', rel: 'about', direction: '->' }],
      },
      named,
      NOW,
    );
    expect(stranger.nodes[1]?.label).toBe('HPX0004D');
    // and the walk alone still builds
    expect(neighborsGraph(FOCUS, undefined, NOW).nodes.find((node) => node.id === noteId(8))?.label).toBe(
      'HPX00008',
    );
  });

  it('a_note_two_steps_out_is_named_by_its_title', () => {
    // the timeline of the entity does not know this note: the step does
    expect(graph.nodes.find((node) => node.id === noteId(10))).toEqual({
      id: noteId(10),
      label: 'Sprint 12 closes the release',
      kind: 'note',
      depth: 2,
      faded: false,
    });
    const walk = neighborsGraph(
      {
        entity: 'Gaia',
        depth: 2,
        steps: [
          { depth: 1, entity: 'Orione', from: 'Gaia', rel: 'leads', direction: '->' },
          {
            depth: 2,
            entity: `note:${noteId(77)}`,
            from: 'Orione',
            rel: 'declared by',
            direction: '<-',
            note_id: noteId(77),
            title: 'Gaia drinks espresso after lunch',
          },
          // a step with no title: the eight characters of its id
          { depth: 2, entity: `note:${noteId(78)}`, from: 'Orione', rel: 'declared by', direction: '<-' },
        ],
      },
      undefined,
      NOW,
    );
    expect(walk.nodes.find((node) => node.id === noteId(77))?.label).toBe('Gaia drinks espresso after lunch');
    expect(walk.nodes.find((node) => node.id === noteId(78))?.label).toBe('HPX0004E');
    // at the first depth too
    const near = neighborsGraph(
      {
        entity: 'Orione',
        depth: 1,
        steps: [
          {
            depth: 1,
            entity: `note:${noteId(77)}`,
            from: 'Orione',
            rel: 'declared by',
            direction: '<-',
            note_id: noteId(77),
            title: 'Gaia drinks espresso after lunch',
          },
        ],
      },
      undefined,
      NOW,
    );
    expect(near.nodes[1]?.label).toBe('Gaia drinks espresso after lunch');
  });

  it('the title names the note reached when the note that declares the edge is that note — and only then', () => {
    // a conflict copy declares the edge that reaches the original: the title is the copy's, not the original's
    const conflict = neighborsGraph(
      {
        entity: 'Orione',
        depth: 1,
        steps: [
          {
            depth: 1,
            entity: `note:${noteId(6)}`,
            from: 'Orione',
            rel: 'conflitto',
            direction: '<-',
            note_id: noteId(5),
            title: 'The Orione project starts in March',
          },
        ],
      },
      undefined,
      NOW,
    );
    expect(conflict.nodes[1]?.label).toBe('HPX00006');
    // the timeline's note names it when the page knows it, the title being another note's
    const february = BIG.corrected.note;
    const known = neighborsGraph(
      {
        entity: 'Orione',
        depth: 1,
        steps: [
          {
            depth: 1,
            entity: `note:${noteId(6)}`,
            from: 'Orione',
            rel: 'conflitto',
            direction: '<-',
            note_id: noteId(5),
            title: 'The Orione project starts in March',
          },
        ],
      },
      new Map([[february.id, february]]),
      NOW,
    );
    expect(known.nodes[1]?.label).toBe('The Orione project starts in February');
    // a blank title is no title
    const blank = neighborsGraph(
      {
        entity: 'Gaia',
        depth: 1,
        steps: [
          {
            depth: 1,
            entity: `note:${noteId(77)}`,
            from: 'Gaia',
            rel: 'about',
            direction: '->',
            note_id: noteId(77),
            title: '  ',
          },
        ],
      },
      undefined,
      NOW,
    );
    expect(blank.nodes[1]?.label).toBe('HPX0004D');
  });

  it('a focus that is a note is a note at the centre, and the walk never draws its own start as a neighbour', () => {
    const onNote = neighborsGraph({
      entity: `note:${noteId(8)}`,
      depth: 1,
      steps: [
        { depth: 1, entity: `note:${noteId(8)}`, from: `note:${noteId(8)}`, rel: 'itself', direction: '->' },
        {
          depth: 1,
          entity: 'Orione',
          from: `note:${noteId(8)}`,
          rel: 'about',
          direction: '->',
          note_id: noteId(8),
          title: 'Gaia leads the Orione project',
        },
      ],
    }, undefined, NOW);
    expect(onNote.nodes).toEqual([
      { id: noteId(8), label: 'HPX00008', kind: 'note', depth: 0 },
      { id: 'Orione', label: 'Orione', kind: 'entity', depth: 1, faded: false },
    ]);
    expect(onNote.links).toEqual([{ from: noteId(8), to: 'Orione', faded: false }]);
  });

  it('a hostile name is a node like any other: its string is kept whole', () => {
    const hostile = neighborsGraph({
      entity: HOSTILE.tag,
      depth: 1,
      steps: [{ depth: 1, entity: HOSTILE.long, from: HOSTILE.tag, rel: HOSTILE.braces, direction: '->' }],
    }, undefined, NOW);
    expect(hostile.nodes.map((node) => node.label)).toEqual([HOSTILE.tag, HOSTILE.long]);
  });
});

describe('the graph of a search', () => {
  const graph = searchGraph(BIG.search, NOW);

  it('lights the hits and the tags two of them at least share: a note a hit, an entity a tag, an edge each', () => {
    expect(graph.nodes.filter((node) => node.kind === 'note').map((node) => node.label)).toEqual([
      'Gaia prefers green tea',
      'Claudio drinks coffee, not tea',
      'Gaia drank black tea',
    ]);
    // tea is on two hits and preferences on two: the most shared first, then by name
    expect(graph.nodes.filter((node) => node.kind === 'entity').map((node) => node.id)).toEqual([
      'preferences',
      'tea',
    ]);
    expect(graph.links).toEqual([
      { from: 'tea', to: noteId(1), faded: false },
      { from: 'preferences', to: noteId(1), faded: false },
      { from: 'preferences', to: noteId(2), faded: false },
      { from: 'tea', to: noteId(3), faded: true },
    ]);
    expect(graph.nodes.filter((node) => node.kind === 'more')).toEqual([
      { id: 'more:tags', label: '+1', kind: 'more', count: 1, what: 'tags' },
    ]);
  });

  it('fades the hit that no longer holds, and its edges — judged at the day viewed', () => {
    expect(graph.nodes.find((node) => node.id === noteId(3))?.faded).toBe(true);
    expect(graph.nodes.find((node) => node.id === noteId(1))?.faded).toBe(false);

    // at a day when it still held, it does not: the 30th of November 2024, whole
    const then = searchGraph(BIG.search, Date.parse('2024-11-30T23:00:00Z'));
    expect(then.nodes.find((node) => node.id === noteId(3))?.faded).toBe(false);
    expect(then.links.find((link) => link.to === noteId(3))?.faded).toBe(false);
    // and from the day after
    expect(
      searchGraph(BIG.search, Date.parse('2024-12-01T00:00:00Z')).nodes.find((node) => node.id === noteId(3))?.faded,
    ).toBe(true);
  });

  it('has a cap: forty tags at most, the most shared first; the rest is one «+N» of tags', () => {
    const note = (at: number, tags: string[]): Out['NoteOut'] => ({ ...BIG.search.hits[0]!.note, id: noteId(300 + at), tags });
    // forty hits, ten tags each, drawn from sixty
    const hits = Array.from({ length: 40 }, (_, at) => ({
      kind: 'note',
      cell: 'studio',
      score: 1,
      note: note(at, Array.from({ length: 10 }, (_, k) => `tag-${String((at * 7 + k * 3) % 60).padStart(2, '0')}`)),
    }));
    const capped = searchGraph({ query: 'x', hits }, NOW);

    const tags = capped.nodes.filter((node) => node.kind === 'entity');
    const drawn = new Set(tags.map((node) => node.id));
    expect(capped.nodes.filter((node) => node.kind === 'note')).toHaveLength(40);
    expect(tags).toHaveLength(40);
    expect(capped.nodes.filter((node) => node.kind === 'more')).toEqual([
      { id: 'more:tags', label: '+20', kind: 'more', count: 20, what: 'tags' },
    ]);
    // no edge leaves a tag nobody draws
    expect(capped.links.every((link) => drawn.has(link.from))).toBe(true);
    // the most shared first: a tag of many hits is drawn, and one of two may be the «+N»
    const shared = new Map<string, number>();
    for (const { note: hit } of hits) for (const tag of hit.tags) shared.set(tag, (shared.get(tag) ?? 0) + 1);
    const counts = [...shared.values()].sort((a, b) => b - a);
    expect(tags.map((node) => shared.get(node.id))).toEqual(counts.slice(0, 40));
    // a tag one hit alone carries is none of the nodes, and is counted
    const alone = searchGraph({ query: 'x', hits: [{ kind: 'note', cell: 'studio', score: 1, note: note(1, ['alone']) }] }, NOW);
    expect(alone.nodes.map((node) => node.kind)).toEqual(['note', 'more']);
    expect(alone.nodes[1]).toEqual({ id: 'more:tags', label: '+1', kind: 'more', count: 1, what: 'tags' });
  });

  it('an answer with no hit is an empty graph', () => {
    expect(searchGraph({ query: 'nothing', hits: [] }, NOW)).toEqual({ nodes: [], links: [] });
  });
});

describe('the graph of an island opened', () => {
  it('is the island at the centre and a note a node around it', () => {
    const graph = notesGraph({ kind: 'tag', key: 'orione' }, BIG.notes, NOW);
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
    expect(notesGraph({ kind: 'type', key: 'fact' }, { notes: [], next_cursor: null }, NOW).nodes).toHaveLength(1);
  });
});

describe('the name of a note', () => {
  it('is the title, else the first line of the body, else the last eight characters of its id', () => {
    expect(noteName(BIG.search.hits[0]!.note)).toBe('Gaia prefers green tea');
    expect(noteName({ ...BIG.search.hits[0]!.note, title: null, body: '  First line\r\nSecond line' })).toBe('First line');
    expect(noteName({ ...BIG.search.hits[0]!.note, title: '  ', body: '' })).toBe('HPX00001');
    expect(noteName({ ...BIG.search.hits[0]!.note, title: HOSTILE.tag })).toBe(HOSTILE.tag);
  });
});

describe('a short id, and a name cut', () => {
  it('is the LAST eight characters: a burst of ids born together is told apart', () => {
    // the fixture says it, as every ULID does: ten characters of time, the same for all born in one 256 ms
    const burst = [noteId(1), noteId(2), noteId(3)];
    expect(new Set(burst.map((id) => id.slice(0, 8))).size).toBe(1);

    expect(burst.map(shortId)).toEqual(['HPX00001', 'HPX00002', 'HPX00003']);
    // and so are the notes named when nothing else names them — on the map, in the links of a page
    const unnamed = (id: string): Out['NoteOut'] => ({ ...BIG.search.hits[0]!.note, id, title: null, body: '' });
    expect(burst.map((id) => noteName(unnamed(id)))).toEqual(['HPX00001', 'HPX00002', 'HPX00003']);
    expect(entityName(`note:${noteId(1)}`)).toBe('HPX00001');
    // an entity that is no note keeps its name
    expect(entityName('Gaia')).toBe('Gaia');
  });

  it('a name is cut by graphemes for a reader — never inside one — and keeps «…» for what is left', () => {
    expect(shortName('Gaia prefers green tea')).toBe('Gaia prefers green tea');
    // ten thousand characters are no name to hear: the first eighty, and the mark of what is left
    expect(shortName(HOSTILE.long)).toBe(`${'x'.repeat(79)}…`);
    expect(shortName('abcdef', 3)).toBe('ab…');
    expect(shortName('abc', 3)).toBe('abc');
    // a sign and its skin tone are one grapheme: not cut inside
    expect(shortName('👍🏽'.repeat(100))).toBe(`${'👍🏽'.repeat(79)}…`);
  });
});

describe('a browser without Intl.Segmenter', () => {
  it('still has the page: a name is cut by code points then — one may be cut inside, the lesser evil', () => {
    // the rest of Intl stays: only the segmenter is missing, as before Firefox 125
    vi.stubGlobal('Intl', Object.assign(Object.create(Intl), { Segmenter: undefined }));

    expect(shortName('Gaia prefers green tea')).toBe('Gaia prefers green tea');
    expect(shortName('x'.repeat(100))).toBe(`${'x'.repeat(79)}…`);
    // a sign and its skin tone are two code points: the cut may fall between them
    expect(shortName('👍🏽'.repeat(100))).toBe(`${'👍🏽'.repeat(39)}👍…`);
  });
});
