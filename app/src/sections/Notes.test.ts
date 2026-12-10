// SPDX-License-Identifier: Apache-2.0

// The Notes as a person meets them, through the frame — the filters live in
// the address, and only the frame hands the page what the address says —
// and through the one fake server: a filter chosen is written in place,
// never pushed, and the notes are asked with it; an empty filter is never
// asked; the assistant is chosen among the assistants connected, read
// where the page of Assistants reads them — and when they cannot be read
// the choice stays with «All»; «Load more» asks the page after from the
// last id of the page before, with the same filters; an empty memory and
// an empty answer each say so; the hostile text of the review is text in
// the list; a read that fails says why, and a next page that fails says
// it beside its way. A failed read offers «Try again»: the same address,
// and the focus goes to the title of the page. The page and the Decisions
// are two tabs: links, and the one in view is said.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import App from '../App.svelte';
import { cellPath } from '../api/cell';
import { apiPath, paths, withQuery, type TypedPath } from '../api/paths';
import { setLang } from '../i18n';
import { BIG, CLIENTS, HOSTILE, MARCH, noteId } from '../lib/fixtures';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { comeIn, memory, refused, stubServer } from '../test/server';

/** An address of the memory, built as the app builds it: once the session is in. */
const NOTES = (): TypedPath<typeof paths.notes> => cellPath(paths.notes);

/** Every address the notes were asked at, in their order. */
function asked(server: ReturnType<typeof stubServer>): string[] {
  return server.asked.filter((address) => address.startsWith(NOTES()));
}

/** The names of the notes listed. */
function listed(): (string | null)[] {
  return within(screen.getByRole('list', { name: 'The notes' })).getAllByRole('link').map((link) => link.textContent);
}

/** The tabs of the page — the Notes and the Decisions —: a navigation of its own, beside the rail's. */
function tabs(): HTMLElement {
  return screen.getByRole('navigation', { name: 'Notes and decisions' });
}

/** What the tabs say: the name of each, its address, and whether it is the one in view. */
function saidOf(tabs: HTMLElement): (string | null)[][] {
  return within(tabs)
    .getAllByRole('link')
    .map((link) => [link.textContent, link.getAttribute('href'), link.getAttribute('aria-current')]);
}

