// SPDX-License-Identifier: Apache-2.0

// The router, ours: a few lines on the History API. An address is the
// first route of the registry whose segments it matches — `:name` takes
// one segment and becomes a parameter; a route without a parameter is
// tried before one with — and moving inside the app is a step of the
// history (`go`), not a reload. Going back and forward is followed. No
// library: the app has a handful of addresses and one parameter.
//
// The registry imports its pages, and a page reads the router: a cycle,
// and a harmless one — the router touches the registry only when a route
// is resolved, and `current` is derived from `path` lazily: the first
// read comes after every module has loaded, whatever the order.

import { sections, type Section } from './sections';

/** Where the person is: the section whose route matches, and its parameters. */
export interface Route {
  section: Section;
  params: Record<string, string>;
}

/** What sits between the slashes of an address or of a route. */
function pieces(of: string): string[] {
  return of.split('/').filter(Boolean);
}

/** Whether a route takes a parameter: a segment that starts with `:`. */
function takesParameters(route: string): boolean {
  return pieces(route).some((piece) => piece.startsWith(':'));
}

/** The parameters when `pattern` matches `address`, null when it does not. */
function match(pattern: string[], address: string[]): Record<string, string> | null {
  if (pattern.length !== address.length) return null;
  const params: Record<string, string> = {};
  for (const [at, piece] of pattern.entries()) {
    if (piece.startsWith(':')) params[piece.slice(1)] = address[at];
    else if (piece !== address[at]) return null;
  }
  return params;
}

/** The route of `path`: the first that matches, or null when no page lives there. */
export function resolve(path: string): Route | null {
  let address: string[];
  try {
    address = pieces(path).map(decodeURIComponent);
  } catch {
    // the half of an escaped character is no address
    return null;
  }
  // the routes without a parameter come first: `/notes/new` is a fixed
  // route before it is a note called "new", wherever it sits in the registry
  for (const fixed of [true, false]) {
    for (const section of sections) {
      if (takesParameters(section.route) === fixed) continue;
      const params = match(pieces(section.route), address);
      if (params) return { section, params };
    }
  }
  return null;
}

class Router {
  /** The address in the bar. */
  path = $state(window.location.pathname);
  /** The page it is: null when the address is no page. */
  current = $derived(resolve(this.path));

  constructor() {
    window.addEventListener('popstate', () => {
      this.path = window.location.pathname;
    });
  }

  /** Move to `path` inside the app: a step in the history, and the page. */
  go(path: string): void {
    window.history.pushState(null, '', path);
    this.path = path;
  }
}

export const router = new Router();
