// SPDX-License-Identifier: Apache-2.0

// The page of a note, as a person meets it, through the one fake server:
// the note as text — what it is, when it holds, who wrote it — with the
// link to the note that corrected it and to those it corrected; the story,
// the versions before the one it has, the oldest first, each with the way
// to bring it back, which asks first and sends the version; a refusal is
// the server's message beside the version, and the way comes back; a note
// that is not there is a state, not an empty page; the hostile text of the
// review is text. The decision that decided the note is a line under the
// facts — by whom, when, and whether it still stands —, read from the
// whole registry: none, or a registry that cannot be read, draws nothing.
// A read that fails offers «Try again»: the same address, and the focus
// goes to the title of the page.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { tick } from 'svelte';
import App from '../App.svelte';
import { api } from '../api/client';
import { cellPath } from '../api/cell';
import { paths } from '../api/paths';
import type { components } from '../api/schema';
import { momentInWords, setLang } from '../i18n';
import { CORRECTED, DECISIONS, FEBRUARY, HOSTILE, MARCH, noteId, STORY } from '../lib/fixtures';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { comeIn, memory, refused, REFUSALS, refusal, stubServer } from '../test/server';
import NoteDetail from './NoteDetail.svelte';

type NoteDetailOut = components['schemas']['NoteDetailOut'];
type DecisionOut = components['schemas']['DecisionOut'];

const at = (id: string): string => cellPath(paths.note, { id });
const restore = (id: string): string => cellPath(paths.restore, { id });
/** The registry of the decisions: the page of a note reads it whole, to find the one that decided the note. */
const REGISTRY = (): string => cellPath(paths.decisions);
/** The eight characters of an id the app shows: the LAST eight, as the engine names a note — the first are the same for every id born in one 256 ms. */
const SHORT = 'HPX00005';
/** When the decision of the fixtures was taken, in the words of the language in use — as the page says it. */
const WHEN = (): string => momentInWords(DECISIONS.decisions[0]!.decided_at);

/** A decision that decided the Orione note — accepted by the person from the app, standing — unless said otherwise. */
function onTheNote(more: Partial<DecisionOut> = {}): DecisionOut {
  return { ...DECISIONS.decisions[0]!, op_id: noteId(310), proposal: MARCH.id, ...more };
}

/** The line of the decision that decided the note, under the facts — or nothing, while the page draws none. */
function line(): HTMLElement | null {
  return document.querySelector('article.note .decided');
}

/** The page of a note, handed where it is as the frame hands it: its id. */
function show(id: string): ReturnType<typeof render> {
  return render(NoteDetail, { params: { id } });
}

/** How many times an address was asked. */
function times(server: ReturnType<typeof stubServer>, address: string): number {
  return server.fetch.mock.calls.filter(([asked]) => asked === address).length;
}

/** The note itself: the article the page draws around one note. */
function article(): HTMLElement {
  return document.querySelector('article.note') as HTMLElement;
}

