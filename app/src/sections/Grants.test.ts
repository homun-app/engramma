// SPDX-License-Identifier: Apache-2.0

// Permessi — the Grants —, as a person meets them, through the frame and
// the one fake server: the preset in a word, the requests that wait, the
// concessions with their tracts, the tools — all from one answer. Revoking
// costs one click; approving a request asks first, in a question that is
// named by what it grants, and shows what it grants. Escape leaves either
// question — the approval's and the restriction's —: nothing goes, and the
// focus goes back to the way in. Every act is written once, waits for the
// reading that follows, says what was done by a status that was in the
// page before, and keeps the focus on a target that stays. A refusal is
// the server's message beside the row. The acts are signed by the DEVICE:
// the page never says they are signed by the person from the app. The
// rail's orange dot is on Permessi while a request waits. A read that
// fails offers «Try again».

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { api } from '../api/client';
import { apiPath, paths } from '../api/paths';
import type { components } from '../api/schema';
import { setLang } from '../i18n';
import { ASK, EMPTY, GRANT_ENDED, GRANT_IN_FORCE, GRANTS, HOSTILE, noteId } from '../lib/fixtures';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { comeIn, memory, REFUSALS, refusal, refused, stubServer } from '../test/server';
import { waiting } from '../waiting.svelte';

type ActOut = components['schemas']['ActOut'];

/** The addresses of the page and of its four acts — outside the memory. */
const VIEW = (): string => apiPath(paths.grants);
const REVOKE = (id: string): string => apiPath(paths.revoke, { id });
const RESTRICT = (id: string): string => apiPath(paths.restrict, { id });
const APPROVE = (id: string): string => apiPath(paths.approve, { id });
const DENY = (id: string): string => apiPath(paths.deny, { id });

