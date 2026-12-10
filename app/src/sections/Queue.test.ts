// SPDX-License-Identifier: Apache-2.0

// The Queue as a person meets it, through the one fake server and the real
// component: a proposal shows who asks, why and how sure; a correction the
// text before; a review that did not decide its reason. Every decision
// goes through the one helper — «Edit and accept» sends the new text, a
// refusal is the server's message beside the item, the button back and the
// list read again. The shortcuts act on the current item, are named on the
// page, and are silent in a field and under a modifier. The hostile text
// of the review is text. An empty queue says so, and the page feeds the
// orange dot of the rail. A read that fails offers «Try again»: the same
// address, and the place is kept — the row at the same place, else the
// title of the page. Through the frame: the Queue is the first tab of the
// Decisions — the registry is the second —, links, and the one in view is
// said.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { api } from '../api/client';
import { cellPath } from '../api/cell';
import { paths } from '../api/paths';
import { setLang } from '../i18n';
import { BIG, EMPTY, HOSTILE, noteId, SHAPES } from '../lib/fixtures';
import { router } from '../router.svelte';
import { sections } from '../sections';
import { session } from '../session.svelte';
import { comeIn, memory, refused, REFUSALS, refusal, stubServer } from '../test/server';
import { waiting } from '../waiting.svelte';
import Queue from './Queue.svelte';

/** An address of the memory, built as the app builds it: once the session is in. */
const QUEUE = (): string => cellPath(paths.proposals);
const decision = (n: number): string => cellPath(paths.decision, { id: noteId(n) });

/** The Queue, handed where it is as the frame hands it: its section. */
function show(): ReturnType<typeof render> {
  return render(Queue, { section: sections.find((section) => section.id === 'queue')! });
}

/** The rows of the queue. */
function rows(): HTMLElement[] {
  return within(screen.getByRole('list', { name: 'The proposals waiting' })).getAllByRole('listitem');
}

/** The tabs of the Decisions — «To decide», this page, and «Decided» —: a navigation of its own, beside the rail's. */
function tabs(): HTMLElement {
  return screen.getByRole('navigation', { name: 'To decide or decided' });
}

/** What the tabs say: the name of each, its address, and whether it is the one in view. */
function saidOf(tabs: HTMLElement): (string | null)[][] {
  return within(tabs)
    .getAllByRole('link')
    .map((link) => [link.textContent, link.getAttribute('href'), link.getAttribute('aria-current')]);
}

/** A button of a row, by its name. */
function button(row: HTMLElement, name: string): HTMLButtonElement {
  return within(row).getByRole('button', { name }) as HTMLButtonElement;
}

/** How many times an address was asked. */
function times(server: ReturnType<typeof stubServer>, address: string): number {
  return server.fetch.mock.calls.filter(([asked]) => asked === address).length;
}

/** The last write to an address, as it was sent. */
function written(server: ReturnType<typeof stubServer>, address: string): RequestInit | undefined {
  return server.fetch.mock.calls.filter(([asked]) => asked === address).at(-1)?.[1];
}

/** Which row is the current one, each said or not. */
function current(): (string | null)[] {
  return rows().map((row) => row.getAttribute('aria-current'));
}

/** A key pressed where nothing has the focus: the browser sends it from the body. */
function press(key: string, modifiers: KeyboardEventInit = {}): Promise<boolean> {
  return fireEvent.keyDown(document.body, { key, ...modifiers });
}

