// SPDX-License-Identifier: Apache-2.0

// The Home as a person meets it, through the one fake server: a memory
// that is empty says how to start and draws no map; the proposals that
// wait are counted and the first two can be decided — through the one
// helper, with the server's message beside a refusal and the list read
// again; the card of an update is there only when there is one; and the
// calls that are secondary fail alone. A read that fails offers «Try
// again»: the three primary reads at the same addresses, and the focus
// goes to the title of the page. After a decision a status says what was
// done and how many wait, and the focus goes to the heading of the panel.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { api } from '../api/client';
import { cellPath } from '../api/cell';
import { apiPath, paths, withQuery } from '../api/paths';
import type { components } from '../api/schema';
import { BIG, EMPTY, FAILED, HOSTILE, noteId, OFF, UPDATE } from '../lib/fixtures';
import { TAG_ISLANDS } from '../lib/graph';
import { setLang, t } from '../i18n';
import { router } from '../router.svelte';
import { sections } from '../sections';
import { session } from '../session.svelte';
import { CAPABILITIES, comeIn, CSRF, memory, REFUSALS, refused, refusal, stubServer } from '../test/server';
import { waiting as waitingStore } from '../waiting.svelte';
import Home from './Home.svelte';
import { DONE } from './Home.svelte';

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
    // nothing of what this page read waits for the next test: the proposals, and the version that is out
    waitingStore.queue = null;
    waitingStore.update = null;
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

    // the hero holds the map of the notes, and the brief counts what the server said
    expect(await screen.findByRole('application', { name: /^Map of the notes\./ })).toBeTruthy();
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

    // the map of the notes, by the keyboard: the arrows go from point to point, a line says which; Enter on a tag opens its island
    router.go('/');
    const second = show();
    const sky = await screen.findByRole('application', { name: /^Map of the notes\./ });
    sky.focus();
    const live = (): string => second.container.querySelector('[aria-live="polite"].sr-only')?.textContent ?? '';
    for (let step = 0; step < 50 && !live().startsWith('#orione,'); step++) await fireEvent.keyDown(sky, { key: 'ArrowDown' });
    expect(live()).toMatch(/^#orione, tag of \d+ threads?$/);
    await fireEvent.keyDown(sky, { key: 'Enter' });
    expect(window.location.pathname).toBe('/search');
    expect(window.location.search).toBe('?island=tag%3Aorione');
    second.unmount();

    // and on a note, its page
    router.go('/');
    const third = show();
    const again = await screen.findByRole('application', { name: /^Map of the notes\./ });
    again.focus();
    const said = (): string => third.container.querySelector('[aria-live="polite"].sr-only')?.textContent ?? '';
    for (let step = 0; step < 50 && !/, note, /.test(said()); step++) await fireEvent.keyDown(again, { key: 'ArrowDown' });
    expect(said()).toMatch(/, note, /);
    await fireEvent.keyDown(again, { key: 'Enter' });
    expect(window.location.pathname).toMatch(/^\/notes\//);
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

  it('a_failed_read_offers_try_again', async () => {
    comeIn();
    stubServer([
      [withQuery(cellPath(paths.islands), { limit: TAG_ISLANDS }), () => refused(500, 'ENGINE', 'the islands could not be read')],
      ...memory(BIG),
    ]);
    show();

    // one alert for the three primary reads — the first that failed is the one said —: the page's words, the server's in English, and the way out in it
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The memory could not be read.');
    expect(within(said).getByText('the islands could not be read').closest('[lang="en"]')).toBeTruthy();
    const again = within(said).getByRole('button', { name: 'Try again' });
    expect(again.getAttribute('type')).toBe('button');
    expect(screen.getAllByRole('alert')).toEqual([said]);
    // the page stays whole under it — nothing is replaced —: the rest was read, and the map has no island to draw, so no way into one
    expect(await screen.findByRole('heading', { level: 2, name: '3 proposals wait for you' })).toBeTruthy();
    expect(screen.getByText('2,000 notes')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'orione' })).toBeNull();
  });

  it('try_again_asks_the_same_addresses_and_the_focus_goes_to_the_heading', async () => {
    comeIn();
    let islands = 0;
    const server = stubServer([
      // fails once, then answers
      [withQuery(cellPath(paths.islands), { limit: TAG_ISLANDS }), () => (++islands === 1 ? refused(500, 'ENGINE', 'the islands could not be read') : BIG.islands)],
      // the notes of the sky cannot be read: the islands stand in their place
      [withQuery(cellPath(paths.notes), { limit: 200 }), () => refused(500, 'ENGINE', 'the notes could not be read')],
      ...memory(BIG),
    ]);
    show();
    const said = await screen.findByRole('alert');
    expect(await screen.findByRole('heading', { level: 2, name: '3 proposals wait for you' })).toBeTruthy();
    // the page asked its three primary reads first — the overview, the islands, the proposals —, then its secondary ones
    const primary = server.asked.slice(0, 3);
    expect(primary[0]).toContain(cellPath(paths.overview));
    expect(primary.slice(1)).toEqual([withQuery(cellPath(paths.islands), { limit: TAG_ISLANDS }), cellPath(paths.proposals)]);
    const before = server.asked.length;

    // the focus reaches the way out, and presses it
    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    // the islands were read again — the map has its islands —; the alert goes when the answers land
    expect(await screen.findByRole('button', { name: 'orione' })).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    // the three primary reads — the overview, the islands, the proposals —, each once more at the same address, and nothing else: the secondary calls are not the alert's
    expect(server.asked.slice(before)).toEqual(primary);
    // and the focus went to the title of the page
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
  });

  it('the alert of a read that failed stays while another read lands: each clears its own', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    stubServer([
      [cellPath(paths.overview), async () => {
        await inFlight;
        return BIG.overview;
      }],
      [withQuery(cellPath(paths.islands), { limit: TAG_ISLANDS }), () => refused(500, 'ENGINE', 'the islands could not be read')],
      ...memory(BIG),
    ]);
    show();
    const said = await screen.findByRole('alert');

    // the overview lands after the islands failed: the alert is the same element, and it stays
    release();
    expect(await screen.findByText('2,000 notes')).toBeTruthy();
    expect(screen.getByRole('alert')).toBe(said);
    expect(said.textContent).toContain('the islands could not be read');
  });

  it('a_failed_re_read_after_a_write_keeps_the_rows_and_the_place', async () => {
    comeIn();
    let readings = 0;
    stubServer([
      [cellPath(paths.decision, { id: noteId(101) }), { decision: 'accept', op: noteId(201) }],
      [cellPath(paths.proposals), () => (++readings === 1 ? BIG.proposals : refused(500, 'ENGINE', 'the proposals could not be read'))],
      ...memory(BIG),
    ]);
    await api.start();
    show();
    await screen.findByRole('heading', { level: 2, name: '3 proposals wait for you' });
    const status = screen.getByRole('status');

    // the first row holds the focus on its way
    const accept = button(waiting()[0]!, 'Accept');
    accept.focus();
    expect(document.activeElement).toBe(accept);
    await fireEvent.click(accept);

    // the decision is written; the reading that follows fails: said by the alert — over the rows, which stay, the one decided too —, and the focus stays on the button that was pressed
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The memory could not be read.');
    expect(within(said).getByText('the proposals could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(within(said).getByRole('button', { name: 'Try again' })).toBeTruthy();
    expect(waiting()).toHaveLength(3);
    expect(document.activeElement).toBe(accept);
    // what was done is said — the write happened —, without a count: the one the page holds is the count of before, and is not said as the server's
    await waitFor(() => expect(status.textContent).toBe('Accepted.'));
    expect(screen.getByRole('status')).toBe(status);
  });

  it('after a decision a status that was in the page before says what was done and how many wait, and the focus goes to the heading of the panel', async () => {
    comeIn();
    let proposals = BIG.proposals.proposals;
    stubServer([
      [cellPath(paths.decision, { id: noteId(101) }), { decision: 'accept', op: noteId(201) }],
      [cellPath(paths.decision, { id: noteId(102) }), { decision: 'rejected', op: noteId(202) }],
      [cellPath(paths.proposals), () => ({ proposals })],
      ...memory(BIG),
    ]);
    await api.start();
    show();
    // the status is in the page before it has anything to say: a reader hears its text change, never its arrival. The heading of the panel can take the focus
    const heading = await screen.findByRole('heading', { level: 2, name: '3 proposals wait for you' });
    const status = screen.getByRole('status');
    expect(status.textContent).toBe('');
    expect(heading.getAttribute('tabindex')).toBe('-1');

    // the first row holds the focus, and is accepted; the server answers without it: the row that held the focus leaves
    const accept = button(waiting()[0]!, 'Accept');
    accept.focus();
    proposals = proposals.slice(1);
    await fireEvent.click(accept);
    await waitFor(() => expect(waiting()).toHaveLength(2));
    await waitFor(() => expect(status.textContent).toBe('Accepted. 2 proposals wait for you.'));
    // it is the same element whose text changed
    expect(screen.getByRole('status')).toBe(status);
    expect(screen.queryByRole('alert')).toBeNull();
    // and the focus went to the heading of the panel: the same element, under another count
    expect(screen.getByRole('heading', { level: 2, name: '2 proposals wait for you' })).toBe(heading);
    expect(document.activeElement).toBe(heading);

    // a rejection is said the same, in its own word
    const reject = button(waiting()[0]!, 'Reject');
    reject.focus();
    proposals = proposals.slice(1);
    await fireEvent.click(reject);
    await waitFor(() => expect(status.textContent).toBe('Rejected. 1 proposal waits for you.'));
    expect(screen.getByRole('status')).toBe(status);
    expect(document.activeElement).toBe(heading);
    expect(screen.getByRole('heading', { level: 2, name: '1 proposal waits for you' })).toBe(heading);
  });

  it('a refused decision says nothing in the status: the alert beside the row does', async () => {
    comeIn();
    const server = stubServer([
      [cellPath(paths.decision, { id: noteId(101) }), () => refusal('decided')],
      ...memory(BIG),
    ]);
    await api.start();
    show();
    await screen.findByRole('heading', { level: 2, name: '3 proposals wait for you' });
    const status = screen.getByRole('status');
    const reads = (): number =>
      server.fetch.mock.calls.filter(([asked]) => asked === cellPath(paths.proposals)).length;

    await fireEvent.click(button(waiting()[0]!, 'Accept'));
    expect(await within(waiting()[0]!).findByText(REFUSALS.decided.message)).toBeTruthy();
    expect(within(waiting()[1]!).queryByRole('alert')).toBeNull();
    // the list is read again all the same — and nothing is said of the decision
    await waitFor(() => expect(reads()).toBe(2));
    expect(status.textContent).toBe('');
    expect(waiting()).toHaveLength(3);
  });

  it('the status speaks once the re-read has ended: never over the rows before, with the count of before', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    let readings = 0;
    stubServer([
      [cellPath(paths.decision, { id: noteId(101) }), { decision: 'accept', op: noteId(201) }],
      [
        cellPath(paths.proposals),
        async () => {
          readings += 1;
          if (readings === 1) return BIG.proposals;
          await inFlight;
          return { proposals: BIG.proposals.proposals.slice(1) };
        },
      ],
      ...memory(BIG),
    ]);
    await api.start();
    show();
    await screen.findByRole('heading', { level: 2, name: '3 proposals wait for you' });
    const status = screen.getByRole('status');
    const reads = (): number => readings;

    // the decision is written; the reading it asked for is on its way: nothing is said yet
    await fireEvent.click(button(waiting()[0]!, 'Accept'));
    await waitFor(() => expect(reads()).toBe(2));
    expect(status.textContent).toBe('');

    // it lands, and the status speaks — with the count the server gave
    release();
    await waitFor(() => expect(status.textContent).toBe('Accepted. 2 proposals wait for you.'));
  });

  it('a decision is said by its own word — the three of them: an edit is «Edited and accepted.», never «Rejected.»', () => {
    setLang('en');
    // every decision of the document has its word: the day the Home can edit, its status is ready
    expect(Object.keys(DONE).sort()).toEqual(['accept', 'edit', 'reject']);
    expect((['accept', 'reject', 'edit'] as const).map((decision) => t(DONE[decision]))).toEqual([
      'Accepted.',
      'Rejected.',
      'Edited and accepted.',
    ]);
    // and in Italian, in the voice of its own button («Modifica e accetta»)
    setLang('it');
    expect(t(DONE.edit)).toBe('Modificata e accettata.');
    setLang('en');
  });

  it('«Try again» pressed with the focus elsewhere leaves it there: the alert says nothing to the page', async () => {
    comeIn();
    let islands = 0;
    stubServer([
      [
        withQuery(cellPath(paths.islands), { limit: TAG_ISLANDS }),
        () => (++islands === 1 ? refused(500, 'ENGINE', 'the islands could not be read') : BIG.islands),
      ],
      [
        // the notes of the sky cannot be read: the islands stand in their place
        withQuery(cellPath(paths.notes), { limit: 200 }),
        () => refused(500, 'ENGINE', 'the notes could not be read'),
      ],
      ...memory(BIG),
    ]);
    show();
    const said = await screen.findByRole('alert');

    // the focus is on the box of the search when the way out is pressed
    const box = screen.getByRole('searchbox', { name: 'Search the memory' });
    box.focus();
    await fireEvent.click(within(said).getByRole('button', { name: 'Try again' }));

    // the answers land and the alert goes — and the focus stays on the box: the title does not take it
    expect(await screen.findByRole('button', { name: 'orione' })).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(document.activeElement).toBe(box);
  });
});