/** What the server answers to an act: its JSON, `done` first. */
function act(done: string, kind: string): ActOut {
  return { actions: [], at: '2026-12-08T12:00:00.000Z', by: '0d0158be', cell: null, done, id: noteId(600), kind, subject: 'mcp:grok', until_ms: null };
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

/** The requests that wait: the list, named by how many they are. */
function asks(): HTMLElement {
  return screen.getByRole('list', { name: /requests? waits?$/ });
}

/** The concessions. */
function concessions(): HTMLElement {
  return screen.getByRole('list', { name: 'The concessions' });
}

/** The line of the preset: the page's word, then the preset — a known one translated, one it does not know as it came. */
function preset(): HTMLElement {
  return screen.getByText(/^Preset:/) as HTMLElement;
}

/** A row of a list, by whom it is about. */
function row(of: HTMLElement, who: string): HTMLElement {
  return within(of).getByText(who, { selector: 'b, .subject' }).closest('li') as HTMLElement;
}

/** The one status of the page: the one that tells what an act did. */
function told(): HTMLElement {
  const statuses = screen.getAllByRole('status');
  expect(statuses).toHaveLength(1);
  return statuses[0] as HTMLElement;
}

/** The dot: a span hidden from a reader, on an entry of the rail. */
const dot = (entry: HTMLElement): Element | null => entry.querySelector('span[aria-hidden="true"]');

describe('Grants', () => {
  afterEach(() => {
    cleanup();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    waiting.asks = null;
    waiting.queue = null;
    router.go('/');
    setLang('en');
  });

  it.each(['same', 'changed', 'shared', 'obsolete', 'unverified'])('local session comparison · %s', async mode => {
    comeIn();
    const settings = { cells: ['default'], direct: false, follow_grants: false, write: [] };
    const saved = { client: 'Cursor', state: mode === 'obsolete' ? 'obsolete' : 'current', settings };
    const session = {
      settings, instance: 'A', version: '1', started: 100, matches_saved: mode !== 'changed',
      available: [{ cell: 'default', registry: ['readonce'], actions: ['readonce'], limits: [] }],
      create: [], wildcard_create: false
    };
    const agent = {
      tool: GRANT_IN_FORCE.subject, saved: mode === 'shared' ? [saved, saved] : [saved],
      sessions: mode === 'unverified' ? [] : [session], unverified: mode === 'unverified'
    };
    const access = { checked: 200000, agents: [agent], incomplete: false };
    const server = stubServer(memory({ grants: { ...GRANTS, access } }));
    router.go('/grants');
    render(App);
    const summary = await screen.findByText('Compare configurations');
    expect(summary.closest('details')?.open).toBe(mode !== 'same');
    if (mode === 'shared') expect(screen.getByText(/Identity shared/)).toBeTruthy();
    if (mode === 'unverified') expect(screen.queryByText(/Matching parameters/)).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Refresh inspection' }));
    await waitFor(() => expect(times(server, VIEW())).toBe(2));
    expect(times(server, REVOKE(GRANT_IN_FORCE.id))).toBe(0);
  });

  it('revoke_is_one_click_and_concede_asks_twice', async () => {
    comeIn();
    const server = stubServer([
      [REVOKE(GRANT_IN_FORCE.id), act('revoked', 'revoca')],
      [APPROVE(ASK.id), act('granted', 'concedi')],
      ...memory(),
    ]);
    await api.start();
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: /requests? waits?$/ });

    // Revoke: the request goes at the FIRST click — nothing is asked before, and the body is the empty object the route takes
    const cursor = row(concessions(), 'tool:9a3f5c21');
    await fireEvent.click(within(cursor).getByRole('button', { name: 'Revoke' }));
    await waitFor(() => expect(times(server, REVOKE(GRANT_IN_FORCE.id))).toBe(1));
    expect(server.fetch.mock.calls.find(([asked]) => asked === REVOKE(GRANT_IN_FORCE.id))?.[1]?.method).toBe('POST');
    expect(sent(server, REVOKE(GRANT_IN_FORCE.id))).toEqual({});
    await waitFor(() => expect(told().textContent).toBe('The concession is revoked.'));

    // Approve: the first click asks — and shows what it grants: the actions, the cell, the expiry
    const grok = row(asks(), 'mcp:grok');
    await fireEvent.click(within(grok).getByRole('button', { name: 'Approve' }));
    expect(times(server, APPROVE(ASK.id))).toBe(0);
    expect(
      await within(grok).findByText(
        /^Approving grants to mcp:grok exactly what it asked: read, propose, on the cell studio, until January 31, 2027/,
      ),
    ).toBeTruthy();

    // the request goes only from the confirmation
    await fireEvent.click(within(grok).getByRole('button', { name: 'Grant it' }));
    await waitFor(() => expect(times(server, APPROVE(ASK.id))).toBe(1));
    expect(sent(server, APPROVE(ASK.id))).toEqual({});
    await waitFor(() => expect(told().textContent).toBe('The request is granted.'));
  });

  it('the confirmation of an approval can be left: nothing goes, and the request keeps waiting', async () => {
    comeIn();
    const server = stubServer([...memory()]);
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: /requests? waits?$/ });

    const grok = row(asks(), 'mcp:grok');
    await fireEvent.click(within(grok).getByRole('button', { name: 'Approve' }));
    const leave = within(grok).getByRole('button', { name: 'Keep it waiting' });
    leave.focus();
    await fireEvent.click(leave);

    // the question closes, nothing was sent, and the focus goes back to the way that asked
    expect(within(grok).queryByRole('button', { name: 'Grant it' })).toBeNull();
    const approve = within(grok).getByRole('button', { name: 'Approve' });
    await waitFor(() => expect(document.activeElement).toBe(approve));
    expect(server.asked).toEqual([VIEW()]);
    expect(told().textContent).toBe('');
  });

  it('the question of an approval is a group named by what it grants', async () => {
    comeIn();
    stubServer([...memory()]);
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: /requests? waits?$/ });

    await fireEvent.click(within(row(asks(), 'mcp:grok')).getByRole('button', { name: 'Approve' }));

    // a group — as the restore's question is —, NAMED by what it grants: a reader put on a way hears what the way is about
    const question = screen.getByRole('group', {
      name: /^Approving grants to mcp:grok exactly what it asked: read, propose, on the cell studio, until January 31, 2027/,
    });
    expect(within(question).getByRole('button', { name: 'Grant it' })).toBeTruthy();
    expect(within(question).getByRole('button', { name: 'Keep it waiting' })).toBeTruthy();
    // its two ways are in it, and they are all it holds to press
    expect(within(question).getAllByRole('button')).toHaveLength(2);
  });

  it('Escape leaves the question: nothing is sent, and the focus goes back to Approve', async () => {
    comeIn();
    const server = stubServer([...memory()]);
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: /requests? waits?$/ });

    // the approval's, from the way that grants — where the focus went when the question opened. The ways are drawn again
    // each time a question closes: the way back is asked for each time
    const grok = row(asks(), 'mcp:grok');
    const approve = (): HTMLButtonElement => within(grok).getByRole('button', { name: 'Approve' }) as HTMLButtonElement;
    await fireEvent.click(approve());
    const grant = within(grok).getByRole('button', { name: 'Grant it' }) as HTMLButtonElement;
    await waitFor(() => expect(document.activeElement).toBe(grant));
    await fireEvent.keyDown(grant, { key: 'Escape' });

    // the question closes, nothing was sent, and the focus goes back to the way that asked
    expect(within(grok).queryByRole('group')).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(approve()));
    expect(server.asked).toEqual([VIEW()]);
    expect(told().textContent).toBe('');

    // and from the other way
    await fireEvent.click(approve());
    await fireEvent.keyDown(within(grok).getByRole('button', { name: 'Keep it waiting' }), { key: 'Escape' });
    expect(within(grok).queryByRole('group')).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(approve()));

    // a key that is composing another is no Escape, and another key is none: the question stays
    await fireEvent.click(approve());
    await fireEvent.keyDown(within(grok).getByRole('button', { name: 'Grant it' }), { key: 'Escape', isComposing: true });
    await fireEvent.keyDown(within(grok).getByRole('button', { name: 'Grant it' }), { key: 'Tab' });
    expect(within(grok).getByRole('group')).toBeTruthy();
    await fireEvent.keyDown(within(grok).getByRole('button', { name: 'Grant it' }), { key: 'Escape' });
    await waitFor(() => expect(document.activeElement).toBe(approve()));
    expect(server.asked).toEqual([VIEW()]);

    // the restriction's — a form named by what it asks —, from its first box: where the focus went when the question opened
    const cursor = row(concessions(), 'tool:9a3f5c21');
    const restrict = (): HTMLButtonElement => within(cursor).getByRole('button', { name: 'Restrict' }) as HTMLButtonElement;
    const asking = 'Restrict it: it keeps what is chosen — never more than it holds.';
    await fireEvent.click(restrict());
    expect(within(cursor).getByRole('form', { name: asking })).toBeTruthy();
    const first = within(cursor).getByRole('checkbox', { name: 'read' });
    await waitFor(() => expect(document.activeElement).toBe(first));
    await fireEvent.keyDown(first, { key: 'Escape' });
    await waitFor(() => expect(within(cursor).queryByRole('form')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(restrict()));

    // and from anywhere else the focus can stand in it: its date, and either way
    for (const place of [
      (): HTMLElement => within(cursor).getByLabelText('Ends on (optional)'),
      (): HTMLElement => within(cursor).getByRole('button', { name: 'Restrict it' }),
      (): HTMLElement => within(cursor).getByRole('button', { name: 'Leave it' }),
    ]) {
      await fireEvent.click(restrict());
      // the way that restricts is closed while the restriction changes nothing: a box less opens it
      await fireEvent.click(within(cursor).getByRole('checkbox', { name: 'propose' }));
      const standing = place();
      standing.focus();
      await fireEvent.keyDown(standing, { key: 'Escape' });

      await waitFor(() => expect(within(cursor).queryByRole('form')).toBeNull());
      await waitFor(() => expect(document.activeElement).toBe(restrict()));
    }
    expect(server.asked).toEqual([VIEW()]);
    expect(told().textContent).toBe('');
  });

  it('while an act is in flight its question stays: Escape leaves nothing — the write is on its way, and cannot be called back', async () => {
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    comeIn();
    const server = stubServer([
      [
        APPROVE(ASK.id),
        async () => {
          await inFlight;
          return act('granted', 'concedi');
        },
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: /requests? waits?$/ });

    // the approval is on its way: its question stays, and Escape — on the way that grants, which waits — leaves nothing
    const grok = row(asks(), 'mcp:grok');
    await fireEvent.click(within(grok).getByRole('button', { name: 'Approve' }));
    const grant = within(grok).getByRole('button', { name: 'Grant it' }) as HTMLButtonElement;
    await fireEvent.click(grant);
    expect(grant.disabled).toBe(true);
    await fireEvent.keyDown(grant, { key: 'Escape' });
    expect(within(grok).getByRole('group')).toBeTruthy();
    expect(times(server, APPROVE(ASK.id))).toBe(1);

    // it is granted: the act closes its question itself, after the reading that follows
    release();
    await waitFor(() => expect(times(server, VIEW())).toBe(2));
    await waitFor(() => expect(within(grok).queryByRole('group')).toBeNull());
    expect(told().textContent).toBe('The request is granted.');
    expect(times(server, APPROVE(ASK.id))).toBe(1);
  });

  it('an approval the server refuses is said beside the row — somebody answered first —, and the question stays with its way back', async () => {
    comeIn();
    const server = stubServer([[APPROVE(ASK.id), refusal('closed')], ...memory()]);
    await api.start();
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: /requests? waits?$/ });

    const grok = row(asks(), 'mcp:grok');
    await fireEvent.click(within(grok).getByRole('button', { name: 'Approve' }));
    const grant = within(grok).getByRole('button', { name: 'Grant it' }) as HTMLButtonElement;
    grant.focus();
    await fireEvent.click(grant);

    // the registry's words, as they are: English, an alert, on the row acted on — the request is closed already
    const said = await within(grok).findByRole('alert');
    expect(said.textContent).toBe(REFUSALS.closed.message);
    expect(said.getAttribute('lang')).toBe('en');
    expect(within(row(concessions(), 'homun:story')).queryByRole('alert')).toBeNull();
    // the question stays, with the way that was pressed — and its ways are back, once the view has been read again
    expect(within(grok).getByRole('button', { name: 'Grant it' })).toBe(grant);
    await waitFor(() => expect(grant.disabled).toBe(false));
    expect(grant.getAttribute('aria-busy')).toBe('false');
    expect(times(server, VIEW())).toBe(2);
    expect(document.activeElement).toBe(grant);
    // nothing was granted: nothing is said
    expect(told().textContent).toBe('');
  });

  it('deny is one click — with the note typed, when there is one', async () => {
    comeIn();
    let server = stubServer([[DENY(ASK.id), act('denied', 'nega')], ...memory()]);
    await api.start();
    router.go('/grants');
    const first = render(App);
    await screen.findByRole('list', { name: /requests? waits?$/ });

    // the note is optional, and typed before: the click sends at once
    const grok = row(asks(), 'mcp:grok');
    await fireEvent.input(within(grok).getByLabelText('Why (optional)'), { target: { value: 'Gaia said no' } });
    await fireEvent.click(within(grok).getByRole('button', { name: 'Deny' }));
    await waitFor(() => expect(times(server, DENY(ASK.id))).toBe(1));
    expect(sent(server, DENY(ASK.id))).toEqual({ note: 'Gaia said no' });
    await waitFor(() => expect(told().textContent).toBe('The request is denied.'));
    first.unmount();

    // with no note: the empty object — the route takes an object, and nothing else
    server = stubServer([[DENY(ASK.id), act('denied', 'nega')], ...memory()]);
    render(App);
    await screen.findByRole('list', { name: /requests? waits?$/ });
    await fireEvent.click(within(row(asks(), 'mcp:grok')).getByRole('button', { name: 'Deny' }));
    await waitFor(() => expect(times(server, DENY(ASK.id))).toBe(1));
    expect(sent(server, DENY(ASK.id))).toEqual({});
  });

  it('restrict sends { actions, until?, note? }: what the concession keeps, an expiry when there is one, the note when there is one', async () => {
    comeIn();
    let server = stubServer([[RESTRICT(GRANT_IN_FORCE.id), act('restricted', 'restringi')], ...memory()]);
    await api.start();
    router.go('/grants');
    const first = render(App);
    await screen.findByRole('list', { name: 'The concessions' });

    // the way opens the form on the row — nothing is sent yet
    const cursor = row(concessions(), 'tool:9a3f5c21');
    await fireEvent.click(within(cursor).getByRole('button', { name: 'Restrict' }));
    expect(times(server, RESTRICT(GRANT_IN_FORCE.id))).toBe(0);
    expect(await within(cursor).findByText('Restrict it: it keeps what is chosen — never more than it holds.')).toBeTruthy();

    // what it holds now is what is chosen; `write`, that a restriction took, is not even offered
    const read = within(cursor).getByRole('checkbox', { name: 'read' }) as HTMLInputElement;
    const propose = within(cursor).getByRole('checkbox', { name: 'propose' }) as HTMLInputElement;
    expect(read.checked).toBe(true);
    expect(propose.checked).toBe(true);
    expect(within(cursor).queryByRole('checkbox', { name: 'write' })).toBeNull();
    // with everything chosen and no expiry, there is nothing to restrict: the way is closed
    expect((within(cursor).getByRole('button', { name: 'Restrict it' }) as HTMLButtonElement).disabled).toBe(true);

    // less actions, an expiry, a note: all three go
    await fireEvent.click(propose);
    await fireEvent.input(within(cursor).getByLabelText('Ends on (optional)'), { target: { value: '2027-03-01' } });
    await fireEvent.input(within(cursor).getByLabelText('Why (optional)'), { target: { value: 'only reading from now on' } });
    await fireEvent.click(within(cursor).getByRole('button', { name: 'Restrict it' }));
    await waitFor(() => expect(times(server, RESTRICT(GRANT_IN_FORCE.id))).toBe(1));
    expect(sent(server, RESTRICT(GRANT_IN_FORCE.id))).toEqual({ actions: ['read'], until: '2027-03-01', note: 'only reading from now on' });
    await waitFor(() => expect(told().textContent).toBe('The concession is restricted.'));
    first.unmount();

    // actions alone: no `until`, no `note` in the body — a key that is not given is not sent
    server = stubServer([[RESTRICT(GRANT_IN_FORCE.id), act('restricted', 'restringi')], ...memory()]);
    render(App);
    await screen.findByRole('list', { name: 'The concessions' });
    const again = row(concessions(), 'tool:9a3f5c21');
    await fireEvent.click(within(again).getByRole('button', { name: 'Restrict' }));
    await fireEvent.click(within(again).getByRole('checkbox', { name: 'propose' }));
    await fireEvent.click(within(again).getByRole('button', { name: 'Restrict it' }));
    await waitFor(() => expect(times(server, RESTRICT(GRANT_IN_FORCE.id))).toBe(1));
    expect(sent(server, RESTRICT(GRANT_IN_FORCE.id))).toEqual({ actions: ['read'] });
  });

  it('an expiry alone is a restriction: no action chosen, a date — and the actions go as the empty list', async () => {
    comeIn();
    const server = stubServer([[RESTRICT(GRANT_IN_FORCE.id), act('restricted', 'restringi')], ...memory()]);
    await api.start();
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: 'The concessions' });

    const cursor = row(concessions(), 'tool:9a3f5c21');
    await fireEvent.click(within(cursor).getByRole('button', { name: 'Restrict' }));
    const way = within(cursor).getByRole('button', { name: 'Restrict it' }) as HTMLButtonElement;
    // nothing chosen and no expiry: closed — "a restriction names actions, an expiry, or both"
    await fireEvent.click(within(cursor).getByRole('checkbox', { name: 'read' }));
    await fireEvent.click(within(cursor).getByRole('checkbox', { name: 'propose' }));
    expect(way.disabled).toBe(true);
    await fireEvent.input(within(cursor).getByLabelText('Ends on (optional)'), { target: { value: '2027-03-01' } });
    expect(way.disabled).toBe(false);
    await fireEvent.click(way);
    await waitFor(() => expect(times(server, RESTRICT(GRANT_IN_FORCE.id))).toBe(1));
    expect(sent(server, RESTRICT(GRANT_IN_FORCE.id))).toEqual({ actions: [], until: '2027-03-01' });
  });

  it('a restriction the server refuses is said beside the row, and the row’s ways come back — the form stays with what was chosen', async () => {
    comeIn();
    const server = stubServer([[RESTRICT(GRANT_IN_FORCE.id), refusal('wider')], ...memory()]);
    await api.start();
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: 'The concessions' });

    const cursor = row(concessions(), 'tool:9a3f5c21');
    await fireEvent.click(within(cursor).getByRole('button', { name: 'Restrict' }));
    await fireEvent.click(within(cursor).getByRole('checkbox', { name: 'propose' }));
    const way = within(cursor).getByRole('button', { name: 'Restrict it' }) as HTMLButtonElement;
    await fireEvent.click(way);

    // the registry's words, as they are: English, an alert, on the row acted on
    const said = await within(cursor).findByRole('alert');
    expect(said.textContent).toBe(REFUSALS.wider.message);
    expect(said.getAttribute('lang')).toBe('en');
    expect(within(row(concessions(), 'homun:story')).queryByRole('alert')).toBeNull();
    // the form stays, with what was chosen — and its way is back, once the view has been read again
    expect((within(cursor).getByRole('checkbox', { name: 'read' }) as HTMLInputElement).checked).toBe(true);
    expect((within(cursor).getByRole('checkbox', { name: 'propose' }) as HTMLInputElement).checked).toBe(false);
    await waitFor(() => expect(way.disabled).toBe(false));
    expect(way.getAttribute('aria-busy')).toBe('false');
    // and the view was read again all the same: a refusal says it moved under the page
    expect(times(server, VIEW())).toBe(2);
    // nothing was written: nothing is said
    expect(told().textContent).toBe('');
  });

  it('a revocation the server refuses is said beside the concession, and its way comes back', async () => {
    comeIn();
    const server = stubServer([[REVOKE(GRANT_IN_FORCE.id), refused(404, 'NOT_FOUND', 'no such concession')], ...memory()]);
    await api.start();
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: 'The concessions' });

    const cursor = row(concessions(), 'tool:9a3f5c21');
    const revoke = within(cursor).getByRole('button', { name: 'Revoke' }) as HTMLButtonElement;
    revoke.focus();
    await fireEvent.click(revoke);

    const said = await within(cursor).findByRole('alert');
    expect(said.textContent).toBe('no such concession');
    expect(said.getAttribute('lang')).toBe('en');
    await waitFor(() => expect(revoke.disabled).toBe(false));
    expect(times(server, VIEW())).toBe(2);
    expect(document.activeElement).toBe(revoke);
    expect(told().textContent).toBe('');
  });

  it('after an act the list is read again, and a status that was in the page before it speaks says what was done', async () => {
    comeIn();
    const server = stubServer([[REVOKE(GRANT_IN_FORCE.id), act('revoked', 'revoca')], ...memory()]);
    await api.start();
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: 'The concessions' });

    // the status is in the page before it has anything to say: one, and alone
    const status = told();
    expect(status.textContent).toBe('');
    expect(times(server, VIEW())).toBe(1);

    await fireEvent.click(within(row(concessions(), 'tool:9a3f5c21')).getByRole('button', { name: 'Revoke' }));

    // what the server did is said: the same element whose text changed — and the view was read again
    await waitFor(() => expect(status.textContent).toBe('The concession is revoked.'));
    expect(told()).toBe(status);
    await waitFor(() => expect(times(server, VIEW())).toBe(2));
  });

  it('when the row leaves with its act the focus goes to the heading of its part; when it stays, to the row', async () => {
    let queue = [ASK];
    comeIn();
    const server = stubServer([
      [DENY(ASK.id), act('denied', 'nega')],
      [RESTRICT(GRANT_IN_FORCE.id), act('restricted', 'restringi')],
      [VIEW(), () => ({ ...GRANTS, queue })],
      ...memory(),
    ]);
    await api.start();
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: '1 request waits' });

    // the heading of the requests: it takes the focus when the last row leaves with its act
    const asksTitle = screen.getByRole('heading', { level: 2, name: '1 request waits' });
    expect(asksTitle.getAttribute('tabindex')).toBe('-1');

    // a request denied: it leaves the queue — the heading stays, says that nothing waits, and takes the focus
    const deny = within(row(asks(), 'mcp:grok')).getByRole('button', { name: 'Deny' });
    deny.focus();
    queue = [];
    await fireEvent.click(deny);
    await waitFor(() => expect(times(server, VIEW())).toBe(2));
    expect(await screen.findByRole('heading', { level: 2, name: 'No request waits for you' })).toBe(asksTitle);
    expect(screen.queryByRole('list', { name: /requests? waits?$/ })).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(asksTitle));

    // a concession restricted: its form closes — the way that had the focus goes with it —, and the row, which stays, takes the focus
    const cursor = row(concessions(), 'tool:9a3f5c21');
    await fireEvent.click(within(cursor).getByRole('button', { name: 'Restrict' }));
    await fireEvent.click(within(cursor).getByRole('checkbox', { name: 'propose' }));
    const way = within(cursor).getByRole('button', { name: 'Restrict it' }) as HTMLButtonElement;
    way.focus();
    await fireEvent.click(way);
    await waitFor(() => expect(times(server, VIEW())).toBe(3));
    await waitFor(() => expect(within(cursor).queryByRole('button', { name: 'Restrict it' })).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(cursor));
    expect(cursor.getAttribute('tabindex')).toBe('-1');
    expect(within(cursor).getByRole('button', { name: 'Restrict' })).toBeTruthy();
  });

  it('one write at a time on a row: while it is in flight — and while the reading that follows it is on its way — the row’s ways wait, and another row’s stay open', async () => {
    let release!: () => void;
    let releaseRead!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    // the reading that follows the act waits for a release of its own, as the write does
    const onItsWay = new Promise<void>((resolve) => {
      releaseRead = resolve;
    });
    let readings = 0;
    comeIn();
    const server = stubServer([
      [
        REVOKE(GRANT_IN_FORCE.id),
        async () => {
          await inFlight;
          return act('revoked', 'revoca');
        },
      ],
      [
        VIEW(),
        async () => {
          if (++readings > 1) await onItsWay;
          return GRANTS;
        },
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: 'The concessions' });

    // the first: its ways wait while it is written
    const cursor = row(concessions(), 'tool:9a3f5c21');
    await fireEvent.click(within(cursor).getByRole('button', { name: 'Revoke' }));
    const revoke = within(cursor).getByRole('button', { name: 'Revoke' }) as HTMLButtonElement;
    expect(revoke.disabled).toBe(true);
    expect(revoke.getAttribute('aria-busy')).toBe('true');
    expect((within(cursor).getByRole('button', { name: 'Restrict' }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(revoke);
    expect(times(server, REVOKE(GRANT_IN_FORCE.id))).toBe(1);

    // another row's ways stay open meanwhile
    const story = row(concessions(), 'homun:story');
    expect((within(story).getByRole('button', { name: 'Revoke' }) as HTMLButtonElement).disabled).toBe(false);

    // the write is answered, and the view is read again: THAT reading is awaited too — while it is on its way
    // the ways still wait, and a click sends no second act
    release();
    await waitFor(() => expect(times(server, VIEW())).toBe(2));
    expect(revoke.disabled).toBe(true);
    expect(revoke.getAttribute('aria-busy')).toBe('true');
    expect((within(cursor).getByRole('button', { name: 'Restrict' }) as HTMLButtonElement).disabled).toBe(true);
    expect(times(server, REVOKE(GRANT_IN_FORCE.id))).toBe(1);
    await fireEvent.click(revoke);
    expect(times(server, REVOKE(GRANT_IN_FORCE.id))).toBe(1);

    // the reading lands: the ways come back — and it is still one write
    releaseRead();
    await waitFor(() => expect(revoke.disabled).toBe(false));
    expect(times(server, REVOKE(GRANT_IN_FORCE.id))).toBe(1);
  });

  it('the preset, the concessions with their tracts, and the tools are shown — the server’s words for what it names', async () => {
    comeIn();
    stubServer(memory());
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: 'The concessions' });

    // the preset, in a word — translated — and what it means
    expect(preset().textContent).toBe('Preset: free');
    expect(screen.getByText('Host agents have default read, propose, write and delete rights on every cell. Connected MCP tools have separate permissions.')).toBeTruthy();

    // a request: who asks, on which cell, for which actions, until when — the instant kept on the element —, and why
    const grok = row(asks(), 'mcp:grok');
    expect(within(grok).getByText('studio', { selector: 'dd' })).toBeTruthy();
    expect(within(grok).getAllByText('read')).toHaveLength(1);
    expect(within(grok).getByText(/^January 31, 2027/).closest('time')?.getAttribute('datetime')).toBe(ASK.until);
    expect(within(grok).getByText('Claudio asked Grok to remember his trips')).toBeTruthy();

    // a concession in force: who holds it, the actor it signs with, its actions now, and its tracts
    const cursor = row(concessions(), 'tool:9a3f5c21');
    expect(within(cursor).getByText('mcp:cursor').tagName).toBe('CODE');
    expect(within(cursor).getByText('every cell', { selector: 'dd' })).toBeTruthy();
    expect(within(cursor).getByText('In force', { selector: 'dd' })).toBeTruthy();
    expect(within(cursor).getByText('The tracts', { selector: 'p' })).toBeTruthy();
    const tracts = within(cursor).getAllByRole('listitem');
    expect(tracts).toHaveLength(2);
    expect(tracts[0]?.textContent).toContain('read, propose, write, every cell');
    expect(tracts[1]?.textContent).toContain('read, propose, every cell');
    expect(tracts[1]?.textContent).toContain('for ever');
    expect(tracts[0]?.querySelector('time')?.getAttribute('datetime')).toBe(GRANT_IN_FORCE.tracts[0]!.from);

    // a concession that ended: not in force, no action, no actor — and its tract on every cell but one
    const story = row(concessions(), 'homun:story');
    expect(within(story).getByText('Not in force', { selector: 'dd' })).toBeTruthy();
    expect(within(story).getByText('no action')).toBeTruthy();
    expect(within(story).getByText('nobody', { selector: 'dd' })).toBeTruthy();
    expect(within(story).getByText(/every cell but journal/)).toBeTruthy();
    expect(within(story).getByText(GRANT_ENDED.note)).toBeTruthy();

    // a tool: its label, the actor it is bound to, its source
    const tool = within(screen.getByRole('list', { name: 'The tools' })).getByRole('listitem');
    expect(within(tool).getByText('Cursor', { selector: 'b' })).toBeTruthy();
    expect(within(tool).getByText('tool:9a3f5c21', { selector: '.subject' })).toBeTruthy();
    expect(within(tool).getByText('mcp:cursor').closest('code')).toBeTruthy();
    expect(within(tool).getByText('stdio').closest('[lang="en"]')).toBeTruthy();

    // the acts are the device's: the page never says they are the person's, from the app
    expect(screen.queryByText(/user@app/)).toBeNull();
  });

  it('the other preset is translated too, and one the page does not know is shown as it came', async () => {
    comeIn();
    stubServer(memory({ grants: { ...GRANTS, preset: 'gestisci' } }));
    router.go('/grants');
    const first = render(App);
    await waitFor(() => expect(preset().textContent).toBe('Preset: managed'));
    expect(screen.getByText('Each permission requires a grant. Sessions may have additional limits.')).toBeTruthy();
    first.unmount();

    stubServer(memory({ grants: { ...GRANTS, preset: HOSTILE.tag } }));
    render(App);
    await waitFor(() => expect(preset().textContent).toBe(`Preset: ${HOSTILE.tag}`));
    expect(preset().querySelector('[lang="en"]')?.textContent).toBe(HOSTILE.tag);
    expect(screen.queryByText(/Nothing is granted implicitly/)).toBeNull();
  });

  it('nothing waits, nothing is conceded, no tool is linked: each part says so', async () => {
    comeIn();
    stubServer(memory({ grants: EMPTY.grants }));
    router.go('/grants');
    render(App);

    expect(await screen.findByRole('heading', { level: 2, name: 'No request waits for you' })).toBeTruthy();
    expect(screen.getByText('No concession yet')).toBeTruthy();
    expect(screen.getByText('No tool is linked')).toBeTruthy();
    expect(within(screen.getByRole('main')).queryAllByRole('list')).toHaveLength(0);
    expect(screen.queryAllByRole('button', { name: /Approve|Deny|Restrict|Revoke/ })).toHaveLength(0);
  });

  it('the rail’s dot is on Permessi while a request waits, and leaves when the last is answered', async () => {
    let queue = [ASK];
    comeIn();
    const server = stubServer([
      [DENY(ASK.id), act('denied', 'nega')],
      [VIEW(), () => ({ ...GRANTS, queue })],
      ...memory(),
    ]);
    await api.start();
    router.go('/grants');
    render(App);

    // nothing read yet: the entry is called by its name alone, and no dot is drawn
    expect(dot(screen.getByRole('link', { name: 'Grants' }))).toBeNull();
    expect(waiting.asks).toBeNull();

    // a request waits: the dot, and the entry's NAME says how many
    await screen.findByRole('list', { name: '1 request waits' });
    const grants = screen.getByRole('link', { name: 'Grants, 1 request waits' });
    expect(dot(grants)).not.toBeNull();
    expect(within(grants).queryByRole('img')).toBeNull();
    expect(waiting.asks).toBe(1);

    // the last one is answered: the reading that follows says none waits — the dot is gone
    queue = [];
    await fireEvent.click(within(row(asks(), 'mcp:grok')).getByRole('button', { name: 'Deny' }));
    await screen.findByRole('heading', { level: 2, name: 'No request waits for you' });
    expect(times(server, VIEW())).toBe(2);
    expect(waiting.asks).toBe(0);
    expect(dot(screen.getByRole('link', { name: 'Grants' }))).toBeNull();
    expect(screen.queryByRole('link', { name: 'Grants, 1 request waits' })).toBeNull();

    // and a session that ends drops what it read
    waiting.asks = 2;
    await tick();
    session.expire();
    await tick();
    expect(waiting.asks).toBeNull();
  });

  it('a failed read offers «Try again»: the same address again, and the focus goes to the title', async () => {
    let readings = 0;
    comeIn();
    const server = stubServer([
      [VIEW(), () => (++readings === 1 ? refused(500, 'ENGINE', 'the registry could not be read') : GRANTS)],
      ...memory(),
    ]);
    router.go('/grants');
    render(App);

    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The grants could not be read.');
    expect(within(said).getByText('the registry could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(screen.getAllByRole('alert')).toEqual([said]);
    expect(within(screen.getByRole('main')).queryByRole('list')).toBeNull();
    expect(screen.queryByText('No request waits for you')).toBeNull();

    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    expect(await screen.findByRole('list', { name: 'The concessions' })).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(server.asked).toEqual([VIEW(), VIEW()]);
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
  });

  it('a failed re-read after an act keeps the rows under the alert, and still says what was done', async () => {
    let readings = 0;
    comeIn();
    const server = stubServer([
      [REVOKE(GRANT_IN_FORCE.id), act('revoked', 'revoca')],
      [
        VIEW(),
        () => {
          readings += 1;
          // the reading that follows the act fails; the one «Try again» asks answers
          if (readings === 2) return refused(500, 'ENGINE', 'the registry could not be read');
          return GRANTS;
        },
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: 'The concessions' });
    const status = told();

    await fireEvent.click(within(row(concessions(), 'tool:9a3f5c21')).getByRole('button', { name: 'Revoke' }));
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The grants could not be read.');
    // the rows stay under the alert, and the act is said all the same: the write happened
    expect(screen.getByRole('list', { name: 'The concessions' })).toBeTruthy();
    await waitFor(() => expect(status.textContent).toBe('The concession is revoked.'));

    // «Try again»: the view lands, the alert goes with the focus inside it — to the title
    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(times(server, VIEW())).toBe(3);
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));
  });

  it('hostile subjects, cells and notes are text, and nothing is born from them', async () => {
    comeIn();
    stubServer(
      memory({
        grants: {
          ...GRANTS,
          queue: [{ ...ASK, subject: HOSTILE.tag, cell: HOSTILE.braces, note: HOSTILE.rtl, actions: ['read', 'constructor'] }],
          grants: [],
          tools: [{ id: 'tool:x', label: HOSTILE.braces, actor: null, source: HOSTILE.rtl, client: null, oauth_grant: null }],
        },
      }),
    );
    router.go('/grants');
    const { container } = render(App);
    await screen.findByRole('list', { name: '1 request waits' });
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => '');

    const grok = row(asks(), HOSTILE.tag);
    expect(within(grok).getByText(HOSTILE.tag, { selector: 'b' }).textContent).toBe(HOSTILE.tag);
    expect(within(grok).getByText(HOSTILE.braces, { selector: 'dd' })).toBeTruthy();
    expect(within(grok).getByText(HOSTILE.rtl).closest('[dir="auto"]')).toBeTruthy();
    // an action that is a word on every object is a word like any other: shown as it came
    expect(within(grok).getByText('constructor').closest('[lang="en"]')).toBeTruthy();
    // a tool bound to nobody says so
    const tool = within(screen.getByRole('list', { name: 'The tools' })).getByRole('listitem');
    expect(within(tool).getByText('not bound to an actor')).toBeTruthy();
    expect(within(tool).getByText(HOSTILE.rtl).closest('[lang="en"]')).toBeTruthy();
    expect(alert).not.toHaveBeenCalled();
    expect(container.querySelector('img, [onerror], [src]')).toBeNull();

    alert.mockRestore();
  });

  it('in Italian the page speaks Italian, with no reload', async () => {
    comeIn();
    stubServer(memory());
    router.go('/grants');
    render(App);
    await screen.findByRole('list', { name: 'The concessions' });

    setLang('it');
    expect(await screen.findByRole('heading', { level: 1 }).then((heading) => heading.textContent)).toBe('Permessi');
    expect(screen.getByRole('heading', { level: 2, name: '1 richiesta aspetta' })).toBeTruthy();
    expect(screen.getByRole('list', { name: 'Le concessioni' })).toBeTruthy();
    expect(preset().textContent).toBe('Preset: libero');
    expect(screen.getAllByRole('button', { name: 'Revoca' })).toHaveLength(2);
  });
});