describe('the Notes', () => {
  afterEach(() => {
    cleanup();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    router.go('/');
    setLang('en');
  });

  it('the Notes and the Decisions are two tabs: links, and the one in view is said', async () => {
    comeIn();
    stubServer(memory());
    router.go('/notes');
    render(App);
    await screen.findByRole('list', { name: 'The notes' });

    // a navigation of its own, named: two links, each to its page — and no tab of a reader, which is a panel of the page one is on
    expect(within(tabs()).queryByRole('tab')).toBeNull();
    expect(saidOf(tabs())).toEqual([
      ['Notes', '/notes', 'page'],
      ['Decisions', '/decisions', null],
    ]);

    // the tab of the Decisions: a step in the history, and the page that follows keeps its own title
    await fireEvent.click(within(tabs()).getByRole('link', { name: 'Decisions' }));
    expect(window.location.pathname).toBe('/decisions');
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Decisions');
    expect(saidOf(tabs())).toEqual([
      ['Notes', '/notes', null],
      ['Decisions', '/decisions', 'page'],
    ]);
    await waitFor(() => expect(document.title).toBe('Decisions · engramma'));

    // Back: the Notes again, and their tab is the one in view
    window.history.back();
    await waitFor(() => expect(window.location.pathname).toBe('/notes'));
    expect(saidOf(tabs())).toEqual([
      ['Notes', '/notes', 'page'],
      ['Decisions', '/decisions', null],
    ]);
  });

  it('in Italian the tabs speak Italian, with no reload', async () => {
    comeIn();
    stubServer(memory());
    router.go('/notes');
    render(App);
    await screen.findByRole('list', { name: 'The notes' });

    setLang('it');
    const control = await screen.findByRole('navigation', { name: 'Note e decisioni' });
    expect(saidOf(control).map(([name]) => name)).toEqual(['Note', 'Decisioni']);
  });

  it('the_filters_live_in_the_address', async () => {
    comeIn();
    const server = stubServer(memory());
    router.go('/notes');
    render(App);
    await screen.findByRole('list', { name: 'The notes' });
    const entries = window.history.length;

    // the tag is chosen among the memory's, the type among those the memory holds
    const tag = screen.getByRole('combobox', { name: 'Tag' }) as HTMLSelectElement;
    expect([...tag.options].map((option) => option.value)).toEqual([
      '',
      'orione',
      'preferences',
      'tea',
      'milano',
      'torino',
      'bologna',
      'gaia',
      'claudio',
      'coffee',
    ]);
    const type = screen.getByRole('combobox', { name: 'Type' }) as HTMLSelectElement;
    expect([...type.options].map((option) => option.value)).toEqual(['', 'fact', 'note', 'preference', 'person']);
    // the value asked is the key as the memory spells it; the word shown is the page's
    expect([...type.options].map((option) => option.textContent)).toEqual(['Any type', 'Fact', 'Note', 'Preference', 'Person']);
    expect(server.asked).toContain(cellPath(paths.tags));
    expect(server.asked).toContain(cellPath(paths.overview));

    // each filter is written in place — the history does not grow — and asked
    await fireEvent.change(tag, { target: { value: 'orione' } });
    expect(window.location.search).toBe('?tag=orione');
    await fireEvent.change(type, { target: { value: 'fact' } });
    expect(window.location.search).toBe('?tag=orione&type=fact');
    // the assistant is chosen: the value asked is the identity, as the address writes it
    await fireEvent.change(screen.getByRole('combobox', { name: 'Assistant' }), { target: { value: 'mcp:claude-code' } });
    expect(window.location.search).toBe('?tag=orione&type=fact&actor=mcp%3Aclaude-code');
    await fireEvent.change(screen.getByLabelText('From'), { target: { value: '2026-11-01' } });
    await fireEvent.change(screen.getByLabelText('Until'), { target: { value: '2026-11-30' } });
    expect(window.location.search).toBe('?tag=orione&type=fact&actor=mcp%3Aclaude-code&since=2026-11-01&until=2026-11-30');
    await waitFor(() =>
      expect(asked(server).at(-1)).toBe(
        withQuery(NOTES(), { tag: 'orione', type: 'fact', actor: 'mcp:claude-code', since: '2026-11-01', until: '2026-11-30' }),
      ),
    );
    expect(window.history.length).toBe(entries);

    // a filter left is never asked: not as an empty value, not at all
    await fireEvent.change(tag, { target: { value: '' } });
    expect(window.location.search).toBe('?type=fact&actor=mcp%3Aclaude-code&since=2026-11-01&until=2026-11-30');
    await waitFor(() =>
      expect(asked(server).at(-1)).toBe(
        withQuery(NOTES(), { type: 'fact', actor: 'mcp:claude-code', since: '2026-11-01', until: '2026-11-30' }),
      ),
    );
    expect(window.history.length).toBe(entries);
    expect(asked(server).some((address) => /=(&|$)/.test(address))).toBe(false);

    // an address that says it all: the fields show it, and the notes are asked with it
    router.go('/notes?tag=tea&type=person&actor=mcp%3Acursor&since=2026-10-01&until=2026-10-31');
    expect(await screen.findByRole('combobox', { name: 'Tag' })).toBeTruthy();
    expect((screen.getByRole('combobox', { name: 'Tag' }) as HTMLSelectElement).value).toBe('tea');
    expect((screen.getByRole('combobox', { name: 'Type' }) as HTMLSelectElement).value).toBe('person');
    expect((screen.getByRole('combobox', { name: 'Assistant' }) as HTMLSelectElement).value).toBe('mcp:cursor');
    expect((screen.getByLabelText('From') as HTMLInputElement).value).toBe('2026-10-01');
    expect((screen.getByLabelText('Until') as HTMLInputElement).value).toBe('2026-10-31');
    await waitFor(() =>
      expect(asked(server).at(-1)).toBe(
        withQuery(NOTES(), { tag: 'tea', type: 'person', actor: 'mcp:cursor', since: '2026-10-01', until: '2026-10-31' }),
      ),
    );
  });

  it('the assistant is chosen among the assistants connected: «All» first, then each by its name', async () => {
    comeIn();
    const server = stubServer(memory({ assistants: { clients: CLIENTS } }));
    router.go('/notes');
    render(App);

    // «All» — no filter —, then the assistants the server lists: the connected ones, each with its name;
    // the value is the identity, which is the `source` of the notes it proposed
    const actor = (await screen.findByRole('combobox', { name: 'Assistant' })) as HTMLSelectElement;
    await waitFor(() =>
      expect([...actor.options].map((option) => [option.textContent, option.value])).toEqual([
        ['Any assistant', ''],
        ['Cursor', 'mcp:cursor'],
        ['Claude Code', 'mcp:claude-code'],
        ['VS Code', 'mcp:vscode'],
        ['OpenCode', 'mcp:opencode'],
      ]),
    );
    // read where the page of the Assistants reads them
    expect(server.asked).toContain(apiPath(paths.assistants));
  });

  it('an identity is offered once though two clients carry it, and an entry with no identity offers nothing', async () => {
    comeIn();
    stubServer(
      memory({
        assistants: {
          clients: [
            // two clients, one identity
            { ...CLIENTS[1]!, id: 'claude-desktop', name: 'Claude Desktop' },
            CLIENTS[1]!,
            // connected, but an entry of before the identities: nothing to filter by
            CLIENTS[2]!,
            // found on the computer, with no entry
            CLIENTS[5]!,
          ],
        },
      }),
    );
    router.go('/notes');
    render(App);

    const actor = (await screen.findByRole('combobox', { name: 'Assistant' })) as HTMLSelectElement;
    await waitFor(() =>
      expect([...actor.options].map((option) => [option.textContent, option.value])).toEqual([
        ['Any assistant', ''],
        ['Claude Desktop', 'mcp:claude-code'],
      ]),
    );
  });

  it('the assistant the address names is the one chosen, and the notes are asked with it', async () => {
    comeIn();
    const server = stubServer(memory());
    router.go('/notes?actor=mcp%3Aclaude-code');
    render(App);

    const actor = (await screen.findByRole('combobox', { name: 'Assistant' })) as HTMLSelectElement;
    expect(actor.value).toBe('mcp:claude-code');
    // named by its identity until the assistants answer, then by its name
    await waitFor(() => expect(actor.selectedOptions[0]?.textContent).toBe('Claude Code'));
    await waitFor(() => expect(asked(server).at(-1)).toBe(withQuery(NOTES(), { actor: 'mcp:claude-code' })));
  });

  it('an assistant the address carries between spaces is chosen by its name, and asked without them', async () => {
    comeIn();
    const server = stubServer(memory());
    router.go('/notes?actor=%20mcp%3Acursor%20');
    render(App);

    const actor = (await screen.findByRole('combobox', { name: 'Assistant' })) as HTMLSelectElement;
    await waitFor(() => expect(actor.selectedOptions[0]?.textContent).toBe('Cursor'));
    // no choice is born of the spaces: the two the server lists, and «All»
    expect([...actor.options].map((option) => option.value)).toEqual(['', 'mcp:cursor', 'mcp:claude-code']);
    await waitFor(() => expect(asked(server).at(-1)).toBe(withQuery(NOTES(), { actor: 'mcp:cursor' })));
  });

  it('an assistant the address names that none carries is a choice all the same: an old link keeps its filter', async () => {
    comeIn();
    const server = stubServer(memory());
    router.go('/notes?actor=mcp%3Aold-bot');
    render(App);

    const actor = (await screen.findByRole('combobox', { name: 'Assistant' })) as HTMLSelectElement;
    expect(actor.value).toBe('mcp:old-bot');
    // after the assistants the server lists, named as it came
    await waitFor(() =>
      expect([...actor.options].map((option) => option.value)).toEqual(['', 'mcp:cursor', 'mcp:claude-code', 'mcp:old-bot']),
    );
    expect(actor.selectedOptions[0]?.textContent).toBe('mcp:old-bot');
    await waitFor(() => expect(asked(server).at(-1)).toBe(withQuery(NOTES(), { actor: 'mcp:old-bot' })));
  });

  it('when the assistants cannot be read the select stays with «All», and the page works the same', async () => {
    comeIn();
    stubServer([[apiPath(paths.assistants), refused(500, 'ENGINE', 'the assistants could not be read')], ...memory()]);
    router.go('/notes');
    const first = render(App);
    await screen.findByRole('list', { name: 'The notes' });

    // nothing to choose among, and nothing said of it: the assistants are a secondary read
    const actor = screen.getByRole('combobox', { name: 'Assistant' }) as HTMLSelectElement;
    expect(actor.options).toHaveLength(1);
    expect(actor.value).toBe('');
    expect(screen.queryByRole('alert')).toBeNull();
    expect(listed()).toHaveLength(4);
    // and the other filters move as ever
    await fireEvent.change(screen.getByRole('combobox', { name: 'Tag' }), { target: { value: 'tea' } });
    expect(window.location.search).toBe('?tag=tea');
    first.unmount();

    // an address that names an assistant keeps it all the same
    router.go('/notes?actor=mcp%3Aold-bot');
    render(App);
    const kept = (await screen.findByRole('combobox', { name: 'Assistant' })) as HTMLSelectElement;
    expect(kept.value).toBe('mcp:old-bot');
    expect([...kept.options].map((option) => option.value)).toEqual(['', 'mcp:old-bot']);
  });

  it('a silence of the server on the assistants is the page’s business: the session stands, and nothing is shown of it', async () => {
    comeIn();
    const server = stubServer([
      [
        apiPath(paths.assistants),
        async () => {
          throw new TypeError('Failed to fetch');
        },
      ],
      ...memory(),
    ]);
    router.go('/notes');
    render(App);
    await screen.findByRole('list', { name: 'The notes' });
    expect(server.asked).toContain(apiPath(paths.assistants));
    // the silence was heard by now — and it is not the session's
    await new Promise((resolve) => setTimeout(resolve, 20));

    expect(session.state).toBe('ready');
    expect(screen.queryByRole('alert')).toBeNull();
    const actor = screen.getByRole('combobox', { name: 'Assistant' }) as HTMLSelectElement;
    expect(actor.options).toHaveLength(1);
    expect(listed()).toHaveLength(4);
  });

  it('a tag the memory does not list is shown as chosen all the same, when the address names it', async () => {
    comeIn();
    stubServer(memory());
    router.go('/notes?tag=zzz-not-a-tag');
    render(App);

    const tag = (await screen.findByRole('combobox', { name: 'Tag' })) as HTMLSelectElement;
    expect(tag.value).toBe('zzz-not-a-tag');
    expect([...tag.options].map((option) => option.value)).toContain('zzz-not-a-tag');
  });

  it('a chosen filter is asked as the address says it: it is not trimmed as if it were typed', async () => {
    comeIn();
    const server = stubServer(memory());
    router.go('/notes?tag=%20orione%20');
    render(App);

    // a tag is chosen among the memory's: the page takes the address at its word, spaces included
    await waitFor(() => expect(asked(server).at(-1)).toBe(withQuery(NOTES(), { tag: ' orione ' })));
    expect((screen.getByRole('combobox', { name: 'Tag' }) as HTMLSelectElement).value).toBe(' orione ');
  });

  it('notes_page_with_the_cursor', async () => {
    comeIn();
    const before = BIG.notes.notes.slice(0, 2);
    const after = BIG.notes.notes.slice(2);
    const server = stubServer([
      [withQuery(NOTES(), { tag: 'orione', cursor: MARCH.id }), { notes: after, next_cursor: null }],
      [withQuery(NOTES(), { tag: 'orione' }), { notes: before, next_cursor: MARCH.id }],
      ...memory(),
    ]);
    router.go('/notes?tag=orione');
    render(App);
    await screen.findByRole('list', { name: 'The notes' });
    expect(listed()).toEqual(['Gaia leads the Orione project', 'The Orione project starts in March']);

    // «Load more» asks the page after, from the last id of the page before — with the same filters
    await fireEvent.click(screen.getByRole('button', { name: 'Load more' }));
    await waitFor(() => expect(listed()).toHaveLength(4));
    expect(asked(server)).toEqual([
      withQuery(NOTES(), { tag: 'orione' }),
      withQuery(NOTES(), { tag: 'orione', cursor: MARCH.id }),
    ]);
    // the notes of the page before stay first
    expect(listed()).toEqual([
      'Gaia leads the Orione project',
      'The Orione project starts in March',
      'Claudio lived in Bologna',
      'Sprint 12 closes the release',
    ]);
    // the last page: no way to load more
    expect(screen.queryByRole('button', { name: 'Load more' })).toBeNull();
  });

  it('a note that comes on two pages is listed once: the notes a page already shows are left out of the next', async () => {
    comeIn();
    const [first, , third] = BIG.notes.notes;
    const again = { ...first!, id: noteId(77), title: 'Gaia takes the train on Fridays', body: 'Gaia takes the train on Fridays' };
    const server = stubServer([
      // the page after repeats two of the notes shown, and brings one new
      [withQuery(NOTES(), { cursor: BIG.notes.next_cursor }), { notes: [first!, third!, again], next_cursor: null }],
      ...memory(),
    ]);
    router.go('/notes');
    render(App);
    await screen.findByRole('list', { name: 'The notes' });
    expect(listed()).toHaveLength(4);

    await fireEvent.click(screen.getByRole('button', { name: 'Load more' }));
    await waitFor(() => expect(listed()).toHaveLength(5));
    // once each: the way to a note is not drawn twice
    const ways = within(screen.getByRole('list', { name: 'The notes' }))
      .getAllByRole('link')
      .map((link) => link.getAttribute('href'));
    expect(new Set(ways).size).toBe(5);
    expect(ways).toContain(`/notes/${noteId(77)}`);
    expect(server.asked).toContain(withQuery(NOTES(), { cursor: BIG.notes.next_cursor }));
  });

  it('while the next page is on its way the way to load it waits; one that fails says so beside it, and the way comes back', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    const server = stubServer([
      [
        withQuery(NOTES(), { cursor: noteId(10) }),
        async () => {
          await inFlight;
          return refused(500, 'ENGINE', 'the next page could not be read');
        },
      ],
      ...memory(),
    ]);
    router.go('/notes');
    render(App);
    await screen.findByRole('list', { name: 'The notes' });

    await fireEvent.click(screen.getByRole('button', { name: 'Load more' }));
    const more = screen.getByRole('button', { name: 'Load more' }) as HTMLButtonElement;
    expect(more.disabled).toBe(true);
    expect(more.getAttribute('aria-busy')).toBe('true');

    // the page after fails: its words beside the way, the way back, and the notes stay
    release();
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The next page could not be read.');
    expect(within(said).getByText('the next page could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(listed()).toHaveLength(4);
    const back = screen.getByRole('button', { name: 'Load more' }) as HTMLButtonElement;
    expect(back.disabled).toBe(false);
    expect(back.getAttribute('aria-busy')).toBe('false');
    expect(asked(server)).toEqual([NOTES(), withQuery(NOTES(), { cursor: noteId(10) })]);
  });

  it('a row is the way to its note', async () => {
    comeIn();
    stubServer(memory());
    router.go('/notes');
    render(App);

    expect((await screen.findByRole('link', { name: 'Sprint 12 closes the release' })).getAttribute('href')).toBe(
      `/notes/${noteId(10)}`,
    );
  });

  it('notes_with_nothing_say_so', async () => {
    comeIn();
    stubServer(memory({ notes: { notes: [], next_cursor: null } }));
    router.go('/notes');
    const first = render(App);

    // an empty memory
    expect(await screen.findByText('There is no note in the memory yet')).toBeTruthy();
    expect(screen.queryByRole('list', { name: 'The notes' })).toBeNull();
    expect(screen.queryByText('No note answers these filters')).toBeNull();
    first.unmount();

    // an empty answer
    router.go('/notes?tag=orione');
    render(App);
    expect(await screen.findByText('No note answers these filters')).toBeTruthy();
    expect(screen.queryByText('There is no note in the memory yet')).toBeNull();

    // with the way to start over
    const clear = screen.getByRole('link', { name: 'Clear the filters' });
    expect(clear.getAttribute('href')).toBe('/notes');
    await fireEvent.click(clear);
    expect(window.location.search).toBe('');
    expect(await screen.findByText('There is no note in the memory yet')).toBeTruthy();
  });

  it('hostile notes are text in the list, and nothing is born from them', async () => {
    comeIn();
    const [leads] = BIG.notes.notes;
    stubServer(
      memory({
        notes: {
          notes: [
            { ...leads!, title: HOSTILE.tag, body: `${HOSTILE.braces}\n${HOSTILE.rtl}`, tags: [HOSTILE.braces], type: HOSTILE.rtl },
            { ...leads!, id: noteId(77), title: null, body: HOSTILE.long },
          ],
          next_cursor: null,
        },
      }),
    );
    router.go('/notes');
    const { container } = render(App);

    // the name is a link, and it is the text
    const name = await screen.findByRole('link', { name: HOSTILE.tag });
    expect(name.textContent).toBe(HOSTILE.tag);
    expect(name.getAttribute('href')).toBe(`/notes/${noteId(8)}`);
    expect(screen.getByText(HOSTILE.braces)).toBeTruthy();
    // nothing was born from any of it
    expect(document.querySelector('img')).toBeNull();
    expect(container.querySelector('[onerror], [src]')).toBeNull();
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Notes');
    expect(listed()).toHaveLength(2);
  });

  it('a read that fails says so, and the tags that cannot be read take nothing away', async () => {
    comeIn();
    stubServer([
      [cellPath(paths.tags), refused(500, 'ENGINE', 'the tags could not be read')],
      [NOTES(), refused(500, 'ENGINE', 'the notes could not be read')],
      ...memory(),
    ]);
    router.go('/notes');
    render(App);

    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The notes could not be read.');
    expect(within(said).getByText('the notes could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(screen.queryByRole('list', { name: 'The notes' })).toBeNull();
    // the filters stay, with nothing to choose among
    expect(screen.getByRole('combobox', { name: 'Tag' })).toBeTruthy();
    expect((screen.getByRole('combobox', { name: 'Tag' }) as HTMLSelectElement).options).toHaveLength(1);
  });

  it('a_failed_read_offers_try_again', async () => {
    comeIn();
    stubServer([[NOTES(), () => refused(500, 'ENGINE', 'the notes could not be read')], ...memory()]);
    router.go('/notes');
    render(App);

    // the alert alone: the page's words, the server's in English —, and the way out in it. The list and the empty state give way to it; the filters stay
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The notes could not be read.');
    expect(within(said).getByText('the notes could not be read').closest('[lang="en"]')).toBeTruthy();
    const again = within(said).getByRole('button', { name: 'Try again' });
    expect(again.getAttribute('type')).toBe('button');
    expect(screen.getAllByRole('alert')).toEqual([said]);
    expect(screen.queryByRole('list', { name: 'The notes' })).toBeNull();
    expect(screen.queryByText('There is no note in the memory yet')).toBeNull();
    expect(screen.getByRole('combobox', { name: 'Tag' })).toBeTruthy();
  });

  it('try_again_asks_the_same_addresses_and_the_focus_goes_to_the_heading', async () => {
    comeIn();
    let readings = 0;
    const server = stubServer([
      // fails once, then answers
      [NOTES(), () => (++readings === 1 ? refused(500, 'ENGINE', 'the notes could not be read') : BIG.notes)],
      ...memory(),
    ]);
    router.go('/notes');
    render(App);
    const said = await screen.findByRole('alert');
    expect(screen.queryByRole('list', { name: 'The notes' })).toBeNull();

    // the focus reaches the way out, and presses it
    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    // the same address, once more, and nothing else; the answer lands: the alert goes, the notes are listed
    expect(await screen.findByRole('list', { name: 'The notes' })).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(asked(server)).toEqual([NOTES(), NOTES()]);
    // and the focus went to the title of the page
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
  });

  it('a_failed_read_after_a_change_of_address_shows_the_alert_alone', async () => {
    comeIn();
    let readings = 0;
    const server = stubServer([
      [withQuery(NOTES(), { actor: 'mcp:cursor' }), () => (++readings === 1 ? refused(500, 'ENGINE', 'the notes could not be read') : { notes: [], next_cursor: null })],
      ...memory(),
    ]);
    router.go('/notes');
    render(App);
    await screen.findByRole('list', { name: 'The notes' });
    expect(listed()).toHaveLength(4);

    // the filter changes: the read that follows answers another address — when it fails, the notes before are dropped, and the alert stands alone
    await fireEvent.change(screen.getByRole('combobox', { name: 'Assistant' }), { target: { value: 'mcp:cursor' } });
    expect(window.location.search).toBe('?actor=mcp%3Acursor');
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The notes could not be read.');
    expect(screen.queryByRole('list', { name: 'The notes' })).toBeNull();
    expect(screen.queryByText('There is no note in the memory yet')).toBeNull();
    expect(screen.queryByText('No note answers these filters')).toBeNull();

    // the way to read again asks the address the page is at now — and the empty answer is shown
    await fireEvent.click(within(said).getByRole('button', { name: 'Try again' }));
    expect(await screen.findByText('No note answers these filters')).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(asked(server)).toEqual([NOTES(), withQuery(NOTES(), { actor: 'mcp:cursor' }), withQuery(NOTES(), { actor: 'mcp:cursor' })]);
  });

  it('an alert that goes for a change of the address gives the focus inside it to the title: every departure is told', async () => {
    comeIn();
    let readings = 0;
    const server = stubServer([
      // fails once, then answers
      [NOTES(), () => (++readings === 1 ? refused(500, 'ENGINE', 'the notes could not be read') : BIG.notes)],
      ...memory(),
    ]);
    router.go('/notes');
    render(App);
    const said = await screen.findByRole('alert');

    // the focus is on the way out — as it stays after Back — when a filter changes the address
    within(said).getByRole('button', { name: 'Try again' }).focus();
    await fireEvent.change(screen.getByRole('combobox', { name: 'Assistant' }), { target: { value: 'mcp:cursor' } });

    // the new address is asked and answered: the alert is gone, and the focus that was inside the one before went to the title, not to the body
    expect(await screen.findByRole('list', { name: 'The notes' })).toBeTruthy();
    expect(asked(server)).toEqual([NOTES(), withQuery(NOTES(), { actor: 'mcp:cursor' })]);
    expect(screen.queryByRole('alert')).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));
  });
});
