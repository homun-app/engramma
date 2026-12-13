// SPDX-License-Identifier: Apache-2.0

// The map is Svelte's SVG, accessible and bounded: the islands are capped
// at what the app asked for and a bridge is drawn only between two that
// are drawn; «+N» is one node, never N; a hostile name is text — no
// element is born from it — and the whole name is never lost; and a node
// is reached and operated by the keyboard, as by the pointer.
// An island by TYPE is a rounded square and by TAG a circle — told apart
// by shape, not by colour alone — and a type says its name in the
// language in use. Every name is under its circle, never inside, and the
// view is the one the layout answers: what is drawn, and a margin, in
// the ratio of the page.

import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { tick } from 'svelte';
import { setLang } from '../i18n';
import { BIG, FOCUS, HOSTILE, noteId } from '../lib/fixtures';
import { neighborsGraph, notesGraph, searchGraph } from '../lib/graph';
import { layout, RATIO } from '../lib/layout';
import Map from './Map.svelte';

/** The day the walk is judged at. */
const NOW = Date.parse('2026-11-30T12:00:00Z');

/** The nodes of the map, in the order they are drawn. */
function nodes(): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>('g.node')];
}

/** The name a reader hears: every node carries its whole name. */
function named(): (string | null)[] {
  return nodes().map((node) => node.getAttribute('aria-label'));
}

/** The islands of the fixture, drawn. */
function drawnIslands() {
  return render(Map, { mode: 'islands', islands: BIG.islands, onOpen: vi.fn(), onFocus: vi.fn() });
}

