// SPDX-License-Identifier: Apache-2.0

// The Search, one page and three ways — the address decides which — as a
// person meets it, through the one fake server: a hit that no longer holds
// is faded, says since when and links to its note; the list beside the map
// is always the notes the map lights; a click on a node is a new entry in
// the history and Back returns to the focus before, the crumbs following;
// the line of time asks the question again at that day; and a page that
// leaves aborts what it asked, as a newer request supersedes an older one.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { components } from '../api/schema';
import App from '../App.svelte';
import { cellPath } from '../api/cell';
import { paths, withQuery } from '../api/paths';
import { BIG, HOSTILE, noteId } from '../lib/fixtures';
import { noteName } from '../lib/graph';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { comeIn, memory, refused, stubServer, type Call } from '../test/server';
import Search from './Search.svelte';

type NoteOut = components['schemas']['NoteOut'];

/** The names of the notes the map lights: a node each. */
function lit(): (string | null)[] {
  return [...document.querySelectorAll('svg g.node.note')].map((node) => node.getAttribute('aria-label'));
}

/** The names of the cards of a list, in their order. */
function cards(list: HTMLElement): (string | null)[] {
  return within(list).getAllByRole('link').map((link) => link.textContent);
}

/** The crumbs of the way taken: the links and the place reached. */
function crumbs(): (string | null)[] {
  const taken = screen.getByRole('navigation', { name: 'The way taken' });
  return [...taken.querySelectorAll('a, b')].map((place) => place.textContent);
}

