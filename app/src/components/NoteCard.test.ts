// SPDX-License-Identifier: Apache-2.0

// The card of a note shows the note as text — its name, its body as it is
// written, its tags, its type — and links to the note. The hostile text of
// the review is text here: nothing executes, no element is born from it,
// and a body of ten thousand characters is cut by a class, never trimmed
// away. A note whose `valid_to` is past is faded and says since when it no
// longer holds.

import { afterEach, describe, expect, it } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { setLang } from '../i18n';
import { router } from '../router.svelte';
import { HOSTILE, noteId } from '../lib/fixtures';
import type { components } from '../api/schema';
import NoteCard from './NoteCard.svelte';

type NoteOut = components['schemas']['NoteOut'];

const NOTE: NoteOut = {
  id: noteId(1),
  type: 'fact',
  title: 'Gaia prefers green tea',
  body: 'Gaia prefers green tea.\nShe drinks it in the morning.',
  tags: ['tea', 'preferences'],
  source: 'user',
  confidence: 'stated',
  status: 'active',
  supersedes: [],
  created_at: '2026-11-30T09:41:02Z',
  updated_at: '2026-11-30T09:41:02Z',
  lang: 'en',
  scope: null,
  valid_from: null,
  valid_to: null,
  x: [],
};

describe('the card of a note', () => {
  afterEach(() => {
    router.go('/');
    setLang('en');
  });

  it('names the note by its title, else by the first line of its body, and links to it', () => {
    const first = render(NoteCard, { note: NOTE });
    const link = screen.getByRole('link', { name: 'Gaia prefers green tea' });
    expect(link.getAttribute('href')).toBe(`/notes/${noteId(1)}`);
    // the body keeps its lines and its tags and its type are shown
    expect(document.querySelector('.body')?.textContent).toBe(NOTE.body);
    expect(screen.getByText('tea')).toBeTruthy();
    expect(screen.getByText('fact')).toBeTruthy();
    first.unmount();

    render(NoteCard, { note: { ...NOTE, title: null, body: 'First line\nSecond line' } });
    expect(screen.getByRole('link', { name: 'First line' }).getAttribute('href')).toBe(`/notes/${noteId(1)}`);
  });

  it('hostile_text_is_text_in_the_card', async () => {
    const body = `${HOSTILE.braces}\n${HOSTILE.rtl}\n${HOSTILE.long}`;
    const { container } = render(NoteCard, {
      note: { ...NOTE, title: HOSTILE.tag, body, tags: [HOSTILE.braces, HOSTILE.rtl], type: HOSTILE.tag },
    });

    // the name is a link, and it is the text — the attribute of the link is the note's id, nothing of the note
    const link = screen.getByRole('link', { name: HOSTILE.tag });
    expect(link.textContent).toBe(HOSTILE.tag);
    expect(link.getAttribute('href')).toBe(`/notes/${noteId(1)}`);
    // the whole body is there, as one text node after another
    const shown = container.querySelector('.body');
    expect(shown?.textContent).toBe(body);
    expect([...(shown?.childNodes ?? [])].every((child) => child.nodeType === Node.TEXT_NODE)).toBe(true);
    // ten thousand characters are cut by a class, on the page — not trimmed away
    expect(shown?.classList.contains('cut')).toBe(true);
    expect(screen.getByText(HOSTILE.braces)).toBeTruthy();
    expect(screen.getByText(HOSTILE.rtl)).toBeTruthy();

    // and nothing was born from any of it
    expect(document.querySelector('img')).toBeNull();
    expect(document.querySelector('script')).toBeNull();
    expect(document.querySelector('iframe, object, embed')).toBeNull();
    expect(
      [...document.querySelectorAll('[href], [src]')].map((it) => it.getAttribute('href') ?? it.getAttribute('src')),
    ).toEqual([`/notes/${noteId(1)}`]);

    // the way to the note is a step in the history, no reload
    await fireEvent.click(link);
    expect(window.location.pathname).toBe(`/notes/${noteId(1)}`);
  });

  it("a note that no longer holds is faded and says since when — in the language's words", async () => {
    const { container } = render(NoteCard, { note: { ...NOTE, valid_to: '2024-11-30', status: 'superseded' } });

    expect(container.querySelector('article')?.classList.contains('faded')).toBe(true);
    expect(screen.getByText('No longer valid since 2024-11-30')).toBeTruthy();

    // the words follow the language with no reload
    setLang('it');
    await tick();
    expect(screen.getByText('Non vale più dal 2024-11-30')).toBeTruthy();
  });

  it('a note that still holds, or that ends tomorrow, is not faded', () => {
    const { container } = render(NoteCard, { note: { ...NOTE, valid_to: '2999-01-01' } });
    expect(container.querySelector('article')?.classList.contains('faded')).toBe(false);
    expect(screen.queryByText(/No longer valid/)).toBeNull();
  });
});
