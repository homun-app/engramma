// SPDX-License-Identifier: Apache-2.0

// The frame, as a person meets it: the rail follows what the server
// serves, every entry is named for the pointer and for a reader, the
// connection is the one the server names, the session that ended takes
// the place of everything — and takes the focus — and so does a server
// that does not answer. The session is set by hand here: what it reads
// from the server is the client's business (api/client.test.ts) — save
// for the two ways to that last screen, a `load()` under the one fake
// server: the server not there, and the server failing. The page the
// frame holds at `/` is the Home, which asks: the fake server answers it.
// The label of an entry of the rail closes at the click.

import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from './api/client';
import { setLang } from './i18n';
import { router } from './router.svelte';
import type { Capabilities } from './session.svelte';
import { session } from './session.svelte';
import { FEBRUARY, HOSTILE, MARCH, STORY } from './lib/fixtures';
import { memory, stubServer } from './test/server';
import { waiting } from './waiting.svelte';
import App from './App.svelte';

/** The six sections the server serves. */
const ALL = ['memory', 'documents', 'grants', 'devices', 'updates', 'settings'];

/** The capabilities as the server gives them. */
const CAPABILITIES: Capabilities = {
  version: '0.7.0-beta.5',
  sections: ALL,
  connection: { id: 'local', label: 'This Mac' },
  cell: 'default',
  documents_cells: [],
};

/** What the server answers: JSON, as it always does. */
function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

/** The server not there: the network fails. */
function notThere(): ReturnType<typeof vi.fn> {
  return vi.fn(() => Promise.reject(new TypeError('Failed to fetch')));
}

/** The server there, and failing: the engine could not open the memory. */
function failing(): ReturnType<typeof vi.fn> {
  return vi.fn(() =>
    Promise.resolve(
      json(500, { error: { code: 'ENGINE', message: 'the engine could not open the memory' } }),
    ),
  );
}

/** The session as `load` leaves it when the server is in. */
function served(sectionsServed: string[], label = 'This Mac'): void {
  session.capabilities = { ...CAPABILITIES, sections: sectionsServed, connection: { id: 'local', label } };
  session.state = 'ready';
}

/** One attribute of each element, in their order. */
function named(elements: HTMLElement[], attribute: string): (string | null)[] {
  return elements.map((element) => element.getAttribute(attribute));
}

function rail(): HTMLElement {
  return screen.getByRole('navigation', { name: 'Sections' });
}

