// SPDX-License-Identifier: Apache-2.0

// Decisions, as a person meets them, through the frame — the filters live
// in the address, and only the frame hands the page what the address
// says — and through the one fake server: the registry says who decided
// what, when and why, and whether it still stands; one cancellation asks
// its reason first and sends it, and a refusal is said beside the
// decision; the bulk cancellation is a preview first — the confirm is not
// even in the page before the preview answered, and a form that changed
// takes it away — then the second click runs it, signed
// `user@bulk-revert`, and the report and the list follow; an empty
// registry says so; the hostile text of the review is text. A cancelled
// decision says which operation cancelled it. A read that fails offers
// «Try again»: the same address, the focus to the title of the page — and
// after a cancellation the rows stay under the alert.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { api } from '../api/client';
import { cellPath } from '../api/cell';
import { paths, withQuery, type TypedPath } from '../api/paths';
import { DECISIONS, HOSTILE, noteId } from '../lib/fixtures';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { comeIn, memory, refused, REFUSALS, refusal, stubServer } from '../test/server';

/** The registry, one cancellation and the bulk one: addresses of the memory, built as the app builds them — once the session is in. */
const REGISTRY = (): TypedPath<typeof paths.decisions> => cellPath(paths.decisions);
const ONE = (): TypedPath<typeof paths.revertOne> => cellPath(paths.revertOne, { op: noteId(301) });
const MANY = (): TypedPath<typeof paths.revertMany> => cellPath(paths.revertMany);

/** The rows of the registry. */
function rows(): HTMLElement[] {
  return within(screen.getByRole('list', { name: 'The decisions' })).getAllByRole('listitem');
}

/** How many times an address was asked. */
function times(server: ReturnType<typeof stubServer>, address: string): number {
  return server.fetch.mock.calls.filter(([asked]) => asked === address).length;
}

/** The body of the last write to an address, read as the server reads it. */
function sent(server: ReturnType<typeof stubServer>, address: string): unknown {
  const [, init] = server.fetch.mock.calls.filter(([asked]) => asked === address).at(-1) ?? [];
  return typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
}

/** The last eight characters of an id the app shows: the engine's way — the first are the same for every id born together. */
const short = (n: number): string => `HPX${n.toString(16).toUpperCase().padStart(5, '0')}`;

/**
 * The status of the registry's page — the one that tells what a
 * cancellation did —, told apart from the bulk's: the one outside the
 * bulk's region. (Two statuses live on this page: a cancellation's and the
 * bulk's, each in its part.)
 */
function told(): HTMLElement {
  const bulk = screen.getByRole('region', { name: 'Cancel many decisions' });
  const outside = screen.getAllByRole('status').filter((it) => !bulk.contains(it));
  expect(outside).toHaveLength(1);
  return outside[0] as HTMLElement;
}

/** The conflicts the page names, in the bulk's region: the strings the server sent. */
function named(): (string | null)[] {
  const bulk = screen.getByRole('region', { name: 'Cancel many decisions' });
  return [...bulk.querySelectorAll<HTMLElement>('.conflicts li')].map((it) => it.textContent);
}

/** What a bulk revert answers: a preview, or the real one. */
function report(dryRun: boolean, reverted: number, conflicts: string[] = [], purged = 0) {
  return { dry_run: dryRun, reverted, conflicts, purged };
}

