// SPDX-License-Identifier: Apache-2.0

// The frame, as a person meets it: the rail follows what the server
// serves, every entry is named for the pointer and for a reader, the
// connection is the one the server names, the session that ended takes
// the place of everything — and takes the focus. The session is set by
// hand here: what it reads from the server is the client's business
// (api/client.test.ts).

import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { setLang } from './i18n';
import { router } from './router.svelte';
import { sections } from './sections';
import type { Capabilities } from './session.svelte';
import { session } from './session.svelte';
import App from './App.svelte';

/** The five sections the server of v0.7.1 says it serves. */
const ALL = ['memory', 'grants', 'devices', 'updates', 'settings'];

/** The session as `load` leaves it when the server is in. */
function served(sectionsServed: string[], label = 'This Mac'): void {
  const capabilities: Capabilities = {
    version: '0.7.0-beta.5',
    sections: sectionsServed,
    connection: { id: 'local', label },
    cell: 'default',
  };
  session.capabilities = capabilities;
  session.state = 'ready';
}

/** One attribute of each element, in their order. */
function named(elements: HTMLElement[], attribute: string): (string | null)[] {
  return elements.map((element) => element.getAttribute(attribute));
}

function rail(): HTMLElement {
  return screen.getByRole('navigation', { name: 'Sections' });
}

describe('the frame', () => {
  afterEach(() => {
    session.state = 'loading';
    session.capabilities = null;
    router.go('/');
    setLang('en');
    delete sections.find((section) => section.id === 'queue')?.badge;
  });

  it('expired_screen_names_the_command', () => {
    session.state = 'expired';
    render(App);

    // the screen takes the place of everything: no rail, no content
    expect(screen.queryByRole('navigation')).toBeNull();
    expect(screen.getByText('engramma app')).toBeTruthy();

    // and its words follow the language with no reload
    setLang('it');
    flushSync();

    expect(screen.getByText('La sessione è scaduta')).toBeTruthy();
    expect(screen.getByText('engramma app')).toBeTruthy();
  });

  it('when the session expires the focus lands on the heading that says so', async () => {
    served(ALL);
    render(App);
    await fireEvent.click(screen.getByRole('link', { name: 'Queue' }));

    session.expire();
    await tick();

    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.textContent).toBe('The session has expired');
    expect(document.activeElement).toBe(heading);
  });

  it('menu_follows_capabilities', () => {
    served(['memory']);
    const memory = render(App);

    expect(named(within(rail()).getAllByRole('list'), 'aria-label')).toEqual(['Memory']);
    expect(named(within(rail()).getAllByRole('link'), 'aria-label')).toEqual([
      'engramma',
      'Home',
      'Search',
      'Queue',
      'Notes',
      'Decisions',
    ]);
    memory.unmount();

    served(ALL);
    render(App);

    const nav = rail();
    expect(named(within(nav).getAllByRole('list'), 'aria-label')).toEqual([
      'Memory',
      'Access',
      'Devices',
      'System',
    ]);
    expect(named(within(nav).getAllByRole('link'), 'aria-label')).toEqual([
      'engramma',
      'Home',
      'Search',
      'Queue',
      'Notes',
      'Decisions',
      'Assistants',
      'Grants',
      'Devices',
      'Settings',
      'Updates',
    ]);
    // nothing of the groups that are not of this version
    for (const absent of ['Documents', 'Sharing', 'Organization', 'Cluster']) {
      expect(within(nav).queryByRole('list', { name: absent })).toBeNull();
      expect(within(nav).queryByRole('link', { name: absent })).toBeNull();
    }
  });

  it('every entry of the rail carries its name to the pointer and to a reader', () => {
    served(ALL);
    render(App);

    const queue = screen.getByRole('link', { name: 'Queue' });
    expect(queue.getAttribute('data-name')).toBe('Queue');
    expect(queue.getAttribute('href')).toBe('/queue');
    // in Italian too, with no reload
    setLang('it');
    flushSync();
    expect(screen.queryByRole('link', { name: 'Queue' })).toBeNull();
    expect(screen.getByRole('link', { name: 'Coda' }).getAttribute('data-name')).toBe('Coda');
  });

  it('an entry moves the page, and the one in view is said', async () => {
    served(ALL);
    render(App);

    await fireEvent.click(screen.getByRole('link', { name: 'Queue' }));

    expect(window.location.pathname).toBe('/queue');
    expect(screen.getByRole('link', { name: 'Queue' }).getAttribute('aria-current')).toBe('page');
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Queue');
  });

  it('the mark is the way home', async () => {
    served(ALL);
    render(App);
    await fireEvent.click(screen.getByRole('link', { name: 'Queue' }));

    const home = within(rail()).getByRole('link', { name: 'engramma' });
    expect(home.getAttribute('href')).toBe('/');
    await fireEvent.click(home);

    expect(window.location.pathname).toBe('/');
  });

  it('the first thing of the page is the way to the content', () => {
    served(ALL);
    render(App);

    const skip = screen.getByRole('link', { name: 'Skip to the content' });
    expect(skip.getAttribute('href')).toBe('#main');
    expect(document.querySelector('.app')?.firstElementChild).toBe(skip);
    expect(document.querySelector('main')?.id).toBe('main');
  });

  it('the title of the tab names the page, in the language in use', async () => {
    served(ALL);
    render(App);
    await tick();
    expect(document.title).toBe('Home · engramma');

    await fireEvent.click(screen.getByRole('link', { name: 'Queue' }));
    expect(document.title).toBe('Queue · engramma');

    setLang('it');
    await tick();
    expect(document.title).toBe('Coda · engramma');

    session.state = 'expired';
    await tick();
    expect(document.title).toBe('La sessione è scaduta · engramma');
  });

  it('the connection is the one the server names, and only once it is known', () => {
    served(ALL, 'The studio Mac');
    const first = render(App);
    expect(screen.getByTitle('This device').textContent).toBe('The studio Mac');
    first.unmount();

    session.state = 'loading';
    session.capabilities = null;
    render(App);
    expect(screen.queryByText('The studio Mac')).toBeNull();
  });

  it('while the session loads, nothing but the skeleton is shown', () => {
    session.state = 'loading';
    session.capabilities = null;
    render(App);

    expect(screen.getByRole('status').textContent).toBe('Loading…');
    // in the rail, the way home alone: no group, no entry
    expect(within(rail()).queryByRole('list')).toBeNull();
    expect(named(within(rail()).getAllByRole('link'), 'aria-label')).toEqual(['engramma']);
    expect(screen.queryByRole('heading')).toBeNull();
  });

  it('the orange dot sits on the section where something waits', () => {
    served(ALL);
    sections.find((section) => section.id === 'queue')!.badge = 'badge.waiting';
    render(App);

    const queue = screen.getByRole('link', { name: 'Queue' });
    expect(within(queue).getByRole('img', { name: 'Something is waiting here' })).toBeTruthy();
    // and nowhere else
    expect(within(screen.getByRole('link', { name: 'Home' })).queryByRole('img')).toBeNull();
  });

  it('a note is reached by its id', () => {
    served(ALL);
    render(App);

    router.go('/notes/01M96HRA5HXVPK04EKHPX9ZKP4');
    flushSync();

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Note');
  });

  it('an address that is no page says so, with the way back', () => {
    served(ALL);
    render(App);

    router.go('/nowhere');
    flushSync();

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('There is nothing here');
    expect(screen.getByText('No page of the app lives at /nowhere.')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Back to Home' }).getAttribute('href')).toBe('/');
  });
});
