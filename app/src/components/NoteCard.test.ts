// SPDX-License-Identifier: Apache-2.0

// The card of a note shows the note as text — its name, its body as it is
// written, its tags, its type — and links to the note. The hostile text of
// the review is text here: nothing executes, no element is born from it,
// and a body of ten thousand characters is cut by a class, never trimmed
// away. A note whose `valid_to` is behind the day viewed is faded, by
// colour, and says since when it no longer holds: a day is whole.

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
    // and its type, in the words of the page
    expect(screen.getByText('Fact')).toBeTruthy();
    first.unmount();

    render(NoteCard, { note: { ...NOTE, title: null, body: 'First line\nSecond line' } });
    expect(screen.getByRole('link', { name: 'First line' }).getAttribute('href')).toBe(`/notes/${noteId(1)}`);
  });

  it('the type is said in the language of the page — «Project» in English, «Progetto» in Italian — and one the app does not know, as it came', async () => {
    // a label of the page, capitalised, on the chip every tag and type wears: not restyled for it
    const { container, unmount } = render(NoteCard, { note: { ...NOTE, type: 'project' } });
    const chip = container.querySelector('.type')!;
    expect(chip.textContent).toBe('Project');
    expect(chip.classList.contains('chip')).toBe(true);
    expect(chip.getAttribute('dir')).toBe('auto');
    unmount();

    const italian = render(NoteCard, { note: { ...NOTE, type: 'project' } });
    setLang('it');
    await tick();
    expect(italian.container.querySelector('.type')?.textContent).toBe('Progetto');
    // the seven, each in its language
    setLang('en');
    const names = (type: string): string => {
      const shown = render(NoteCard, { note: { ...NOTE, type } });
      const said = shown.container.querySelector('.type')?.textContent ?? '';
      shown.unmount();
      return said;
    };
    expect(['fact', 'person', 'place', 'project', 'event', 'preference', 'note'].map(names)).toEqual(
      ['Fact', 'Person', 'Place', 'Project', 'Event', 'Preference', 'Note'],
    );
    setLang('it');
    expect(['fact', 'person', 'place', 'project', 'event', 'preference', 'note'].map(names)).toEqual(
      ['Fatto', 'Persona', 'Luogo', 'Progetto', 'Evento', 'Preferenza', 'Nota'],
    );
    setLang('en');

    // a type the app does not know is printed as it came, as text — nothing is looked up among what an object inherits
    expect(names('recipe')).toBe('recipe');
    expect(names('constructor')).toBe('constructor');
    const hostile = render(NoteCard, { note: { ...NOTE, type: HOSTILE.tag } });
    expect(hostile.container.querySelector('.type')?.textContent).toBe(HOSTILE.tag);
    expect(document.querySelector('img')).toBeNull();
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

  it("a note that no longer holds is faded and says since when — the day AFTER the last one it held, in the language's words", async () => {
    const { container } = render(NoteCard, {
      note: { ...NOTE, valid_to: '2024-11-30', status: 'superseded' },
      now: Date.parse('2026-11-30T12:00:00Z'),
    });

    expect(container.querySelector('article')?.classList.contains('faded')).toBe(true);
    // the words are the realignment's; the date is the one from which it no longer holds
    expect(screen.getByText('No longer valid since December 1, 2024')).toBeTruthy();

    // the words follow the language with no reload
    setLang('it');
    await tick();
    expect(screen.getByText('Non vale più dal 1 dicembre 2024')).toBeTruthy();
  });

  it('for a datetime, it no longer holds from the instant itself: the sentence names that day', () => {
    render(NoteCard, {
      note: { ...NOTE, valid_to: '2024-11-30T10:30:00Z' },
      now: Date.parse('2024-11-30T10:30:00Z'),
    });

    expect(screen.getByText('No longer valid since November 30, 2024')).toBeTruthy();
  });

  it('is judged at the day viewed, and a day is whole: alive on that day, not faded', () => {
    const then = render(NoteCard, { note: { ...NOTE, valid_to: '2024-11-30' }, now: Date.parse('2024-11-30T23:59:59Z') });
    expect(then.container.querySelector('article')?.classList.contains('faded')).toBe(false);
    expect(screen.queryByText(/No longer valid/)).toBeNull();
    then.unmount();

    // from the day after, at the same address
    const after = render(NoteCard, { note: { ...NOTE, valid_to: '2024-11-30' }, now: Date.parse('2024-12-01T00:00:00Z') });
    expect(after.container.querySelector('article')?.classList.contains('faded')).toBe(true);
  });

  it('every name from the memory starts its punctuation on its own side, and the title is cut as the body is', () => {
    const { container } = render(NoteCard, {
      note: { ...NOTE, title: HOSTILE.rtl, body: HOSTILE.rtl, tags: [HOSTILE.rtl], type: HOSTILE.rtl },
    });

    // dir="auto": a right-to-left name is read from its right
    for (const selector of ['h3 a', '.body', '.tags li', '.type']) {
      expect(container.querySelector(selector)?.getAttribute('dir'), selector).toBe('auto');
    }
    // the title is cut by the same class as the body: a long one is a few lines, not a wall
    expect(container.querySelector('h3')?.classList.contains('cut')).toBe(true);
    expect(container.querySelector('.body')?.classList.contains('cut')).toBe(true);
  });

  it('a note that still holds, or that ends tomorrow, is not faded', () => {
    const { container } = render(NoteCard, { note: { ...NOTE, valid_to: '2999-01-01' }, now: Date.now() });
    expect(container.querySelector('article')?.classList.contains('faded')).toBe(false);
    expect(screen.queryByText(/No longer valid/)).toBeNull();
  });
});
