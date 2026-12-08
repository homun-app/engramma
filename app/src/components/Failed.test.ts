// SPDX-License-Identifier: Apache-2.0

// The alert of a failed read (`Failed`): heard as it arrives, with the
// words of the page and the server's — in English, whatever the language
// —, and «Try again», which calls the page and nothing else. It says the
// page when it goes with the focus it held, so that the page moves it —
// and says nothing when the focus is elsewhere.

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
      title: 'The queue could not be read.',
      message: 'the engine could not read the queue',
      again,
      onGone: () => undefined,
    });

    // the alert is the whole of it, and it is heard as it arrives
    const alert = screen.getByRole('alert');
    expect(container.firstElementChild).toBe(alert);
    expect(alert.classList.contains('failed')).toBe(true);
    expect(within(alert).getByText('The queue could not be read.')).toBeTruthy();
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
    expect(within(alert).getByText('The queue could not be read.')).toBeTruthy();
    expect(within(alert).getByRole('button', { name: 'Riprova' })).toBe(button);
    expect(within(alert).getByText('the engine could not read the queue').closest('[lang="en"]')).toBeTruthy();
  });

  it('a focus that went elsewhere is not the alert’s when it goes — not even when what took it has left', () => {
    const onGone = vi.fn();
    const view = render(Failed, {
      title: 'The queue could not be read.',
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
    view.unmount();
    expect(onGone).not.toHaveBeenCalled();
  });

  it('says the page when it goes with the focus it held — and says nothing when the focus is elsewhere', () => {
    const onGone = vi.fn();
    const words = { title: 'The queue could not be read.', message: 'the engine could not read the queue' };
    const show = (): ReturnType<typeof render> => render(Failed, { ...words, again: () => undefined, onGone });

    // nothing has the focus when it goes: nothing is said
    show().unmount();
    expect(onGone).not.toHaveBeenCalled();

    // the focus is on «Try again» when it goes: the page is told — once —, though the alert is gone by then
    const held = show();
    within(screen.getByRole('alert')).getByRole('button', { name: 'Try again' }).focus();
    held.unmount();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(onGone).toHaveBeenCalledTimes(1);

    // the focus came to «Try again», and went elsewhere before the alert did: its going says nothing more
    const left = show();
    within(screen.getByRole('alert')).getByRole('button', { name: 'Try again' }).focus();
    const field = document.createElement('input');
    document.body.append(field);
    field.focus();
    left.unmount();
    expect(onGone).toHaveBeenCalledTimes(1);
    field.remove();
  });
});
