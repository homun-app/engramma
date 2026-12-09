// SPDX-License-Identifier: Apache-2.0

// `QueueList`, the rows of a queue — for two senses, and knowing neither:
// it is given items and actions, and shows what an item carries, the
// buttons it was given, a refusal beside it, and the way to edit its text.
// Nothing in it says «proposal»: a row is what the page built, and the
// list around it is the page's.

import { fireEvent, render, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { tick } from 'svelte';
import { setLang } from '../i18n';
import { HOSTILE, noteId } from '../lib/fixtures';
import { DECIDE, DECIDE_AND_EDIT, type QueueItem } from '../lib/queue';
import { router } from '../router.svelte';
import QueueList from './QueueList.svelte';

const TEA: QueueItem = {
  id: noteId(1),
  text: 'Gaia prefers green tea',
  title: 'Gaia prefers green tea',
  who: 'mcp:claude-code',
  why: 'the user asked to remember it',
  confidence: 'stated',
  correction: false,
  kind: 'fact',
};
const MARCH: QueueItem = {
  id: noteId(5),
  text: 'The Orione project starts in March',
  who: 'mcp:codex',
  correction: true,
  before: 'The Orione project starts in February',
};

type Given = {
  actions?: typeof DECIDE;
  busy?: Set<string>;
  errors?: Map<string, string>;
};

/** The rows, as a page hands them: the page's list around them is not the component's. */
function show(items: QueueItem[], { actions = DECIDE, busy, errors }: Given = {}) {
  const onAction = vi.fn<(item: QueueItem, action: string, payload?: { text?: string }) => void>();
  const view = render(QueueList, {
    items,
    actions,
    busy: busy ?? new Set<string>(),
    errors: errors ?? new Map<string, string>(),
    onAction,
  });
  /** The rows: the component renders `<li>` after `<li>`, and nothing else. */
  const rows = (): HTMLElement[] => Array.from(view.container.children) as HTMLElement[];
  return { ...view, onAction, rows };
}

/** A button of a row, by its name. */
function button(row: HTMLElement, name: string): HTMLButtonElement {
  return within(row).getByRole('button', { name }) as HTMLButtonElement;
}

/** The way to edit, as the page hands it. */
const EDIT = DECIDE_AND_EDIT;

describe('QueueList', () => {
  afterEach(() => {
    router.go('/');
    setLang('en');
  });

  it('a row shows what an item says, who asks, why, how sure and what it is — and the buttons it was given', () => {
    const { rows } = show([TEA]);
    const [row] = rows();

    // the name is the way to the note, and the text is there as it was written
    expect(within(row!).getByRole('link', { name: 'Gaia prefers green tea' }).getAttribute('href')).toBe(
      `/notes/${noteId(1)}`,
    );
    expect(within(row!).getByText('Gaia prefers green tea', { selector: '.text' })).toBeTruthy();
    expect(within(row!).getByText('mcp:claude-code')).toBeTruthy();
    expect(within(row!).getByText('the user asked to remember it')).toBeTruthy();
    expect(within(row!).getByText('Why:')).toBeTruthy();
    // how sure: the confidence in the words of the page — the engine's own word, in English, and no language said over it
    expect(within(row!).getByText('Confidence:')).toBeTruthy();
    expect(within(row!).getByText('stated').closest('[dir="auto"]')).toBeTruthy();
    expect(within(row!).getByText('stated').getAttribute('lang')).toBeNull();
    // the type in the words of the page, on its chip — a word of the engine stays English on its own side
    expect(within(row!).getByText('Fact').closest('.kind.chip')).toBeTruthy();
    // Accept is the primary, Reject the quiet one
    expect(within(row!).getByRole('button', { name: 'Accept' }).classList.contains('button')).toBe(true);
    expect(button(row!, 'Reject').classList.contains('button-quiet')).toBe(true);
    // the two the Home decides with: no way to edit here
    expect(within(row!).queryByRole('button', { name: 'Edit and accept' })).toBeNull();
  });

  it('the buttons are the ones given: none, two, or three — and a click hands the action on', async () => {
    const quiet = show([TEA], { actions: [] });
    expect(within(quiet.rows()[0]!).queryByRole('button')).toBeNull();
    quiet.unmount();

    const { rows, onAction } = show([TEA, MARCH], { actions: EDIT });
    expect(within(rows()[0]!).getAllByRole('button').map((it) => it.textContent)).toEqual([
      'Accept',
      'Reject',
      'Edit and accept',
    ]);

    await fireEvent.click(button(rows()[1]!, 'Accept'));
    expect(onAction).toHaveBeenCalledWith(MARCH, 'accept');
    await fireEvent.click(button(rows()[1]!, 'Reject'));
    expect(onAction).toHaveBeenCalledWith(MARCH, 'reject');
    // the way to edit opens the text: nothing is handed on until it is confirmed
    expect(onAction).toHaveBeenCalledTimes(2);
  });

  it('a correction says so, and shows the text before', () => {
    const { rows } = show([TEA, MARCH], { actions: [] });

    expect(within(rows()[1]!).getByText('correction')).toBeTruthy();
    expect(within(rows()[1]!).getByText('Before:')).toBeTruthy();
    expect(within(rows()[1]!).getByText('The Orione project starts in February')).toBeTruthy();
    expect(within(rows()[0]!).queryByText('correction')).toBeNull();
    expect(within(rows()[0]!).queryByText('Before:')).toBeNull();
  });

  it("a review that did not decide says why, in the engine's words and in English", () => {
    const { rows } = show([
      { ...MARCH, reviewError: 'the reviewer did not answer within 30 seconds' },
    ]);
    const [row] = rows();

    expect(within(row!).getByText('The automatic review did not decide:')).toBeTruthy();
    expect(within(row!).getByText('the reviewer did not answer within 30 seconds').closest('[lang="en"]')).toBeTruthy();
  });

  it('an item whose write is in flight waits — and only it: its buttons are disabled, say they are busy, and keep their names', () => {
    const { rows } = show([TEA, MARCH], { busy: new Set([TEA.id]) });

    const busy = button(rows()[0]!, 'Accept');
    expect(busy.disabled).toBe(true);
    expect(busy.getAttribute('aria-busy')).toBe('true');
    expect(busy.textContent).toBe('Accept');
    expect(button(rows()[0]!, 'Reject').disabled).toBe(true);
    expect(button(rows()[1]!, 'Accept').disabled).toBe(false);
    expect(button(rows()[1]!, 'Accept').getAttribute('aria-busy')).toBe('false');
  });

  it('a refusal is said beside its item, as an alert in English — and nowhere else', () => {
    const { rows } = show([TEA, MARCH], { errors: new Map([[MARCH.id, 'decided already']]) });

    const said = within(rows()[1]!).getByRole('alert');
    expect(said.textContent).toBe('decided already');
    expect(within(said).getByText('decided already').closest('[lang="en"]')).toBeTruthy();
    expect(within(rows()[0]!).queryByRole('alert')).toBeNull();
  });

  it('edit and accept opens the text — the whole of it, and the focus in it — and hands the new text on', async () => {
    const { rows, onAction } = show([TEA, MARCH], { actions: EDIT });

    await fireEvent.click(button(rows()[1]!, 'Edit and accept'));
    const field = within(rows()[1]!).getByRole('textbox', { name: 'The text, as it will be kept' }) as HTMLTextAreaElement;
    expect(field.value).toBe('The Orione project starts in March');
    await waitFor(() => expect(document.activeElement).toBe(field));
    // beside the text: what a means while it is open
    expect(within(rows()[1]!).getByText('Press a to accept with this text.')).toBeTruthy();
    // while the text is open the other buttons of the item give way to it
    expect(within(rows()[1]!).queryByRole('button', { name: 'Accept' })).toBeNull();
    expect(within(rows()[0]!).getByRole('button', { name: 'Accept' })).toBeTruthy();

    await fireEvent.input(field, { target: { value: 'The Orione project starts in April' } });
    await fireEvent.click(button(rows()[1]!, 'Accept with this text'));

    expect(onAction).toHaveBeenCalledTimes(1);
    expect(onAction).toHaveBeenCalledWith(MARCH, 'edit', { text: 'The Orione project starts in April' });
  });

  it('the way to confirm is closed while the text is blank: the server takes no edit without one', async () => {
    const { rows } = show([MARCH], { actions: EDIT });
    await fireEvent.click(button(rows()[0]!, 'Edit and accept'));

    const field = within(rows()[0]!).getByRole('textbox') as HTMLTextAreaElement;
    await fireEvent.input(field, { target: { value: '  ' } });
    expect(button(rows()[0]!, 'Accept with this text').disabled).toBe(true);
    await fireEvent.input(field, { target: { value: 'The Orione project starts in April' } });
    expect(button(rows()[0]!, 'Accept with this text').disabled).toBe(false);
  });

  it('a long name is cut for a reader, and kept whole for the eye', () => {
    const short = show([{ ...TEA, title: 'Gaia prefers green tea' }], { actions: [] });
    // a name that fits is its own name: nothing is said over it
    expect(within(short.rows()[0]!).getByRole('link', { name: 'Gaia prefers green tea' }).getAttribute('aria-label')).toBeNull();
    short.unmount();

    const { rows } = show([{ ...TEA, title: HOSTILE.long }], { actions: [] });
    const link = rows()[0]!.querySelector('a')!;
    // the eye keeps the whole of it, cut by the class; a reader hears the first characters, and the mark of the rest
    expect(link.textContent).toBe(HOSTILE.long);
    expect(link.classList.contains('cut')).toBe(true);
    expect(link.getAttribute('aria-label')).toBe(`${'x'.repeat(79)}…`);
  });

  it('cancel, or Escape, closes the text and sends nothing — and the focus goes back to the way to edit', async () => {
    const { rows, onAction } = show([MARCH], { actions: EDIT });

    await fireEvent.click(button(rows()[0]!, 'Edit and accept'));
    await fireEvent.input(within(rows()[0]!).getByRole('textbox'), { target: { value: 'changed' } });
    await fireEvent.click(button(rows()[0]!, 'Cancel'));
    expect(within(rows()[0]!).queryByRole('textbox')).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(button(rows()[0]!, 'Edit and accept')));

    await fireEvent.click(button(rows()[0]!, 'Edit and accept'));
    await fireEvent.keyDown(within(rows()[0]!).getByRole('textbox'), { key: 'Escape' });
    expect(within(rows()[0]!).queryByRole('textbox')).toBeNull();

    expect(onAction).not.toHaveBeenCalled();
  });

  it('while the edited text is being written the way to confirm waits; it closes when the write ends well, and stays on a refusal', async () => {
    const first = show([MARCH], { actions: EDIT });
    await fireEvent.click(button(first.rows()[0]!, 'Edit and accept'));
    await fireEvent.click(button(first.rows()[0]!, 'Accept with this text'));

    // in flight
    await first.rerender({ busy: new Set([MARCH.id]) });
    const confirm = button(first.rows()[0]!, 'Accept with this text');
    expect(confirm.disabled).toBe(true);
    expect(confirm.getAttribute('aria-busy')).toBe('true');

    // the write ended well: the text closes by itself
    await first.rerender({ busy: new Set() });
    expect(first.container.querySelector('textarea')).toBeNull();
    first.unmount();

    // a refusal: the text stays, with its text, and the server says why beside it
    const second = show([MARCH], { actions: EDIT });
    await fireEvent.click(button(second.rows()[0]!, 'Edit and accept'));
    await fireEvent.input(within(second.rows()[0]!).getByRole('textbox'), { target: { value: 'changed' } });
    await second.rerender({ busy: new Set([MARCH.id]) });
    await second.rerender({
      busy: new Set(),
      errors: new Map([[MARCH.id, 'decided already']]),
    });
    const field = within(second.rows()[0]!).getByRole('textbox') as HTMLTextAreaElement;
    expect(field.value).toBe('changed');
    expect(within(second.rows()[0]!).getByRole('alert').textContent).toBe('decided already');
    expect(button(second.rows()[0]!, 'Accept with this text').disabled).toBe(false);
  });

  it('the type of a row follows the language, and one the app does not know is shown as it came', async () => {
    const { rows, unmount } = show([TEA]);
    expect(within(rows()[0]!).getByText('Fact')).toBeTruthy();
    setLang('it');
    await tick();
    expect(within(rows()[0]!).getByText('Fatto')).toBeTruthy();
    unmount();
    setLang('en');

    // a free string from the server: as it is, as text
    const other = show([{ ...TEA, kind: 'recipe' }]);
    expect(within(other.rows()[0]!).getByText('recipe')).toBeTruthy();
  });

  it('how sure a row is follows the language — «Confidenza: dedotta» — and a confidence the app does not know is the engine’s word, in English', async () => {
    /** What a row says of how sure it is: its label and its word. */
    const said = (row: HTMLElement): string => (row.querySelector('.confidence')?.textContent ?? '').replace(/\s+/g, ' ').trim();
    const { rows, unmount } = show([{ ...TEA, confidence: 'inferred' }]);

    expect(said(rows()[0]!)).toBe('Confidence: inferred');
    // a word the app knows is the page's own: no language is said over it
    expect(rows()[0]!.querySelector('.sure')?.getAttribute('lang')).toBeNull();

    // the same row, in Italian: the engine's word says what it means
    setLang('it');
    await tick();
    expect(said(rows()[0]!)).toBe('Confidenza: dedotta');
    expect(rows()[0]!.querySelector('.sure')?.getAttribute('lang')).toBeNull();
    unmount();
    setLang('en');

    // a free string from the server: as it came, in English — on its own side, whatever the language
    const other = show([{ ...TEA, confidence: 'guessed' }]);
    expect(said(other.rows()[0]!)).toBe('Confidence: guessed');
    expect(within(other.rows()[0]!).getByText('guessed').closest('[lang="en"][dir="auto"]')).toBeTruthy();
    setLang('it');
    await tick();
    expect(said(other.rows()[0]!)).toBe('Confidenza: guessed');
    expect(within(other.rows()[0]!).getByText('guessed').closest('[lang="en"][dir="auto"]')).toBeTruthy();
  });

  it('hostile text is text: every name from the memory is shown as it is, on its own side, and nothing is born from it', () => {
    const { container, rows } = show(
      [
        {
          ...TEA,
          title: HOSTILE.tag,
          text: `${HOSTILE.braces}\n${HOSTILE.rtl}`,
          who: HOSTILE.rtl,
          why: HOSTILE.braces,
          kind: HOSTILE.tag,
          confidence: HOSTILE.rtl,
          correction: true,
          before: HOSTILE.long,
          reviewError: HOSTILE.tag,
        },
      ],
      { actions: EDIT },
    );
    const [row] = rows();
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => {});

    expect(within(row!).getByRole('link', { name: HOSTILE.tag }).textContent).toBe(HOSTILE.tag);
    // its lines are kept
    expect(row!.querySelector('.text')?.textContent).toBe(`${HOSTILE.braces}\n${HOSTILE.rtl}`);
    expect(within(row!).getByText(HOSTILE.braces, { selector: '.reason' })).toBeTruthy();
    expect(within(row!).getByText(HOSTILE.long).classList.contains('cut')).toBe(true);

    // nothing executes, and no element comes from it
    expect(alert).not.toHaveBeenCalled();
    expect(document.querySelector('img')).toBeNull();
    expect(container.querySelector('[onerror], [src]')).toBeNull();
    for (const link of container.querySelectorAll('[href]')) {
      expect(link.getAttribute('href')?.startsWith('/notes/')).toBe(true);
    }
    // every name from the memory carries dir="auto" — the confidence too, here a word the app does not know: as it is, in English
    for (const selector of ['.name a', '.text', '.who', '.reason', '.before', '.review', '.kind', '.sure']) {
      expect(row!.querySelector(selector)?.getAttribute('dir'), selector).toBe('auto');
    }
    expect(within(row!).getByText(HOSTILE.rtl, { selector: '.sure' }).closest('[lang="en"]')).toBeTruthy();
    alert.mockRestore();
  });
});
