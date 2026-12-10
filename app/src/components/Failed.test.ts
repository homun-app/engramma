// SPDX-License-Identifier: Apache-2.0

// The alert of a failed read (`Failed`): heard as it arrives, with the
// words of the page and the server's — in English, whatever the language
// —, and «Try again», which calls the page and nothing else. It owns its
// presence — no message, no alert —, and it says the page when it goes
// with the focus inside it, BEFORE it leaves the document, so that the
// page moves it — and says nothing when the focus is elsewhere.

import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../i18n';
import Failed from './Failed.svelte';

describe('the alert of a failed read', () => {
  afterEach(() => {
    setLang('en');
  });

  it('says what could not be read and why — the server’s words in English —, and offers to try again', async () => {
    const again = vi.fn();
    const { container } = render(Failed, {
      title: 'The proposals to decide could not be read.',
      message: 'the engine could not read the queue',
      again,
      onGone: () => undefined,
    });

    // the alert is the whole of it, and it is heard as it arrives
    const alert = screen.getByRole('alert');
    expect(container.firstElementChild).toBe(alert);
    expect(alert.classList.contains('failed')).toBe(true);
    expect(within(alert).getByText('The proposals to decide could not be read.')).toBeTruthy();
    expect(within(alert).getByText('the engine could not read the queue').closest('[lang="en"]')).toBeTruthy();

    // one way out, under the words: it calls the page, and nothing else
    const button = within(alert).getByRole('button', { name: 'Try again' });
    expect(button.getAttribute('type')).toBe('button');
    expect(within(alert).getAllByRole('button')).toHaveLength(1);
    expect(again).not.toHaveBeenCalled();
    await fireEvent.click(button);
    expect(again).toHaveBeenCalledTimes(1);

    // the words are handed on as they are — the page's in its own language, the server's in English —; the button's are the app's: in Italian, with no reload, the same element
    setLang('it');
    flushSync();
    expect(within(alert).getByText('The proposals to decide could not be read.')).toBeTruthy();
    expect(within(alert).getByRole('button', { name: 'Riprova' })).toBe(button);
    expect(within(alert).getByText('the engine could not read the queue').closest('[lang="en"]')).toBeTruthy();
  });

  it('a focus that went elsewhere is not the alert’s when it goes — not even when what took it has left', async () => {
    const onGone = vi.fn();
    const view = render(Failed, {
      title: 'The proposals to decide could not be read.',
      message: 'the engine could not read the queue',
      again: () => undefined,
      onGone,
    });

    // the focus came to «Try again», then went to a field of the page — and the field left: nothing is said of that, and the focus is nobody's
    within(screen.getByRole('alert')).getByRole('button', { name: 'Try again' }).focus();
    const field = document.createElement('input');
    document.body.append(field);
    field.focus();
    field.remove();
    expect(document.activeElement).toBe(document.body);

    // the alert goes: it does not hold the focus, and says nothing — a focus the page lost is the page's
    await view.rerender({ title: 'The proposals to decide could not be read.', message: null, again: () => undefined, onGone });
    expect(onGone).not.toHaveBeenCalled();
  });

  it('says the page when it goes with the focus inside it — and says nothing when the focus is elsewhere', async () => {
    const onGone = vi.fn();
    const words = { title: 'The proposals to decide could not be read.', message: 'the engine could not read the queue' };
    const show = (): ReturnType<typeof render> => render(Failed, { ...words, again: () => undefined, onGone });

    // nothing has the focus when it goes: nothing is said
    await show().rerender({ ...words, message: null });
    expect(onGone).not.toHaveBeenCalled();

    // the focus is on «Try again» when it goes: the page is told — once —, before the alert leaves the document
    const held = show();
    within(screen.getByRole('alert')).getByRole('button', { name: 'Try again' }).focus();
    await held.rerender({ ...words, message: null });
    expect(screen.queryByRole('alert')).toBeNull();
    expect(onGone).toHaveBeenCalledTimes(1);

    // the focus came to «Try again», and went elsewhere before the alert did: its going says nothing more
    const left = show();
    within(screen.getByRole('alert')).getByRole('button', { name: 'Try again' }).focus();
    const field = document.createElement('input');
    document.body.append(field);
    field.focus();
    await left.rerender({ ...words, message: null });
    expect(onGone).toHaveBeenCalledTimes(1);
    field.remove();
  });

  it('says the page while the alert is still in the document: the focus is on its button at the call', async () => {
    /** What the page sees at the call: the alert is in the document, and it is what holds the focus. */
    const seen: { connected: boolean; focusInside: boolean }[] = [];
    const words = { title: 'The proposals to decide could not be read.', message: 'the engine could not read the queue' };
    const alert = (): HTMLElement => screen.getByRole('alert');
    const view = render(Failed, {
      ...words,
      again: () => undefined,
      onGone: () => {
        seen.push({ connected: alert().isConnected, focusInside: alert().contains(document.activeElement) });
      },
    });
    within(alert()).getByRole('button', { name: 'Try again' }).focus();

    // the alert goes: the page is told once — while the alert is still in the document, the focus still on its button
    await view.rerender({ ...words, message: null });
    expect(seen).toEqual([{ connected: true, focusInside: true }]);
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('says nothing when the focus is elsewhere: on a button of the page, or on nobody', async () => {
    const onGone = vi.fn();
    const words = { title: 'The proposals to decide could not be read.', message: 'the engine could not read the queue' };
    const show = (): ReturnType<typeof render> => render(Failed, { ...words, again: () => undefined, onGone });

    // the focus is on a button of the page — a row's —, outside the alert: its going says nothing, and the focus stays there
    const row = document.createElement('button');
    document.body.append(row);
    row.focus();
    await show().rerender({ ...words, message: null });
    expect(onGone).not.toHaveBeenCalled();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(document.activeElement).toBe(row);
    row.remove();

    // nothing has the focus when it goes: nothing is said
    expect(document.activeElement).toBe(document.body);
    await show().rerender({ ...words, message: null });
    expect(onGone).not.toHaveBeenCalled();
  });

  it('says nothing when the words change and the alert stays: the focus stays on «Try again»', async () => {
    const onGone = vi.fn();
    const words = { title: 'The proposals to decide could not be read.', again: () => undefined, onGone };
    const view = render(Failed, { ...words, message: 'the engine could not read the queue' });
    const button = within(screen.getByRole('alert')).getByRole('button', { name: 'Try again' });
    button.focus();

    // the read was asked again, and failed with other words: the same alert, the same button
    await view.rerender({ ...words, message: 'the engine still could not read the queue' });
    expect(onGone).not.toHaveBeenCalled();
    expect(within(screen.getByRole('alert')).getByText('the engine still could not read the queue').closest('[lang="en"]')).toBeTruthy();
    expect(within(screen.getByRole('alert')).getByRole('button', { name: 'Try again' })).toBe(button);
    expect(document.activeElement).toBe(button);
  });

  it('says nothing when the page goes with it: the alert tells of its own going, never of the page’s', () => {
    const onGone = vi.fn();
    const view = render(Failed, {
      title: 'The proposals to decide could not be read.',
      message: 'the engine could not read the queue',
      again: () => undefined,
      onGone,
    });
    within(screen.getByRole('alert')).getByRole('button', { name: 'Try again' }).focus();

    view.unmount();
    expect(onGone).not.toHaveBeenCalled();
  });
});
