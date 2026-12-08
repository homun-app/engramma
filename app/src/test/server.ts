// SPDX-License-Identifier: Apache-2.0

// The one fake server of the tests. No test reaches a network: under
// `stubServer` the `fetch` the client calls is ours, and answers what a
// handler says — by path and by query, the JSON the API always answers.
// A handler is named by its address, built as the app builds it
// (`cellPath`, `apiPath`, `withQuery`: the constants, never a literal), so
// a test that asks for the notes of a tag with `limit=40` proves the page
// asked exactly that. The first handler whose address matches answers; a
// handler without a query answers every query of its path; a path nobody
// handles is what the server says of a route it does not have, a 404. The
// way in — the session — is always answered: a write needs its csrf.
//
// The cell is never `default`: the tripwire of `source.test.ts` is strict,
// and rightly so — the app reads the cell where the server names it, and
// the paths of the tests are built the same way.

import { vi, type Mock } from 'vitest';
import { SESSION_PATH } from '../api/client';
import { cellPath } from '../api/cell';
import { apiPath, paths } from '../api/paths';
import type { Memory } from '../lib/fixtures';
import { BIG } from '../lib/fixtures';
import { session, type Capabilities } from '../session.svelte';

/** The csrf of the fake session: what every write of the tests repeats. */
export const CSRF = '7d1f0c9a3b5e8246a0c1d3e5f7b9a2c4';

/** Every section the server of this version serves. */
export const EVERY = ['memory', 'grants', 'devices', 'updates', 'settings'];

/** What the fake server declares about itself. The cell is never `default`. */
export const CAPABILITIES: Capabilities = {
  version: '0.7.1',
  sections: EVERY,
  connection: { id: 'local', label: 'This Mac' },
  cell: 'studio',
};

/** What the API always answers: JSON. */
export function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

/** A refusal, in the one shape of the API. */
export function refused(status: number, code: string, message: string): Response {
  return json(status, { error: { code, message } });
}

/** One request as it reaches the server. */
export interface Call {
  method: string;
  /** The path alone. */
  path: string;
  query: URLSearchParams;
  /** The body, when it is JSON. */
  body: unknown;
  signal: AbortSignal | null | undefined;
}

/**
 * What a handler answers: a value — an object, a list, a string, a
 * number, `null` — as JSON with a 200; a `Response`, as it is; or a
 * function, asked at each call, that returns either — a promise included,
 * for a request that has to wait.
 */
export type Reply =
  | Response
  | Record<string, unknown>
  | unknown[]
  | string
  | number
  | null
  | ((call: Call) => Reply | Promise<Reply>);

/** A handler: the address it answers, built from the constants, and what it says. */
export type Handler = readonly [address: string, reply: Reply];

type Fetch = (input: RequestInfo | URL, init?: RequestInit) => Promise<Response>;

export interface Server {
  /** The fake `fetch`: each call is a request, `[address, init]`. */
  fetch: Mock<Fetch>;
  /** What was asked so far, in order: each address as it was sent. */
  readonly asked: string[];
}

/** An address in two parts: the path, and its query — null when it has none. */
function parts(address: string): { path: string; query: URLSearchParams | null } {
  const url = new URL(address, 'http://localhost');
  return { path: url.pathname, query: url.search ? url.searchParams : null };
}

/** Whether `query` holds exactly the pairs of `wanted`, whatever their order. */
function same(query: URLSearchParams, wanted: URLSearchParams): boolean {
  const pairs = (params: URLSearchParams): string[] =>
    [...params.entries()].map(([name, value]) => `${name}=${value}`).sort();
  return pairs(query).join('&') === pairs(wanted).join('&');
}

/** The answer of a handler: a function is asked; a `Response` stands; the rest is JSON. */
async function answer(reply: Reply, call: Call): Promise<Response> {
  const value = typeof reply === 'function' ? await reply(call) : reply;
  return value instanceof Response ? value : json(200, value);
}

/** What the server says when no handler does: the way in always, the rest a 404. */
function ofTheServer(call: Call): Response {
  if (call.path === SESSION_PATH) return json(200, { csrf: CSRF, actor: 'user@app' });
  if (call.path === apiPath(paths.capabilities)) return json(200, CAPABILITIES);
  return refused(404, 'NOT_FOUND', 'no such route');
}

/** The server in the tests: `fetch` is stubbed, and answers `handlers`. */
export function stubServer(handlers: Handler[] = []): Server {
  const routes = handlers.map(([address, reply]) => ({ ...parts(address), reply }));
  const fetch_ = vi.fn<Fetch>((input, init) => {
    const url = new URL(String(input), 'http://localhost');
    const route = routes.find(
      (it) => it.path === url.pathname && (it.query === null || same(url.searchParams, it.query)),
    );
    let body: unknown;
    try {
      body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    } catch {
      // not JSON: the server would refuse it, and no test sends it
      body = undefined;
    }
    const call: Call = {
      method: init?.method ?? 'GET',
      path: url.pathname,
      query: url.searchParams,
      body,
      signal: init?.signal,
    };
    return route ? answer(route.reply, call) : Promise.resolve(ofTheServer(call));
  });
  vi.stubGlobal('fetch', fetch_);
  return {
    fetch: fetch_,
    get asked() {
      return fetch_.mock.calls.map(([input]) => String(input));
    },
  };
}

/**
 * The handlers that answer like a memory on every path the pages read,
 * whatever the query: the big memory of the fixtures, with what `of` says
 * different in its place — so a fixture grows only where it differs. `first`
 * comes before them, for the answers a test wants exact.
 */
export function memory(of: Partial<Memory> = {}, ...first: Handler[]): Handler[] {
  const m: Memory = { ...BIG, ...of };
  return [
    ...first,
    [cellPath(paths.overview), m.overview],
    [cellPath(paths.islands), m.islands],
    [cellPath(paths.proposals), m.proposals],
    [cellPath(paths.search), m.search],
    [cellPath(paths.neighbors), m.neighbors],
    [cellPath(paths.timeline), m.timeline],
    [cellPath(paths.notes), m.notes],
    [apiPath(paths.updates), m.updates],
    [apiPath(paths.assistants), m.assistants],
    [apiPath(paths.devices), m.devices],
  ];
}

/**
 * The session as `load` leaves it when the server is in — set by hand:
 * what the server answered is the client's business, tested apart.
 */
export function comeIn(capabilities: Capabilities = CAPABILITIES): void {
  session.state = 'ready';
  session.capabilities = capabilities;
  session.error = null;
}
