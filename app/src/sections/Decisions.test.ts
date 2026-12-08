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
// registry says so; the hostile text of the review is text.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { api } from '../api/client';
import { cellPath } from '../api/cell';
import { paths, withQuery, type TypedPath } from '../api/paths';
import { DECISIONS, HOSTILE, noteId } from '../lib/fixtures';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { comeIn, memory, REFUSALS, refusal, stubServer } from '../test/server';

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
    // from the terminal: rejected, then cancelled — it stands no more, and cannot be cancelled again
    expect(within(terminal!).getByText('user@cli', { selector: '.actor' })).toBeTruthy();
    expect(within(terminal!).getByText('Rejected')).toBeTruthy();
    expect(within(terminal!).getByText('Cancelled')).toBeTruthy();
    expect(within(terminal!).queryByRole('button')).toBeNull();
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

    // and the registry is read again
    await waitFor(() => expect(times(server, REGISTRY())).toBe(2));
    expect(screen.queryByRole('textbox', { name: 'The reason' })).toBeNull();
  });

  it('a cancellation the server refuses is said beside the decision, and the way comes back', async () => {
    comeIn();
    const server = stubServer([[ONE(), refusal('reverted')], ...memory()]);
    await api.start();
    router.go('/decisions');
    render(App);
    await screen.findByRole('list', { name: 'The decisions' });

    await fireEvent.click(within(rows()[0]!).getByRole('button', { name: 'Cancel this decision' }));
    await fireEvent.input(within(rows()[0]!).getByRole('textbox', { name: 'The reason' }), { target: { value: 'again' } });
    await fireEvent.click(within(rows()[0]!).getByRole('button', { name: 'Cancel it' }));

    // the engine's words, as they are: English, an alert, on the decision acted on
    const said = await within(rows()[0]!).findByRole('alert');
    expect(said.textContent).toBe(REFUSALS.reverted.message);
    expect(said.getAttribute('lang')).toBe('en');
    expect(within(rows()[1]!).queryByRole('alert')).toBeNull();
    // the question is gone and the way is back
    expect(within(rows()[0]!).queryByRole('textbox', { name: 'The reason' })).toBeNull();
    const back = within(rows()[0]!).getByRole('button', { name: 'Cancel this decision' }) as HTMLButtonElement;
    expect(back.disabled).toBe(false);
    // and the registry is read again all the same
    await waitFor(() => expect(times(server, REGISTRY())).toBe(2));
  });

  it('bulk_revert_previews_first', async () => {
    comeIn();
    const server = stubServer([
      [
        MANY(),
        (call) => ((call.body as { dry_run: boolean }).dry_run ? report(true, 2, [noteId(303)]) : report(false, 2)),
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
    expect(screen.getByText('1 cannot be cancelled: a later operation stands in the way.')).toBeTruthy();
    expect(screen.getByText('They are cancelled as user@bulk-revert.')).toBeTruthy();

    // only now the second click is in the page: it runs it for real
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel them' }));
    expect(await screen.findByText('2 decisions cancelled.')).toBeTruthy();
    expect(times(server, MANY())).toBe(2);
    expect(sent(server, MANY())).toEqual({ by: 'user@app', dry_run: false });
    expect(screen.queryByRole('button', { name: 'Cancel them' })).toBeNull();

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
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Decisions');
    alert.mockRestore();
  });
});
