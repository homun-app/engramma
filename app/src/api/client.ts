// SPDX-License-Identifier: Apache-2.0

// The one client of the API: nothing else in the app speaks to the
// server. Every call carries the session's cookie (`same-origin`); the
// csrf of `GET /session` — kept here, in memory, never in `localStorage`
// — goes on every write in `X-Engramma-CSRF`; and every answer that is
// not a 2xx becomes an `ApiError`, in the one shape of the API. A 401
// ends the session before the error is thrown: the page shows the way in
// again instead of everything.
//
// The client and the session store name each other — the client ends the
// session, the store loads it through the client — and neither touches
// the other while the modules load: only inside their functions.

import { session } from '../session.svelte';
import type { components } from './schema';

type SessionOut = components['schemas']['SessionOut'];

/** The methods of a write: everything but GET, HEAD and OPTIONS. */
export type Method = 'POST' | 'PUT' | 'PATCH' | 'DELETE';

/** What the app asks first: the csrf of its session. */
export const SESSION_PATH = '/api/v1/session';

const CSRF_HEADER = 'X-Engramma-CSRF';

/** A refusal — the API's (`status` is its own) or the road's (`status` is `0`). */
export class ApiError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly status: number,
  ) {
    super(message);
    this.name = 'ApiError';
  }
}

/** The csrf of the session: in memory, and nowhere else. */
let csrf: string | null = null;

/**
 * The error of an answer that is not the API's: the server's own shape
 * says why, or what answered was not the server.
 */
function notTheApi(status: number): ApiError {
  return new ApiError(
    'BAD_ANSWER',
    `the server answered ${status} outside the shape of the API`,
    0,
  );
}

/** The `{ code, message }` of an error answer, when the value is one. */
function refusal(value: unknown): { code: string; message: string } | null {
  if (typeof value !== 'object' || value === null || !('error' in value)) return null;
  const error = (value as { error: unknown }).error;
  if (typeof error !== 'object' || error === null) return null;
  const { code, message } = error as Record<string, unknown>;
  return typeof code === 'string' && typeof message === 'string' ? { code, message } : null;
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const write = method !== 'GET' && method !== 'HEAD' && method !== 'OPTIONS';
  const headers: Record<string, string> = { Accept: 'application/json' };
  if (write) {
    headers['Content-Type'] = 'application/json';
    if (csrf !== null) headers[CSRF_HEADER] = csrf;
  }

  let answer: Response;
  try {
    answer = await fetch(path, {
      method,
      headers,
      credentials: 'same-origin',
      body: write ? JSON.stringify(body ?? {}) : undefined,
    });
  } catch {
    throw new ApiError('NO_SERVER', 'the server did not answer', 0);
  }
  // the session is over, whatever the body says: the page must not
  // wait for it to know
  if (answer.status === 401) session.expire();

  let value: unknown;
  try {
    value = JSON.parse(await answer.text());
  } catch {
    value = undefined;
  }
  if (!answer.ok) {
    const said = refusal(value);
    throw said
      ? new ApiError(said.code, said.message, answer.status)
      : notTheApi(answer.status);
  }
  if (value === undefined) throw notTheApi(answer.status);
  return value as T;
}

export const api = {
  /** Come in: read the csrf of the session and keep it for every write. */
  async start(): Promise<void> {
    csrf = null;
    csrf = (await request<SessionOut>('GET', SESSION_PATH)).csrf;
  },
  get<T>(path: string): Promise<T> {
    return request<T>('GET', path);
  },
  send<T>(method: Method, path: string, body?: unknown): Promise<T> {
    return request<T>(method, path, body);
  },
};

/**
 * The path of something in the memory: under THE cell, the one the
 * capabilities name — read there every time, never written by hand.
 * Each part is one segment of the address.
 */
export function cellPath(...parts: string[]): string {
  const cell = session.capabilities?.cell;
  if (!cell) throw new Error('the cell is not known: the capabilities were not read yet');
  return `/${['api', 'v1', 'cells', cell, ...parts].map(encodeURIComponent).join('/')}`;
}