describe('the frame', () => {
  // the fake server, in for every test: the page at `/` asks, and nothing may reach a network
  beforeEach(() => {
    stubServer([]);
  });

  afterEach(() => {
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    router.go('/');
    setLang('en');
    waiting.queue = null;
  });

  it('keeps the four management destinations separate from the full directory', async () => {
    served(ALL);
    render(App);
    await fireEvent.click(screen.getByRole('button', { name: 'Manage' }));
    expect(router.path).toBe('/queue');
    expect(router.query.tab).toBe('overview');
    const panel = document.querySelector('#sections')!;
    expect(panel.querySelector('nav')).toBeNull();
    expect(rail().closest('details')?.open).toBe(false);
    const buttons = Array.from(panel.querySelectorAll('button'));
    expect(buttons.map(b => b.firstChild?.textContent?.trim())).toEqual([
      'To do', 'Who can do what', 'Memory health', 'Preferences',
    ]);
    for (const [index, path, tab] of [
      [1, '/assistants', undefined], [2, '/settings', 'health'],
      [3, '/settings', 'preferences'], [0, '/queue', 'overview'],
    ] as const) {
      await fireEvent.click(buttons[index]!);
      expect(router.path).toBe(path);
      expect(router.query.tab).toBe(tab);
      expect(panel.querySelectorAll('[aria-current=page]')).toHaveLength(1);
      expect(buttons[index]!.getAttribute('aria-current')).toBe('page');
    }
    await fireEvent.click(screen.getByRole('button', { name: 'Manage' }));
    expect(router.path).toBe('/');
  });

  it('expired_screen_names_the_command', () => {
    session.state = 'expired';
    render(App);

    // the screen takes the place of everything: no rail, no content
    expect(screen.queryByRole('navigation')).toBeNull();
    expect(screen.getByText('engramma app')).toBeTruthy();

    // and its words follow the language with no reload
    setLang('it');
    flushSync();

    expect(screen.getByText('La sessione è scaduta')).toBeTruthy();
    expect(screen.getByText('engramma app')).toBeTruthy();
  });

  it('when the session expires the focus lands on the heading that says so', async () => {
    served(ALL);
    render(App);
    await fireEvent.click(screen.getByRole('link', { name: 'Decisions' }));

    session.expire();
    await tick();

    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.textContent).toBe('The session has expired');
    expect(document.activeElement).toBe(heading);
  });

  it('a_server_that_is_not_there_is_shown', async () => {
    served(ALL);
    render(App);
    await fireEvent.click(screen.getByRole('link', { name: 'Decisions' }));
    vi.stubGlobal('fetch', notThere());

    await session.load();
    await tick();

    // the screen takes the place of everything: no rail, no link, no page
    expect(screen.queryByRole('navigation')).toBeNull();
    expect(screen.queryByRole('link')).toBeNull();
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.textContent).toBe('The server is not answering');
    // the frame that was there is gone: the heading takes the focus
    expect(document.activeElement).toBe(heading);
    // and the error says why, as text
    expect(screen.getByText('the server did not answer')).toBeTruthy();
    expect(document.title).toBe('The server is not answering · engramma');
    // the silence is the server's: the way to open it again is named
    expect(screen.getByText('Engramma is not running, or it is taking too long.')).toBeTruthy();
    expect(screen.getByText('engramma app')).toBeTruthy();

    // and its words follow the language with no reload
    setLang('it');
    flushSync();

    expect(screen.getByText('Il server non risponde')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Riprova' })).toBeTruthy();

    // the server is back, and the person tries again…
    stubServer([]);
    setLang('en');
    flushSync();
    await fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(session.state).toBe('ready'));
    await tick();

    // …and is back where they were: the router did not move
    expect(window.location.pathname).toBe('/queue');
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('To decide');
    expect(screen.queryByText('The server is not answering')).toBeNull();
    expect(document.title).toBe('Decisions · engramma');
    expect(session.error).toBeNull();
    // the frame that is back is new: the focus went with the screen, and lands on the main
    expect(document.activeElement).toBe(document.getElementById('main'));
  });

  it('after a good retry the focus lands on the main of the frame', async () => {
    served(ALL);
    render(App);
    // the screen, then the frame back: what a good retry does
    session.fail(new ApiError('TIMEOUT', 'the server did not answer within 15 seconds', 0));
    await tick();
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));

    served(ALL);
    await tick();

    const main = document.getElementById('main');
    expect(main).not.toBeNull();
    expect(document.activeElement).toBe(main);
  });

  it('unreachable_screen_says_what_went_wrong', () => {
    session.fail(new ApiError('TIMEOUT', 'the server did not answer within 15 seconds', 0));
    render(App);

    // the message of the error, as it is — the title names the page
    expect(screen.getByText('the server did not answer within 15 seconds')).toBeTruthy();
    expect(document.title).toBe('The server is not answering · engramma');
    // and the way in is named, as on the page of the expired session
    expect(screen.getByText('engramma app')).toBeTruthy();
  });

  it('unreachable_screen_names_a_server_that_answered_and_failed', async () => {
    vi.stubGlobal('fetch', failing());

    await session.load();
    render(App);

    // the server is up: its own words are shown, and nobody is sent to the command
    expect(screen.getByText('The server answered, but it could not serve the page.')).toBeTruthy();
    expect(screen.getByText('the engine could not open the memory')).toBeTruthy();
    expect(screen.queryByText('engramma app')).toBeNull();
    expect(screen.queryByText('Engramma is not running, or it is taking too long.')).toBeNull();
    // but trying again is still the way
    expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();

    setLang('it');
    flushSync();

    expect(screen.getByText('Il server ha risposto, ma non è riuscito a mostrare la pagina.')).toBeTruthy();
    expect(screen.queryByText('engramma app')).toBeNull();
  });

  it('menu_follows_capabilities', () => {
    served(['memory']);
    const memory = render(App);

    expect(named(within(rail()).getAllByRole('list'), 'aria-label')).toEqual(['Main entries']);
    expect(named(within(rail()).getAllByRole('link'), 'aria-label')).toEqual([
      'engramma',
      'Home',
      'Search',
      'Decisions',
      'Memory',
      'Docs on homun.app: Home (opens in a new tab)',
    ]);
    // the registry of the Decisions is the second tab of their entry: no entry of its own — nor is the Queue an entry under that name: this is its entry
    expect(within(rail()).queryByRole('link', { name: 'Decided' })).toBeNull();
    expect(within(rail()).queryByRole('link', { name: 'Queue' })).toBeNull();
    expect(within(rail()).getByRole('link', { name: 'Decisions' }).getAttribute('href')).toBe('/queue');
    memory.unmount();

    served(ALL);
    render(App);

    const nav = rail();
    expect(named(within(nav).getAllByRole('list'), 'aria-label')).toEqual([
      'Main entries',
      'Access',
      'Devices',
      'System',
    ]);
    expect(named(within(nav).getAllByRole('link'), 'aria-label')).toEqual([
      'engramma',
      'Home',
      'Search',
      'Documents',
      'Decisions',
      'Memory',
      'Assistants',
      'Grants',
      'Devices',
      'Settings',
      'Updates',
      'Docs on homun.app: Home (opens in a new tab)',
    ]);
    // nothing of the groups that are not of this version
    for (const absent of ['Sharing', 'Organization', 'Cluster']) {
      expect(within(nav).queryByRole('list', { name: absent })).toBeNull();
      expect(within(nav).queryByRole('link', { name: absent })).toBeNull();
    }
  });

  it('every entry of the side shows its name, and carries it to a reader', () => {
    served(ALL);
    render(App);

    const decisions = screen.getByRole('link', { name: 'Decisions' });
    expect(decisions.textContent?.trim()).toBe('Decisions');
    expect(decisions.getAttribute('href')).toBe('/queue');
    // the groups are headed in words too, hidden from a reader: the list says its name already
    expect(within(rail()).getByText('Access').getAttribute('aria-hidden')).toBe('true');
    // in Italian too, with no reload: «Decisions» is there, and the entry once called «Queue» is not
    setLang('it');
    flushSync();
    expect(screen.queryByRole('link', { name: 'Decisions' })).toBeNull();
    expect(screen.queryByRole('link', { name: 'Coda' })).toBeNull();
    expect(screen.getByRole('link', { name: 'Decisioni' }).textContent?.trim()).toBe('Decisioni');
  });

  it('the main entries stand under the mark with no heading — Home, Search, Decisions, Memory —, and are a group for a reader all the same', () => {
    served(ALL);
    render(App);
    const nav = rail();

    // nothing between the mark and the first entry: the list of the main entries comes right after the brand
    expect(nav.querySelector('.brand')?.nextElementSibling?.tagName).toBe('UL');
    expect(within(nav).queryByText('Main entries')).toBeNull();
    // the word of the entry is written once: no heading over it repeats it
    expect(within(nav).getAllByText('Memory')).toHaveLength(1);
    const main = within(nav).getByRole('list', { name: 'Main entries' });
    expect(within(main).getAllByRole('link').map((link) => link.getAttribute('href'))).toEqual([
      '/',
      '/search',
      '/documents',
      '/queue',
      '/notes',
    ]);

    // the other groups keep their heading — in words for the eye, hidden from a reader: the list says its name
    const headings = within(nav).getAllByText(/^(Access|Devices|System)$/, { selector: '.heading' });
    expect(named(headings, 'aria-hidden')).toEqual(['true', 'true', 'true']);

    // in Italian too, with no reload: the group keeps its name for a reader, and its order
    setLang('it');
    flushSync();
    expect(within(main).getAllByRole('link').map((link) => link.getAttribute('aria-label'))).toEqual([
      'Home',
      'Ricerca',
      'Documenti',
      'Decisioni',
      'Memoria',
    ]);
    expect(within(nav).getByRole('list', { name: 'Voci principali' })).toBe(main);
    expect(within(nav).queryByText('Memoria', { selector: '.heading' })).toBeNull();
  });

  it('«Memory» is the entry of the notes — «Notes» is an entry no more —, and one note is «Note» still', async () => {
    served(ALL);
    render(App);
    const nav = rail();
    expect(within(nav).getByRole('link', { name: 'Memory' }).getAttribute('href')).toBe('/notes');
    expect(within(nav).queryByRole('link', { name: 'Notes' })).toBeNull();

    // the page of the list is titled as its entry is
    router.go('/notes');
    await waitFor(() => expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Memory'));
    await waitFor(() => expect(document.title).toBe('Memory · engramma'));

    // in Italian, with no reload
    setLang('it');
    await tick();
    expect(within(nav).getByRole('link', { name: 'Memoria' }).textContent?.trim()).toBe('Memoria');
    expect(within(nav).queryByRole('link', { name: 'Note' })).toBeNull();
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Memoria');
    await waitFor(() => expect(document.title).toBe('Memoria · engramma'));

    // the page of ONE note keeps its own name, in the title of the page and in that of the tab
    router.go('/notes/01M96HRA5HXVPK04EKHPX9ZKP4');
    flushSync();
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Nota');
    expect(document.title).toBe('Nota · engramma');
    expect(within(nav).getByRole('link', { name: 'Memoria' }).getAttribute('aria-current')).toBe('page');
  });

  it('the search is a key away from anywhere', async () => {
    served(ALL);
    render(App);

    // off a Mac the key is Control+K: the search, its box in the focus
    await fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    await tick();
    expect(window.location.pathname).toBe('/search');
    expect(document.activeElement).toBe(screen.getByRole('searchbox'));

    // a K alone is no jump: it is the Queue's, and the text's
    await fireEvent.click(screen.getByRole('link', { name: 'Home' }));
    await fireEvent.keyDown(window, { key: 'k' });
    expect(window.location.pathname).toBe('/');

    // and from any page: the Queue's
    await fireEvent.click(screen.getByRole('link', { name: 'Decisions' }));
    await fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    await tick();
    expect(window.location.pathname).toBe('/search');
    expect(document.activeElement).toBe(screen.getByRole('searchbox'));
  });

  it('on a Mac the key is ⌘K, as a Mac spells it', async () => {
    // the frame reads the platform when it is drawn
    vi.stubGlobal('navigator', { platform: 'MacIntel', userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X)' });
    served(ALL);
    render(App);

    const search = within(rail()).getByRole('link', { name: 'Search' });
    expect(search.getAttribute('aria-keyshortcuts')).toBe('Meta+K');
    expect(search.querySelector('kbd')?.textContent).toBe('⌘K');

    await fireEvent.keyDown(window, { key: 'k', metaKey: true });
    await tick();
    expect(window.location.pathname).toBe('/search');
    expect(document.activeElement).toBe(screen.getByRole('searchbox'));
  });

  it('the box of the side is gone: the way to the search is the entry of the rail, which says its key', () => {
    served(ALL);
    render(App);

    // no button under the mark: the entry was already there
    expect(screen.queryByRole('button', { name: 'Search memory and documents (Command K or Control K)' })).toBeNull();
    expect(document.querySelector('.jump')).toBeNull();
    expect(within(rail()).queryByRole('button')).toBeNull();

    // the entry of the Search is a link, as every entry, and carries the key: for a reader by its attribute, for the eye by a key cap
    // that says nothing — the name of the entry stays its own
    const search = within(rail()).getByRole('link', { name: 'Search' });
    expect(search.getAttribute('href')).toBe('/search');
    expect(search.getAttribute('aria-keyshortcuts')).toBe('Control+K');
    const key = search.querySelector('kbd');
    expect(key?.getAttribute('aria-hidden')).toBe('true');
    expect(key?.textContent).toBe('Ctrl K');
    expect(key?.closest('a')).toBe(search);

    // and no other entry carries a key: the shortcut is the Search's
    for (const name of ['Home', 'Decisions', 'Memory', 'Assistants', 'Settings']) {
      const entry = within(rail()).getByRole('link', { name });
      expect(entry.getAttribute('aria-keyshortcuts'), name).toBeNull();
      expect(entry.querySelector('kbd'), name).toBeNull();
    }
  });

  it('an entry moves the page, and the one in view is said', async () => {
    served(ALL);
    render(App);

    await fireEvent.click(screen.getByRole('link', { name: 'Decisions' }));

    expect(window.location.pathname).toBe('/queue');
    expect(screen.getByRole('link', { name: 'Decisions' }).getAttribute('aria-current')).toBe('page');
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('To decide');
  });

  it('the mark is the way home', async () => {
    served(ALL);
    render(App);
    await fireEvent.click(screen.getByRole('link', { name: 'Decisions' }));

    const home = within(rail()).getByRole('link', { name: 'engramma' });
    expect(home.getAttribute('href')).toBe('/');
    await fireEvent.click(home);

    expect(window.location.pathname).toBe('/');
  });

  it('the first thing of the page is the way to the content', () => {
    served(ALL);
    render(App);

    const skip = screen.getByRole('link', { name: 'Skip to the content' });
    expect(skip.getAttribute('href')).toBe('#main');
    expect(document.querySelector('.app')?.firstElementChild).toBe(skip);
    expect(document.querySelector('main')?.id).toBe('main');
  });

  it('the title of the tab names the page, in the language in use', async () => {
    served(ALL);
    render(App);
    await tick();
    expect(document.title).toBe('Home · engramma');

    await fireEvent.click(screen.getByRole('link', { name: 'Decisions' }));
    expect(document.title).toBe('Decisions · engramma');

    setLang('it');
    await tick();
    expect(document.title).toBe('Decisioni · engramma');

    session.state = 'expired';
    await tick();
    expect(document.title).toBe('La sessione è scaduta · engramma');
  });

  it('the connection is said for what it is, its name on the network only at the pointer, and only once it is known', () => {
    served(ALL, 'The studio Mac');
    const first = render(App);
    // a name on the network is often a person's: it is not printed on the page, that a screen shows
    expect(screen.getByTitle('The studio Mac').textContent).toBe('This device');
    expect(screen.queryByText('The studio Mac')).toBeNull();
    first.unmount();

    session.state = 'loading';
    session.capabilities = null;
    render(App);
    expect(screen.queryByText('The studio Mac')).toBeNull();
  });

  it('the foot of the rail is the way to the docs of the section in view, in the language in use, in a tab of its own', async () => {
    served(ALL);
    render(App);

    const docs = within(rail()).getByRole('link', { name: 'Docs on homun.app: Home (opens in a new tab)' });
    expect(docs.textContent?.trim()).toBe('Docs↗');
    expect(docs.getAttribute('href')).toBe('https://homun.app/docs/engramma/quickstart/');
    // another tab, closed to this one: the page of the site reaches nothing of the app
    expect(docs.getAttribute('target')).toBe('_blank');
    expect(docs.getAttribute('rel')).toBe('noopener noreferrer');

    await fireEvent.click(screen.getByRole('link', { name: 'Devices' }));
    expect(docs.getAttribute('href')).toBe('https://homun.app/docs/engramma/sync/');
    expect(docs.getAttribute('aria-label')).toBe('Docs on homun.app: Devices (opens in a new tab)');

    setLang('it');
    await tick();
    expect(docs.getAttribute('href')).toBe('https://homun.app/it/docs/engramma/sync/');
    expect(docs.textContent?.trim()).toBe('Documentazione↗');
  });

  it('while the session loads, nothing but the skeleton is shown', () => {
    session.state = 'loading';
    session.capabilities = null;
    render(App);

    expect(screen.getByRole('status').textContent).toBe('Loading…');
    // in the rail, the way home alone: no group, no entry
    expect(within(rail()).queryByRole('list')).toBeNull();
    expect(named(within(rail()).getAllByRole('link'), 'aria-label')).toEqual(['engramma']);
    expect(screen.queryByRole('heading')).toBeNull();
  });

  it('the_side_shows_the_count_when_something_waits', async () => {
    served(ALL);
    render(App);

    // nothing read yet: the entry is called by its name alone, and no dot is drawn
    /** The dot: a span hidden from a reader, on an entry — its sign is hidden too, and is an svg. */
    const dot = (entry: HTMLElement): Element | null => entry.querySelector('span[aria-hidden="true"]');

    const queue = screen.getByRole('link', { name: 'Decisions' });
    expect(dot(queue)).toBeNull();

    // three wait: the dot is on the entry of the Decisions — and the entry's NAME says how many, in its plural
    waiting.queue = 3;
    await tick();
    expect(screen.getByRole('link', { name: 'Decisions, 3 proposals wait' })).toBe(queue);
    expect(dot(queue)).not.toBeNull();
    expect(screen.queryByRole('link', { name: 'Decisions' })).toBeNull();
    // the dot itself says nothing to a reader: the name carries the count
    expect(within(queue).queryByRole('img')).toBeNull();
    // and nowhere else
    expect(dot(screen.getByRole('link', { name: 'Home' }))).toBeNull();

    // one, in its singular
    waiting.queue = 1;
    await tick();
    expect(screen.getByRole('link', { name: 'Decisions, 1 proposal waits' })).toBe(queue);

    // the count is written after the name, for the eye
    expect(dot(queue)?.textContent).toBe('1');

    // in Italian too, with no reload
    setLang('it');
    flushSync();
    expect(screen.getByRole('link', { name: 'Decisioni, 1 proposta aspetta' })).toBe(queue);
    setLang('en');
    flushSync();

    // none left: the dot is gone, and the name is the name alone
    waiting.queue = 0;
    await tick();
    expect(dot(queue)).toBeNull();
    expect(screen.getByRole('link', { name: 'Decisions' })).toBe(queue);
  });

  it('the count of the waiting does not outlive the session: it is dropped with what the session read', async () => {
    served(ALL);
    render(App);
    waiting.queue = 3;
    await tick();
    expect(screen.getByRole('link', { name: 'Decisions, 3 proposals wait' })).toBeTruthy();

    // the server falls silent: nothing it said is shown any more, the count included
    session.fail(new ApiError('TIMEOUT', 'the server did not answer within 15 seconds', 0));
    await tick();
    expect(waiting.queue).toBeNull();
    expect(screen.queryByRole('link', { name: 'Decisions, 3 proposals wait' })).toBeNull();

    // back in: nothing is said to wait until a page reads again — a count of before would lie
    served(ALL);
    await tick();
    expect(screen.getByRole('link', { name: 'Decisions' })).toBeTruthy();

    // and a session that ends drops it the same
    waiting.queue = 2;
    await tick();
    session.expire();
    await tick();
    expect(waiting.queue).toBeNull();
  });

  it('the tab of a note carries its name — cut when it is long — and the section alone on leaving it', async () => {
    served(ALL);
    stubServer(memory({ story: { ...STORY, note: { ...STORY.note, title: HOSTILE.long } } }));
    render(App);

    router.go(`/notes/${FEBRUARY.id}`);
    // what the page has open comes first, then its section
    await waitFor(() => expect(document.title).toBe('The Orione project starts in February · Note · engramma'));

    // a name of ten thousand characters: the first ones, and the mark of the rest
    router.go(`/notes/${MARCH.id}`);
    await waitFor(() => expect(document.title).toBe(`${'x'.repeat(79)}… · Note · engramma`));

    // leaving the note: the section alone, as for every page
    router.go('/notes');
    flushSync();
    expect(document.title).toBe('Memory · engramma');
  });

  it('the rail knows where the person is: a note is of the Memory, and the Decisions — the registry — are of their entry, whose page is the Queue', () => {
    served(ALL);
    render(App);
    /** The addresses of the entries in view — `aria-current="page"`. */
    const inView = (): (string | null)[] =>
      within(rail())
        .getAllByRole('link')
        .filter((link) => link.getAttribute('aria-current') === 'page')
        .map((link) => link.getAttribute('href'));

    expect(inView()).toEqual(['/']);

    // inside a note: the entry of the Memory is the one in view, and only it
    router.go('/notes/01M96HRA5HXVPK04EKHPX9ZKP4');
    flushSync();
    expect(inView()).toEqual(['/notes']);
    expect(screen.getByRole('link', { name: 'Memory' }).classList.contains('on')).toBe(true);
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Note');

    router.go('/notes');
    flushSync();
    expect(inView()).toEqual(['/notes']);

    // the Queue: its own page, under the entry of the Decisions — titled «To decide» there
    router.go('/queue');
    flushSync();
    expect(inView()).toEqual(['/queue']);
    expect(screen.getByRole('link', { name: 'Decisions' }).getAttribute('aria-current')).toBe('page');
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('To decide');

    // the registry: a page within the Decisions — their entry is the one in view, and the page has no entry of its own
    router.go('/decisions');
    flushSync();
    expect(inView()).toEqual(['/queue']);
    expect(within(rail()).queryByRole('link', { name: 'Decided' })).toBeNull();
    expect(screen.getByRole('link', { name: 'Decisions' }).getAttribute('aria-current')).toBe('page');
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Decided');

    // elsewhere, that entry is no more in view than the others
    router.go('/');
    flushSync();
    expect(inView()).toEqual(['/']);
    expect(screen.getByRole('link', { name: 'Decisions' }).getAttribute('aria-current')).toBeNull();
    expect(screen.getByRole('link', { name: 'Memory' }).getAttribute('aria-current')).toBeNull();
  });

  it('a note is reached by its id', () => {
    served(ALL);
    render(App);

    router.go('/notes/01M96HRA5HXVPK04EKHPX9ZKP4');
    flushSync();

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Note');
  });

  it('the page is handed the query of its address: it never reads the bar', async () => {
    served(ALL);
    render(App);

    router.go('/search?q=tea');
    await tick();

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Search');
    expect((screen.getByRole('searchbox', { name: 'Search memory and documents' }) as HTMLInputElement).value).toBe('tea');

    router.go('/notes/01M96HRA5HXVPK04EKHPX9ZKP4');
    await tick();
    expect(window.location.search).toBe('');
  });

  it('an address that is no page says so, with the way back', () => {
    served(ALL);
    render(App);

    router.go('/nowhere');
    flushSync();

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('There is nothing here');
    expect(screen.getByText('No page of the app lives at /nowhere.')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Back to Home' }).getAttribute('href')).toBe('/');
  });
});