describe('the map', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    setLang('en');
  });

  it('islands_are_capped', () => {
    const { container } = drawnIslands();

    // three hundred tags were given: the types and twenty-four islands are drawn
    expect(nodes()).toHaveLength(BIG.islands.by_type.length + 24);
    for (const { key } of BIG.islands.by_tag.slice(0, 24)) {
      expect(named()).toContain(key);
    }
    // a type says the name of its type, in the language in use
    expect(named()).toEqual(expect.arrayContaining(['Facts', 'Notes', 'Preferences', 'People']));
    for (const { key } of BIG.islands.by_tag.slice(24)) {
      expect(named()).not.toContain(key);
    }

    // a bridge only between two drawn islands: the four of the first tags, with their number.
    // A thread is one line, or the parts a name it could not cross leaves (the test after this one)
    const drawn = new Set(named());
    const bridges = BIG.islands.bridges.filter((bridge) => drawn.has(bridge.a) && drawn.has(bridge.b));
    expect(bridges).toHaveLength(4);
    expect(container.querySelectorAll('line').length).toBeGreaterThanOrEqual(bridges.length);
    expect([...container.querySelectorAll('text.shared')].map((text) => text.textContent)).toEqual(
      expect.arrayContaining(['38', '21', '12', '9']),
    );
    expect(screen.getByRole('group', { name: /^Map of the memory\./ })).toBeTruthy();
  });

  it('focus_shows_plus_n', () => {
    render(Map, {
      mode: 'focus',
      graph: neighborsGraph(FOCUS, undefined, NOW),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });

    // «+17» is drawn, as text — one node, not seventeen
    expect(screen.getByText('+17')).toBeTruthy();
    expect(screen.getByRole('img', { name: '17 more neighbours, not drawn' })).toBeTruthy();
    expect(nodes()).toHaveLength(1 + new Set(FOCUS.steps.map((step) => step.entity)).size + 1);
  });

  it('hostile_names_are_text_in_the_map', () => {
    const { container } = render(Map, {
      mode: 'islands',
      islands: {
        by_type: [
          { key: HOSTILE.braces, count: 2 },
          { key: HOSTILE.rtl, count: 3 },
          { key: HOSTILE.long, count: 1 },
        ],
        by_tag: [{ key: HOSTILE.tag, count: 3 }],
        bridges: [],
      },
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });

    // as text, whole: in a <text>, in a <title>, for a reader
    const texts = [...container.querySelectorAll('text')].map((text) => text.textContent);
    expect(texts).toContain(HOSTILE.tag);
    expect(texts).toContain(HOSTILE.braces);
    expect(texts).toContain(HOSTILE.rtl);
    expect(named()).toEqual([HOSTILE.braces, HOSTILE.rtl, HOSTILE.long, HOSTILE.tag]);
    expect([...container.querySelectorAll('title')].map((title) => title.textContent)).toContain(HOSTILE.tag);

    // a name of ten thousand characters is cut on the map — its first characters and «…» — and kept whole for a reader
    const cut = texts.find((text) => text?.endsWith('…'));
    expect(cut).toBe(`${HOSTILE.long.slice(0, 31)}…`);

    // and nothing was born from it
    expect(document.querySelector('img')).toBeNull();
    expect(document.querySelector('script')).toBeNull();
    expect(document.querySelector('[onerror], [onload], [href], [src]')).toBeNull();
    expect(container.querySelector('foreignObject')).toBeNull();
  });

  /** Where a node sits, read from the attribute that places it. */
  function at(node: Element): [number, number] {
    const place = /translate\(([-\d.]+) ([-\d.]+)\)/.exec(node.getAttribute('transform') ?? '');
    return [Number(place?.[1]), Number(place?.[2])];
  }

  /** The nodes a reader can operate: a button each. */
  function buttons(): HTMLElement[] {
    return nodes().filter((node) => node.getAttribute('role') === 'button');
  }

  it('a_node_is_reachable_by_keyboard', async () => {
    const onOpen = vi.fn();
    const onFocus = vi.fn();
    render(Map, { mode: 'focus', graph: neighborsGraph(FOCUS, undefined, NOW), onOpen, onFocus });

    const claudio = screen.getByRole('button', { name: 'Claudio' });
    // named by the LAST eight characters of its id, when nothing else names it
    const note = screen.getByRole('button', { name: 'HPX00008' });

    // a node a reader can operate is a button, named by its whole name
    for (const node of buttons()) {
      expect(node.querySelector('title')?.textContent).toBe(node.getAttribute('aria-label'));
    }
    // the «+17» says what it is and how many, and is no button: it leads nowhere
    const more = screen.getByRole('img', { name: '17 more neighbours, not drawn' });
    expect(more.getAttribute('tabindex')).toBeNull();
    // the centre of a focus is no button either: it would push the very focus it is the centre of
    const centre = screen.getByRole('img', { name: 'Gaia' });
    expect(centre.classList.contains('center')).toBe(true);
    expect(centre.getAttribute('tabindex')).toBeNull();

    claudio.focus();
    expect(document.activeElement).toBe(claudio);

    await fireEvent.keyDown(claudio, { key: 'Enter' });
    expect(onFocus).toHaveBeenCalledExactlyOnceWith('Claudio');

    await fireEvent.keyDown(claudio, { key: ' ' });
    expect(onFocus).toHaveBeenCalledTimes(2);
    expect(onFocus).toHaveBeenLastCalledWith('Claudio');

    // another key does nothing
    await fireEvent.keyDown(claudio, { key: 'a' });
    expect(onFocus).toHaveBeenCalledTimes(2);

    // a note opens by its id; an entity is focused by its name — the pointer too
    await fireEvent.keyDown(note, { key: 'Enter' });
    expect(onOpen).toHaveBeenCalledExactlyOnceWith(noteId(8));
    await fireEvent.click(claudio);
    expect(onFocus).toHaveBeenLastCalledWith('Claudio');
  });

  it('the_map_is_one_stop_of_the_keyboard', () => {
    render(Map, {
      mode: 'focus',
      graph: neighborsGraph(FOCUS, undefined, NOW),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });

    // one Tab enters the map and one leaves it: a single node holds the stop, the first — the centre is no button
    const stops = document.querySelectorAll('svg [tabindex="0"]');
    expect(stops).toHaveLength(1);
    expect(stops[0]?.getAttribute('aria-label')).toBe('Orione');
    for (const node of buttons().slice(1)) {
      expect(node.getAttribute('tabindex')).toBe('-1');
    }
    for (const node of nodes()) {
      if (node.getAttribute('role') !== 'button') expect(node.hasAttribute('tabindex')).toBe(false);
    }

    // and the group tells a reader how many nodes there are, and the keys
    // and the group tells a reader what it counts: the nodes to open, among all those drawn
    expect(nodes()).toHaveLength(11);
    expect(buttons()).toHaveLength(9);
    const map = screen.getByRole('group', { name: /^Map of the memory\. 9 nodes to open of 11 drawn\./ });
    const said = map.getAttribute('aria-label') ?? '';
    for (const key of ['arrow keys', 'Home and End', 'Enter and Space']) {
      expect(said).toContain(key);
    }
  });

  it('the count of the group is of the nodes to open, among those drawn — in its plural', () => {
    // one note to open, and the «+1» of the tag nobody shares drawn beside it
    const view = render(Map, {
      mode: 'focus',
      graph: searchGraph({ query: 'x', hits: [{ kind: 'note', cell: 'studio', score: 1, note: BIG.search.hits[1]!.note }] }, NOW),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });
    expect(nodes()).toHaveLength(2);
    expect(buttons()).toHaveLength(1);
    expect(screen.getByRole('group', { name: /^Map of the memory\. 1 node to open of 2 drawn\./ })).toBeTruthy();
    view.unmount();

    // and every island is one to open
    render(Map, { mode: 'islands', islands: BIG.islands, onOpen: vi.fn(), onFocus: vi.fn() });
    const every = BIG.islands.by_type.length + 24;
    const said = new RegExp(`^Map of the memory\\. ${every} nodes to open of ${every} drawn\\.`);
    expect(screen.getByRole('group', { name: said })).toBeTruthy();
  });

  it('the_arrows_move_to_the_nearest_node_on_that_side', async () => {
    render(Map, {
      mode: 'focus',
      graph: neighborsGraph(FOCUS, undefined, NOW),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });
    const distance = (from: Element, to: Element): number =>
      Math.hypot(at(to)[0] - at(from)[0], at(to)[1] - at(from)[1]);
    const nearest = (from: Element, side: (to: [number, number]) => boolean): Element | null => {
      const here = at(from);
      return buttons()
        .filter((node) => node !== from && side([at(node)[0] - here[0], at(node)[1] - here[1]]))
        .sort((a, b) => distance(from, a) - distance(from, b))[0] ?? null;
    };
    /** A key pressed on the node that holds the stop: where the stop is after. */
    const pressed = async (key: string): Promise<Element> => {
      const from = document.querySelector<HTMLElement>('svg [tabindex="0"]')!;
      from.focus();
      await fireEvent.keyDown(from, { key });
      return document.activeElement as Element;
    };

    // to the right: the nearest of the nodes on the right, and the stop moves with it
    const from = document.querySelector<HTMLElement>('svg [tabindex="0"]')!;
    const right = nearest(from, ([dx]) => dx > 0)!;
    expect(right).not.toBeNull();
    const moved = await pressed('ArrowRight');
    expect(moved).toBe(right);
    expect(document.activeElement).toBe(right);
    expect(at(moved)[0]).toBeGreaterThan(at(from)[0]);
    expect(moved.getAttribute('tabindex')).toBe('0');
    expect(from.getAttribute('tabindex')).toBe('-1');

    // above, left, below: the nearest on that side each time
    const sides: [string, (to: [number, number]) => boolean][] = [
      ['ArrowUp', ([, dy]) => dy < 0],
      ['ArrowLeft', ([dx]) => dx < 0],
      ['ArrowDown', ([, dy]) => dy > 0],
    ];
    for (const [key, side] of sides) {
      const here = document.querySelector<HTMLElement>('svg [tabindex="0"]')!;
      const wanted = nearest(here, side);
      const there = await pressed(key);
      // nobody on that side: the stop stays where it is
      expect(there).toBe(wanted ?? here);
    }

    // Home and End: the first and the last a reader can operate
    expect(await pressed('Home')).toBe(buttons()[0]);
    expect(await pressed('End')).toBe(buttons().at(-1));
  });

  it('enter_on_a_centre_that_is_a_note_opens_it', async () => {
    const onOpen = vi.fn();
    render(Map, {
      mode: 'focus',
      graph: neighborsGraph({
        entity: `note:${noteId(8)}`,
        depth: 1,
        steps: [{ depth: 1, entity: 'Orione', from: `note:${noteId(8)}`, rel: 'about', direction: '->' }],
      }, undefined, NOW),
      onOpen,
      onFocus: vi.fn(),
    });

    // a note at the centre is a button, and it is the one that holds the stop
    const centre = screen.getByRole('button', { name: 'HPX00008' });
    expect(centre.getAttribute('tabindex')).toBe('0');
    await fireEvent.keyDown(centre, { key: 'Enter' });
    expect(onOpen).toHaveBeenCalledExactlyOnceWith(noteId(8));
  });

  it('a name is cut by graphemes, never inside one — and shorter two steps out', () => {
    // an e with a combining acute accent: two code points, one grapheme
    const cafe = 'e\u0301';
    render(Map, {
      mode: 'focus',
      graph: neighborsGraph({
        entity: 'Centre',
        depth: 3,
        steps: [
          { depth: 1, entity: cafe.repeat(25), from: 'Centre', rel: 'r', direction: '->' },
          {
            depth: 1,
            entity: 'One step out: a name of thirty-six letters',
            from: 'Centre',
            rel: 'r',
            direction: '->',
          },
          {
            depth: 2,
            entity: 'Two steps out: a name of thirty-six letters',
            from: 'One step out: a name of thirty-six letters',
            rel: 'r',
            direction: '->',
          },
          {
            depth: 3,
            entity: 'Three steps out: a name of thirty-six letters',
            from: 'Two steps out: a name of thirty-six letters',
            rel: 'r',
            direction: '->',
          },
        ],
      }, undefined, NOW),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });
    const shown = (name: string): string | null =>
      buttons().find((button) => button.getAttribute('aria-label') === name)?.querySelector('text')?.textContent ?? null;

    // the first step shows up to twenty graphemes; the second and the third twelve
    expect(shown(cafe.repeat(25))).toBe(`${cafe.repeat(19)}…`);
    expect(shown('One step out: a name of thirty-six letters')).toBe('One step out: a nam…');
    expect(shown('Two steps out: a name of thirty-six letters')).toBe('Two steps o…');
    expect(shown('Three steps out: a name of thirty-six letters')).toBe('Three steps…');
  });

  it('a browser without Intl.Segmenter still has the map: the nodes are drawn and named whole, and a long name is cut by code points', () => {
    // only the segmenter is missing, as before Firefox 125
    vi.stubGlobal('Intl', Object.assign(Object.create(Intl), { Segmenter: undefined }));
    // an e with a combining acute accent: two code points, one grapheme
    const cafe = 'e\u0301';
    render(Map, {
      mode: 'focus',
      graph: neighborsGraph(
        {
          entity: 'Centre',
          depth: 1,
          steps: [{ depth: 1, entity: cafe.repeat(25), from: 'Centre', rel: 'r', direction: '->' }],
        },
        undefined,
        NOW,
      ),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });

    // the node is there, and a reader has its whole name
    expect(named()).toContain(cafe.repeat(25));
    expect(buttons()).toHaveLength(1);
    // the eye has the first nineteen code points — the cut may fall inside a grapheme, and that is the lesser evil
    const shown = buttons()[0]?.querySelector('text')?.textContent;
    expect(shown).toBe(`${cafe.repeat(9)}e…`);
  });

  it('the centre of an opened type island is no button that does nothing: an image, and no stop of the keyboard', () => {
    // a type is no entity: nobody walks from it, so nothing could come of operating its centre
    render(Map, {
      mode: 'focus',
      graph: notesGraph({ kind: 'type', key: 'fact' }, BIG.notes, NOW),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });

    expect(screen.queryByRole('button', { name: 'Facts' })).toBeNull();
    const centre = screen.getByRole('img', { name: 'Facts' });
    expect(centre.getAttribute('tabindex')).toBeNull();
    // a reader still has its name, and the one stop of the keyboard is one of the notes
    expect(named()).toContain('Facts');
    expect(buttons()).toHaveLength(BIG.notes.notes.length);
    expect(buttons().filter((button) => button.getAttribute('tabindex') === '0')).toHaveLength(1);
  });

  it('a type island is a rounded square and a tag island a circle: told apart by shape, whatever the eye makes of the colour', () => {
    const { container } = drawnIslands();

    const typed = [...container.querySelectorAll<SVGGElement>('g.node.island[data-type]')];
    expect(typed.map((group) => group.dataset.type)).toEqual(['fact', 'note', 'preference', 'person']);
    for (const group of typed) {
      const square = group.querySelector('rect');
      expect(square, group.dataset.type).toBeTruthy();
      // rounded: a corner is cut, and less than half of the side
      const side = Number(square!.getAttribute('width'));
      const corner = Number(square!.getAttribute('rx'));
      expect(corner).toBeGreaterThan(0);
      expect(corner).toBeLessThan(side / 2);
      expect(group.querySelector('circle')).toBeNull();
    }
    // the tag islands are circles, and carry no type
    const tags = [...container.querySelectorAll<SVGGElement>('g.node.island:not([data-type])')];
    expect(tags).toHaveLength(24);
    for (const group of tags) {
      expect(group.querySelector('circle')).toBeTruthy();
      expect(group.querySelector('rect')).toBeNull();
    }
  });

  it('an island by type says the name of its type in the language in use, with its count under it; a tag says the tag', async () => {
    const { container } = drawnIslands();
    const says = (type: string): (string | null)[] =>
      [...container.querySelectorAll(`g.node[data-type="${type}"] text`)].map((text) => text.textContent);
    const tagged = (tag: string): (string | null)[] =>
      [...container.querySelectorAll(`g.node[aria-label="${tag}"] text`)].map((text) => text.textContent);

    // a label, in English — the plural: an island is a group, whatever it holds
    expect(says('fact')).toEqual(['Facts', '1,400 notes']);
    expect(says('person')).toEqual(['People', '90 notes']);
    expect(tagged('orione')).toEqual(['orione', '120 notes']);

    // the words follow the language with no reload — and the figure is written its way
    setLang('it');
    await tick();
    expect(says('fact')).toEqual(['Fatti', '1400 note']);
    expect(says('person')).toEqual(['Persone', '90 note']);
    expect(tagged('orione')).toEqual(['orione', '120 note']);
  });

  it('a type the app does not know keeps the name it came with, as text, on a square like the others', () => {
    const { container } = render(Map, {
      mode: 'islands',
      islands: { by_type: [{ key: 'recipe', count: 3 }, { key: HOSTILE.tag, count: 1 }], by_tag: [], bridges: [] },
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });

    expect(named()).toEqual(['recipe', HOSTILE.tag]);
    for (const group of nodes()) {
      expect(group.hasAttribute('data-type')).toBe(false);
      expect(group.querySelector('rect')).toBeTruthy();
    }
    expect([...container.querySelectorAll('text')].map((text) => text.textContent)).toEqual(
      expect.arrayContaining(['recipe', HOSTILE.tag, '3 notes', '1 note']),
    );
    // and nothing was born from it
    expect(document.querySelector('img')).toBeNull();
    expect(container.querySelector('foreignObject')).toBeNull();
  });

  it('the centre of an opened type island is the same rounded square, and says the name of its type — one note or many, the plural', async () => {
    const view = render(Map, {
      mode: 'focus',
      graph: notesGraph({ kind: 'type', key: 'project' }, BIG.notes, NOW),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });
    const centre = (): HTMLElement => screen.getByRole('img', { name: /^Pro/ });
    expect(centre().classList.contains('island')).toBe(true);
    expect(centre().querySelector('rect')).toBeTruthy();
    expect(centre().querySelector('circle')).toBeNull();
    expect([...centre().querySelectorAll('text')].map((text) => text.textContent)).toEqual(['Projects', '4 notes']);
    // the tag island opened says its tag
    view.unmount();
    const tag = render(Map, {
      mode: 'focus',
      graph: notesGraph({ kind: 'tag', key: 'orione' }, BIG.notes, NOW),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });
    expect(screen.getByRole('img', { name: 'orione' }).querySelector('circle')).toBeTruthy();
    expect(screen.getByRole('img', { name: 'orione' }).querySelector('rect')).toBeNull();
    tag.unmount();

    // one note: still the plural — a group is named by it whatever it holds —, in both languages: read under the square, heard by a reader, and in its title
    render(Map, {
      mode: 'focus',
      graph: notesGraph({ kind: 'type', key: 'project' }, { notes: [BIG.notes.notes[0]!], next_cursor: null }, NOW),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });
    const inEnglish = screen.getByRole('img', { name: 'Projects' });
    expect(inEnglish.querySelector('text')?.textContent).toBe('Projects');
    expect(inEnglish.querySelector('title')?.textContent).toBe('Projects');
    setLang('it');
    await tick();
    const inItalian = screen.getByRole('img', { name: 'Progetti' });
    expect(inItalian.querySelector('text')?.textContent).toBe('Progetti');
    expect(inItalian.querySelector('title')?.textContent).toBe('Progetti');
  });

  it('every name is outside its shape, never inside — under it, or moved from a thread: above it, beside it — and the centre’s the same', () => {
    const graph = neighborsGraph(FOCUS, undefined, NOW);
    render(Map, { mode: 'focus', graph, onOpen: vi.fn(), onFocus: vi.fn() });
    const laid = layout(graph);
    expect(nodes().length).toBeGreaterThan(5);
    // the walk the eye looked at, where threads fell under names: the layout moved some of them
    expect(laid.nodes.some((spot) => spot.side !== 'below')).toBe(true);
    for (const spot of laid.nodes) {
      const group = nodes().find((node) => node.dataset.node === spot.node.id)!;
      const shape = group.querySelector('circle, rect')!;
      const name = group.querySelector('text.name')!;
      const bottom = shape.tagName === 'circle' ? Number(shape.getAttribute('r')) : Number(shape.getAttribute('height')) / 2;
      // the page draws what the layout says: where the name is written
      expect(Number(name.getAttribute('x')), spot.node.id).toBe(spot.nameX);
      expect(Number(name.getAttribute('y')), spot.node.id).toBe(spot.nameY);
      // and that is outside the shape. Under it, a line's ascent below the edge; above it; beside it — the centre carries the ink, and its name too is outside
      const x = spot.nameX;
      const y = spot.nameY;
      if (spot.side === 'below') {
        expect(y, spot.node.id).toBeGreaterThan(bottom);
        expect(y, spot.node.id).toBeLessThan(bottom + 20);
        expect(x, spot.node.id).toBe(0);
      } else if (spot.side === 'above') {
        expect(y, spot.node.id).toBeLessThan(-bottom);
        expect(x, spot.node.id).toBe(0);
      } else {
        expect(Math.abs(x), spot.node.id).toBeGreaterThan(bottom);
      }
    }
    // an island: its name and its count, two lines — the count under the name
    const opened = render(Map, {
      mode: 'focus',
      graph: notesGraph({ kind: 'tag', key: 'orione' }, BIG.notes, NOW),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });
    const island = opened.container.querySelector('g.node.island');
    const lines = [...island!.querySelectorAll('text')].map((text) => Number(text.getAttribute('y')));
    expect(lines).toHaveLength(2);
    expect(lines[1]!).toBeGreaterThan(lines[0]!);
  });

  it('a thread is drawn on the line between the two nodes of its bridge — whole, or in parts, one after the other', () => {
    const { container } = drawnIslands();
    const drawn = new Set(named());
    const bridges = BIG.islands.bridges.filter((bridge) => drawn.has(bridge.a) && drawn.has(bridge.b));
    const lines = [...container.querySelectorAll<SVGLineElement>('line')].map((line) =>
      ['x1', 'y1', 'x2', 'y2'].map((name) => Number(line.getAttribute(name))),
    );
    const place = (id: string): [number, number] => at(nodes().find((node) => node.dataset.node === id)!);
    /** Where an end of a line stands on the thread from `from` to `to`: its share of it, and its distance off it. */
    const along = (x: number, y: number, from: [number, number], to: [number, number]): { share: number; off: number } => {
      const dx = to[0] - from[0];
      const dy = to[1] - from[1];
      const share = ((x - from[0]) * dx + (y - from[1]) * dy) / (dx * dx + dy * dy);
      return { share, off: Math.abs((x - from[0]) * dy - (y - from[1]) * dx) / Math.hypot(dx, dy) };
    };

    // every line is part of a bridge's thread, inside it; the parts of a thread follow one another
    let claimed = 0;
    for (const { a, b } of bridges) {
      const from = place(`tag:${a}`);
      const to = place(`tag:${b}`);
      const mine = lines
        .map((line) => ({ line, first: along(line[0]!, line[1]!, from, to), last: along(line[2]!, line[3]!, from, to) }))
        .filter(({ first, last }) => first.off < 0.2 && last.off < 0.2)
        .sort((one, other) => one.first.share - other.first.share);
      expect(mine.length, `${a} → ${b}`).toBeGreaterThanOrEqual(1);
      let share = 0;
      for (const { first, last } of mine) {
        expect(first.share, `${a} → ${b}`).toBeGreaterThanOrEqual(share - 1e-6);
        expect(last.share, `${a} → ${b}`).toBeGreaterThan(first.share);
        expect(last.share, `${a} → ${b}`).toBeLessThanOrEqual(1);
        share = last.share;
      }
      claimed += mine.length;
    }
    expect(claimed).toBe(lines.length);
    // and on these islands the pass cut some threads: more lines than bridges
    expect(lines.length).toBeGreaterThan(bridges.length);
  });

  it('the view is the one the layout answers: what is drawn and a margin, in the ratio of the page, never larger than the box', () => {
    const graph = neighborsGraph(FOCUS, undefined, NOW);
    const view = render(Map, { mode: 'focus', graph, onOpen: vi.fn(), onFocus: vi.fn() });
    const svg = view.container.querySelector('svg.map')!;
    const laid = layout(graph);
    const [x, y, width, height] = (svg.getAttribute('viewBox') ?? '').split(' ').map(Number) as [number, number, number, number];
    expect([x, y, width, height]).toEqual([laid.view.x, laid.view.y, laid.view.width, laid.view.height]);
    expect(width / height).toBeCloseTo(RATIO, 9);
    // a small focus gets a view smaller than the box: the drawing fills the frame
    expect(width).toBeLessThan(laid.box.width);
    expect(width).toBeGreaterThanOrEqual(480);

    // and the islands, the biggest graph the Home draws, are in the box the layout grew for them
    view.unmount();
    const big = drawnIslands();
    const [bx, by, bw, bh] = (big.container.querySelector('svg.map')!.getAttribute('viewBox') ?? '').split(' ').map(Number) as [
      number,
      number,
      number,
      number,
    ];
    expect(bx).toBeGreaterThanOrEqual(0);
    expect(by).toBeGreaterThanOrEqual(0);
    expect(bw / bh).toBeCloseTo(RATIO, 9);
    expect(bw).toBeGreaterThan(660 * 0.8);
    expect(bx + bw).toBeLessThanOrEqual(1600);
  });
});
