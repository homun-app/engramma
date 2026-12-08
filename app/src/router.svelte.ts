// SPDX-License-Identifier: Apache-2.0

// The router, ours: a few lines on the History API. An address is the
// first route of the registry whose segments it matches — `:name` takes
// one segment and becomes a parameter; a route without a parameter is
// tried before one with — and moving inside the app is a step of the
// history (`go`, `navigate`), never a reload. Going back and forward is
// followed. No library: the app has a handful of addresses and one
// parameter.
//
// The modules look one way: the router reads the registry, the registry
// imports its pages, and a page is handed where it is — nothing comes
// back. `current` is derived from `path` and lazy all the same: it is
// resolved at the first read, after every module has loaded. So the day
// a page that must move imports `navigate` from here — registry → page →
// router → registry — the router still touches the registry only inside
// a function, never while it loads.

import { sections, takesParameters, type PageProps, type Section } from './sections';

/** Where the person is: what the page of the route is handed. */
export type Route = PageProps;

/** What sits between the slashes of an address or of a route. */
function pieces(of: string): string[] {
  return of.split('/').filter(Boolean);
}

/** The parameters when `pattern` matches `address`, null when it does not. */
function match(pattern: string[], address: string[]): Record<string, string> | null {
  if (pattern.length !== address.length) return null;
  // no prototype: a segment called `__proto__` would be a key, like any other
  const params: Record<string, string> = Object.create(null);
  for (const [at, piece] of pattern.entries()) {
    const segment = address[at];
    if (segment === undefined) return null;
    if (piece.startsWith(':')) params[piece.slice(1)] = segment;
    else if (piece !== segment) return null;
  }
  return params;
}

/**
 * The route of `path`: the first of `routes` that matches — the registry
 * unless said otherwise — or null when no page lives there.
 */
export function resolve(path: string, routes: readonly Section[] = sections): Route | null {
  let address: string[];
  try {
    address = pieces(path).map(decodeURIComponent);
  } catch {
    // the half of an escaped character is no address
    return null;
  }
  // the routes without a parameter come first: `/notes/new` is a fixed
  // route before it is a note called "new", wherever it sits in the registry
  for (const withParameter of [false, true]) {
    for (const section of routes) {
      if (withParameter !== takesParameters(section.route)) continue;
      const params = match(pieces(section.route), address);
      if (params) return { section, params };
    }
  }
  return null;
}

class Router {
  /**
   * The path in the bar: the pathname alone. A query or a hash stays in
   * the address — the history keeps it — and is not read here: whether a
   * page may follow `?q=` through the router is for Search to decide
   * (Compito 3).
   */
  path = $state(window.location.pathname);
  /** The page it is: null when the address is no page. */
  current = $derived(resolve(this.path));

  constructor() {
    window.addEventListener('popstate', () => this.follow());
  }

  /** Move inside the app — `url` may carry a query, a hash: a step in the history, and the page. */
  go(url: string): void {
    window.history.pushState(null, '', url);
    this.follow();
  }

  /** Read the bar: the step we wrote and the step the person goes back to write the same thing. */
  private follow(): void {
    this.path = window.location.pathname;
  }
}

export const router = new Router();

/**
 * A click on a link of the app is a step in the history, no reload —
 * unless the pointer asks for a tab of its own (a modifier key, another
 * button), or the link is not of this page: a `target` other than
 * `_self`, another origin, or a download — the browser saves it, it is
 * no address to go to. Then the browser does what it would have done.
 */
export function navigate(event: MouseEvent): void {
  const link = event.currentTarget;
  if (
    event.defaultPrevented ||
    event.button !== 0 ||
    event.metaKey ||
    event.ctrlKey ||
    event.shiftKey ||
    event.altKey ||
    !(link instanceof HTMLAnchorElement) ||
    (link.target !== '' && link.target !== '_self') ||
    link.hasAttribute('download') ||
    link.origin !== location.origin
  ) {
    return;
  }
  event.preventDefault();
  router.go(link.getAttribute('href') ?? '/');
}
