// SPDX-License-Identifier: Apache-2.0

// The Home as a person meets it, through the one fake server: a memory
// that is empty says how to start and draws no map; the proposals that
// wait are counted and the first two can be decided — through the one
// helper, with the server's message beside a refusal and the list read
// again; the card of an update is there only when there is one; and the
// calls that are secondary fail alone.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { api } from '../api/client';
import { cellPath } from '../api/cell';
import { apiPath, paths } from '../api/paths';
import type { components } from '../api/schema';
import { BIG, EMPTY, FAILED, HOSTILE, noteId, OFF, UPDATE } from '../lib/fixtures';
import { router } from '../router.svelte';
import { sections } from '../sections';
import { session } from '../session.svelte';
import { CAPABILITIES, comeIn, CSRF, memory, refused, stubServer } from '../test/server';
import { waiting as waitingStore } from '../waiting.svelte';
import Home from './Home.svelte';

type UpdatesOut = components['schemas']['UpdatesOut'];

/** The proposals waiting, each in its row. */
function waiting(): HTMLElement[] {
  return within(screen.getByRole('list', { name: 'The proposals waiting' })).getAllByRole('listitem');
}

/** The Home, handed where it is as the frame hands it: its section. */
function show(): ReturnType<typeof render> {
  return render(Home, { section: sections.find((section) => section.id === 'home')! });
}

/** A button of a row, by its name. */
function button(row: HTMLElement, name: string): HTMLButtonElement {
  return within(row).getByRole('button', { name }) as HTMLButtonElement;
}