describe('the page of a note', () => {
  afterEach(() => {
    cleanup();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    router.go('/');
    setLang('en');
  });

  it('a proposal accepted has no story: its one version is the note as it waited, with the same words — nothing to bring back', async () => {
    comeIn();
    const accepted: NoteDetailOut = {
      note: MARCH,
      history: [{ version: 1, op_id: noteId(51), note: { ...MARCH, status: 'quarantined' } }],
      superseded_by: null,
    };
    stubServer([[at(MARCH.id), accepted], ...memory()]);
    show(MARCH.id);
    await waitFor(() => expect(article()).not.toBeNull());
    expect(within(article()).getAllByText(MARCH.body).length).toBeGreaterThan(0);
    expect(screen.queryByRole('heading', { name: 'The versions before' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Restore this version' })).toBeNull();
  });

  it('a_note_shows_its_story_and_the_link_to_the_new_one', async () => {
    comeIn();
    const server = stubServer([[restore(FEBRUARY.id), { ok: FEBRUARY.id }], ...memory()]);
    // a write needs the csrf: the way in is read first, as the app does before any page
    await api.start();
    show(FEBRUARY.id);

    // the note that corrected it is a link — to its page
    expect((await screen.findByRole('link', { name: SHORT })).getAttribute('href')).toBe(`/notes/${MARCH.id}`);
    expect(screen.getByText('Corrected by')).toBeTruthy();

    // the story: the version before, with the way to bring it back
    expect(screen.getByRole('heading', { level: 2, name: 'The versions before' })).toBeTruthy();
    expect(screen.getByText('Version 1')).toBeTruthy();
    expect(within(article()).getByText('The Orione project starts in February', { selector: '.version .text' })).toBeTruthy();
    const way = screen.getByRole('button', { name: 'Restore this version' });

    // one click asks first: what will happen is said, and nothing is sent
    await fireEvent.click(way);
    expect(await screen.findByText('Bring back version 1?')).toBeTruthy();
    expect(screen.getByText('The text the note has now becomes a version of its story: it can be brought back from here.')).toBeTruthy();
    expect(times(server, restore(FEBRUARY.id))).toBe(0);

    // the confirmation sends the version, to the path of the document
    await fireEvent.click(screen.getByRole('button', { name: 'Restore' }));
    await waitFor(() => expect(times(server, restore(FEBRUARY.id))).toBe(1));
    const [, sent] = server.fetch.mock.calls.find(([asked]) => asked === restore(FEBRUARY.id)) ?? [];
    expect(sent?.method).toBe('POST');
    expect(sent?.body).toBe(JSON.stringify({ version: 1 }));

    // then the page is loaded again, and says it is back
    await waitFor(() => expect(times(server, at(FEBRUARY.id))).toBe(2));
    expect(await screen.findByText('Version 1 is back.')).toBeTruthy();
    expect(screen.queryByText('Bring back version 1?')).toBeNull();
  });

  it('after a restore the place is kept: the focus lands on the story, and a status that was there before speaks', async () => {
    comeIn();
    const server = stubServer([[restore(FEBRUARY.id), { ok: FEBRUARY.id }], ...memory()]);
    await api.start();
    show(FEBRUARY.id);
    const way = await screen.findByRole('button', { name: 'Restore this version' });

    // the status is in the page before it has anything to say: a reader hears its text change, never its arrival
    const status = screen.getByRole('status');
    expect(status.textContent).toBe('');
    const story = screen.getByRole('heading', { level: 2, name: 'The versions before' });
    expect(document.activeElement).not.toBe(story);

    await fireEvent.click(way);
    await fireEvent.click(await screen.findByRole('button', { name: 'Restore' }));

    // it is the same element whose text changed
    await waitFor(() => expect(status.textContent).toBe('Version 1 is back.'));
    expect(screen.getByRole('status')).toBe(status);
    expect(screen.getAllByRole('status')).toHaveLength(1);
    // the page was loaded again, and the focus is on the story's heading — a target the loading kept
    await waitFor(() => expect(times(server, at(FEBRUARY.id))).toBe(2));
    expect(screen.getByRole('heading', { level: 2, name: 'The versions before' })).toBe(story);
    await waitFor(() => expect(document.activeElement).toBe(story));
  });

  it('the status of a restore speaks once the page is read again — never over the story before, whatever the re-read does', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    let reads = 0;
    const after: NoteDetailOut = {
      ...CORRECTED,
      // the text the note had before becomes a version of its story
      history: [...CORRECTED.history, { version: 2, op_id: noteId(54), note: { ...FEBRUARY, status: 'active', valid_to: null } }],
    };
    const server = stubServer([
      [restore(FEBRUARY.id), { ok: FEBRUARY.id }],
      [
        at(FEBRUARY.id),
        async () => {
          reads += 1;
          if (reads === 1) return CORRECTED;
          await inFlight;
          return after;
        },
      ],
      ...memory(),
    ]);
    await api.start();
    show(FEBRUARY.id);
    const way = await screen.findByRole('button', { name: 'Restore this version' });
    const status = screen.getByRole('status');
    expect(status.textContent).toBe('');

    await fireEvent.click(way);
    await fireEvent.click(await screen.findByRole('button', { name: 'Restore' }));

    // the restore is answered; the page is being read again — and the story before is still the one shown: nothing is said yet
    await waitFor(() => expect(times(server, at(FEBRUARY.id))).toBe(2));
    expect(status.textContent).toBe('');
    expect(within(document.querySelector('article.note') as HTMLElement).getAllByText(/^Version \d+$/)).toHaveLength(1);

    // the page has landed, with the new version: said now
    release();
    await waitFor(() => expect(status.textContent).toBe('Version 1 is back.'));
    expect(within(document.querySelector('article.note') as HTMLElement).getAllByText(/^Version \d+$/)).toHaveLength(2);
    expect(screen.getByRole('status')).toBe(status);
  });

  it('the story is told oldest first, and the note links to those it corrected', async () => {
    comeIn();
    stubServer(memory());
    show(MARCH.id);

    await screen.findByRole('heading', { level: 2, name: 'The versions before' });
    expect(within(article()).getAllByText(/^Version \d+$/).map((it) => it.textContent)).toEqual(['Version 1', 'Version 2']);
    expect(within(article()).getByText('The Orione project starts on March 15', { selector: '.version .text' })).toBeTruthy();
    expect(within(article()).getByText('The Orione project starts in late March', { selector: '.version .text' })).toBeTruthy();
    // and nobody corrected it: no such link
    expect(screen.queryByText('Corrected by')).toBeNull();
    // the note it corrected: February, by ITS last eight characters
    const corrected = screen.getByRole('link', { name: 'HPX00006' });
    expect(corrected.getAttribute('href')).toBe(`/notes/${FEBRUARY.id}`);
    expect(screen.getByText('It corrected')).toBeTruthy();
  });

  it('a note that was decided says by whom and when, under the facts, with the way to the decision', async () => {
    comeIn();
    // the registry has a decision on another note too: the line speaks of this note's alone
    const server = stubServer(memory({ decisions: { decisions: [DECISIONS.decisions[1]!, onTheNote()] } }));
    show(MARCH.id);
    await waitFor(() => expect(line()).not.toBeNull());

    // accepted, by whom, when — in the words of the page —, and the way to the registry
    expect(line()!.textContent).toBe(`Accepted by user@app on ${WHEN()} See the decision`);
    // who decided is a name from the memory: as it came, with its own direction
    const actor = within(line()!).getByText('user@app');
    expect(actor.getAttribute('dir')).toBe('auto');
    expect(within(line()!).getByRole('link', { name: 'See the decision' }).getAttribute('href')).toBe('/decisions');
    // under the facts: the line follows them in the article
    expect(article().querySelector('.facts + .decided')).toBe(line());
    // a decision that stands is said in the ink of the page: it does not fade
    expect(line()!.classList.contains('cancelled')).toBe(false);

    // the registry is read whole — no filter of the server asks for the decisions of one note —, and once for this note
    expect(server.asked).toContain(REGISTRY());
    expect(times(server, REGISTRY())).toBe(1);
  });

  it('a decision that was rejected, or cancelled, says so — and one cancelled fades, as what no longer holds does', async () => {
    comeIn();
    // rejected from the terminal, then cancelled: it stands no more
    stubServer(
      memory({
        decisions: {
          decisions: [onTheNote({ decision: 'reject', actor: 'user@cli', state: 'reverted', reverted_by: noteId(401) })],
        },
      }),
    );
    const cancelled = show(MARCH.id);
    await waitFor(() => expect(line()).not.toBeNull());
    expect(line()!.textContent).toBe(`Rejected by user@cli on ${WHEN()} — cancelled See the decision`);
    expect(line()!.classList.contains('cancelled')).toBe(true);
    cancelled.unmount();

    // rejected, and standing: nothing is said of a cancellation, and the line does not fade
    stubServer(memory({ decisions: { decisions: [onTheNote({ decision: 'reject' })] } }));
    show(MARCH.id);
    await waitFor(() => expect(line()).not.toBeNull());
    expect(line()!.textContent).toBe(`Rejected by user@app on ${WHEN()} See the decision`);
    expect(line()!.classList.contains('cancelled')).toBe(false);
  });

  it('of several decisions on the note, the one that stands is the one said', async () => {
    comeIn();
    stubServer(
      memory({
        decisions: {
          // rejected, then cancelled, then accepted: the acceptance says where the note stands
          decisions: [
            onTheNote({ op_id: noteId(311), decision: 'reject', state: 'reverted', reverted_by: noteId(401) }),
            onTheNote({ op_id: noteId(312), decided_at: '2026-12-06T12:00:00Z' }),
          ],
        },
      }),
    );
    show(MARCH.id);
    await waitFor(() => expect(line()).not.toBeNull());

    expect(line()!.textContent).toBe(`Accepted by user@app on ${momentInWords('2026-12-06T12:00:00Z')} See the decision`);
    expect(line()!.classList.contains('cancelled')).toBe(false);
  });

  it('a word of the engine the page does not know is a decision all the same: said so, in the page’s words', async () => {
    comeIn();
    // a word that is on every object: looked up carelessly, it would be taken for a decision of the page
    stubServer(memory({ decisions: { decisions: [onTheNote({ decision: 'constructor' })] } }));
    show(MARCH.id);
    await waitFor(() => expect(line()).not.toBeNull());

    expect(line()!.textContent).toBe(`Decided by user@app on ${WHEN()} See the decision`);
  });

  it('a note nobody decided has no line — the registry is read all the same', async () => {
    comeIn();
    const server = stubServer(memory());
    show(MARCH.id);
    await screen.findByRole('heading', { level: 2, name: 'The versions before' });

    // the registry answered — the fixtures decide other notes —, and nothing is drawn
    await waitFor(() => expect(times(server, REGISTRY())).toBe(1));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(line()).toBeNull();
    expect(within(article()).queryByRole('link', { name: 'See the decision' })).toBeNull();
  });

  it('when the registry cannot be read the line is not there, and the page works the same', async () => {
    comeIn();
    const server = stubServer([
      [REGISTRY(), refused(500, 'ENGINE', 'the registry could not be read')],
      [restore(MARCH.id), { ok: MARCH.id }],
      ...memory(),
    ]);
    // a write needs the csrf: the way in is read first, as the app does before any page
    await api.start();
    show(MARCH.id);
    await screen.findByRole('heading', { level: 2, name: 'The versions before' });
    await waitFor(() => expect(times(server, REGISTRY())).toBe(1));
    await new Promise((resolve) => setTimeout(resolve, 20));

    // nothing is said of it — no alert —, no line is drawn, and the note is whole
    expect(screen.queryByRole('alert')).toBeNull();
    expect(line()).toBeNull();
    expect(screen.getAllByText(/^Version \d+$/)).toHaveLength(2);

    // and the page works: a restore goes, as on any note
    await fireEvent.click(screen.getAllByRole('button', { name: 'Restore this version' })[0]!);
    await fireEvent.click(await screen.findByRole('button', { name: 'Restore' }));
    expect(await screen.findByText('Version 1 is back.')).toBeTruthy();
    expect(line()).toBeNull();
  });

  it('a silence of the server on the registry is the page’s business: the session stands, and nothing is shown of it', async () => {
    comeIn();
    const server = stubServer([
      [
        REGISTRY(),
        async () => {
          throw new TypeError('Failed to fetch');
        },
      ],
      ...memory(),
    ]);
    show(MARCH.id);
    await screen.findByRole('heading', { level: 2, name: 'The versions before' });
    await waitFor(() => expect(times(server, REGISTRY())).toBe(1));
    // the silence was heard by now — and it is not the session's
    await new Promise((resolve) => setTimeout(resolve, 20));

    expect(session.state).toBe('ready');
    expect(session.error).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(line()).toBeNull();
  });

  it('another note at the same page reads the registry again: the line is the one of the note shown', async () => {
    comeIn();
    const server = stubServer(
      memory({
        decisions: {
          // both the Orione notes were decided: February from the terminal, March from the app
          decisions: [onTheNote(), onTheNote({ op_id: noteId(311), proposal: FEBRUARY.id, actor: 'user@cli' })],
        },
      }),
    );
    router.go(`/notes/${FEBRUARY.id}`);
    render(App);
    await screen.findByText('Corrected by');
    await waitFor(() => expect(line()?.textContent).toContain('Accepted by user@cli'));

    // the way to the note that corrected it is a step inside the same page — and the line follows the note
    await fireEvent.click(screen.getByRole('link', { name: SHORT }));
    expect(window.location.pathname).toBe(`/notes/${MARCH.id}`);
    await waitFor(() => expect(line()?.textContent).toBe(`Accepted by user@app on ${WHEN()} See the decision`));
    // the registry is read again for the other note — it may have moved under the page
    await waitFor(() => expect(times(server, REGISTRY())).toBe(2));
  });

  it('the way to the decision leads to the registry', async () => {
    comeIn();
    stubServer(memory({ decisions: { decisions: [onTheNote()] } }));
    router.go(`/notes/${MARCH.id}`);
    render(App);
    await waitFor(() => expect(line()).not.toBeNull());

    await fireEvent.click(within(line()!).getByRole('link', { name: 'See the decision' }));
    expect(window.location.pathname).toBe('/decisions');
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Decided');
  });

  it('a hostile actor is text in the line, and nothing is born from it', async () => {
    comeIn();
    stubServer(memory({ decisions: { decisions: [onTheNote({ actor: HOSTILE.tag })] } }));
    const { container } = show(MARCH.id);
    await waitFor(() => expect(line()).not.toBeNull());
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => '');

    const actor = within(line()!).getByText(HOSTILE.tag);
    expect(actor.textContent).toBe(HOSTILE.tag);
    expect(actor.getAttribute('dir')).toBe('auto');
    expect(within(line()!).getByRole('link', { name: 'See the decision' }).getAttribute('href')).toBe('/decisions');
    // nothing executes, no element is born from any of it
    expect(alert).not.toHaveBeenCalled();
    expect(container.querySelector('img, [onerror], [src]')).toBeNull();

    alert.mockRestore();
  });

  it('in Italian the line speaks Italian, with no reload', async () => {
    comeIn();
    stubServer(memory({ decisions: { decisions: [onTheNote()] } }));
    show(MARCH.id);
    await waitFor(() => expect(line()).not.toBeNull());

    setLang('it');
    await tick();

    expect(line()!.textContent).toBe(`Accettata da user@app il ${WHEN()} Vedi la decisione`);
    expect(within(line()!).getByRole('link', { name: 'Vedi la decisione' }).getAttribute('href')).toBe('/decisions');
  });

  it('another note at the same page is read again: the id decides', async () => {
    comeIn();
    const server = stubServer(memory());
    router.go(`/notes/${FEBRUARY.id}`);
    render(App);

    // the way to the note that corrected it is a step inside the same page
    await fireEvent.click(await screen.findByRole('link', { name: SHORT }));
    expect(window.location.pathname).toBe(`/notes/${MARCH.id}`);
    // the page before stays until the other note is read
    expect(await screen.findByRole('heading', { level: 2, name: 'The Orione project starts in March' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'The versions before' })).toBeTruthy();
    expect(screen.queryByText('Corrected by')).toBeNull();
    expect(server.asked).toContain(at(MARCH.id));
  });

  it('a restore the server refuses is said beside the version, and the way comes back', async () => {
    comeIn();
    const server = stubServer([[restore(MARCH.id), refusal('purged')], ...memory()]);
    await api.start();
    show(MARCH.id);

    const ways = await screen.findAllByRole('button', { name: 'Restore this version' });
    await fireEvent.click(ways[1]!);
    await fireEvent.click(await screen.findByRole('button', { name: 'Restore' }));

    // the engine's words, as they are: English, an alert, beside the version asked for
    const said = await screen.findByRole('alert');
    expect(said.textContent).toBe(REFUSALS.purged.message);
    expect(said.getAttribute('lang')).toBe('en');
    const version = said.closest('li') as HTMLElement;
    expect(within(version).getByText('Version 2')).toBeTruthy();
    // the question is gone, the way is back, and the page was not loaded again
    expect(screen.queryByText('Bring back version 2?')).toBeNull();
    expect((within(version).getByRole('button', { name: 'Restore this version' }) as HTMLButtonElement).disabled).toBe(false);
    expect(times(server, at(MARCH.id))).toBe(1);
  });

  it('to cancel the question asks nothing, and the focus goes back to the way', async () => {
    comeIn();
    const server = stubServer(memory());
    show(MARCH.id);

    await screen.findAllByRole('button', { name: 'Restore this version' });
    const ways = () => screen.getAllByRole('button', { name: 'Restore this version' });
    await fireEvent.click(ways()[1]!);
    expect(await screen.findByText('Bring back version 2?')).toBeTruthy();

    // Escape, or the way to cancel: no restore is sent
    await fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    expect(screen.queryByText('Bring back version 2?')).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(ways()[1]));
    await fireEvent.click(ways()[0]!);
    await fireEvent.click(await screen.findByRole('button', { name: 'Cancel' }));
    expect(screen.queryByText('Bring back version 1?')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();

    expect(server.fetch.mock.calls.some(([asked]) => asked === restore(MARCH.id))).toBe(false);
  });

  it('while a restore is in flight its way waits', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    stubServer([
      [
        restore(MARCH.id),
        async () => {
          await inFlight;
          return { ok: MARCH.id };
        },
      ],
      ...memory(),
    ]);
    await api.start();
    show(MARCH.id);

    await fireEvent.click((await screen.findAllByRole('button', { name: 'Restore this version' }))[0]!);
    await fireEvent.click(await screen.findByRole('button', { name: 'Restore' }));
    const confirming = screen.getByRole('button', { name: 'Restore' }) as HTMLButtonElement;
    expect(confirming.disabled).toBe(true);
    expect(confirming.getAttribute('aria-busy')).toBe('true');

    release();
    expect(await screen.findByText('Version 1 is back.')).toBeTruthy();
  });

  it('a note that no longer holds is faded and says since when; one that holds is not', async () => {
    comeIn();
    stubServer(memory());
    const first = show(FEBRUARY.id);

    await screen.findByText('Corrected by');
    expect(article().classList.contains('faded')).toBe(true);
    expect(screen.getByText('No longer valid since November 16, 2026')).toBeTruthy();
    // and it says what it is: no longer in force
    expect(screen.getByText('Superseded')).toBeTruthy();
    first.unmount();

    show(MARCH.id);
    await screen.findByRole('heading', { level: 2, name: 'The versions before' });
    expect(article().classList.contains('faded')).toBe(false);
    expect(screen.queryByText(/No longer valid/)).toBeNull();
    expect(screen.queryByText('Superseded')).toBeNull();
  });

  it('a quarantined or deleted note says its status', async () => {
    comeIn();
    const quarantined: NoteDetailOut = {
      ...STORY,
      note: { ...STORY.note, status: 'quarantined' },
      history: [],
    };
    stubServer([[at(MARCH.id), quarantined], ...memory()]);
    const first = show(MARCH.id);

    expect(await screen.findByText('In the Queue: not decided yet')).toBeTruthy();
    expect(screen.queryByText('Deleted')).toBeNull();
    first.unmount();

    stubServer([[at(MARCH.id), { ...quarantined, note: { ...quarantined.note, status: 'deleted' } }], ...memory()]);
    show(MARCH.id);
    expect(await screen.findByText('Deleted')).toBeTruthy();
    expect(screen.queryByText('In the Queue: not decided yet')).toBeNull();
  });

  it('a status the page does not know is shown as the engine spells it — and a word every object has is no status of the page', async () => {
    comeIn();
    // a word that is on every object: looked up carelessly, it would be taken for a status of the page
    const odd: NoteDetailOut = { ...STORY, note: { ...STORY.note, status: 'constructor' }, history: [] };
    stubServer([[at(MARCH.id), odd], ...memory()]);
    show(MARCH.id);

    // the word as it is, in English, and the page whole
    const said = await screen.findByText('constructor');
    expect(said.getAttribute('lang')).toBe('en');
    expect(said.classList.contains('status')).toBe(true);
    expect(document.querySelector('article.note')).toBeTruthy();
  });

  it('a note that is not there is a state, not an empty page', async () => {
    comeIn();
    stubServer([[at(noteId(99)), refusal('noNote')], ...memory()]);
    show(noteId(99));

    expect(await screen.findByRole('heading', { level: 2, name: 'There is no note here' })).toBeTruthy();
    // the server's words, as they are
    const said = screen.getByText(REFUSALS.noNote.message);
    expect(said.closest('[lang="en"]')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'All the notes' }).getAttribute('href')).toBe('/notes');
    // and nothing of a note is drawn around it
    expect(document.querySelector('article.note')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Restore this version' })).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('a read that fails for another reason says so', async () => {
    comeIn();
    stubServer([[at(MARCH.id), refused(500, 'ENGINE', 'the engine could not read the note')], ...memory()]);
    show(MARCH.id);

    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The note could not be read.');
    expect(within(said).getByText('the engine could not read the note').closest('[lang="en"]')).toBeTruthy();
    expect(document.querySelector('article.note')).toBeNull();
  });

  it('a_failed_read_offers_try_again', async () => {
    comeIn();
    stubServer([[at(MARCH.id), () => refused(500, 'ENGINE', 'the engine could not read the note')], ...memory()]);
    show(MARCH.id);

    // the alert alone: the page's words, the server's in English —, and the way out in it
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The note could not be read.');
    expect(within(said).getByText('the engine could not read the note').closest('[lang="en"]')).toBeTruthy();
    expect(within(said).getByRole('button', { name: 'Try again' }).getAttribute('type')).toBe('button');
    expect(screen.getAllByRole('alert')).toEqual([said]);
    expect(document.querySelector('article.note')).toBeNull();
    // a note that is not there is a state, not a failure: its way is the one to the notes
    expect(screen.queryByText('There is no note here')).toBeNull();
  });

  it('try_again_asks_the_same_addresses_and_the_focus_goes_to_the_heading', async () => {
    comeIn();
    let readings = 0;
    const server = stubServer([
      // fails once, then answers
      [at(MARCH.id), () => (++readings === 1 ? refused(500, 'ENGINE', 'the engine could not read the note') : STORY)],
      ...memory(),
    ]);
    show(MARCH.id);
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The note could not be read.');

    // the focus reaches the way out, and presses it
    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    // the same address, once more, and nothing else — the registry is no part of «Try again»: the note is; the answer lands: the alert goes, the note is there
    expect(await screen.findByRole('heading', { level: 2, name: 'The versions before' })).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(server.asked).toEqual([at(MARCH.id), REGISTRY(), at(MARCH.id)]);
    // and the focus went to the title of the page
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
  });

  it('«Try again» that is answered 404 lands the focus on the title too: a note that is not there takes the alert’s place', async () => {
    comeIn();
    let readings = 0;
    stubServer([
      // fails once, then the note is not there any more
      [at(MARCH.id), () => (++readings === 1 ? refused(500, 'ENGINE', 'the engine could not read the note') : refusal('noNote'))],
      ...memory(),
    ]);
    show(MARCH.id);
    const said = await screen.findByRole('alert');

    // the focus reaches the way out, and presses it
    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    // the alert goes with the note that is not there — a state, not a failure —: its words are shown, and the focus went to the title of the page
    expect(await screen.findByRole('heading', { level: 2, name: 'There is no note here' })).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));
  });

  it('a_failed_re_read_after_a_write_keeps_the_rows_and_the_place', async () => {
    comeIn();
    let reads = 0;
    const server = stubServer([
      [restore(FEBRUARY.id), { ok: FEBRUARY.id }],
      // the first read answers; the one after the restore fails
      [
        at(FEBRUARY.id),
        () => {
          reads += 1;
          return reads === 1 ? CORRECTED : refused(500, 'ENGINE', 'the engine could not read the note');
        },
      ],
      ...memory(),
    ]);
    await api.start();
    show(FEBRUARY.id);
    const way = await screen.findByRole('button', { name: 'Restore this version' });
    // the status is in the page before it has anything to say; the article and the story's heading are there to stay
    const status = screen.getByRole('status');
    const story = screen.getByRole('heading', { level: 2, name: 'The versions before' });
    const note = article();
    expect(status.textContent).toBe('');

    await fireEvent.click(way);
    await fireEvent.click(await screen.findByRole('button', { name: 'Restore' }));

    // the restore is written, and the reading that follows fails: said by the alert — over the article, which stays —
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The note could not be read.');
    expect(within(said).getByText('the engine could not read the note').closest('[lang="en"]')).toBeTruthy();
    expect(within(said).getByRole('button', { name: 'Try again' })).toBeTruthy();
    expect(article()).toBe(note);
    expect(times(server, restore(FEBRUARY.id))).toBe(1);
    expect(times(server, at(FEBRUARY.id))).toBe(2);
    // …and the status still says what came back — the write happened —, and the focus went to the story's heading, as on success
    await waitFor(() => expect(status.textContent).toBe('Version 1 is back.'));
    expect(screen.getByRole('status')).toBe(status);
    expect(screen.getByRole('heading', { level: 2, name: 'The versions before' })).toBe(story);
    await waitFor(() => expect(document.activeElement).toBe(story));
  });

  it('a failed read that follows another note shows the alert alone: the note before answered another address', async () => {
    comeIn();
    stubServer([[at(MARCH.id), () => refused(500, 'ENGINE', 'the engine could not read the note')], ...memory()]);
    router.go(`/notes/${FEBRUARY.id}`);
    render(App);
    await screen.findByText('Corrected by');

    // the way to the note that corrected it is a step inside the same page: that note cannot be read
    await fireEvent.click(screen.getByRole('link', { name: SHORT }));
    expect(window.location.pathname).toBe(`/notes/${MARCH.id}`);
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The note could not be read.');
    // the note before is not held under the alert: it was another note's page
    expect(document.querySelector('article.note')).toBeNull();
    expect(screen.queryByText('Corrected by')).toBeNull();
  });

  it('«Try again» pressed with the focus elsewhere leaves it there: the alert says nothing to the page', async () => {
    comeIn();
    let reads = 0;
    const server = stubServer([
      [restore(FEBRUARY.id), { ok: FEBRUARY.id }],
      // the first read answers; the one after the restore fails; the one «Try again» asks answers
      [
        at(FEBRUARY.id),
        () => {
          reads += 1;
          return reads === 2 ? refused(500, 'ENGINE', 'the engine could not read the note') : CORRECTED;
        },
      ],
      ...memory(),
    ]);
    await api.start();
    show(FEBRUARY.id);
    const story = await screen.findByRole('heading', { level: 2, name: 'The versions before' });

    await fireEvent.click(screen.getByRole('button', { name: 'Restore this version' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Restore' }));
    const said = await screen.findByRole('alert');
    // the reading that follows the restore fails — and the story's heading took the focus, as on success
    await waitFor(() => expect(document.activeElement).toBe(story));

    // «Try again» is pressed without the focus coming to it: the reading lands, the alert goes — and the focus stays on the story
    await fireEvent.click(within(said).getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(times(server, at(FEBRUARY.id))).toBe(3);
    expect(document.activeElement).toBe(story);
  });

  it('the note says what it is: its text as it was written, its type, how sure, who wrote it, when it holds, and its tags', async () => {
    comeIn();
    stubServer(memory());
    show(FEBRUARY.id);
    await screen.findByText('Corrected by');

    /** The value the page gives to a fact of the note. */
    const fact = (name: string): string => within(article()).getByText(name, { selector: 'dt' }).nextElementSibling?.textContent ?? '';
    expect(fact('Type')).toBe('Fact');
    expect(fact('Confidence')).toBe('stated');
    // how sure: the confidence in the words of the page — the engine's own word, in English, and no language said over it
    expect(within(article()).getByText('stated').closest('[dir="auto"]')).toBeTruthy();
    expect(within(article()).getByText('stated').getAttribute('lang')).toBeNull();
    expect(fact('Source')).toBe('user');
    // a day stays a day; an instant is said in words too, and keeps the instant on the element
    expect(fact('Valid until')).toBe('November 15, 2026');
    expect(within(article()).queryByText('Valid from', { selector: 'dt' })).toBeNull();
    expect(within(article()).getByText('Born', { selector: 'dt' }).nextElementSibling?.querySelector('time')?.getAttribute('datetime')).toBe(
      '2026-11-30T09:41:02Z',
    );
    expect(fact('Born')).toMatch(/2026/);
    // the text keeps its lines and is not cut: the whole of it is this page's
    const text = within(article()).getByText(FEBRUARY.body, { selector: ':scope > .text' });
    expect(text.classList.contains('cut')).toBe(false);
    expect(within(article()).getByText('orione', { selector: 'li' }).getAttribute('dir')).toBe('auto');
  });

  it('how sure the note is follows the language — «Confidenza: dedotta» — and a confidence the app does not know is the engine’s word, in English', async () => {
    /** The note that corrected the Orione note, with a confidence of its own. */
    const sureOf = (confidence: string): NoteDetailOut => ({ ...CORRECTED, note: { ...CORRECTED.note, confidence } });
    /** What the page says of how sure the note is: the name of the fact, and its value. */
    const said = (): string[] => {
      const shown = article().querySelector('dd.confidence');
      return [shown?.previousElementSibling?.textContent ?? '', shown?.textContent ?? ''];
    };
    /** The value alone. */
    const value = (): Element => article().querySelector('dd.confidence')!;

    // deduced by an assistant: the engine's own word, in English — and no language said over it
    comeIn();
    stubServer(memory({}, [at(FEBRUARY.id), sureOf('inferred')]));
    show(FEBRUARY.id);
    await screen.findByText('Corrected by');
    expect(said()).toEqual(['Confidence', 'inferred']);
    // a word the app knows is the page's own: no language is said over it
    expect(value().getAttribute('lang')).toBeNull();

    // the same note, in Italian: the engine's word says what it means
    setLang('it');
    await tick();
    expect(said()).toEqual(['Confidenza', 'dedotta']);
    expect(value().getAttribute('lang')).toBeNull();
    cleanup();
    setLang('en');

    // a free string from the server: as it came, in English — on its own side, whatever the language
    stubServer(memory({}, [at(FEBRUARY.id), sureOf('guessed')]));
    show(FEBRUARY.id);
    await screen.findByText('Corrected by');
    expect(said()).toEqual(['Confidence', 'guessed']);
    expect(value().matches('[lang="en"][dir="auto"]')).toBe(true);
    setLang('it');
    await tick();
    expect(said()).toEqual(['Confidenza', 'guessed']);
    expect(value().matches('[lang="en"][dir="auto"]')).toBe(true);
  });

  it('who wrote the note follows the language — «Fonte: persona» — and an identity, or a word the app does not know, is as it came, in English', async () => {
    /** The note that corrected the Orione note, with a source of its own. */
    const writtenBy = (source: string): NoteDetailOut => ({ ...CORRECTED, note: { ...CORRECTED.note, source } });
    /** What the page says of who wrote the note: the name of the fact, and its value. */
    const said = (): string[] => {
      const shown = article().querySelector('dd.source');
      return [shown?.previousElementSibling?.textContent ?? '', shown?.textContent ?? ''];
    };
    /** The value alone. */
    const value = (): Element => article().querySelector('dd.source')!;
    /** The note shown with a source of its own, read to its end. */
    const shownWith = async (source: string): Promise<void> => {
      stubServer(memory({}, [at(FEBRUARY.id), writtenBy(source)]));
      show(FEBRUARY.id);
      await screen.findByText('Corrected by');
    };

    // said by a person: the engine's own word, in English — and no language said over it
    comeIn();
    await shownWith('user');
    expect(said()).toEqual(['Source', 'user']);
    // a word the app knows is the page's own: no language is said over it
    expect(value().getAttribute('lang')).toBeNull();

    // the same note, in Italian: the engine's word says what it means
    setLang('it');
    await tick();
    expect(said()).toEqual(['Fonte', 'persona']);
    expect(value().getAttribute('lang')).toBeNull();
    cleanup();
    setLang('en');

    // from the terminal: the other word the engine names
    await shownWith('cli');
    expect(said()).toEqual(['Source', 'cli']);
    expect(value().getAttribute('lang')).toBeNull();
    setLang('it');
    await tick();
    expect(said()).toEqual(['Fonte', 'terminale']);
    cleanup();
    setLang('en');

    // an identity — a label, a name and not a word: as it came, on its own side, whatever the language
    await shownWith('mcp:prova');
    expect(said()).toEqual(['Source', 'mcp:prova']);
    expect(value().matches('[lang="en"][dir="auto"]')).toBe(true);
    setLang('it');
    await tick();
    expect(said()).toEqual(['Fonte', 'mcp:prova']);
    expect(value().matches('[lang="en"][dir="auto"]')).toBe(true);
    cleanup();
    setLang('en');

    // a bare word the table does not have: as it came too
    await shownWith('test');
    expect(said()).toEqual(['Source', 'test']);
    expect(value().matches('[lang="en"][dir="auto"]')).toBe(true);
  });

  it('hostile_text_is_text_in_the_note_page', async () => {
    comeIn();
    const hostile: NoteDetailOut = {
      ...STORY,
      note: {
        ...STORY.note,
        title: HOSTILE.tag,
        body: `${HOSTILE.braces}\n${HOSTILE.rtl}`,
        tags: [HOSTILE.tag, HOSTILE.braces],
        type: HOSTILE.rtl,
        source: HOSTILE.braces,
      },
      history: [{ version: 1, op_id: noteId(61), note: { ...STORY.history[0]!.note, title: HOSTILE.braces, body: HOSTILE.long } }],
    };
    stubServer([[at(MARCH.id), hostile], ...memory()]);
    const { container } = show(MARCH.id);
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => '');

    // the note's name, its text, its tags, its type and its source: as they are
    expect((await screen.findByRole('heading', { level: 2, name: HOSTILE.tag })).textContent).toBe(HOSTILE.tag);
    const note = article();
    // the note's own text — not a version's — keeps its lines
    expect(note.querySelector(':scope > .text')?.textContent).toBe(`${HOSTILE.braces}\n${HOSTILE.rtl}`);
    expect(within(note).getByText(HOSTILE.braces, { selector: 'dd' })).toBeTruthy();
    // and the story's: the version's text of ten thousand characters, kept whole
    expect(within(note).getByText(HOSTILE.long)).toBeTruthy();

    // nothing executes, no element is born from any of it, and the page is whole
    expect(alert).not.toHaveBeenCalled();
    expect(document.querySelector('img')).toBeNull();
    expect(container.querySelector('[onerror], [src]')).toBeNull();
    for (const link of container.querySelectorAll('[href]')) {
      expect(link.getAttribute('href')?.startsWith('/')).toBe(true);
    }
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Note');
    expect(within(note).getByRole('button', { name: 'Restore this version' })).toBeTruthy();
    // every name from the memory carries dir="auto"
    for (const selector of ['.name', '.text', '.tags li', '.type', '.source', '.version .title']) {
      expect(note.querySelector(selector)?.getAttribute('dir'), selector).toBe('auto');
    }
    alert.mockRestore();
  });
});