describe('Decisions', () => {
  afterEach(() => {
    cleanup();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    router.go('/');
  });

  it('the Decisions are the second tab of their entry: the Queue is the first, and the rail keeps one entry for the two', async () => {
    comeIn();
    stubServer(memory());
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    // the control is the Decisions' — «To decide» and «Decided» —, with this page in view; and no tab of a reader, which is a panel of the page one is on
    const tabs = screen.getByRole('navigation', { name: 'To decide or decided' });
    expect(within(tabs).queryByRole('tab')).toBeNull();
    expect(within(tabs).getByRole('link', { name: 'To decide' }).getAttribute('aria-current')).toBeNull();
    expect(within(tabs).getByRole('link', { name: 'Decided' }).getAttribute('aria-current')).toBe('page');
    // and the rail has one entry for the two — «Decisions», in view here — and none of their own: neither «Decided» nor «Queue»
    const rail = screen.getByRole('navigation', { name: 'Sections' });
    expect(within(rail).queryByRole('link', { name: 'Decided' })).toBeNull();
    expect(within(rail).queryByRole('link', { name: 'Queue' })).toBeNull();
    expect(within(rail).getByRole('link', { name: 'Decisions' }).getAttribute('aria-current')).toBe('page');
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Decided');

    // the first tab leads to the Queue — its own page, titled «To decide»
    await fireEvent.click(within(tabs).getByRole('link', { name: 'To decide' }));
    expect(window.location.pathname).toBe('/queue');
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('To decide');
  });

  it('the registry says who decided, when, what and why — and whether it still stands', async () => {
    comeIn();
    stubServer(memory());
    router.go('/decisions');
    render(App);

    await screen.findByRole('list', { name: 'The decisions' });
    const [mine, terminal, automatic] = rows();
    // the person, from the app: accepted, and said why
    expect(within(mine!).getByText('user@app', { selector: '.actor' }).getAttribute('dir')).toBe('auto');
    expect(within(mine!).getByText('Accepted')).toBeTruthy();
    expect(within(mine!).getByText('Gaia said so')).toBeTruthy();
    expect(within(mine!).getByRole('button', { name: 'Cancel this decision' })).toBeTruthy();
    expect(within(mine!).queryByText('Cancelled')).toBeNull();
    // the note decided is named by its title, a link to it; a note the server could not name is its id, the last eight characters
    expect(within(mine!).getByRole('link', { name: 'Gaia prefers green tea' }).getAttribute('href')).toBe(`/notes/${noteId(104)}`);
    expect(within(terminal!).getByRole('link', { name: `proposal ${short(105)}` }).getAttribute('href')).toBe(`/notes/${noteId(105)}`);
    expect(within(mine!).queryByText(/in place of/)).toBeNull();
    // from the terminal: rejected, then cancelled — it stands no more, and cannot be cancelled again
    expect(within(terminal!).getByText('user@cli', { selector: '.actor' })).toBeTruthy();
    expect(within(terminal!).getByText('Rejected')).toBeTruthy();
    expect(within(terminal!).getByText('Cancelled')).toBeTruthy();
    expect(within(terminal!).queryByRole('button')).toBeNull();
    // what it would have corrected is said as what it was — not as what the rejection put in place
    expect(within(terminal!).getByText('a correction of')).toBeTruthy();
    expect(within(terminal!).getByRole('link', { name: short(6) }).getAttribute('href')).toBe(`/notes/${noteId(6)}`);
    // an automatic one
    expect(within(automatic!).getByText('reviewer:local', { selector: '.actor' })).toBeTruthy();
    expect(within(automatic!).getByText('Accepted')).toBeTruthy();

    // when: in words, in the language of the app, with the instant kept on the element
    const when = within(mine!).getByText('Decided', { selector: 'dt' }).nextElementSibling?.querySelector('time');
    expect(when?.getAttribute('datetime')).toBe(DECISIONS.decisions[0]!.decided_at);
    expect(when?.textContent).toMatch(/December 4, 2026/);
  });

  it('the_decisions_filters_live_in_the_address', async () => {
    comeIn();
    const server = stubServer(memory());
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });
    const entries = window.history.length;

    // written in place — the history does not grow — and asked
    await fireEvent.input(screen.getByRole('searchbox', { name: 'Decided by' }), { target: { value: 'reviewer:' } });
    await fireEvent.submit(screen.getByRole('searchbox', { name: 'Decided by' }).closest('form')!);
    expect(window.location.search).toBe('?actor=reviewer%3A');
    await fireEvent.change(screen.getByLabelText('From'), { target: { value: '2026-12-04' } });
    await fireEvent.change(screen.getByLabelText('Until'), { target: { value: '2026-12-05' } });
    expect(window.location.search).toBe('?actor=reviewer%3A&since=2026-12-04&until=2026-12-05');
    await waitFor(() =>
      expect(server.asked.at(-1)).toBe(
        withQuery(REGISTRY(), { actor: 'reviewer:', since: '2026-12-04', until: '2026-12-05' }),
      ),
    );
    expect(window.history.length).toBe(entries);

    // an address that says it: the fields show it
    router.go('/decisions?actor=user%40cli&since=2026-12-01');
    expect(await screen.findByRole('searchbox', { name: 'Decided by' })).toBeTruthy();
    expect((screen.getByRole('searchbox', { name: 'Decided by' }) as HTMLInputElement).value).toBe('user@cli');
    expect((screen.getByLabelText('From') as HTMLInputElement).value).toBe('2026-12-01');
    expect((screen.getByLabelText('Until') as HTMLInputElement).value).toBe('');
    await waitFor(() => expect(server.asked.at(-1)).toBe(withQuery(REGISTRY(), { actor: 'user@cli', since: '2026-12-01' })));
  });

  it('the actor is asked trimmed, and shown as it was typed: a space stays in the field', async () => {
    comeIn();
    const server = stubServer(memory());
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    const actor = screen.getByRole('searchbox', { name: 'Decided by' }) as HTMLInputElement;
    await fireEvent.input(actor, { target: { value: ' reviewer: ' } });
    await fireEvent.submit(actor.closest('form')!);
    expect(window.location.search).toBe('?actor=+reviewer%3A+');
    expect(actor.value).toBe(' reviewer: ');
    await waitFor(() => expect(server.asked.at(-1)).toBe(withQuery(REGISTRY(), { actor: 'reviewer:' })));
  });

  it('a_cancelled_decision_asks_its_reason', async () => {
    comeIn();
    const server = stubServer([[ONE(), { decision: noteId(301), outcome: 'reverted', proposal: noteId(104) }], ...memory()]);
    // a write needs the csrf: the way in is read first, as the app does before any page
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    // it asks first, and nothing is sent
    await fireEvent.click(within(rows()[0]!).getByRole('button', { name: 'Cancel this decision' }));
    const reason = within(rows()[0]!).getByRole('textbox', { name: 'The reason' }) as HTMLInputElement;
    expect(await within(rows()[0]!).findByText('Why do you cancel it? The reason stays with the story.')).toBeTruthy();
    expect(times(server, ONE())).toBe(0);

    // the server takes the reason as a key: here it is asked for, and a blank one is none
    const way = within(rows()[0]!).getByRole('button', { name: 'Cancel it' }) as HTMLButtonElement;
    expect(way.disabled).toBe(true);
    await fireEvent.input(reason, { target: { value: '   ' } });
    expect(way.disabled).toBe(true);
    await fireEvent.input(reason, { target: { value: 'a change of mind' } });
    expect(way.disabled).toBe(false);

    // the person's act: the POST, to the path of the document, with the reason
    await fireEvent.click(way);
    await waitFor(() => expect(times(server, ONE())).toBe(1));
    expect(server.fetch.mock.calls.find(([asked]) => asked === ONE())?.[1]?.method).toBe('POST');
    expect(sent(server, ONE())).toEqual({ reason: 'a change of mind' });

    // and the registry is read again; the question is closed
    await waitFor(() => expect(times(server, REGISTRY())).toBe(2));
    await waitFor(() => expect(screen.queryByRole('textbox', { name: 'The reason' })).toBeNull());
  });

  it('a refused cancellation is said beside the decision, and keeps the question and the reason typed — the way comes back', async () => {
    comeIn();
    const server = stubServer([[ONE(), refusal('reverted')], ...memory()]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    await fireEvent.click(within(rows()[0]!).getByRole('button', { name: 'Cancel this decision' }));
    const reason = within(rows()[0]!).getByRole('textbox', { name: 'The reason' }) as HTMLInputElement;
    await fireEvent.input(reason, { target: { value: 'again' } });
    await fireEvent.click(within(rows()[0]!).getByRole('button', { name: 'Cancel it' }));

    // the engine's words, as they are: English, an alert, on the decision acted on
    const said = await within(rows()[0]!).findByRole('alert');
    expect(said.textContent).toBe(REFUSALS.reverted.message);
    expect(said.getAttribute('lang')).toBe('en');
    expect(within(rows()[1]!).queryByRole('alert')).toBeNull();

    // the question stays, with the reason typed — as the Queue keeps a text — and its way is back
    expect(within(rows()[0]!).getByRole('textbox', { name: 'The reason' })).toBe(reason);
    expect(reason.value).toBe('again');
    // its way comes back — once the registry has been read again: until then it waits
    const again = within(rows()[0]!).getByRole('button', { name: 'Cancel it' }) as HTMLButtonElement;
    await waitFor(() => expect(again.disabled).toBe(false));
    expect(again.getAttribute('aria-busy')).toBe('false');
    // nothing was cancelled: nothing is said
    expect(told().textContent).toBe('');
    // and the registry is read again all the same: a refusal says it moved under the page
    await waitFor(() => expect(times(server, REGISTRY())).toBe(2));
  });

  it('after a cancellation the focus goes to the row, and a status that was there before speaks', async () => {
    comeIn();
    // the registry as the server will answer it once the decision is cancelled
    let registry = DECISIONS.decisions;
    const server = stubServer([
      [ONE(), { decision: noteId(301), outcome: 'reverted', proposal: noteId(104) }],
      [REGISTRY(), () => ({ decisions: registry })],
      ...memory(),
    ]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    // the status is in the page before it has anything to say
    const status = told();
    expect(status.textContent).toBe('');
    const row = rows()[0]!;
    registry = registry.map((decision) =>
      decision.op_id === noteId(301) ? { ...decision, state: 'reverted', reverted_by: noteId(402) } : decision,
    );

    await fireEvent.click(within(row).getByRole('button', { name: 'Cancel this decision' }));
    await fireEvent.input(within(row).getByRole('textbox', { name: 'The reason' }), { target: { value: 'a change of mind' } });
    await fireEvent.click(within(row).getByRole('button', { name: 'Cancel it' }));

    // what the server did is said: the same element whose text changed
    await waitFor(() => expect(status.textContent).toBe('The decision is cancelled: its proposal is back in To decide.'));
    expect(told()).toBe(status);
    // the row stays — cancelled now — and takes the focus: the way that had it is gone with the question
    await waitFor(() => expect(times(server, REGISTRY())).toBe(2));
    expect(await within(row).findByText('Cancelled')).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(row));
  });

  it('while one cancellation is in flight the other ways stay open, and its end closes no other question', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    const server = stubServer([
      [
        ONE(),
        async () => {
          await inFlight;
          return { decision: noteId(301), outcome: 'reverted', proposal: noteId(104) };
        },
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    // the first: its way waits while it is written
    await fireEvent.click(within(rows()[0]!).getByRole('button', { name: 'Cancel this decision' }));
    await fireEvent.input(within(rows()[0]!).getByRole('textbox', { name: 'The reason' }), { target: { value: 'first' } });
    await fireEvent.click(within(rows()[0]!).getByRole('button', { name: 'Cancel it' }));
    const waiting = within(rows()[0]!).getByRole('button', { name: 'Cancel it' }) as HTMLButtonElement;
    expect(waiting.disabled).toBe(true);
    expect(waiting.getAttribute('aria-busy')).toBe('true');

    // another decision's way stays open meanwhile, and its question takes the field
    const other = within(rows()[2]!).getByRole('button', { name: 'Cancel this decision' }) as HTMLButtonElement;
    expect(other.disabled).toBe(false);
    await fireEvent.click(other);
    const second = within(rows()[2]!).getByRole('textbox', { name: 'The reason' }) as HTMLInputElement;
    await fireEvent.input(second, { target: { value: 'second' } });

    // the first ends well: the second question is still open, with its words, and keeps the focus
    release();
    await waitFor(() => expect(times(server, REGISTRY())).toBe(2));
    expect(within(rows()[2]!).getByRole('textbox', { name: 'The reason' })).toBe(second);
    expect(second.value).toBe('second');
    expect(document.activeElement).toBe(second);
    expect(within(rows()[0]!).queryByRole('textbox')).toBeNull();
  });

  it('the status of a cancellation is cleared when the registry is asked again', async () => {
    comeIn();
    const server = stubServer([[ONE(), { decision: noteId(301), outcome: 'reverted', proposal: noteId(104) }], ...memory()]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    await fireEvent.click(within(rows()[0]!).getByRole('button', { name: 'Cancel this decision' }));
    await fireEvent.input(within(rows()[0]!).getByRole('textbox', { name: 'The reason' }), { target: { value: 'a change of mind' } });
    await fireEvent.click(within(rows()[0]!).getByRole('button', { name: 'Cancel it' }));
    await waitFor(() => expect(told().textContent).toBe('The decision is cancelled: its proposal is back in To decide.'));

    // the filters change: the registry is asked again — with the filter in its address —, and what was said of the cancellation before goes
    await fireEvent.change(screen.getByLabelText('From'), { target: { value: '2026-12-04' } });
    await waitFor(() => expect(server.asked.at(-1)).toBe(withQuery(REGISTRY(), { since: '2026-12-04' })));
    expect(told().textContent).toBe('');
  });

  it('between a cancellation and the re-read of the registry no second revert goes: the way waits for the list', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    let reads = 0;
    const server = stubServer([
      [ONE(), { decision: noteId(301), outcome: 'reverted', proposal: noteId(104) }],
      [
        REGISTRY(),
        async () => {
          reads += 1;
          if (reads === 1) return DECISIONS;
          await inFlight;
          return {
            decisions: DECISIONS.decisions.map((it) =>
              it.op_id === noteId(301) ? { ...it, state: 'reverted', reverted_by: noteId(402) } : it,
            ),
          };
        },
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    await fireEvent.click(within(rows()[0]!).getByRole('button', { name: 'Cancel this decision' }));
    const reason = within(rows()[0]!).getByRole('textbox', { name: 'The reason' }) as HTMLInputElement;
    await fireEvent.input(reason, { target: { value: 'a change of mind' } });
    await fireEvent.click(within(rows()[0]!).getByRole('button', { name: 'Cancel it' }));

    // the revert is answered; the registry is being read again — and meanwhile the way waits: a click, or Enter, sends nothing
    await waitFor(() => expect(times(server, ONE())).toBe(1));
    await waitFor(() => expect(times(server, REGISTRY())).toBe(2));
    const way = within(rows()[0]!).getByRole('button', { name: 'Cancel it' }) as HTMLButtonElement;
    expect(way.disabled).toBe(true);
    expect(way.getAttribute('aria-busy')).toBe('true');
    await fireEvent.click(way);
    await fireEvent.submit(reason.closest('form')!);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(times(server, ONE())).toBe(1);

    // the list has landed: the question closes, and the row is the one the server says it is now
    release();
    await waitFor(() => expect(within(rows()[0]!).queryByRole('textbox')).toBeNull());
    expect(within(rows()[0]!).getByText('Cancelled')).toBeTruthy();
    expect(times(server, ONE())).toBe(1);
  });

  it('the bulk keeps the place: a status that was there before speaks, and after a run the focus lands on its heading', async () => {
    comeIn();
    const server = stubServer([
      [MANY(), (call) => ((call.body as { dry_run: boolean }).dry_run ? report(true, 1) : report(false, 1))],
      ...memory(),
    ]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    // the status is under the form before it has anything to say; the heading of the bulk can take the focus
    const region = screen.getByRole('region', { name: 'Cancel many decisions' });
    const status = within(region).getByRole('status');
    expect(status.textContent).toBe('');
    const heading = within(region).getByRole('heading', { level: 2, name: 'Cancel many decisions' });
    expect(heading.getAttribute('tabindex')).toBe('-1');

    await fireEvent.input(within(region).getByRole('textbox', { name: 'Who decided' }), { target: { value: 'user@app' } });
    await fireEvent.click(within(region).getByRole('button', { name: 'See what it would cancel' }));
    await waitFor(() => expect(status.textContent).toBe('This would cancel 1 decision.'));
    // the same element whose text changed
    expect(within(region).getByRole('status')).toBe(status);
    expect(within(status).queryByRole('button')).toBeNull();

    // the run for real: the confirm that held the focus goes with the preview — the heading stays, and takes the focus
    const confirm = screen.getByRole('button', { name: 'Cancel them' });
    confirm.focus();
    await fireEvent.click(confirm);
    await waitFor(() => expect(status.textContent).toBe('1 decision cancelled.'));
    expect(within(region).getByRole('status')).toBe(status);
    expect(screen.queryByRole('button', { name: 'Cancel them' })).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(heading));
    expect(times(server, MANY())).toBe(2);
  });

  it('bulk_revert_previews_first', async () => {
    comeIn();
    const conflicts = [`decision ${noteId(303)}: a later operation stands in the way`, `decision ${noteId(302)}: closed by a correction`];
    const server = stubServer([
      [
        MANY(),
        (call) => ((call.body as { dry_run: boolean }).dry_run ? report(true, 2, conflicts) : report(false, 1, [conflicts[0]!])),
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });
    const bulk = within(screen.getByRole('region', { name: 'Cancel many decisions' }));

    // with no filter there is no selection: the way is closed. And nothing can run for real
    expect((bulk.getByRole('button', { name: 'See what it would cancel' }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.queryByRole('button', { name: 'Cancel them' })).toBeNull();

    await fireEvent.input(bulk.getByRole('textbox', { name: 'Who decided' }), { target: { value: 'user@app' } });
    await fireEvent.click(bulk.getByRole('button', { name: 'See what it would cancel' }));

    // the first click is the preview: the server is asked what WOULD happen, and nothing moves
    expect(await screen.findByText('This would cancel 2 decisions.')).toBeTruthy();
    expect(times(server, MANY())).toBe(1);
    expect(sent(server, MANY())).toEqual({ by: 'user@app', dry_run: true });
    expect(screen.getByText('2 cannot be cancelled: later operations stand in the way.')).toBeTruthy();
    // and each is named, as the server named it: which decision stays, and why
    expect(named()).toEqual(conflicts);
    // the server's words, as they are
    expect(screen.getByRole('region', { name: 'Cancel many decisions' }).querySelector('.conflicts')?.getAttribute('lang')).toBe('en');
    expect(screen.getByText('They are cancelled as user@bulk-revert.')).toBeTruthy();
    // the status is the line of the count alone: the ways are outside it, and their waiting re-announces nothing
    const region = screen.getByRole('region', { name: 'Cancel many decisions' });
    const said = within(region).getByRole('status');
    expect(said.textContent).toBe('This would cancel 2 decisions.');
    expect(within(said).queryByRole('button')).toBeNull();

    // only now the second click is in the page: it runs it for real
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel them' }));
    expect(await screen.findByText('1 decision cancelled.')).toBeTruthy();
    expect(times(server, MANY())).toBe(2);
    expect(sent(server, MANY())).toEqual({ by: 'user@app', dry_run: false });
    expect(screen.queryByRole('button', { name: 'Cancel them' })).toBeNull();
    // the report names what stayed too
    expect(named()).toEqual([conflicts[0]]);
    const reported = within(screen.getByRole('region', { name: 'Cancel many decisions' })).getByRole('status');
    expect(reported.textContent).toBe('1 decision cancelled.');
    expect(within(reported).queryByRole('button')).toBeNull();

    // and the list follows
    await waitFor(() => expect(times(server, REGISTRY())).toBe(2));
  });

  it('the confirm is not in the page while the preview is on its way', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    stubServer([
      [
        MANY(),
        async () => {
          await inFlight;
          return report(true, 1);
        },
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    await fireEvent.input(screen.getByRole('textbox', { name: 'Whose proposals' }), { target: { value: 'mcp:' } });
    await fireEvent.click(screen.getByRole('button', { name: 'See what it would cancel' }));
    // on its way: the way to preview waits, and there is no way to run anything
    const preview = screen.getByRole('button', { name: 'See what it would cancel' }) as HTMLButtonElement;
    expect(preview.disabled).toBe(true);
    expect(preview.getAttribute('aria-busy')).toBe('true');
    expect(screen.queryByRole('button', { name: 'Cancel them' })).toBeNull();

    release();
    expect(await screen.findByRole('button', { name: 'Cancel them' })).toBeTruthy();
  });

  it('a form that changed takes the confirm away: the preview was of something else', async () => {
    comeIn();
    const server = stubServer([[MANY(), report(true, 2)], ...memory()]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    await fireEvent.input(screen.getByRole('textbox', { name: 'Who decided' }), { target: { value: 'user@' } });
    await fireEvent.click(screen.getByRole('button', { name: 'See what it would cancel' }));
    expect(await screen.findByRole('button', { name: 'Cancel them' })).toBeTruthy();

    // one letter more: what would be cancelled is another thing
    await fireEvent.input(screen.getByRole('textbox', { name: 'Who decided' }), { target: { value: 'user@cli' } });
    expect(screen.queryByRole('button', { name: 'Cancel them' })).toBeNull();
    expect(screen.queryByText('This would cancel 2 decisions.')).toBeNull();
    expect(times(server, MANY())).toBe(1);
  });

  it('a preview that would cancel nothing has nothing to confirm', async () => {
    comeIn();
    stubServer([[MANY(), report(true, 0, [noteId(302)], 1)], ...memory()]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    await fireEvent.input(screen.getByRole('textbox', { name: 'Whose proposals' }), { target: { value: 'mcp:' } });
    await fireEvent.click(screen.getByRole('button', { name: 'See what it would cancel' }));

    expect(await screen.findByText('This would cancel 0 decisions.')).toBeTruthy();
    expect(screen.getByText('1 has purged content: the decision is cancelled, nothing comes back.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Cancel them' })).toBeNull();
  });

  it('the server refuses a bulk it cannot run, and its words are said', async () => {
    comeIn();
    stubServer([[MANY(), refusal('anAssistant')], ...memory()]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    // `by` names an assistant: it proposes, and never decides
    await fireEvent.input(screen.getByRole('textbox', { name: 'Who decided' }), { target: { value: 'mcp:grok' } });
    await fireEvent.click(screen.getByRole('button', { name: 'See what it would cancel' }));

    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The cancellation could not run.');
    expect(within(said).getByText(REFUSALS.anAssistant.message).closest('[lang="en"]')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Cancel them' })).toBeNull();
    // the list was not touched
    expect(screen.getByRole('list', { name: 'The decisions' })).toBeTruthy();
  });

  it('decisions_with_nothing_say_so', async () => {
    comeIn();
    stubServer(memory({ decisions: { decisions: [] } }));
    router.go('/decisions');
    const first = render(App);

    expect(await screen.findByText('No decision yet')).toBeTruthy();
    expect(screen.queryByRole('list', { name: 'The decisions' })).toBeNull();
    expect(screen.queryByText('No decision answers these filters')).toBeNull();
    first.unmount();

    router.go('/decisions?actor=user%40cli');
    render(App);
    expect(await screen.findByText('No decision answers these filters')).toBeTruthy();
    expect(screen.queryByText('No decision yet')).toBeNull();
    // the way to cancel many is there all the same: it is not a list
    expect(screen.getByRole('region', { name: 'Cancel many decisions' })).toBeTruthy();
  });

  it('hostile actors and reasons are text, and nothing is born from them', async () => {
    comeIn();
    stubServer(
      memory({
        decisions: {
          decisions: [
            {
              ...DECISIONS.decisions[0]!,
              actor: HOSTILE.tag,
              reason: `${HOSTILE.braces} ${HOSTILE.rtl}`,
            },
            // a word that is on every object: looked up carelessly, it would be taken for a decision of the page
            { ...DECISIONS.decisions[1]!, op_id: noteId(304), decision: 'constructor' },
          ],
        },
      }),
    );
    router.go('/decisions');
    const { container } = render(App);
    await screen.findByRole('list', { name: 'The decisions' });
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => '');

    const [row, odd] = rows();
    expect(within(row!).getByText(HOSTILE.tag, { selector: '.actor' }).textContent).toBe(HOSTILE.tag);
    expect(within(row!).getByText(`${HOSTILE.braces} ${HOSTILE.rtl}`)).toBeTruthy();
    // shown as the registry spells it, in English
    expect(within(odd!).getByText('constructor').closest('[lang="en"]')).toBeTruthy();
    expect(alert).not.toHaveBeenCalled();
    expect(document.querySelector('img')).toBeNull();
    expect(container.querySelector('[onerror], [src]')).toBeNull();
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Decided');
    alert.mockRestore();
  });

  it('a decision that was cancelled says which operation cancelled it: the last eight characters, in English', async () => {
    comeIn();
    stubServer(memory());
    router.go('/decisions');
    render(App);

    await screen.findByRole('list', { name: 'The decisions' });
    const [standing, cancelled] = rows();
    // the registry says who cancelled it: the id as the app shows it short — the LAST eight characters —, on its own side in English
    const by = within(cancelled!).getByText(short(401));
    expect(within(cancelled!).getByText(/^Cancelled by the operation/)).toBeTruthy();
    expect(by.closest('[lang="en"]')).toBeTruthy();
    expect(by.textContent).toBe(noteId(401).slice(-8));
    // a decision that stands is cancelled by nothing
    expect(within(standing!).queryByText(/^Cancelled by the operation/)).toBeNull();
  });

  it('a_failed_read_offers_try_again', async () => {
    comeIn();
    stubServer([[REGISTRY(), () => refused(500, 'ENGINE', 'the registry could not be read')], ...memory()]);
    router.go('/decisions');
    render(App);

    // the alert alone: the page's words, the server's in English —, and the way out in it. The registry and its empty state give way to it; the bulk, outside the list, stays
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The decisions could not be read.');
    expect(within(said).getByText('the registry could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(within(said).getByRole('button', { name: 'Try again' }).getAttribute('type')).toBe('button');
    expect(screen.getAllByRole('alert')).toEqual([said]);
    expect(screen.queryByRole('list', { name: 'The decisions' })).toBeNull();
    expect(screen.queryByText('No decision yet')).toBeNull();
    expect(screen.getByRole('region', { name: 'Cancel many decisions' })).toBeTruthy();
  });

  it('try_again_asks_the_same_addresses_and_the_focus_goes_to_the_heading', async () => {
    comeIn();
    let readings = 0;
    const server = stubServer([
      // fails once, then answers
      [REGISTRY(), () => (++readings === 1 ? refused(500, 'ENGINE', 'the registry could not be read') : DECISIONS)],
      ...memory(),
    ]);
    router.go('/decisions');
    render(App);
    const said = await screen.findByRole('alert');
    expect(screen.queryByRole('list', { name: 'The decisions' })).toBeNull();

    // the focus reaches the way out, and presses it
    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    // the same address, once more, and nothing else; the answer lands: the alert goes, the registry is there
    expect(await screen.findByRole('list', { name: 'The decisions' })).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(server.asked).toEqual([REGISTRY(), REGISTRY()]);
    // and the focus went to the title of the page
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
  });

  it('a_failed_re_read_after_a_write_keeps_the_rows_and_the_place', async () => {
    comeIn();
    let registry = DECISIONS.decisions;
    let readings = 0;
    const server = stubServer([
      [ONE(), { decision: noteId(301), outcome: 'reverted', proposal: noteId(104) }],
      [
        REGISTRY(),
        () => {
          readings += 1;
          // the reading that follows the cancellation fails; the one «Try again» asks answers
          if (readings === 2) return refused(500, 'ENGINE', 'the registry could not be read');
          return { decisions: registry };
        },
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });
    const status = told();
    const row = rows()[0]!;

    // the cancellation is written, and the reading that follows fails: said by the alert — over the rows, which stay —
    await fireEvent.click(within(row).getByRole('button', { name: 'Cancel this decision' }));
    await fireEvent.input(within(row).getByRole('textbox', { name: 'The reason' }), { target: { value: 'a change of mind' } });
    await fireEvent.click(within(row).getByRole('button', { name: 'Cancel it' }));
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The decisions could not be read.');
    expect(within(said).getByText('the registry could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(within(said).getByRole('button', { name: 'Try again' })).toBeTruthy();
    expect(rows()).toHaveLength(3);
    expect(times(server, REGISTRY())).toBe(2);
    // …and the cancellation is said all the same: the question closes, and its row — which stays — takes the focus, as on success
    await waitFor(() => expect(within(row).queryByRole('textbox')).toBeNull());
    expect(status.textContent).toBe('The decision is cancelled: its proposal is back in To decide.');
    await waitFor(() => expect(document.activeElement).toBe(row));

    // «Try again»: the registry lands as the server has it now — cancelled, and by which operation —; the alert goes
    registry = registry.map((decision) =>
      decision.op_id === noteId(301) ? { ...decision, state: 'reverted', reverted_by: noteId(402) } : decision,
    );
    await fireEvent.click(within(said).getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(times(server, REGISTRY())).toBe(3);
    expect(within(row).getByText('Cancelled')).toBeTruthy();
    expect(within(row).getByText(short(402)).closest('[lang="en"]')).toBeTruthy();
  });

  it('a_failed_read_after_a_change_of_address_shows_the_alert_alone', async () => {
    comeIn();
    const server = stubServer([
      [withQuery(REGISTRY(), { since: '2026-12-04' }), () => refused(500, 'ENGINE', 'the registry could not be read')],
      ...memory(),
    ]);
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });
    expect(rows()).toHaveLength(3);

    // the filter changes: the read that follows answers another address — when it fails, the rows before are dropped, and the alert stands alone
    await fireEvent.change(screen.getByLabelText('From'), { target: { value: '2026-12-04' } });
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The decisions could not be read.');
    expect(screen.queryByRole('list', { name: 'The decisions' })).toBeNull();
    expect(screen.queryByText('No decision yet')).toBeNull();
    expect(screen.queryByText('No decision answers these filters')).toBeNull();
    // and nothing else was asked of the registry since the filter changed
    expect(server.asked).toEqual([REGISTRY(), withQuery(REGISTRY(), { since: '2026-12-04' })]);
  });

  it('an alert that goes for a change of the address gives the focus inside it to the title: every departure is told', async () => {
    comeIn();
    const server = stubServer([
      [REGISTRY(), () => refused(500, 'ENGINE', 'the registry could not be read')],
      ...memory(),
    ]);
    router.go('/decisions');
    render(App);
    const said = await screen.findByRole('alert');

    // the focus is on the way out — as it stays after Back, or a filter — when the address changes
    within(said).getByRole('button', { name: 'Try again' }).focus();
    await fireEvent.change(screen.getByLabelText('From'), { target: { value: '2026-12-04' } });
    await waitFor(() => expect(server.asked).toContain(withQuery(REGISTRY(), { since: '2026-12-04' })));

    // the new address fails too — a new alert is heard —, and the focus that was inside the one before went to the title, not to the body
    expect(await screen.findByRole('alert')).not.toBe(said);
    expect(screen.getAllByRole('alert')).toHaveLength(1);
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));
  });

  it('«Try again» pressed with the focus elsewhere leaves it there: the alert says nothing to the page', async () => {
    comeIn();
    let registry = DECISIONS.decisions;
    let readings = 0;
    const server = stubServer([
      [ONE(), { decision: noteId(301), outcome: 'reverted', proposal: noteId(104) }],
      [
        REGISTRY(),
        () => {
          readings += 1;
          // the reading that follows the cancellation fails
          if (readings === 2) return refused(500, 'ENGINE', 'the registry could not be read');
          return { decisions: registry };
        },
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });
    const row = rows()[0]!;
    registry = registry.map((decision) =>
      decision.op_id === noteId(301) ? { ...decision, state: 'reverted', reverted_by: noteId(402) } : decision,
    );

    await fireEvent.click(within(row).getByRole('button', { name: 'Cancel this decision' }));
    await fireEvent.input(within(row).getByRole('textbox', { name: 'The reason' }), { target: { value: 'a change of mind' } });
    await fireEvent.click(within(row).getByRole('button', { name: 'Cancel it' }));
    const said = await screen.findByRole('alert');
    // the cancellation is said all the same, and its row — which stays — takes the focus, as on success
    await waitFor(() => expect(document.activeElement).toBe(row));

    // «Try again» is pressed without the focus coming to it: the reading lands, the alert goes — and the focus stays on the row
    await fireEvent.click(within(said).getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(times(server, REGISTRY())).toBe(3);
    expect(document.activeElement).toBe(row);
  });
});
