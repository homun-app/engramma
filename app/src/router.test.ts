// SPDX-License-Identifier: Apache-2.0

// The router is ours, a few lines on the History API: what it matches
// and what it refuses, the step it writes being the one it reads, the
// query of the address — which lives here, and is handed to the page —
// and the navigation: a link of this page is a step in the history, a link
// that is not is the browser's own.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { navigate, resolve, router } from './router.svelte';
import { sections, type Section } from './sections';

const NOTE = sections.find((section) => section.id === 'note')!;
/** `/notes/new`: a fixed route the registry does not have, for the order of the matching. */
const FRESH: Section = { ...NOTE, route: '/notes/new' };

describe('resolve', () => {
  it('resolves an address to its section and its parameters', () => {
    expect(resolve('/')).toMatchObject({ section: { id: 'home' }, params: {} });
    expect(resolve('/notes/01M96HRA5HXVPK04EKHPX9ZKP4')).toMatchObject({
      section: { id: 'note' },
      params: { id: '01M96HRA5HXVPK04EKHPX9ZKP4' },
    });
    // a slash too many is no other page
    expect(resolve('/notes/')).toMatchObject({ section: { id: 'notes' }, params: {} });
  });

  it('decodes an escaped id, and refuses what is not an address', () => {
    expect(resolve('/notes/01ABC%2Fdef%20x')?.params).toEqual({ id: '01ABC/def x' });
    // the half of an escaped character
    expect(resolve('/notes/%E0%A4%A')).toBeNull();
  });

  it('matches whole segments: /notesXYZ is no Notes', () => {
    expect(resolve('/notesXYZ')).toBeNull();
    expect(resolve('/notes/01ABC/elsewhere')).toBeNull();
    expect(resolve('/nowhere')).toBeNull();
  });

  it('tries the fixed routes before the ones with a parameter, whatever their order', () => {
    // the route with the parameter comes first in the list: the fixed one wins all the same
    expect(resolve('/notes/new', [NOTE, FRESH])?.section).toBe(FRESH);
    expect(resolve('/notes/01ABC', [NOTE, FRESH])?.section).toBe(NOTE);
  });

  it('hands out a map without a prototype', () => {
    const proto: Section = { ...NOTE, route: '/notes/:__proto__' };
    const params = resolve('/notes/anything', [proto])?.params;

    expect(params && Object.getPrototypeOf(params)).toBeNull();
    expect(params && Object.hasOwn(params, '__proto__')).toBe(true);
    expect(params?.['__proto__']).toBe('anything');
    expect(Object.getPrototypeOf(router.current?.params)).toBeNull();
  });

  it("the query of an address is the page's too: each key once, its first value", () => {
    expect(resolve('/search', undefined, '?focus=Gaia&depth=2&depth=3')).toMatchObject({
      section: { id: 'search' },
      params: {},
      query: { focus: 'Gaia', depth: '2' },
    });
    expect(resolve('/search')?.query).toEqual({});
    // as the browser reads a query: a `+` is a space, a key may have no value, and the half of an escape is replaced, never thrown
    expect(resolve('/search', undefined, '?q=green+tea&flag&a=1&a=2&odd=%E0%A4%A')?.query).toEqual({
      q: 'green tea',
      flag: '',
      a: '1',
      odd: '\uFFFD%A',
    });
    // a key called `__proto__` is a key, like any other
    const query = resolve('/search', undefined, '?__proto__=a%20value')?.query;
    expect(Object.getPrototypeOf(query)).toBeNull();
    expect(query && Object.hasOwn(query, '__proto__')).toBe(true);
    expect(query?.['__proto__']).toBe('a value');
  });
});