describe('the Search', () => {
  afterEach(() => {
    // the pages go first: a reset of the session under a mounted page would ask with no cell
    cleanup();
    vi.useRealTimers();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    router.go('/');
  });

  it('search_at_marks_superseded', async () => {
    comeIn();
    stubServer(memory(BIG));
    render(Search, { query: { q: 'green tea' } });

    // the hit that no longer holds is faded, says since when, and links to its note
    const faded = (await screen.findByRole('link', { name: 'Gaia drank black tea' })).closest('article');
    expect(faded?.classList.contains('faded')).toBe(true);
    expect(within(faded as HTMLElement).getByText('No longer valid since 2024-11-30')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Gaia drank black tea' }).getAttribute('href')).toBe(
      `/notes/${noteId(3)}`,
    );

    // the ones that still hold are not
    const living = screen.getByRole('link', { name: 'Gaia prefers green tea' }).closest('article');
    expect(living?.classList.contains('faded')).toBe(false);
    expect(within(living as HTMLElement).queryByText(/No longer valid/)).toBeNull();
    // and on the map the same: the note faded, its tags not
    expect(screen.getByRole('button', { name: 'Gaia drank black tea' }).classList.contains('faded')).toBe(true);
    expect(screen.getByRole('button', { name: 'tea' }).classList.contains('faded')).toBe(false);
  });

  it('the_list_is_always_next_to_the_map', async () => {
    comeIn();

    // the question: the cards are the notes the map lights, and nothing else was asked
    let server = stubServer(memory(BIG));
    let view = render(Search, { query: { q: 'green tea' } });
    const answer = await screen.findByRole('list', { name: 'The answer' });

    expect(cards(answer)).toEqual(lit());
    expect([...lit()].sort()).toEqual(BIG.search.hits.map((hit) => noteName(hit.note)).sort());
    expect(server.asked).toEqual([withQuery(cellPath(paths.search), { q: 'green tea', limit: 40 })]);
    view.unmount();

    // an island opened: the notes it holds, asked by its tag — a type island by its type
    server = stubServer(memory(BIG));
    view = render(Search, { query: {} });
    await fireEvent.click(await screen.findByRole('button', { name: 'orione' }));

    const opened = await screen.findByRole('list', { name: 'Notes in orione' });
    expect(cards(opened)).toEqual(lit());
    expect([...lit()].sort()).toEqual(BIG.notes.notes.map(noteName).sort());
    expect(server.asked).toContain(withQuery(cellPath(paths.notes), { tag: 'orione', limit: 40 }));

    // back to the whole memory — in place, a word to press — and a type island asks by its type
    await fireEvent.click(screen.getByRole('button', { name: 'The whole memory' }));
    await screen.findByRole('button', { name: 'orione' });
    expect(screen.queryByRole('complementary')).toBeNull();

    await fireEvent.click(screen.getByRole('button', { name: 'fact' }));
    await waitFor(() =>
      expect(server.asked).toContain(withQuery(cellPath(paths.notes), { type: 'fact', limit: 40 })),
    );
    expect(screen.getByRole('list', { name: 'Notes in fact' })).toBeTruthy();
    view.unmount();

    // the focus: the walk on the map, the notes about the entity beside it
    server = stubServer(memory(BIG));
    view = render(Search, { query: { focus: 'Gaia', depth: '2' } });

    const story = await screen.findByRole('list', { name: 'Notes about Gaia' });
    expect(cards(story)).toEqual(BIG.timeline.notes.map(noteName));
    expect(screen.getByRole('button', { name: 'Gaia' })).toBeTruthy();
    expect(screen.getByText('+17')).toBeTruthy();
    view.unmount();

    // nothing answers: its state says so
    stubServer(
      memory({
        ...BIG,
        search: { query: 'the weather', hits: [] },
        neighbors: { entity: 'Nobody', depth: 1, steps: [] },
        timeline: { entity: 'Nobody', notes: [] },
      }),
    );
    view = render(Search, { query: { q: 'the weather' } });
    expect(await screen.findByText('Nothing answers.')).toBeTruthy();
    expect(document.querySelector('svg g.node')).toBeNull();
    view.unmount();

    render(Search, { query: { focus: 'Nobody', depth: '1' } });
    await screen.findByRole('button', { name: 'Nobody' });
    expect(screen.getByText('Nothing answers.')).toBeTruthy();
  });

  it('an island whose notes cannot be read fails alone: the island stays, the list says why', async () => {
    comeIn();
    stubServer([
      [
        withQuery(cellPath(paths.notes), { tag: 'orione', limit: 40 }),
        refused(500, 'ENGINE', 'the notes of the tag could not be read'),
      ],
      ...memory(BIG),
    ]);
    render(Search, { query: {} });
    await fireEvent.click(await screen.findByRole('button', { name: 'orione' }));

    const column = await screen.findByRole('complementary', { name: 'Notes in orione' });
    expect(within(column).getByText('The notes could not be read.')).toBeTruthy();
    expect(within(column).getByText('the notes of the tag could not be read')).toBeTruthy();
    expect(within(column).queryByRole('list')).toBeNull();

    // the page stays whole: the map with the island at its centre, the way back, and no «nothing answers»
    expect(screen.getByRole('button', { name: 'orione' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'The whole memory' })).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.queryByText('Nothing answers.')).toBeNull();

    await fireEvent.click(screen.getByRole('button', { name: 'The whole memory' }));
    await screen.findByRole('button', { name: 'fact' });
    expect(screen.queryByText('the notes of the tag could not be read')).toBeNull();
  });

  it('search_without_a_question_is_the_islands', async () => {
    comeIn();
    const server = stubServer(memory(BIG));
    render(Search, { query: {} });

    expect(await screen.findByRole('group', { name: 'Map of the memory' })).toBeTruthy();
    // the types and the twenty-four tag islands the app asked for
    expect(document.querySelectorAll('svg g.node.island')).toHaveLength(BIG.islands.by_type.length + 24);
    // no line of time, no card beside: no note is lit yet
    expect(screen.queryByRole('slider')).toBeNull();
    expect(screen.queryByRole('article')).toBeNull();
    expect(server.asked).toEqual([withQuery(cellPath(paths.islands), { limit: 24 })]);
  });

  it('a_click_on_a_node_opens_a_focus_and_back_returns_to_the_one_before', async () => {
    comeIn();
    const server = stubServer(memory(BIG));
    router.go('/search?focus=Gaia&depth=2');
    render(App);

    await screen.findByRole('button', { name: 'Claudio' });
    expect(crumbs()).toEqual(['The whole memory', 'Gaia']);
    expect(screen.getByRole('button', { name: '2 steps' }).getAttribute('aria-pressed')).toBe('true');

    // a click on a node is a new entry: Back will return to the focus before
    await fireEvent.click(screen.getByRole('button', { name: 'Claudio' }));
    expect(window.location.search).toBe('?focus=Claudio&depth=1');
    await waitFor(() => expect(crumbs()).toEqual(['The whole memory', 'Gaia', 'Claudio']));
    expect(server.asked).toContain(withQuery(cellPath(paths.neighbors), { entity: 'Claudio', depth: 1 }));

    window.history.back();
    await waitFor(() => expect(window.location.search).toBe('?focus=Gaia&depth=2'));
    // the crumbs follow, cut where the address returned
    await waitFor(() => expect(crumbs()).toEqual(['The whole memory', 'Gaia']));

    // the depth is the same focus seen wider: the address changes in place, the way does not grow
    const entries = window.history.length;
    await fireEvent.click(screen.getByRole('button', { name: '3 steps' }));
    expect(window.location.search).toBe('?focus=Gaia&depth=3');
    expect(window.history.length).toBe(entries);
    expect(server.asked).toContain(withQuery(cellPath(paths.neighbors), { entity: 'Gaia', depth: 3 }));
    expect(crumbs()).toEqual(['The whole memory', 'Gaia']);
  });

  it('the line of time asks the question again at that day', async () => {
    comeIn();
    const server = stubServer(memory(BIG));
    render(Search, { query: { q: 'green tea' } });
    await screen.findByRole('list', { name: 'The answer' });

    const range = screen.getByRole('slider', { name: 'See the memory as it was' });
    const questions = (): string[] =>
      server.asked.filter((asked) => asked.startsWith(withQuery(cellPath(paths.search), { q: 'green tea' })));

    // the first day of the line is a year back: asked again, at that instant in UTC
    await fireEvent.input(range, { target: { value: '0' } });
    expect(questions()).toHaveLength(2);
    const at = new URL(questions()[1]!, 'http://localhost').searchParams.get('at');
    expect(Math.abs(Date.parse(at!) - Date.now())).toBeLessThan(367 * 86_400_000);
    expect(Math.abs(Date.parse(at!) - Date.now())).toBeGreaterThan(360 * 86_400_000);
    expect(at).toMatch(/^\d{4}-\d{2}-\d{2}T00:00:00(\.000)?Z$/);

    // back to today: asked again, with no `at`
    await fireEvent.input(range, { target: { value: range.getAttribute('max')! } });
    expect(questions()).toHaveLength(3);
    expect(new URL(questions()[2]!, 'http://localhost').searchParams.has('at')).toBe(false);
  });

  it('a_page_aborts_its_requests_when_it_leaves', async () => {
    comeIn();
    const signals: AbortSignal[] = [];
    /** A request that never comes back — until its signal says so, as a browser's `fetch` does. */
    const never = (call: Call): Promise<Response> =>
      new Promise<Response>((_resolve, reject) => {
        call.signal?.addEventListener('abort', () => reject(call.signal?.reason));
        if (call.signal) signals.push(call.signal);
      });
    const server = stubServer([
      [cellPath(paths.neighbors), never],
      [cellPath(paths.timeline), never],
      [withQuery(cellPath(paths.search), { q: 'tea', limit: 40 }), never],
      ...memory(BIG),
    ]);

    const view = render(Search, { query: { focus: 'Gaia', depth: '1' } });
    await waitFor(() => expect(signals).toHaveLength(2));

    // a newer request supersedes the older: both of the focus before are aborted
    await view.rerender({ query: { focus: 'Claudio', depth: '1' } });
    await waitFor(() => expect(signals).toHaveLength(4));
    expect(signals.slice(0, 2).every((signal) => signal.aborted)).toBe(true);
    expect(signals.slice(2).every((signal) => !signal.aborted)).toBe(true);
    expect(server.asked).toContain(withQuery(cellPath(paths.neighbors), { entity: 'Claudio', depth: 1 }));

    // and the page leaving aborts what it still asks
    view.unmount();
    expect(signals.every((signal) => signal.aborted)).toBe(true);
  });

  it('while the person types the address is written in place; Enter is a step in the history', async () => {
    comeIn();
    stubServer(memory(BIG));
    vi.useFakeTimers();
    const view = render(Search, { query: {} });
    const box = screen.getByRole('searchbox', { name: 'Search the memory' }) as HTMLInputElement;
    const entries = window.history.length;

    await fireEvent.input(box, { target: { value: 'te' } });
    await fireEvent.input(box, { target: { value: 'tea' } });
    // nothing yet: a moment after the last letter
    expect(window.location.search).toBe('');
    await vi.advanceTimersByTimeAsync(250);

    // written in place: the entry before still leads where it led
    expect(window.location.search).toBe('?q=tea');
    expect(window.history.length).toBe(entries);

    // Enter pushes
    await fireEvent.submit(box.closest('form')!);
    expect(window.location.search).toBe('?q=tea');
    expect(window.history.length).toBe(entries + 1);

    vi.useRealTimers();
    view.unmount();
  });

  it('a hostile focus is text in the crumbs, and its notes text in the list', async () => {
    comeIn();
    const hostile: NoteOut = {
      ...BIG.timeline.notes[0]!,
      title: HOSTILE.braces,
      body: `${HOSTILE.tag}\n${HOSTILE.long}`,
      tags: [HOSTILE.rtl],
    };
    stubServer(
      memory({
        ...BIG,
        neighbors: {
          entity: HOSTILE.tag,
          depth: 1,
          steps: [{ depth: 1, entity: HOSTILE.rtl, rel: HOSTILE.braces, direction: '->' }],
        },
        timeline: { entity: HOSTILE.tag, notes: [hostile] },
      }),
    );
    render(Search, { query: { focus: HOSTILE.tag, depth: '1' } });

    // the crumbs, the title of the list, the map: the name as text, whole
    expect(crumbs()).toEqual(['The whole memory', HOSTILE.tag]);
    const story = await screen.findByRole('list', { name: `Notes about ${HOSTILE.tag}` });
    expect(screen.getByRole('button', { name: HOSTILE.rtl })).toBeTruthy();

    // and the notes about it are cards: text, nothing born from it
    expect(within(story).getByRole('link', { name: HOSTILE.braces }).textContent).toBe(HOSTILE.braces);
    expect(document.querySelector('img')).toBeNull();
    expect(story.querySelector('.body')?.textContent).toBe(`${HOSTILE.tag}\n${HOSTILE.long}`);
  });
});