describe('the Home', () => {
  afterEach(() => {
    // the page goes first: a reset of the session under a mounted page would ask with no cell
    cleanup();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    waitingStore.queue = null;
    router.go('/');
  });

  it('home_empty_memory_says_how_to_start', async () => {
    comeIn();
    stubServer(memory(EMPTY));
    show();

    expect(await screen.findByText('The memory is empty')).toBeTruthy();
    // no map — there is nothing to draw — and the way to start is named
    expect(screen.queryByRole('group', { name: /^Map of the memory\./ })).toBeNull();
    expect(document.querySelector('svg')).toBeNull();
    expect(screen.getByText('engramma connect')).toBeTruthy();
    expect(screen.getByText('0 notes')).toBeTruthy();
    expect(screen.getByText('No proposal waits for you')).toBeTruthy();
    // the search is there all the same
    expect(screen.getByRole('searchbox', { name: 'Search the memory' })).toBeTruthy();
  });

  it('home_shows_waiting_proposals', async () => {
    comeIn();
    stubServer(memory(BIG));
    show();

    expect(
      await screen.findByRole('heading', { level: 2, name: '3 proposals wait for you' }),
    ).toBeTruthy();

    // Accept and Reject on the first two; the third waits for the Queue
    expect(screen.getAllByRole('button', { name: 'Accept' })).toHaveLength(2);
    expect(screen.getAllByRole('button', { name: 'Reject' })).toHaveLength(2);
    expect(waiting()).toHaveLength(3);
    expect(within(waiting()[2]!).queryByRole('button')).toBeNull();
    // who proposed, what a correction replaces, and why a review did not decide
    expect(within(waiting()[0]!).getByText('mcp:claude-code')).toBeTruthy();
    expect(within(waiting()[1]!).getByText('correction')).toBeTruthy();
    // the words of the page, and the memory's text on its own side
    expect(within(waiting()[1]!).getByText('Before:')).toBeTruthy();
    expect(within(waiting()[1]!).getByText('The Orione project starts in February')).toBeTruthy();
    expect(
      within(waiting()[2]!).getByText('the reviewer did not answer within 30 seconds'),
    ).toBeTruthy();
    // and the way to all of them
    expect(screen.getByRole('link', { name: 'All of them' }).getAttribute('href')).toBe('/queue');

    // the hero holds the map of the islands, and the brief counts what the server said
    expect(screen.getByRole('group', { name: /^Map of the memory\./ })).toBeTruthy();
    expect(screen.getByText('2,000 notes')).toBeTruthy();
    expect(screen.getByText('12 notes this week')).toBeTruthy();
    expect(screen.getByText('2 assistants connected')).toBeTruthy();
    expect(screen.getByText('3 devices')).toBeTruthy();
    expect(screen.queryByText('The memory is empty')).toBeNull();
  });

  it('home_shows_the_update_card_only_when_there_is_one', async () => {
    comeIn();

    // there is one: the card names the version and the way to what it brings
    stubServer(memory({ ...BIG, updates: UPDATE }));
    const first = show();
    expect(await screen.findByText('0.7.1 is available')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'What’s new' }).getAttribute('href')).toBe('/updates');
    first.unmount();

    // and there is none — current, off, failed: no card
    for (const updates of [BIG.updates, OFF, FAILED] as UpdatesOut[]) {
      stubServer(memory({ updates }));
      const view = show();
      await screen.findByText('2,000 notes');
      expect(screen.queryByText(/is available/)).toBeNull();
      expect(screen.queryByRole('link', { name: 'What’s new' })).toBeNull();
      view.unmount();
    }
  });

  it('home_decides_through_the_one_helper', async () => {
    comeIn();
    let proposals = BIG.proposals.proposals;
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    const server = stubServer([
      [cellPath(paths.decision, { id: noteId(101) }), async () => {
        await inFlight;
        return { decision: 'accept', op: noteId(201) };
      }],
      [cellPath(paths.decision, { id: noteId(102) }), () => refused(409, 'CONFLICT', 'decided already')],
      [cellPath(paths.proposals), () => ({ proposals })],
      ...memory(BIG),
    ]);
    // a write needs the csrf: the way in is read first, as the app does before any page
    await api.start();
    const times = (address: string): number =>
      server.fetch.mock.calls.filter(([asked]) => asked === address).length;

    show();
    await screen.findByRole('heading', { level: 2, name: '3 proposals wait for you' });

    // Accept on the first: the POST the helper sends, to the path of the document
    await fireEvent.click(within(waiting()[0]!).getByRole('button', { name: 'Accept' }));
    const decision = server.fetch.mock.calls.find(
      ([asked]) => asked === cellPath(paths.decision, { id: noteId(101) }),
    );
    // the address was matched as the document builds it — the method and the body are the document's too
    expect(decision?.[0]).toBe(cellPath(paths.decision, { id: noteId(101) }));
    expect(decision?.[1]?.method).toBe('POST');
    expect(decision?.[1]?.body).toBe(JSON.stringify({ decision: 'accept' }));
    expect(new Headers(decision?.[1]?.headers).get('X-Engramma-CSRF')).toBe(CSRF);

    // while it is in flight the buttons of that proposal wait — and only those
    const busy = button(waiting()[0]!, 'Accept');
    expect(busy.disabled).toBe(true);
    expect(busy.getAttribute('aria-busy')).toBe('true');
    // its label is the same: a button that waits says what it will do
    expect(busy.textContent).toBe('Accept');
    expect(button(waiting()[0]!, 'Reject').disabled).toBe(true);
    expect(button(waiting()[1]!, 'Accept').disabled).toBe(false);

    // the server decided: the list is read again, and the proposal is gone
    proposals = proposals.slice(1);
    release();
    await waitFor(() => expect(waiting()).toHaveLength(2));
    expect(times(cellPath(paths.proposals))).toBe(2);
    expect(within(waiting()[0]!).getByText('correction')).toBeTruthy();

    // a refusal: the server's message beside the proposal, the button back, the list read again
    await fireEvent.click(within(waiting()[0]!).getByRole('button', { name: 'Reject' }));
    expect(await within(waiting()[0]!).findByText('decided already')).toBeTruthy();
    expect(within(waiting()[0]!).getByText('decided already').closest('[lang="en"]')).toBeTruthy();
    const back = button(waiting()[0]!, 'Reject');
    expect(back.disabled).toBe(false);
    expect(back.getAttribute('aria-busy')).toBe('false');
    expect(times(cellPath(paths.proposals))).toBe(3);
    // and nothing else was asked of the decisions
    expect(times(cellPath(paths.decision, { id: noteId(103) }))).toBe(0);
  });

  it('the_home_feeds_the_dot', async () => {
    comeIn();
    stubServer(memory());
    const first = show();

    // the proposals that wait, as the rail's dot reads them
    expect(await screen.findByRole('heading', { level: 2, name: '3 proposals wait for you' })).toBeTruthy();
    expect(waitingStore.queue).toBe(3);
    first.unmount();

    // nothing waits: said so too — a dot that stayed would lie
    stubServer(memory(EMPTY));
    show();
    // said when the answer lands — before it, the last count stands
    await waitFor(() => expect(waitingStore.queue).toBe(0));
  });

  it('the brief counts the assistants and the devices only when the server serves them', async () => {
    comeIn({ ...CAPABILITIES, sections: ['memory'] });
    const server = stubServer(memory(BIG));
    const first = show();
    await screen.findByText('2,000 notes');

    expect(screen.queryByText(/assistants connected/)).toBeNull();
    expect(screen.queryByText(/\d devices?/)).toBeNull();
    // not even asked
    expect(server.asked).not.toContain(apiPath(paths.assistants));
    expect(server.asked).not.toContain(apiPath(paths.devices));
    first.unmount();

    comeIn();
    stubServer(memory(BIG));
    show();
    expect(await screen.findByText('2 assistants connected')).toBeTruthy();
  });

  it('home_counts_only_the_assistants_of_this_memory', async () => {
    comeIn();
    const [cursor, claudeCode, codex] = BIG.assistants.clients;
    // another client of the computer, with an entry of its own
    const desktop = { ...cursor!, id: 'claude-desktop', name: 'Claude Desktop' };

    // two entries point at the root this server serves, one at another
    // root, and one client has no entry: two assistants are connected
    stubServer(
      memory({
        assistants: {
          clients: [
            { ...cursor!, root: 'served' },
            { ...claudeCode!, root: 'served' },
            { ...desktop, root: 'another' },
            codex!,
          ],
        },
      }),
    );
    const first = show();
    expect(await screen.findByText('2 assistants connected')).toBeTruthy();
    expect(screen.queryByText('3 assistants connected')).toBeNull();
    first.unmount();

    // the figure follows the root served, not the entries: one of the two
    // points elsewhere now
    stubServer(
      memory({
        assistants: {
          clients: [
            { ...cursor!, root: 'served' },
            { ...claudeCode!, root: 'another' },
            { ...desktop, root: 'another' },
            codex!,
          ],
        },
      }),
    );
    show();
    expect(await screen.findByText('1 assistant connected')).toBeTruthy();
  });

  it('a secondary call that fails takes its part away, never the page', async () => {
    comeIn();
    stubServer([
      [apiPath(paths.updates), refused(500, 'ENGINE', 'the update check failed')],
      [apiPath(paths.devices), () => new Response('<html>502</html>', { status: 502 })],
      ...memory({ updates: UPDATE }),
    ]);
    show();
    await screen.findByRole('heading', { level: 2, name: '3 proposals wait for you' });

    // the card and the device are gone; the page is whole, and the session untouched
    expect(screen.queryByText(/is available/)).toBeNull();
    expect(screen.queryByText(/\d devices?/)).toBeNull();
    expect(screen.getByText('2 assistants connected')).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(session.state).toBe('ready');
  });

  it('the big search goes to the Search with the question, and an island of the hero opens there — in the address', async () => {
    comeIn();
    stubServer(memory());
    const first = show();

    const box = screen.getByRole('searchbox', { name: 'Search the memory' });
    await fireEvent.input(box, { target: { value: '  where does Claudio work? ' } });
    await fireEvent.submit(box.closest('form')!);
    expect(window.location.pathname).toBe('/search');
    expect(window.location.search).toBe('?q=where+does+Claudio+work%3F');
    first.unmount();

    // a tag island: its nodes by its tag; a type island: by its type — not the focus way
    router.go('/');
    show();
    await fireEvent.click(await screen.findByRole('button', { name: 'orione' }));
    expect(window.location.pathname).toBe('/search');
    expect(window.location.search).toBe('?island=tag%3Aorione');

    await fireEvent.click(screen.getByRole('button', { name: 'fact' }));
    expect(window.location.search).toBe('?island=type%3Afact');
  });

  it('a_page_that_unmounts_with_a_decision_in_flight_reads_nothing_again', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    const server = stubServer([
      [
        cellPath(paths.decision, { id: noteId(101) }),
        async () => {
          await inFlight;
          return { decision: 'accept', op: noteId(201) };
        },
      ],
      ...memory(),
    ]);
    await api.start();

    const view = show();
    await screen.findByRole('heading', { level: 2, name: '3 proposals wait for you' });
    const reads = (): number =>
      server.fetch.mock.calls.filter(([asked]) => asked === cellPath(paths.proposals)).length;
    expect(reads()).toBe(1);

    // the decision is in flight, and the page goes
    await fireEvent.click(button(waiting()[0]!, 'Accept'));
    expect(server.fetch.mock.calls.some(([asked]) => asked === cellPath(paths.decision, { id: noteId(101) }))).toBe(true);
    view.unmount();

    // the answer comes all the same, to a page that is gone: nobody asks for the list again
    release();
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(reads()).toBe(1);
  });

  it('a hostile proposer and a failed review are text on the Home, and a long name is cut', async () => {
    comeIn();
    stubServer(
      memory({
        proposals: {
          proposals: [
            {
              ...BIG.proposals.proposals[0]!,
              proposer: HOSTILE.tag,
              note: { ...BIG.proposals.proposals[0]!.note, title: HOSTILE.long },
            },
            {
              ...BIG.proposals.proposals[2]!,
              review_error: `${HOSTILE.braces} ${HOSTILE.tag}`,
              target_text: undefined,
            },
          ],
        },
      }),
    );
    const { container } = show();

    expect(await screen.findByRole('heading', { level: 2, name: '2 proposals wait for you' })).toBeTruthy();
    expect(within(waiting()[0]!).getByText(HOSTILE.tag)).toBeTruthy();
    expect(within(waiting()[1]!).getByText(`${HOSTILE.braces} ${HOSTILE.tag}`)).toBeTruthy();
    // and nothing was born from any of it: the only addresses are the app's own
    expect(document.querySelector('img')).toBeNull();
    expect(container.querySelector('[onerror], [src]')).toBeNull();
    for (const link of container.querySelectorAll('[href]')) {
      expect(link.getAttribute('href')?.startsWith('/')).toBe(true);
    }
    // the name of ten thousand characters is cut by the class, kept whole
    const name = within(waiting()[0]!).getByText(HOSTILE.long);
    expect(name.classList.contains('cut')).toBe(true);
    expect(name.textContent).toBe(HOSTILE.long);
  });
});
