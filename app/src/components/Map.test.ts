// SPDX-License-Identifier: Apache-2.0

// The map is Svelte's SVG, accessible and bounded: the islands are capped
// at what the app asked for and a bridge is drawn only between two that
// are drawn; «+N» is one node, never N; a hostile name is text — no
// element is born from it — and the whole name is never lost; and a node
// is reached and operated by the keyboard, as by the pointer.

import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { BIG, FOCUS, HOSTILE, noteId } from '../lib/fixtures';
import { neighborsGraph } from '../lib/graph';
import Map from './Map.svelte';

/** The nodes of the map, in the order they are drawn. */
function nodes(): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>('g.node')];
}

/** The name a reader hears: every node carries its whole name. */
function named(): (string | null)[] {
  return nodes().map((node) => node.getAttribute('aria-label'));
}

describe('the map', () => {
  it('islands_are_capped', () => {
    const { container } = render(Map, {
      mode: 'islands',
      islands: BIG.islands,
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });

    // three hundred tags were given: the types and twenty-four islands are drawn
    expect(nodes()).toHaveLength(BIG.islands.by_type.length + 24);
    for (const { key } of [...BIG.islands.by_type, ...BIG.islands.by_tag.slice(0, 24)]) {
      expect(named()).toContain(key);
    }
    for (const { key } of BIG.islands.by_tag.slice(24)) {
      expect(named()).not.toContain(key);
    }

    // a bridge only between two drawn islands: the four of the first tags, with their number
    const threads = container.querySelectorAll('line');
    const drawn = new Set(named());
    expect(threads).toHaveLength(
      BIG.islands.bridges.filter((bridge) => drawn.has(bridge.a) && drawn.has(bridge.b)).length,
    );
    expect([...container.querySelectorAll('text')].map((text) => text.textContent)).toEqual(
      expect.arrayContaining(['38', '21', '12', '9']),
    );
    expect(screen.getByRole('group', { name: 'Map of the memory' })).toBeTruthy();
  });

  it('focus_shows_plus_n', () => {
    render(Map, {
      mode: 'focus',
      graph: neighborsGraph(FOCUS),
      onOpen: vi.fn(),
      onFocus: vi.fn(),
    });

    // «+17» is drawn, as text — one node, not seventeen
    expect(screen.getByText('+17')).toBeTruthy();
    expect(screen.getByRole('img', { name: '17 more, not drawn' })).toBeTruthy();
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

  it('a_node_is_reachable_by_keyboard', async () => {
    const onOpen = vi.fn();
    const onFocus = vi.fn();
    render(Map, { mode: 'focus', graph: neighborsGraph(FOCUS), onOpen, onFocus });

    const centre = screen.getByRole('button', { name: 'Gaia' });
    const claudio = screen.getByRole('button', { name: 'Claudio' });
    const note = screen.getByRole('button', { name: '01M96HRA' });

    // every node is a button a reader can reach, with the pointer or with the keyboard
    for (const node of [centre, claudio, note]) {
      expect(node.getAttribute('tabindex')).toBe('0');
      expect(node.querySelector('title')?.textContent).toBe(node.getAttribute('aria-label'));
    }
    // the «+17» says what it is, and is no button: it leads nowhere
    const more = screen.getByRole('img', { name: '17 more, not drawn' });
    expect(more.getAttribute('tabindex')).toBeNull();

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
    await fireEvent.click(centre);
    expect(onFocus).toHaveBeenLastCalledWith('Gaia');
  });
});