describe('the Queue', () => {
  afterEach(() => {
    // the page goes first: a reset of the session under a mounted page would ask with no cell
    cleanup();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    waiting.queue = null;
    router.go('/');
    setLang('en');
  });

  it('the Queue is the first tab of the Decisions: links, and the one in view is said', async () => {
    comeIn();
    stubServer(memory());
    router.go('/queue');
    render(App);
    await screen.findByRole('list', { name: 'The proposals waiting' });

    // a navigation of its own, named: two links, each to its page — and no tab of a reader, which is a panel of the page one is on
    expect(within(tabs()).queryByRole('tab')).toBeNull();
    expect(saidOf(tabs())).toEqual([
      ['To decide', '/queue', 'page'],
      ['Decided', '/decisions', null],
    ]);
    // the page is titled as its tab is; the tab of the browser names the entry of the rail
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('To decide');
    expect(document.title).toBe('Decisions · engramma');

    // the tab of the Decisions: a step in the history, and the page that follows keeps its own title
    await fireEvent.click(within(tabs()).getByRole('link', { name: 'Decided' }));
    expect(window.location.pathname).toBe('/decisions');
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Decided');
    expect(saidOf(tabs())).toEqual([
      ['To decide', '/queue', null],
      ['Decided', '/decisions', 'page'],
    ]);
    await waitFor(() => expect(document.title).toBe('Decided · engramma'));

    // Back: the Queue again, and its tab is the one in view
    window.history.back();
    await waitFor(() => expect(window.location.pathname).toBe('/queue'));
    expect(saidOf(tabs())).toEqual([
      ['To decide', '/queue', 'page'],
      ['Decided', '/decisions', null],
    ]);
  });

  it('in Italian the tabs speak Italian, with no reload — and the title of the page with them', async () => {
    comeIn();
    stubServer(memory());
    router.go('/queue');
    render(App);
    await screen.findByRole('list', { name: 'The proposals waiting' });

    setLang('it');
    const control = await screen.findByRole('navigation', { name: 'Da decidere o decise' });
    expect(saidOf(control).map(([name]) => name)).toEqual(['Da decidere', 'Decise']);
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Da decidere');
    expect(document.title).toBe('Decisioni · engramma');
  });

  it('queue_item_shows_who_why_and_confidence', async () => {
    comeIn();
    stubServer(memory());
    const { container } = show();

    expect(await screen.findByRole('list', { name: 'The proposals waiting' })).toBeTruthy();
    const [first] = rows();
    // who asks, why, how sure, and what it is — and what it says, twice: its name and its text
    expect(within(first!).getByText('mcp:claude-code').closest('[dir="auto"]')).toBeTruthy();
    expect(within(first!).getByText('the user asked to remember it')).toBeTruthy();
    // how sure: the confidence in the words of the page — the engine's own word, in English, and no language said over it
    expect(within(first!).getByText('Confidence:')).toBeTruthy();
    expect(within(first!).getByText('stated').closest('[dir="auto"]')).toBeTruthy();
    expect(within(first!).getByText('stated').getAttribute('lang')).toBeNull();
    expect(within(first!).getByText('Fact')).toBeTruthy();
    // the name is the way to the note: the proposal's id is its note's, the server says
    expect(within(first!).getByRole('link', { name: 'Gaia prefers green tea' }).getAttribute('href')).toBe(
      `/notes/${noteId(101)}`,
    );
    expect(container.querySelector('.text')?.textContent).toBe('Gaia prefers green tea');
    // three wait, and every one of them can be decided, edited too
    expect(screen.getByText('3 proposals wait')).toBeTruthy();
    expect(screen.getAllByRole('button', { name: 'Accept' })).toHaveLength(3);
    expect(screen.getAllByRole('button', { name: 'Edit and accept' })).toHaveLength(3);
    // and the orange dot knows
    expect(waiting.queue).toBe(3);
  });

  it('queue_correction_shows_the_text_before', async () => {
    comeIn();
    stubServer(memory({ proposals: SHAPES }));
    show();
    await screen.findByRole('list', { name: 'The proposals waiting' });

    // a correction says so, and shows the text it would replace
    const withText = rows()[1]!;
    expect(within(withText).getByText('correction')).toBeTruthy();
    expect(within(withText).getByText('Before:')).toBeTruthy();
    expect(within(withText).getByText('Gaia lives in Milan').closest('[dir="auto"]')).toBeTruthy();
    // one whose target is gone is a correction all the same, with nothing to compare with
    const withoutText = rows()[2]!;
    expect(within(withoutText).getByText('correction')).toBeTruthy();
    expect(within(withoutText).queryByText('Before:')).toBeNull();
    // a new fact is none
    expect(within(rows()[0]!).queryByText('correction')).toBeNull();
    expect(within(rows()[0]!).queryByText('Before:')).toBeNull();
  });

  it('queue_shows_review_error', async () => {
    comeIn();
    stubServer(memory());
    show();
    await screen.findByRole('list', { name: 'The proposals waiting' });

    // the engine's words, as they are: English, whatever the language of the page, and as text
    const failed = rows()[2]!;
    expect(within(failed).getByText('The automatic review did not decide:')).toBeTruthy();
    expect(within(failed).getByText('the reviewer did not answer within 30 seconds').closest('[lang="en"]')).toBeTruthy();
    expect(within(rows()[0]!).queryByText('The automatic review did not decide:')).toBeNull();
  });

  it('edit_and_accept_sends_the_new_text', async () => {
    comeIn();
    const server = stubServer([[decision(102), { decision: 'accepted', op: noteId(201) }], ...memory()]);
    // a write needs the csrf: the way in is read first, as the app does before any page
    await api.start();
    show();
    await screen.findByRole('list', { name: 'The proposals waiting' });

    await fireEvent.click(button(rows()[1]!, 'Edit and accept'));
    const field = within(rows()[1]!).getByRole('textbox', {
      name: 'The text, as it will be kept',
    }) as HTMLTextAreaElement;
    // the text opens with what the proposal says
    expect(field.value).toBe('The Orione project starts in March');
    await fireEvent.input(field, { target: { value: 'The Orione project starts in April' } });
    await fireEvent.click(button(rows()[1]!, 'Accept with this text'));

    // the POST the helper sends: to the path of the document, with the decision and its text
    await waitFor(() => expect(times(server, decision(102))).toBe(1));
    expect(written(server, decision(102))).toMatchObject({
      method: 'POST',
      body: JSON.stringify({ decision: 'edit', text: 'The Orione project starts in April' }),
    });
  });

  it('failed_decision_shows_the_message_and_reloads', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    const server = stubServer([
      [decision(101), async () => {
        await inFlight;
        return refusal('decided');
      }],
      ...memory(),
    ]);
    await api.start();
    show();
    await screen.findByRole('list', { name: 'The proposals waiting' });

    await fireEvent.click(button(rows()[0]!, 'Accept'));
    // while it is in flight the buttons of that item wait — and only those
    expect(button(rows()[0]!, 'Accept').disabled).toBe(true);
    expect(button(rows()[0]!, 'Accept').getAttribute('aria-busy')).toBe('true');
    expect(button(rows()[1]!, 'Accept').disabled).toBe(false);

    // the server refuses: its message beside the item, in English; the button back; the list read again
    release();
    const said = await within(rows()[0]!).findByText(REFUSALS.decided.message);
    expect(said.closest('[role="alert"][lang="en"]')).toBeTruthy();
    const back = button(rows()[0]!, 'Accept');
    expect(back.disabled).toBe(false);
    expect(back.getAttribute('aria-busy')).toBe('false');
    expect(times(server, QUEUE())).toBe(2);
    // the item is still there, waiting: nothing else was asked
    expect(rows()).toHaveLength(3);
    expect(times(server, decision(102))).toBe(0);
  });

  it('a decided proposal leaves the queue, and the list is read again', async () => {
    comeIn();
    let proposals = BIG.proposals.proposals;
    const server = stubServer([
      [decision(101), { decision: 'accepted', op: noteId(201) }],
      [QUEUE(), () => ({ proposals })],
      ...memory(),
    ]);
    await api.start();
    show();
    await screen.findByRole('list', { name: 'The proposals waiting' });

    // the server will answer without the first
    proposals = proposals.slice(1);
    await fireEvent.click(button(rows()[0]!, 'Reject'));
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(written(server, decision(101))?.body).toBe(JSON.stringify({ decision: 'reject' }));
    expect(within(rows()[0]!).getByText('correction')).toBeTruthy();
    // and the dot follows
    expect(waiting.queue).toBe(2);
  });

  it('hostile_proposal_is_text', async () => {
    comeIn();
    const [tea, correction] = BIG.proposals.proposals;
    stubServer(
      memory({
        proposals: {
          proposals: [
            {
              ...tea!,
              proposer: HOSTILE.tag,
              reason: HOSTILE.braces,
              auto_failed: true,
              review_error: `${HOSTILE.braces} ${HOSTILE.tag}`,
              note: {
                ...tea!.note,
                title: HOSTILE.long,
                body: `${HOSTILE.braces}\n${HOSTILE.rtl}`,
                tags: [HOSTILE.tag],
                type: HOSTILE.rtl,
              },
            },
            { ...correction!, target_text: `${HOSTILE.tag} ${HOSTILE.rtl}` },
          ],
        },
      }),
    );
    const { container } = show();
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => {});

    await screen.findByRole('list', { name: 'The proposals waiting' });
    const [first, second] = rows();
    expect(within(first!).getByText(HOSTILE.tag, { selector: '.who' })).toBeTruthy();
    expect(within(first!).getByText(HOSTILE.braces, { selector: '.reason' })).toBeTruthy();
    expect(within(first!).getByText(`${HOSTILE.braces} ${HOSTILE.tag}`).closest('[lang="en"]')).toBeTruthy();
    expect(first!.querySelector('.text')?.textContent).toBe(`${HOSTILE.braces}\n${HOSTILE.rtl}`);
    expect(within(first!).getByText(HOSTILE.rtl, { selector: '.kind' })).toBeTruthy();
    expect(within(second!).getByText(`${HOSTILE.tag} ${HOSTILE.rtl}`)).toBeTruthy();
    // the name of ten thousand characters is cut by the class, kept whole
    const name = within(first!).getByText(HOSTILE.long);
    expect(name.classList.contains('cut')).toBe(true);
    expect(name.textContent).toBe(HOSTILE.long);

    // nothing executes, no element is born from any of it, and the page is whole
    expect(alert).not.toHaveBeenCalled();
    expect(document.querySelector('img')).toBeNull();
    expect(container.querySelector('[onerror]')).toBeNull();
    expect(container.querySelector('[src]')).toBeNull();
    for (const script of document.querySelectorAll('script')) {
      expect(script.getAttribute('src')?.startsWith('/assets/') ?? false).toBe(true);
    }
    for (const link of container.querySelectorAll('[href]')) {
      expect(link.getAttribute('href')?.startsWith('/')).toBe(true);
    }
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('To decide');
    expect(rows()).toHaveLength(2);
    alert.mockRestore();
  });

  it('the_shortcuts_act_on_the_current_item', async () => {
    comeIn();
    let proposals = BIG.proposals.proposals;
    const server = stubServer([
      [decision(101), { decision: 'accepted', op: noteId(201) }],
      [decision(102), () => refusal('decided')],
      [QUEUE(), () => ({ proposals })],
      ...memory(),
    ]);
    await api.start();
    router.go('/queue');
    show();
    await screen.findByRole('list', { name: 'The proposals waiting' });

    // the keys are named on the page
    expect(screen.getByText('Keys: j and k move, a accepts, r rejects, e edits, Enter opens the note.')).toBeTruthy();
    // the first item is the current one: marked, and said
    expect(current()).toEqual(['true', null, null]);
    expect(screen.getByRole('status').textContent).toBe('Item 1 of 3');

    // j moves down, k up, and k at the first stays
    await press('j');
    expect(current()).toEqual([null, 'true', null]);
    expect(screen.getByRole('status').textContent).toBe('Item 2 of 3');
    await press('k');
    await press('k');
    expect(current()).toEqual(['true', null, null]);
    expect(screen.getByRole('status').textContent).toBe('Item 1 of 3');

    // a accepts the current one: the POST the helper sends — and the server will answer without it
    proposals = proposals.slice(1);
    await press('a');
    await waitFor(() => expect(times(server, decision(101))).toBe(1));
    expect(written(server, decision(101))?.body).toBe(JSON.stringify({ decision: 'accept' }));
    // the first is gone, and the current one is what took its place
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(current()).toEqual(['true', null]);
    expect(within(rows()[0]!).getByText('correction')).toBeTruthy();

    // r rejects it — and a refusal leaves it there, said
    await press('r');
    await waitFor(() => expect(times(server, decision(102))).toBe(1));
    expect(written(server, decision(102))?.body).toBe(JSON.stringify({ decision: 'reject' }));
    await within(rows()[0]!).findByRole('alert');
    expect(current()).toEqual(['true', null]);

    // e opens the text of the current one, and the focus goes into it
    await press('e');
    const field = within(rows()[0]!).getByRole('textbox', {
      name: 'The text, as it will be kept',
    }) as HTMLTextAreaElement;
    await waitFor(() => expect(document.activeElement).toBe(field));

    // e pressed again, from outside the text: the focus goes back into it, and the words written stay
    await fireEvent.input(field, { target: { value: 'The Orione project starts in April' } });
    field.blur();
    await press('e');
    expect(field.value).toBe('The Orione project starts in April');
    await waitFor(() => expect(document.activeElement).toBe(field));

    // in a field the shortcuts are silent: a letter is a letter, and j does not move
    await fireEvent.keyDown(field, { key: 'a' });
    await fireEvent.keyDown(field, { key: 'j' });
    await fireEvent.keyDown(field, { key: 'r' });
    expect(times(server, decision(102))).toBe(1);
    expect(current()).toEqual(['true', null]);

    // nor under a modifier, nor held down
    await press('a', { ctrlKey: true });
    await press('r', { metaKey: true });
    await press('j', { altKey: true });
    await press('k', { shiftKey: true });
    await press('a', { repeat: true });
    expect(times(server, decision(102))).toBe(1);
    expect(current()).toEqual(['true', null]);

    // Enter belongs to what has the focus: on a button, it is the button's own
    field.blur();
    const accept = button(rows()[1]!, 'Accept');
    accept.focus();
    await fireEvent.keyDown(accept, { key: 'Enter' });
    expect(window.location.pathname).toBe('/queue');

    // on nothing that acts, Enter opens the note of the current item
    document.body.focus();
    await press('Enter');
    expect(window.location.pathname).toBe(`/notes/${noteId(102)}`);
  });

  it('r on a row in flight writes nothing more, and its buttons stay busy until the one write ends', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    const server = stubServer([
      [
        decision(101),
        async () => {
          await inFlight;
          return { decision: 'accepted', op: noteId(201) };
        },
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/queue');
    show();
    await screen.findByRole('list', { name: 'The proposals waiting' });

    // a: the write goes, and the row waits
    await press('a');
    expect(times(server, decision(101))).toBe(1);
    expect(button(rows()[0]!, 'Accept').disabled).toBe(true);

    // r on the same row while it is in flight — pressed, and held down: nothing more is written
    await press('r');
    await press('r', { repeat: true });
    expect(times(server, decision(101))).toBe(1);

    // the buttons stay busy until the one write ends: they do not come back in the middle of it
    expect(button(rows()[0]!, 'Reject').disabled).toBe(true);
    expect(button(rows()[0]!, 'Accept').getAttribute('aria-busy')).toBe('true');

    release();
    await waitFor(() => expect(times(server, QUEUE())).toBe(2));
    expect(times(server, decision(101))).toBe(1);
  });

  it('a on an open text accepts with the draft — and writes nothing while the draft is blank; the page says so beside the text', async () => {
    comeIn();
    const server = stubServer([[decision(101), { decision: 'accepted', op: noteId(201) }], ...memory()]);
    await api.start();
    router.go('/queue');
    show();
    await screen.findByRole('list', { name: 'The proposals waiting' });

    await press('e');
    const field = within(rows()[0]!).getByRole('textbox', {
      name: 'The text, as it will be kept',
    }) as HTMLTextAreaElement;
    // beside the text: what a means while it is open
    expect(within(rows()[0]!).getByText('Press a to accept with this text.')).toBeTruthy();

    // the text emptied, and the focus out of it: a is silent, as the way to confirm is closed
    await fireEvent.input(field, { target: { value: '   ' } });
    expect(button(rows()[0]!, 'Accept with this text').disabled).toBe(true);
    field.blur();
    await press('a');
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(server.fetch.mock.calls.some(([asked]) => asked === decision(101))).toBe(false);

    // with words in it: a accepts with them
    await fireEvent.input(field, { target: { value: 'Gaia prefers black tea' } });
    field.blur();
    await press('a');
    await waitFor(() => expect(times(server, decision(101))).toBe(1));
    expect(written(server, decision(101))?.body).toBe(JSON.stringify({ decision: 'edit', text: 'Gaia prefers black tea' }));
  });

  it('a decision that removes the row that held the focus keeps the focus in the list, and «Item n of m» follows', async () => {
    comeIn();
    let proposals = BIG.proposals.proposals;
    const server = stubServer([
      [decision(101), { decision: 'accepted', op: noteId(201) }],
      [decision(102), { decision: 'accepted', op: noteId(202) }],
      [decision(103), { decision: 'accepted', op: noteId(203) }],
      [QUEUE(), () => ({ proposals })],
      ...memory(),
    ]);
    await api.start();
    router.go('/queue');
    show();
    await screen.findByRole('list', { name: 'The proposals waiting' });
    const said = (): string => screen.getByRole('status').textContent ?? '';

    // the second row is the current one, and holds the focus on its way
    await press('j');
    expect(said()).toBe('Item 2 of 3');
    const accept = button(rows()[1]!, 'Accept');
    accept.focus();
    expect(document.activeElement).toBe(accept);

    // it is decided and it leaves: the row that took its place has the focus, and the place is said again
    proposals = proposals.filter((proposal) => proposal.id !== noteId(102));
    await fireEvent.click(accept);
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(said()).toBe('Item 2 of 2');
    await waitFor(() => expect(document.activeElement).toBe(rows()[1]));
    expect(rows()[1]!.getAttribute('aria-current')).toBe('true');

    // the last of them leaves: the one before it takes the focus
    proposals = [proposals[0]!];
    const last = rows()[1]!;
    button(last, 'Accept').focus();
    await fireEvent.click(button(last, 'Accept'));
    await waitFor(() => expect(rows()).toHaveLength(1));
    expect(said()).toBe('Item 1 of 1');
    await waitFor(() => expect(document.activeElement).toBe(rows()[0]));

    // and the last row: the heading of the list takes the focus — the rows are gone, the page is not
    proposals = [];
    const only = rows()[0]!;
    button(only, 'Accept').focus();
    await fireEvent.click(button(only, 'Accept'));
    const heading = await screen.findByRole('heading', { level: 2, name: 'Nothing waits for a decision' });
    await waitFor(() => expect(document.activeElement).toBe(heading));
    expect(screen.queryByRole('status')).toBeNull();
    expect(times(server, decision(101))).toBe(1);
    expect(times(server, decision(102))).toBe(1);
    expect(times(server, decision(103))).toBe(1);
  });

  it('an_empty_queue_says_so', async () => {
    comeIn();
    stubServer(memory(EMPTY));
    show();

    expect(await screen.findByText('Nothing waits for a decision')).toBeTruthy();
    // no list of proposals — the tabs of the Decisions are the one list the page has
    expect(screen.queryByRole('list', { name: 'The proposals waiting' })).toBeNull();
    // no keys to name, when there is nothing to act on
    expect(screen.queryByText(/Keys:/)).toBeNull();
    expect(screen.queryByRole('status')).toBeNull();
    expect(waiting.queue).toBe(0);
  });

  it('a_queue_that_cannot_be_read_says_so', async () => {
    comeIn();
    stubServer([[QUEUE(), refused(500, 'ENGINE', 'the engine could not read the queue')], ...memory()]);
    show();

    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The proposals to decide could not be read.');
    expect(within(said).getByText('the engine could not read the queue').closest('[lang="en"]')).toBeTruthy();
    expect(screen.queryByRole('list', { name: 'The proposals waiting' })).toBeNull();
    expect(waiting.queue).toBeNull();
  });

  it('a_failed_read_offers_try_again', async () => {
    comeIn();
    stubServer([[QUEUE(), () => refused(500, 'ENGINE', 'the engine could not read the queue')]]);
    show();

    // the alert alone: the page's words, the server's in English —, and the way out in it. Nothing else is said
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The proposals to decide could not be read.');
    expect(within(said).getByText('the engine could not read the queue').closest('[lang="en"]')).toBeTruthy();
    const again = within(said).getByRole('button', { name: 'Try again' });
    expect(again.getAttribute('type')).toBe('button');
    expect(screen.getAllByRole('alert')).toEqual([said]);
    expect(screen.queryByRole('list', { name: 'The proposals waiting' })).toBeNull();
    expect(screen.queryByText('Nothing waits for a decision')).toBeNull();
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('try_again_asks_the_same_addresses_and_the_focus_goes_to_the_heading', async () => {
    comeIn();
    let readings = 0;
    const server = stubServer([
      // fails once, then answers
      [QUEUE(), () => (++readings === 1 ? refused(500, 'ENGINE', 'the engine could not read the queue') : BIG.proposals)],
    ]);
    show();
    const said = await screen.findByRole('alert');

    // the focus reaches the way out, and presses it
    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    // the same address, once more, and nothing else; the answer lands: the alert goes, the rows are there
    await screen.findByRole('list', { name: 'The proposals waiting' });
    expect(screen.queryByRole('alert')).toBeNull();
    expect(server.asked).toEqual([QUEUE(), QUEUE()]);
    // and the focus went to the title of the page — no row is waited for —; the dot follows
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
    expect(waiting.queue).toBe(3);
  });

  it('a_failed_re_read_after_a_write_keeps_the_rows_and_the_place', async () => {
    comeIn();
    let readings = 0;
    const server = stubServer([
      [decision(101), { decision: 'accepted', op: noteId(201) }],
      [
        QUEUE(),
        () => {
          readings += 1;
          if (readings === 2) return refused(500, 'ENGINE', 'the engine could not read the queue');
          return readings === 1 ? BIG.proposals : { proposals: BIG.proposals.proposals.slice(1) };
        },
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/queue');
    show();
    await screen.findByRole('list', { name: 'The proposals waiting' });
    const said = (): string => screen.getByRole('status').textContent ?? '';

    // the first row holds the focus on its way
    const accept = button(rows()[0]!, 'Accept');
    accept.focus();
    expect(document.activeElement).toBe(accept);
    await fireEvent.click(accept);

    // the decision is written; the reading that follows fails: said by the alert — over the rows, which stay —, and the focus stays where it was
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('The proposals to decide could not be read.');
    expect(within(alert).getByText('the engine could not read the queue').closest('[lang="en"]')).toBeTruthy();
    expect(within(alert).getByRole('button', { name: 'Try again' })).toBeTruthy();
    expect(rows()).toHaveLength(3);
    expect(document.activeElement).toBe(accept);
    expect(times(server, QUEUE())).toBe(2);
    expect(waiting.queue).toBe(3);

    // «Try again»: the reading lands, the row that left gives its place to the one that took it — as after a good re-read
    await fireEvent.click(within(alert).getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(screen.queryByRole('alert')).toBeNull();
    expect(times(server, QUEUE())).toBe(3);
    expect(within(rows()[0]!).getByText('correction')).toBeTruthy();
    expect(said()).toBe('Item 1 of 2');
    expect(document.activeElement).toBe(rows()[0]);
    expect(rows()[0]!.getAttribute('aria-current')).toBe('true');
  });

  it('«Try again» after a refused decision whose reading failed gives the focus back to the row that held it', async () => {
    comeIn();
    let readings = 0;
    const server = stubServer([
      [decision(101), () => refusal('decided')],
      [QUEUE(), () => (++readings === 2 ? refused(500, 'ENGINE', 'the engine could not read the queue') : BIG.proposals)],
      ...memory(),
    ]);
    await api.start();
    router.go('/queue');
    show();
    await screen.findByRole('list', { name: 'The proposals waiting' });
    const accept = button(rows()[0]!, 'Accept');
    accept.focus();
    await fireEvent.click(accept);

    // refused, and the reading that follows fails: two alerts — the server's beside the row, the page's over the list —; the rows stay, and the focus on the button
    const again = await screen.findByRole('button', { name: 'Try again' });
    const alert = again.closest('[role="alert"]') as HTMLElement;
    expect(alert.textContent).toContain('The proposals to decide could not be read.');
    expect(within(rows()[0]!).getByRole('alert').textContent).toBe(REFUSALS.decided.message);
    expect(rows()).toHaveLength(3);
    expect(document.activeElement).toBe(accept);

    // the focus goes to «Try again», and presses it: the reading lands, the row is still there — and the focus goes back to it, not to the title
    again.focus();
    await fireEvent.click(again);
    await waitFor(() => expect(times(server, QUEUE())).toBe(3));
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull());
    expect(rows()).toHaveLength(3);
    expect(document.activeElement).toBe(rows()[0]);
  });

  it('«Try again» pressed with the focus elsewhere leaves it there: the alert says nothing to the page', async () => {
    comeIn();
    let readings = 0;
    stubServer([
      [QUEUE(), () => (++readings === 1 ? refused(500, 'ENGINE', 'the engine could not read the queue') : BIG.proposals)],
    ]);
    show();
    const said = await screen.findByRole('alert');

    // the focus is elsewhere — on a field that is not the alert's — when the way out is pressed
    const field = document.createElement('input');
    document.body.append(field);
    field.focus();
    await fireEvent.click(within(said).getByRole('button', { name: 'Try again' }));

    // the answer lands, the alert goes — and the focus stays on the field: the title does not take it
    expect(await screen.findByRole('list', { name: 'The proposals waiting' })).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(document.activeElement).toBe(field);
    field.remove();
  });
});