describe('the history', () => {
  afterEach(() => {
    router.go('/');
  });

  it('go keeps the path whole: a query and a hash stay in the address, the page is the path', () => {
    router.go('/notes?x=1');

    expect(window.location.pathname).toBe('/notes');
    expect(window.location.search).toBe('?x=1');
    expect(router.path).toBe('/notes');
    expect(router.current?.section.id).toBe('notes');

    router.go('/queue#top');

    expect(router.path).toBe('/queue');
    expect(window.location.hash).toBe('#top');
    expect(router.current?.section.id).toBe('queue');
  });

  it('going back is followed: the address as the history kept it', async () => {
    router.go('/notes?x=1');
    router.go('/queue');

    window.history.back();
    await vi.waitFor(() => {
      expect(router.current?.section.id).toBe('notes');
      expect(window.location.search).toBe('?x=1');
    });
  });

  it('the_query_lives_in_the_router', async () => {
    // after a move: the query is the address's, each key once, and the page is handed it
    router.go('/search?q=green%20tea&focus=Gaia&focus=Claudio');

    expect(router.query).toEqual({ q: 'green tea', focus: 'Gaia' });
    expect(router.current).toMatchObject({
      section: { id: 'search' },
      params: {},
      query: { q: 'green tea', focus: 'Gaia' },
    });
    // a page reads it and cannot change it
    expect(Object.isFrozen(router.query)).toBe(true);
    expect(Object.getPrototypeOf(router.query)).toBeNull();
    expect(Object.hasOwn(router.query, '__proto__')).toBe(false);

    // replace writes the address and adds no entry to the history
    const entries = window.history.length;
    router.go('/search?q=tea', { replace: true });

    expect(window.location.search).toBe('?q=tea');
    expect(router.query).toEqual({ q: 'tea' });
    expect(window.history.length).toBe(entries);

    // a step pushes, and Back returns to the query before
    router.go('/search?q=coffee');
    expect(window.history.length).toBe(entries + 1);

    window.history.back();
    await vi.waitFor(() => {
      expect(router.query).toEqual({ q: 'tea' });
      expect(router.current?.query).toEqual({ q: 'tea' });
    });

    // on the start: the address the page was opened at
    window.history.replaceState(null, '', '/notes/01M96HRA5HXVPK04EKHPX9ZKP4?from=search');
    vi.resetModules();
    const fresh = await import('./router.svelte');

    expect(fresh.router.current).toMatchObject({
      section: { id: 'note' },
      params: { id: '01M96HRA5HXVPK04EKHPX9ZKP4' },
      query: { from: 'search' },
    });
  });
});

describe('navigate', () => {
  afterEach(() => {
    router.go('/');
  });

  /**
   * A link in the page, clicked: whether the router left it to the
   * browser. jsdom cannot follow a link: when it is left, the default
   * action is taken here in its place, so nothing is printed.
   */
  function press(
    href: string,
    options: { target?: string; download?: boolean } & MouseEventInit = {},
  ): boolean {
    const { target = '', download = false, ...click } = options;
    const link = document.createElement('a');
    link.href = href;
    link.target = target;
    // `<a download>`: an attribute with no value
    if (download) link.setAttribute('download', '');
    link.textContent = 'a link';
    document.body.append(link);
    let left = false;
    link.addEventListener('click', navigate);
    link.addEventListener('click', (event) => {
      left = !event.defaultPrevented;
      event.preventDefault();
    });
    link.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ...click }));
    link.remove();
    return left;
  }

  it('a left click on a link of this page is a step in the history', () => {
    expect(press('/queue')).toBe(false);

    expect(window.location.pathname).toBe('/queue');
    expect(router.current?.section.id).toBe('queue');

    // `_self` is this page, said in other words
    expect(press('/', { target: '_self' })).toBe(false);
    expect(window.location.pathname).toBe('/');
  });

  it('a pointer that asks for a tab of its own is obeyed', () => {
    const others = [{ ctrlKey: true }, { metaKey: true }, { shiftKey: true }, { altKey: true }, { button: 1 }];

    for (const other of others) {
      expect(press('/queue', other), JSON.stringify(other)).toBe(true);
    }
    expect(window.location.pathname).toBe('/');
  });

  it("a link that is not of this page is the browser's", () => {
    expect(press('/queue', { target: '_blank' })).toBe(true);
    expect(press('https://example.invalid/')).toBe(true);
    expect(press('mailto:someone@example.invalid')).toBe(true);
    expect(window.location.pathname).toBe('/');
  });

  it("a link that downloads is the browser's: it saves, it does not move", () => {
    expect(press('/queue', { download: true })).toBe(true);
    expect(window.location.pathname).toBe('/');
  });
});
