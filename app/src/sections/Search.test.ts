// SPDX-License-Identifier: Apache-2.0

// The Search, one page and four ways — the address decides which — as a
// person meets it, through the one fake server: a hit that no longer holds
// at the day viewed is faded, says since when and links to its note; the
// list beside the map is always the notes the map lights; an island opened
// and a question asked at a day are in the address, so Back returns from
// both; a click on a node is a new entry in the history and Back returns to
// the focus before, the crumbs following; an emptied box is no question;
// the line of time keeps the view until the new answer lands; and a page
// that leaves aborts what it asked, as a newer request supersedes an older.
// A read that fails offers «Try again»: the same reads at the same
// addresses, and the focus goes to the title of the page.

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

/** A day the page can be asked at: the first of June 2024, in UTC. */
const AT = '2024-06-01T00:00:00.000Z';

/** The names of the notes the map lights: a point each — the buttons under its canvas. */
function lit(): (string | null)[] {
  return [...document.querySelectorAll('[data-kind="note"]')].map((node) => node.getAttribute('aria-label'));
}

/** Whether a point of the map is faded. */
function fadedOnMap(point: HTMLElement): boolean {
  return point.dataset.faded === 'true';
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

/** Every address asked of a path of the memory, in their order. */
function askedOf(server: ReturnType<typeof stubServer>, path: string): string[] {
  return server.asked.filter((asked) => asked.startsWith(path));
}

/** A request that never comes back — until its signal says so, as a browser's `fetch` does. */
function never(call: Call): Promise<Response> {
  return new Promise<Response>((_resolve, reject) => {
    call.signal?.addEventListener('abort', () => reject(call.signal?.reason));
  });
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

  it('shows incomplete search and identifies excluded content', async () => {
    comeIn();
    stubServer(memory({}, [paths.indexing, { model:'granite@1', cells:[{
      name:'contratti', total:2, missing:1, active:false, failed:false,
      pending:[{title:'Polizza.pdf',modified:true}]
    }] }]));
    router.go('/search?q=garage');
    render(App);
    expect(await screen.findByText('Partial search')).toBeTruthy();
    expect(screen.getByRole('button',{name:/Indexing.*50%/})).toBeTruthy();
    expect(screen.getByText('Polizza.pdf')).toBeTruthy();
    expect(screen.getByText(/Changed, awaiting update/)).toBeTruthy();
  });

  it('search_at_marks_superseded', async () => {
    comeIn();
    stubServer(memory());
    render(Search, { query: { q: 'green tea' } });

    // the hit that no longer holds is faded, says since when, and links to its note
    const faded = (await screen.findByRole('link', { name: 'Gaia drank black tea' })).closest('article');
    expect(faded?.classList.contains('faded')).toBe(true);
    expect(within(faded as HTMLElement).getByText('No longer valid since December 1, 2024')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Gaia drank black tea' }).getAttribute('href')).toBe(
      `/notes/${noteId(3)}`,
    );

    // the ones that still hold are not
    const living = screen.getByRole('link', { name: 'Gaia prefers green tea' }).closest('article');
    expect(living?.classList.contains('faded')).toBe(false);
    expect(within(living as HTMLElement).queryByText(/No longer valid/)).toBeNull();
    // and on the map the same: the note faded, its tags not
    expect(fadedOnMap(screen.getByRole('button', { name: 'Gaia drank black tea' }))).toBe(true);
    expect(fadedOnMap(screen.getByRole('button', { name: '#tea' }))).toBe(false);
  });

  it('is faded by the day viewed, not by today: alive at the day in the address, it is not faded', async () => {
    comeIn();
    // a fact that ended long before the day viewed, beside the one that ends in November 2024
    const ended: NoteOut = { ...BIG.search.hits[2]!.note, id: noteId(77), title: 'Gaia drank mint tea', valid_to: '2020-01-01' };
    const server = stubServer(memory({ search: { query: 'green tea', hits: [...BIG.search.hits, { kind: 'note', cell: 'studio', score: 0.3, note: ended }] } }));
    render(Search, { query: { q: 'green tea', at: AT } });

    const alive = (await screen.findByRole('link', { name: 'Gaia drank black tea' })).closest('article');
    expect(alive?.classList.contains('faded')).toBe(false);
    expect(within(alive as HTMLElement).queryByText(/No longer valid/)).toBeNull();
    const gone = screen.getByRole('link', { name: 'Gaia drank mint tea' }).closest('article');
    expect(gone?.classList.contains('faded')).toBe(true);

    // the map agrees with the list: it is the same day for both
    expect(fadedOnMap(screen.getByRole('button', { name: 'Gaia drank black tea' }))).toBe(false);
    expect(fadedOnMap(screen.getByRole('button', { name: 'Gaia drank mint tea' }))).toBe(true);
    // and the engine was asked at that day
    expect(askedOf(server, cellPath(paths.search))).toEqual([
      withQuery(cellPath(paths.search), { q: 'green tea', at: AT, limit: 40 }),
    ]);
  });

  it('the_list_is_always_next_to_the_map', async () => {
    comeIn();

    // the question: the cards are the notes the map lights, and nothing else was asked
    let server = stubServer(memory());
    let view = render(Search, { query: { q: 'green tea' } });
    const answer = await screen.findByRole('list', { name: 'The answer' });

    expect([...cards(answer)].sort()).toEqual([...lit()].sort());
    expect([...lit()].sort()).toEqual(BIG.search.hits.map((hit) => noteName(hit.note)).sort());
    expect(server.asked).toEqual([withQuery(cellPath(paths.search), { q: 'green tea', limit: 40 })]);
    view.unmount();

    // an island opened — it is in the address: the notes it holds, asked by its tag
    server = stubServer(memory());
    view = render(Search, { query: { island: 'tag:orione' } });
    const opened = await screen.findByRole('list', { name: 'Notes with the tag orione' });
    expect([...cards(opened)].sort()).toEqual([...lit()].sort());
    expect([...lit()].sort()).toEqual(BIG.notes.notes.map(noteName).sort());
    expect(server.asked).toContain(withQuery(cellPath(paths.notes), { tag: 'orione', limit: 40 }));
    view.unmount();

    // a type island asks by its type
    server = stubServer(memory());
    view = render(Search, { query: { island: 'type:fact' } });
    // a type island asks by its type — and the page names it in its own words
    expect(await screen.findByRole('list', { name: 'Notes of the type Fact' })).toBeTruthy();
    expect(server.asked).toContain(withQuery(cellPath(paths.notes), { type: 'fact', limit: 40 }));
    view.unmount();

    // the focus: the walk on the map, the notes about the entity beside it
    stubServer(memory());
    view = render(Search, { query: { focus: 'Gaia', depth: '2' } });

    const story = await screen.findByRole('list', { name: 'Notes about Gaia' });
    expect(cards(story)).toEqual(BIG.timeline.notes.map(noteName));
    expect(screen.getByRole('img', { name: '17 more neighbours, not drawn' })).toBeTruthy();
    // and a note of the walk that is among those notes is named by it, not by eight characters
    expect(screen.getByRole('button', { name: 'Gaia leads the Orione project' })).toBeTruthy();
    // the centre of a focus is no button: it would push the very focus it is the centre of
    expect(screen.queryByRole('button', { name: 'Gaia' })).toBeNull();
    expect(screen.getByRole('img', { name: 'Gaia' })).toBeTruthy();
    view.unmount();

    // nothing answers a question: its state says so, and no empty column stands beside the map
    stubServer(memory({ search: { query: 'the weather', hits: [] } }));
    view = render(Search, { query: { q: 'the weather' } });
    expect(await screen.findByText('Nothing answers.')).toBeTruthy();
    expect(document.querySelector('[data-node]')).toBeNull();
    expect(screen.queryByRole('complementary')).toBeNull();
    view.unmount();

    // and nothing is around an entity: said under its map, with no empty column either
    stubServer(memory({ neighbors: { entity: 'Nobody', depth: 1, steps: [] }, timeline: { entity: 'Nobody', notes: [] } }));
    render(Search, { query: { focus: 'Nobody', depth: '1' } });
    await screen.findByRole('img', { name: 'Nobody' });
    expect(screen.getAllByText('Nothing answers.')).toHaveLength(1);
    expect(screen.queryByRole('complementary')).toBeNull();
  });

  it('an island whose notes cannot be read fails alone: the island stays, the list says why', async () => {
    comeIn();
    stubServer([
      [withQuery(cellPath(paths.notes), { tag: 'orione', limit: 40 }), refused(500, 'ENGINE', 'the notes of the tag could not be read')],
      ...memory(),
    ]);
    render(Search, { query: { island: 'tag:orione' } });

    const column = await screen.findByRole('complementary', { name: 'Notes with the tag orione' });
    expect(within(column).getByText('The notes could not be read.')).toBeTruthy();
    expect(within(column).getByText('the notes of the tag could not be read')).toBeTruthy();
    expect(within(column).queryByRole('list')).toBeNull();

    // the page stays whole: the map with the island at its centre (no button: it is the centre), the way back, and no «nothing answers»
    expect(screen.getByRole('img', { name: '#orione' })).toBeTruthy();
    expect(screen.getByRole('link', { name: 'The whole memory' }).getAttribute('href')).toBe('/search');
    // the one alert is the list's own, inside its column — an alert is heard as it arrives —, and it carries the way to read again: none outside it
    expect(screen.getAllByRole('alert')).toEqual([within(column).getByRole('alert')]);
    expect(within(column).getByRole('button', { name: 'Try again' })).toBeTruthy();
    expect(screen.queryByText('Nothing answers.')).toBeNull();
  });

  it('a_failed_read_offers_try_again', async () => {
    comeIn();
    // the islands cannot be read: the alert says why — the page's words, and the server's in English —, with the way to read again; the stage is not drawn
    stubServer([
      [withQuery(cellPath(paths.islands), { limit: 24 }), () => refused(500, 'ENGINE', 'the islands could not be read')],
      ...memory(),
    ]);
    const view = render(Search, { query: {} });

    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The memory could not be read.');
    expect(within(said).getByText('the islands could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(within(said).getByRole('button', { name: 'Try again' }).getAttribute('type')).toBe('button');
    expect(document.querySelector('svg')).toBeNull();
    view.unmount();

    // the notes about the entity cannot be read, under a walk that was: said in the list's column, the way beside the words
    stubServer([
      [withQuery(cellPath(paths.timeline), { entity: 'Gaia' }), () => refused(500, 'ENGINE', 'the notes about Gaia could not be read')],
      ...memory(),
    ]);
    render(Search, { query: { focus: 'Gaia' } });

    const column = await screen.findByRole('complementary', { name: 'Notes about Gaia' });
    const own = await within(column).findByRole('alert');
    expect(own.textContent).toContain('The notes could not be read.');
    expect(within(own).getByText('the notes about Gaia could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(within(own).getByRole('button', { name: 'Try again' })).toBeTruthy();
    expect(within(column).queryByRole('list')).toBeNull();
    expect(screen.getAllByRole('alert')).toEqual([own]);
  });

  it('try_again_asks_the_same_addresses_and_the_focus_goes_to_the_heading', async () => {
    comeIn();
    let readings = 0;
    const server = stubServer([
      [
        withQuery(cellPath(paths.search), { q: 'green tea', limit: 40 }),
        // fails once, then answers
        () => (++readings === 1 ? refused(500, 'ENGINE', 'the engine could not search') : BIG.search),
      ],
      ...memory(),
    ]);
    render(Search, { query: { q: 'green tea' } });
    const asked = withQuery(cellPath(paths.search), { q: 'green tea', limit: 40 });
    const said = await screen.findByRole('alert');
    expect(server.asked).toEqual([asked]);

    // the focus reaches the way out, and presses it
    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    // the same read, at the same address — once more, and nothing else; the answer lands: the alert goes, the list is there
    expect(await screen.findByRole('list', { name: 'The answer' })).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(askedOf(server, cellPath(paths.search))).toEqual([asked, asked]);
    expect(server.asked).toHaveLength(2);
    // and the focus went to the title of the page: the alert it was inside is gone
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
  });

  it('the focus that went elsewhere is left there: the title takes it only from the alert that goes', async () => {
    comeIn();
    let readings = 0;
    stubServer([
      [withQuery(cellPath(paths.islands), { limit: 24 }), () => (++readings === 1 ? refused(500, 'ENGINE', 'the islands could not be read') : BIG.islands)],
      ...memory(),
    ]);
    render(Search, { query: {} });
    const said = await screen.findByRole('alert');
    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    // pressed, and the focus moves on — to the box —, before the answer lands
    await fireEvent.click(again);
    const box = screen.getByRole('searchbox', { name: 'Search memory and documents' });
    box.focus();

    expect(await screen.findByRole('group', { name: /^Map of the memory\./ })).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(document.activeElement).toBe(box);
  });

  it('the alert of the list says too: «Try again» with the focus on it lands it on the title', async () => {
    comeIn();
    let readings = 0;
    const ofTheTag = withQuery(cellPath(paths.notes), { tag: 'orione', limit: 40 });
    const server = stubServer([
      [ofTheTag, () => (++readings === 1 ? refused(500, 'ENGINE', 'the notes of the tag could not be read') : BIG.notes)],
      ...memory(),
    ]);
    render(Search, { query: { island: 'tag:orione' } });
    const column = await screen.findByRole('complementary', { name: 'Notes with the tag orione' });

    // the focus reaches the way out of the list's alert, and presses it
    const again = within(column).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    // the same address, once more, and nothing else; the alert goes, the notes are listed — and the focus went to the title of the page
    expect(await within(column).findByRole('list', { name: 'Notes with the tag orione' })).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(askedOf(server, cellPath(paths.notes))).toEqual([ofTheTag, ofTheTag]);
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
  });

  it('the column leaves with its alert when a retried read of the list lands with no notes: the focus on «Try again» goes to the title', async () => {
    comeIn();
    // the notes of the tag cannot be read once, and then the tag holds none
    let readings = 0;
    const ofTheTag = withQuery(cellPath(paths.notes), { tag: 'orione', limit: 40 });
    const server = stubServer([
      [ofTheTag, () => (++readings === 1 ? refused(500, 'ENGINE', 'the notes of the tag could not be read') : { notes: [], next_cursor: null })],
      ...memory(),
    ]);
    const view = render(Search, { query: { island: 'tag:orione' } });
    const column = await screen.findByRole('complementary', { name: 'Notes with the tag orione' });
    const again = within(column).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    // the same address, once more; the answer holds no note: the column leaves with its alert, and the island stays on the map, alone
    await waitFor(() => expect(screen.queryByRole('complementary')).toBeNull());
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByRole('img', { name: '#orione' })).toBeTruthy();
    expect(askedOf(server, cellPath(paths.notes))).toEqual([ofTheTag, ofTheTag]);
    // and the focus went to the title of the page: the page asked the document before the column left — the alert inside it is gone with it before it can
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
    view.unmount();

    // the notes about the entity, the same: they cannot be read once, and then there are none
    let stories = 0;
    stubServer([
      [
        withQuery(cellPath(paths.timeline), { entity: 'Gaia' }),
        () => (++stories === 1 ? refused(500, 'ENGINE', 'the notes about Gaia could not be read') : { entity: 'Gaia', notes: [] }),
      ],
      ...memory(),
    ]);
    render(Search, { query: { focus: 'Gaia' } });
    const story = await screen.findByRole('complementary', { name: 'Notes about Gaia' });
    const retry = within(story).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    retry.focus();
    await fireEvent.click(retry);

    await waitFor(() => expect(screen.queryByRole('complementary')).toBeNull());
    expect(screen.queryByRole('alert')).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));
  });

  it('the column leaves with its alert when the map’s read fails on the retry and its alert takes the place of the stage: the focus goes to the title', async () => {
    comeIn();
    let walks = 0;
    const server = stubServer([
      // the walk is answered once, then refused
      [
        withQuery(cellPath(paths.neighbors), { entity: 'Gaia', depth: 1 }),
        () => (++walks === 1 ? BIG.neighbors : refused(500, 'ENGINE', 'the walk could not be made')),
      ],
      [withQuery(cellPath(paths.timeline), { entity: 'Gaia' }), () => refused(500, 'ENGINE', 'the notes about Gaia could not be read')],
      ...memory(),
    ]);
    render(Search, { query: { focus: 'Gaia' } });
    const column = await screen.findByRole('complementary', { name: 'Notes about Gaia' });
    const again = within(column).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    // both reads are asked again; the walk is refused: the map's alert takes the place of the stage — and of the column with its alert
    expect(await screen.findByText('The memory could not be read.')).toBeTruthy();
    expect(screen.getAllByRole('alert')).toHaveLength(1);
    expect(screen.queryByRole('complementary')).toBeNull();
    expect(document.querySelector('svg')).toBeNull();
    expect(askedOf(server, cellPath(paths.neighbors))).toHaveLength(2);
    expect(askedOf(server, cellPath(paths.timeline))).toHaveLength(2);
    // and the focus went to the title of the page
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));
  });

  it('the column leaves, and the focus that went elsewhere stays there: the page asks the document only for what is inside the column', async () => {
    comeIn();
    // the notes of the tag cannot be read once, and then the tag holds none
    let readings = 0;
    const ofTheTag = withQuery(cellPath(paths.notes), { tag: 'orione', limit: 40 });
    stubServer([
      [ofTheTag, () => (++readings === 1 ? refused(500, 'ENGINE', 'the notes of the tag could not be read') : { notes: [], next_cursor: null })],
      ...memory(),
    ]);
    const view = render(Search, { query: { island: 'tag:orione' } });
    const column = await screen.findByRole('complementary', { name: 'Notes with the tag orione' });

    // «Try again» is pressed with the focus on the box — outside the column
    const box = screen.getByRole('searchbox', { name: 'Search memory and documents' });
    box.focus();
    await fireEvent.click(within(column).getByRole('button', { name: 'Try again' }));

    // the column leaves with its alert, and the focus is left where it went
    await waitFor(() => expect(screen.queryByRole('complementary')).toBeNull());
    expect(screen.queryByRole('alert')).toBeNull();
    expect(document.activeElement).toBe(box);
    view.unmount();
  });

  it('the column leaves on a change of the address with the focus on its «Try again»: the focus goes to the title too — every departure is the page’s', async () => {
    comeIn();
    stubServer([
      [withQuery(cellPath(paths.notes), { tag: 'orione', limit: 40 }), () => refused(500, 'ENGINE', 'the notes of the tag could not be read')],
      ...memory(),
    ]);
    const view = render(Search, { query: { island: 'tag:orione' } });
    const column = await screen.findByRole('complementary', { name: 'Notes with the tag orione' });
    within(column).getByRole('button', { name: 'Try again' }).focus();

    // the way back to the whole memory: the address changes, and the column leaves with its alert
    await view.rerender({ query: {} });
    await screen.findByRole('group', { name: /^Map of the memory\./ });
    expect(screen.queryByRole('complementary')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));
    view.unmount();
  });

  it('a card under the pointer or in the focus is lit, the light its point takes on the map; it goes when they leave', async () => {
    comeIn();
    stubServer(memory());
    render(Search, { query: { q: 'green tea' } });
    const link = await screen.findByRole('link', { name: 'Gaia prefers green tea' });
    const card = link.closest('li')!;
    expect(card.classList.contains('lit')).toBe(false);
    await fireEvent.pointerEnter(card);
    expect(card.classList.contains('lit')).toBe(true);
    await fireEvent.pointerLeave(card);
    expect(card.classList.contains('lit')).toBe(false);
    await fireEvent.focusIn(link);
    expect(card.classList.contains('lit')).toBe(true);
    await fireEvent.focusOut(link);
    expect(card.classList.contains('lit')).toBe(false);
  });

  it('search_without_a_question_is_the_islands', async () => {
    comeIn();
    const server = stubServer(memory());
    render(Search, { query: {} });

    // the whole memory, the way Obsidian draws a vault: every note a point, every tag a point its notes hang from
    expect(await screen.findByRole('button', { name: '#orione' })).toBeTruthy();
    expect(screen.getByRole('group', { name: /^Map of the memory\./ })).toBeTruthy();
    expect([...lit()].sort()).toEqual(BIG.notes.notes.map(noteName).sort());
    // no line of time, no card beside: no note is lit yet
    expect(screen.queryByRole('slider')).toBeNull();
    expect(screen.queryByRole('article')).toBeNull();
    // the islands — the map while the notes are on their way, and if they cannot be read —, and the notes, a page of the most the server gives
    expect([...server.asked].sort()).toEqual([withQuery(cellPath(paths.islands), { limit: 24 }), withQuery(cellPath(paths.notes), { limit: 200 })].sort());
  });

  it('an_opened_island_is_in_the_address_and_back_closes_it', async () => {
    comeIn();
    const server = stubServer(memory());
    router.go('/search');
    render(App);
    await screen.findByRole('button', { name: '#orione' });

    // a click on a tag is a step in the history: its notes by its tag, as the plan says
    await fireEvent.click(screen.getByRole('button', { name: '#orione' }));
    expect(window.location.search).toBe('?island=tag%3Aorione');
    await screen.findByRole('list', { name: 'Notes with the tag orione' });
    expect(server.asked).toContain(withQuery(cellPath(paths.notes), { tag: 'orione', limit: 40 }));
    expect(crumbs()).toEqual(['The whole memory', 'orione']);

    // Back closes it: the whole memory is back
    window.history.back();
    await waitFor(() => expect(window.location.search).toBe(''));
    await screen.findByRole('button', { name: '#orione' });
    expect(screen.queryByRole('complementary')).toBeNull();

    // and a type island by its type — its name on the map is the page's word, the address keeps the key
    router.go('/search?island=type%3Afact');
    await screen.findByRole('list', { name: 'Notes of the type Fact' });
    expect(server.asked).toContain(withQuery(cellPath(paths.notes), { type: 'fact', limit: 40 }));
    // so is its name on the page: the crumb names the island as the map does, the list names the type
    expect(crumbs()).toEqual(['The whole memory', 'Facts']);
    expect(within(screen.getByRole('complementary', { name: 'Notes of the type Fact' })).getByRole('heading', { level: 2 }).textContent).toBe(
      'Notes of the type Fact',
    );
    // a tag is the person's word, as it is
    router.go('/search?island=tag:orione');
    await screen.findByRole('list', { name: 'Notes with the tag orione' });
    expect(crumbs()).toEqual(['The whole memory', 'orione']);
    // and a type the app does not know is named as it came
    stubServer(memory());
    router.go('/search?island=type:recipe');
    await screen.findByRole('list', { name: 'Notes of the type recipe' });
    expect(crumbs()).toEqual(['The whole memory', 'recipe']);

    // the crumb is the way back, and it is a link
    expect(screen.getByRole('link', { name: 'The whole memory' }).getAttribute('href')).toBe('/search');
  });

  it('a type island opened with ONE note is named by its plural on the page, as on the map; the list names the type of that note', async () => {
    comeIn();
    stubServer(memory({ notes: { notes: [BIG.notes.notes[0]!], next_cursor: null } }));
    router.go('/search?island=type:project');
    render(App);

    // the crumb names the island as the map does — the plural, whatever it holds —; the list, the type of one note
    expect(await screen.findByRole('list', { name: 'Notes of the type Project' })).toBeTruthy();
    expect(crumbs()).toEqual(['The whole memory', 'Projects']);
    // at the centre of its notes on the map, named as the crumb names it — the centre opens nothing: it is the island in view
    expect(screen.getByRole('img', { name: 'Projects' })).toBeTruthy();
    expect(lit()).toEqual([noteName(BIG.notes.notes[0]!)]);
  });

  it('the_day_is_in_the_address: asked at it, shown on the line, and written in place when it moves', async () => {
    comeIn();
    const server = stubServer(memory());
    router.go(`/search?q=green+tea&at=${encodeURIComponent(AT)}`);
    render(App);

    // the engine is asked at that day
    await screen.findByRole('list', { name: 'The answer' });
    expect(askedOf(server, cellPath(paths.search))).toEqual([
      withQuery(cellPath(paths.search), { q: 'green tea', at: AT, limit: 40 }),
    ]);
    // the line stands on that day, and says it
    const range = screen.getByRole('slider', { name: 'See the memory as it was' }) as HTMLInputElement;
    expect(range.value).not.toBe(range.getAttribute('max'));
    expect(screen.getByText('June 1, 2024')).toBeTruthy();
    expect(crumbs()).toEqual(['The whole memory', 'green tea']);
    // the way back from a question is a link too
    expect(screen.getByRole('link', { name: 'The whole memory' }).getAttribute('href')).toBe('/search');

    // the line moves: the address is written in place — the history does not grow — and asked again
    const entries = window.history.length;
    await fireEvent.input(range, { target: { value: String(Number(range.value) + 10) } });
    await waitFor(() => expect(askedOf(server, cellPath(paths.search))).toHaveLength(2));
    expect(window.history.length).toBe(entries);
    const again = new URL(askedOf(server, cellPath(paths.search))[1]!, 'http://localhost').searchParams.get('at');
    expect(Date.parse(again!)).toBe(Date.parse(AT) + 10 * 86_400_000);

    // a new question is a step, and Back returns to the day it was asked at
    router.go('/search?q=coffee');
    await waitFor(() => expect(window.location.search).toBe('?q=coffee'));
    window.history.back();
    await waitFor(() => expect(new URLSearchParams(window.location.search).get('at')).toBe(again));
    expect(screen.getByText('June 11, 2024')).toBeTruthy();
  });

  it('the line of time keeps the view until the new answer lands', async () => {
    comeIn();
    const server = stubServer([
      [withQuery(cellPath(paths.search), { q: 'green tea', at: AT, limit: 40 }), never],
      ...memory(),
    ]);
    router.go('/search?q=green+tea');
    render(App);
    const before = await screen.findByRole('list', { name: 'The answer' });
    expect(within(before).getAllByRole('link')).toHaveLength(3);

    // the line moves and the answer is slow: the notes stay, on the map and in the list, and nothing says «nothing»
    const range = screen.getByRole('slider', { name: 'See the memory as it was' }) as HTMLInputElement;
    const asked = server.asked.length;
    await fireEvent.input(range, { target: { value: String(Number(range.value) - 100) } });
    await waitFor(() => expect(server.asked.length).toBeGreaterThan(asked));
    expect(within(screen.getByRole('list', { name: 'The answer' })).getAllByRole('link')).toHaveLength(3);
    expect(lit()).toHaveLength(3);
    expect(screen.queryByText('Nothing answers.')).toBeNull();
  });

  it('in the focus way «Nothing answers.» waits for both answers: it is not said between the walk and the notes', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    stubServer([
      [
        withQuery(cellPath(paths.timeline), { entity: 'Gaia' }),
        async () => {
          await inFlight;
          return { entity: 'Gaia', notes: [] };
        },
      ],
      ...memory(),
    ]);
    render(Search, { query: { focus: 'Gaia' } });

    // the walk has landed — the map is drawn —, and the notes about the entity have not: nothing is said to answer nothing
    await waitFor(() => expect(document.querySelector('[data-node]')).not.toBeNull());
    expect(screen.queryByText('Nothing answers.')).toBeNull();

    // they land, and they are none: said then, under the map
    release();
    expect(await screen.findByText('Nothing answers.')).toBeTruthy();
  });

  it('an_emptied_box_is_no_question: nothing is ever asked with an empty text', async () => {
    comeIn();
    const server = stubServer(memory());
    router.go('/search');
    render(App);
    const box = screen.getByRole('searchbox', { name: 'Search memory and documents' }) as HTMLInputElement;

    // on the real clock: the box waits a moment after the last letter
    await fireEvent.input(box, { target: { value: 'tea' } });
    await waitFor(() => expect(askedOf(server, cellPath(paths.search))).toHaveLength(1));
    expect(window.location.search).toBe('?q=tea');

    // the box is emptied, then left blank: back to the whole memory, and no search is asked
    await fireEvent.input(box, { target: { value: '' } });
    await waitFor(() => expect(window.location.search).toBe(''));
    await fireEvent.input(box, { target: { value: '   ' } });
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(window.location.search).toBe('');
    expect(askedOf(server, cellPath(paths.search))).toEqual([
      withQuery(cellPath(paths.search), { q: 'tea', limit: 40 }),
    ]);
    expect(askedOf(server, cellPath(paths.islands))).toHaveLength(2);
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('an address with an empty or a blank question is no question either', async () => {
    comeIn();
    const server = stubServer(memory());
    render(Search, { query: { q: '  ', at: AT } });

    await screen.findByRole('group', { name: /^Map of the memory\./ });
    expect(askedOf(server, cellPath(paths.search))).toEqual([]);
  });

  it('a new question typed or entered keeps the day viewed; «Back to today» clears it', async () => {
    comeIn();
    stubServer(memory());
    router.go(`/search?q=green+tea&at=${encodeURIComponent(AT)}`);
    render(App);
    const box = (await screen.findByRole('searchbox', { name: 'Search memory and documents' })) as HTMLInputElement;
    await screen.findByRole('list', { name: 'The answer' });
    const day = encodeURIComponent(AT);

    // typed: a pause after the last letter, and the new question keeps the day
    await fireEvent.input(box, { target: { value: 'coffee' } });
    await waitFor(() => expect(window.location.search).toBe(`?q=coffee&at=${day}`));
    expect(crumbs()).toEqual(['The whole memory', 'coffee']);
    expect(screen.getByText('June 1, 2024')).toBeTruthy();

    // entered: Enter is a step in the history, with the day
    await fireEvent.input(box, { target: { value: 'mint tea' } });
    await fireEvent.submit(box.closest('form')!);
    expect(window.location.search).toBe(`?q=mint+tea&at=${day}`);

    // and the way back to the present clears it
    await fireEvent.click(screen.getByRole('button', { name: 'Back to today' }));
    await waitFor(() => expect(window.location.search).toBe('?q=mint+tea'));
    expect(screen.getByText('Today')).toBeTruthy();
  });

  it('a_click_on_a_node_opens_a_focus_and_back_returns_to_the_one_before', async () => {
    comeIn();
    const server = stubServer(memory());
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

  it('a_page_aborts_its_requests_when_it_leaves', async () => {
    comeIn();
    const signals: AbortSignal[] = [];
    const waiting = (call: Call): Promise<Response> => {
      if (call.signal) signals.push(call.signal);
      return never(call);
    };
    const server = stubServer([
      [cellPath(paths.neighbors), waiting],
      [cellPath(paths.timeline), waiting],
      [withQuery(cellPath(paths.search), { q: 'tea', limit: 40 }), waiting],
      ...memory(),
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
    stubServer(memory());
    vi.useFakeTimers();
    const view = render(Search, { query: {} });
    const box = screen.getByRole('searchbox', { name: 'Search memory and documents' }) as HTMLInputElement;
    const entries = window.history.length;

    await fireEvent.input(box, { target: { value: 'te' } });
    await fireEvent.input(box, { target: { value: 'tea' } });
    // nothing yet: a moment after the last letter
    expect(window.location.search).toBe('');
    await vi.advanceTimersByTimeAsync(250);

    // written in place: the entry before still leads where it led
    expect(window.location.search).toBe('?q=tea');
    expect(window.history.length).toBe(entries);

    // Enter pushes — the question trimmed
    await fireEvent.input(box, { target: { value: '  tea ' } });
    await fireEvent.submit(box.closest('form')!);
    expect(window.location.search).toBe('?q=tea');
    expect(window.history.length).toBe(entries + 1);

    vi.useRealTimers();
    view.unmount();
  });

  it('a hostile focus is text in the crumbs, and its notes text in the list — every name on its own side', async () => {
    comeIn();
    const hostile: NoteOut = {
      ...BIG.timeline.notes[0]!,
      title: HOSTILE.braces,
      body: `${HOSTILE.tag}\n${HOSTILE.long}`,
      tags: [HOSTILE.rtl],
    };
    stubServer(
      memory({
        neighbors: {
          entity: HOSTILE.tag,
          depth: 1,
          steps: [{ depth: 1, entity: HOSTILE.rtl, from: HOSTILE.tag, rel: HOSTILE.braces, direction: '->' }],
        },
        timeline: { entity: HOSTILE.tag, notes: [hostile] },
      }),
    );
    render(Search, { query: { focus: HOSTILE.tag, depth: '1' } });

    // the crumbs, the title of the list, the map: the name as text, whole
    expect(crumbs()).toEqual(['The whole memory', HOSTILE.tag]);
    const story = await screen.findByRole('list', { name: `Notes about ${HOSTILE.tag}` });
    expect(screen.getByRole('button', { name: HOSTILE.rtl })).toBeTruthy();
    // and written from its own side: dir="auto" on the crumb and on the name of the title
    const reached = screen.getByRole('navigation', { name: 'The way taken' }).querySelector('b')!;
    expect(reached.getAttribute('dir')).toBe('auto');
    // …and on the name in the title of the list
    const column = screen.getByRole('complementary', { name: `Notes about ${HOSTILE.tag}` });
    expect(column.querySelector('h2 [dir="auto"]')?.textContent).toBe(HOSTILE.tag);

    // and the notes about it are cards: text, nothing born from it
    expect(within(story).getByRole('link', { name: HOSTILE.braces }).textContent).toBe(HOSTILE.braces);
    expect(document.querySelector('img')).toBeNull();
    expect(story.querySelector('.body')?.textContent).toBe(`${HOSTILE.tag}\n${HOSTILE.long}`);
  });

  it('passage hits are grouped by document with clickable citation chips leading to the viewer', async () => {
    comeIn();
    const docId = noteId(700);
    const p1Id = noteId(701);
    const p2Id = noteId(702);
    const passageNote = (id: string, body: string): NoteOut => ({
      ...BIG.search.hits[0]!.note,
      id,
      type: 'passage',
      title: null,
      body: `${body}\n\n## Relations\n- part_of:: [[Orion Contract.pdf]]\n`,
      tags: [],
      confidence: 'external',
      source: 'file:orion-contract.pdf',
    });

    stubServer(
      memory({
        search: {
          query: 'notice',
          hits: [
            { ...BIG.search.hits[0]!, signals: ['text','graph'] },
            {
              kind: 'passage',
              cell: 'docs',
              signals: ['vector'],
              weak: true,
              score: 0.94,
              note: passageNote(p1Id, 'Termination requires thirty days written notice.'),
              cite: {
                document: 'Orion Contract.pdf',
                document_id: docId,
                page: 4,
                locator: null,
                bbox: [0.1, 0.2, 0.9, 0.35],
                section: 'Cancellation',
              },
              citation: 'Orion Contract.pdf, p. 4 — Cancellation',
            },
            {
              kind: 'passage',
              cell: 'docs',
              score: 0.72,
              note: passageNote(p2Id, 'Renewal notice is sent by email to Claudio.'),
              cite: {
                document: 'Orion Contract.pdf',
                document_id: docId,
                page: 6,
                locator: null,
                bbox: [0.1, 0.5, 0.9, 0.62],
                section: 'Renewal',
              },
              citation: 'Orion Contract.pdf, p. 6 — Renewal',
            },
          ],
        },
      }),
    );

    render(Search, { query: { q: 'notice' } });

    // Summary header groups the two passages under their document and carries full title in title=.
    const summaryText = await screen.findByText('2 passages from Orion Contract.pdf');
    expect(summaryText).toBeTruthy();
    expect(screen.getByText(/matching words · graph connection/)).toBeTruthy();
    expect(screen.getByText(/similar meaning/)).toBeTruthy();
    expect(screen.getByText('Weak match, check the source.')).toBeTruthy();
    expect(summaryText.closest('summary')?.getAttribute('title')).toBe('Orion Contract.pdf');

    // Passages stay off the memory map: only the 1 memory note is drawn on the map.
    expect(lit()).toEqual(['Gaia prefers green tea']);

    // Each citation chip links straight to `/documents/{id}?page=…&passage=…`.
    const chip1 = screen.getByRole('link', {
      name: 'Open citation Orion Contract.pdf, p. 4 — Cancellation',
    });
    expect(chip1.textContent?.trim()).toBe('Orion Contract.pdf · p. 4 · Cancellation');
    expect(chip1.getAttribute('title')).toBe('Orion Contract.pdf, p. 4 — Cancellation');
    expect(chip1.getAttribute('href')).toBe(`/documents/${docId}?page=4&passage=${p1Id}`);

    const chip2 = screen.getByRole('link', {
      name: 'Open citation Orion Contract.pdf, p. 6 — Renewal',
    });
    expect(chip2.getAttribute('href')).toBe(`/documents/${docId}?page=6&passage=${p2Id}`);

    // Clicking the chip navigates in-app to the document viewer at that exact page and passage.
    await fireEvent.click(chip1);
    expect(window.location.pathname).toBe(`/documents/${docId}`);
    expect(window.location.search).toBe(`?page=4&passage=${p1Id}`);
  });

  it('citation chip shortens long document titles to 32 chars and keeps full citation in title and aria-label', async () => {
    comeIn();
    const docId = noteId(710);
    const p1Id = noteId(711);
    const p2Id = noteId(712);
    const longDoc =
      'REGOLAMENTO (UE) 2016/679 DEL PARLAMENTO EUROPEO E DEL CONSIGLIO del 27 aprile 2016 relativo alla protezione…';
    const longSection =
      'Capo III — Diritti dell’interessato — Sezione 2 — Informazione e accesso ai dati personali';
    const fullCitation = `${longDoc}, p. 38 — ${longSection}`;
    const noSectionCitation = `${longDoc}, p. 40`;

    const makePassage = (id: string, body: string): NoteOut => ({
      ...BIG.search.hits[0]!.note,
      id,
      type: 'passage',
      title: null,
      body,
      tags: [],
      confidence: 'external',
      source: 'file:gdpr.pdf',
    });

    stubServer(
      memory({
        search: {
          query: 'accesso',
          hits: [
            BIG.search.hits[0]!,
            {
              kind: 'passage',
              cell: 'docs',
              score: 0.92,
              note: makePassage(p1Id, 'L’interessato ha il diritto di ottenere conferma.'),
              cite: {
                document: longDoc,
                document_id: docId,
                page: 38,
                locator: null,
                bbox: [0.1, 0.2, 0.9, 0.3],
                section: longSection,
              },
              citation: fullCitation,
            },
            {
              kind: 'passage',
              cell: 'docs',
              score: 0.81,
              note: makePassage(p2Id, 'Nessuna sezione su questa pagina.'),
              cite: {
                document: longDoc,
                document_id: docId,
                page: 40,
                locator: null,
                bbox: [0.1, 0.4, 0.9, 0.5],
                section: null,
              },
              citation: noSectionCitation,
            },
          ],
        },
      }),
    );

    render(Search, { query: { q: 'accesso' } });

    const chipWithSection = await screen.findByRole('link', {
      name: `Open citation ${fullCitation}`,
    });
    expect(chipWithSection.getAttribute('title')).toBe(fullCitation);
    const docSpan = chipWithSection.querySelector('.cite-doc');
    const locSpan = chipWithSection.querySelector('.cite-loc');
    const secSpan = chipWithSection.querySelector('.cite-sec');
    expect(docSpan?.textContent).toBeTruthy();
    expect(Array.from(docSpan!.textContent!).length).toBeLessThanOrEqual(32);
    expect(docSpan!.textContent!.endsWith('…')).toBe(true);
    expect(locSpan?.textContent).toBe('p. 38');
    expect(secSpan?.textContent).toBe(longSection);
    expect(chipWithSection.textContent).toBe(`${docSpan!.textContent!} · p. 38 · ${longSection}`);

    const chipWithoutSection = screen.getByRole('link', {
      name: `Open citation ${noSectionCitation}`,
    });
    expect(chipWithoutSection.getAttribute('title')).toBe(noSectionCitation);
    expect(chipWithoutSection.querySelector('.cite-sec')).toBeNull();
    expect(chipWithoutSection.textContent).toBe(`${docSpan!.textContent!} · p. 40`);
  });

  it('hides the map and timeline when results are passages only, and keeps them when memory notes are present', async () => {
    comeIn();
    const docId = noteId(720);
    const p1Id = noteId(721);
    const passageHit: components['schemas']['HitOut'] = {
      kind: 'passage',
      cell: 'docs',
      score: 0.95,
      note: {
        ...BIG.search.hits[0]!.note,
        id: p1Id,
        type: 'passage',
        title: null,
        body: 'Retention period is five years.',
        tags: [],
        confidence: 'external',
        source: 'file:orion-policy.pdf',
      },
      cite: {
        document: 'Orion Policy.pdf',
        document_id: docId,
        page: 7,
        locator: null,
        bbox: [0.1, 0.2, 0.9, 0.3],
        section: 'Retention',
      },
      citation: 'Orion Policy.pdf, p. 7 — Retention',
    };

    // 1. Passages only: full-width results column, no map canvas, no Timeline ("Today").
    stubServer(
      memory({
        search: {
          query: 'retention',
          hits: [passageHit],
        },
      }),
    );
    const view = render(Search, { query: { q: 'retention' } });
    expect(await screen.findByText('1 passage from Orion Policy.pdf')).toBeTruthy();
    const stageOnly = document.querySelector('.stage');
    expect(stageOnly?.classList.contains('passages-only')).toBe(true);
    expect(document.querySelector('.canvas')).toBeNull();
    expect(document.querySelector('[data-kind="note"]')).toBeNull();
    expect(screen.queryByText('Today')).toBeNull();
    view.unmount();

    // 2. With memory notes (alongside passages): map canvas and timeline ARE drawn.
    stubServer(
      memory({
        search: {
          query: 'retention',
          hits: [BIG.search.hits[0]!, passageHit],
        },
      }),
    );
    render(Search, { query: { q: 'retention' } });
    expect(await screen.findByText('1 passage from Orion Policy.pdf')).toBeTruthy();
    const stageMixed = document.querySelector('.stage');
    expect(stageMixed?.classList.contains('passages-only')).toBe(false);
    expect(document.querySelector('.canvas')).not.toBeNull();
    expect(lit()).toEqual(['Gaia prefers green tea']);
    expect(screen.getByText('Today')).toBeTruthy();
  });
});

it('keeps uncertain hits off the map and list until requested', async () => {
  comeIn();
  const hit = { ...BIG.search.hits[0]!, secondary: 'uncertain' as const };
  stubServer(memory({ search: { query: 'green tea', hits: [hit] } }));
  render(Search, { query: { q: 'green tea' } });
  expect(await screen.findByText('No clear match found.')).toBeTruthy();
  expect(screen.queryByRole('complementary')).toBeNull();
  await fireEvent.click(screen.getByRole('button', { name: /Show other results/ }));
  expect(await screen.findByRole('complementary')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: /Hide other results/ }));
  expect(screen.queryByRole('complementary')).toBeNull();
});
