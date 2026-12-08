// SPDX-License-Identifier: Apache-2.0

// The client of the API, under a `fetch` of ours: jsdom has no `fetch`,
// and no test may reach a server. What is proved here is what the browser
// will send — the headers, the credentials, the body — and what the
// client does with what comes back.

import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Capabilities } from '../session.svelte';
import { session } from '../session.svelte';
import { cellPath } from './cell';
import { ApiError, api } from './client';

const SESSION = '/api/v1/session';
const CSRF = '7d1f0c9a3b5e8246a0c1d3e5f7b9a2c4';

const CAPABILITIES: Capabilities = {
  version: '0.7.0-beta.5',
  sections: ['memory', 'grants', 'devices', 'updates', 'settings'],
  connection: { id: 'local', label: 'This Mac' },
  cell: 'default',
};

/** What the API answers: JSON, as it always does. */
function answer(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

/** The way out of the page, answered by `route` and remembered call by call. */
function network(route: (path: string, init?: RequestInit) => Response) {
  const fetch_ = vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === 'string' ? input : input.toString();
    return Promise.resolve(route(new URL(url, 'http://localhost').pathname, init));
  });
  vi.stubGlobal('fetch', fetch_);
  return fetch_;
}

/** The headers of one call, as the browser would hold them. */
function headersOf(call: unknown[]): Headers {
  return new Headers((call[1] as RequestInit | undefined)?.headers);
}

describe('the client of the API', () => {
  afterEach(() => {
    session.state = 'loading';
    session.capabilities = null;
  });

  it('client_sends_csrf_on_writes_only', async () => {
    const fetch_ = network((path) =>
      path === SESSION ? answer(200, { csrf: CSRF, actor: 'user@app' }) : answer(200, {}),
    );

    await api.start();
    await api.get('/api/v1/capabilities');
    await api.send('POST', '/api/v1/cells/x/proposals/1/decision', {
      decision: 'accept',
    });
    await api.send('PUT', '/api/v1/cells/x/policy', { write: 'propose' });

    const [entry, read, post, put] = fetch_.mock.calls;
    // a read carries no token — the session's own read is a read
    for (const call of [entry, read]) {
      expect(headersOf(call).has('X-Engramma-CSRF')).toBe(false);
    }
    // a write carries the csrf of /session, and is JSON
    for (const call of [post, put]) {
      expect(headersOf(call).get('X-Engramma-CSRF')).toBe(CSRF);
      expect(headersOf(call).get('Content-Type')).toBe('application/json');
    }
    expect(post?.[1]?.body).toBe(JSON.stringify({ decision: 'accept' }));
    // the cookie of the session travels on every call
    for (const call of fetch_.mock.calls) {
      expect(call[1]?.credentials).toBe('same-origin');
    }
  });

  it('client_turns_401_into_expired', async () => {
    session.state = 'ready';
    network(() =>
      answer(401, {
        error: { code: 'UNAUTHORIZED', message: 'run `engramma app` again' },
      }),
    );

    const error: unknown = await api
      .get('/api/v1/capabilities')
      .catch((caught: unknown) => caught);

    // the error is the API's own, and the session is over before it is thrown
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({
      code: 'UNAUTHORIZED',
      message: 'run `engramma app` again',
      status: 401,
    });
    expect(session.state).toBe('expired');
  });

  it('the token of a session that ended is not sent again', async () => {
    let over = false;
    const fetch_ = network(() =>
      over ? answer(401, { error: { code: 'UNAUTHORIZED', message: 'no session' } }) : answer(200, {}),
    );
    await api.start();

    over = true;
    await api.get('/api/v1/capabilities').catch(() => undefined);
    await api.send('POST', '/api/v1/cells/x/proposals/1/decision', {}).catch(() => undefined);

    expect(headersOf(fetch_.mock.calls[2]).get('X-Engramma-CSRF')).toBeNull();
  });

  it('a load without a live session ends expired, and quietly', async () => {
    network(() => answer(401, { error: { code: 'UNAUTHORIZED', message: 'no session' } }));

    await session.load();

    expect(session.state).toBe('expired');
    expect(session.capabilities).toBeNull();
  });

  it('a load comes in, then reads the capabilities', async () => {
    const fetch_ = network((path) => {
      if (path === SESSION) return answer(200, { csrf: CSRF, actor: 'user@app' });
      if (path === '/api/v1/capabilities') return answer(200, CAPABILITIES);
      return answer(404, { error: { code: 'NOT_FOUND', message: 'no such route' } });
    });

    await session.load();

    expect(fetch_.mock.calls.map(([path]) => path)).toEqual([
      SESSION,
      '/api/v1/capabilities',
    ]);
    expect(session.state).toBe('ready');
    expect(session.capabilities).toEqual(CAPABILITIES);
  });

  it('any other refusal keeps its code, its message and its status', async () => {
    session.state = 'ready';
    network(() => answer(409, { error: { code: 'CONFLICT', message: 'decided already' } }));

    await expect(
      api.send('POST', '/api/v1/cells/x/proposals/1/decision', {}),
    ).rejects.toMatchObject({ code: 'CONFLICT', message: 'decided already', status: 409 });
    expect(session.state).toBe('ready');
  });

  it("an answer that is not the API's, or none at all, is an error of status 0", async () => {
    session.state = 'ready';
    network(() => new Response('<html>502 Bad Gateway</html>', { status: 502 }));

    await expect(api.get('/api/v1/capabilities')).rejects.toMatchObject({ status: 0 });

    vi.stubGlobal(
      'fetch',
      vi.fn(() => Promise.reject(new TypeError('Failed to fetch'))),
    );
    await expect(api.get('/api/v1/capabilities')).rejects.toMatchObject({
      code: 'NO_SERVER',
      status: 0,
    });
    // neither is the session's end
    expect(session.state).toBe('ready');
  });

  it('the_cell_path_comes_from_capabilities', async () => {
    const fetch_ = network(() => answer(200, {}));
    session.state = 'ready';
    session.capabilities = { ...CAPABILITIES, cell: 'recipes' };

    expect(cellPath('notes')).toBe('/api/v1/cells/recipes/notes');
    expect(cellPath('notes', '01M96HRA5HXVPK04EKHPX9ZKP4', 'restore')).toBe(
      '/api/v1/cells/recipes/notes/01M96HRA5HXVPK04EKHPX9ZKP4/restore',
    );

    await api.get(cellPath('notes'));

    expect(fetch_.mock.calls[0]?.[0]).toBe('/api/v1/cells/recipes/notes');
  });
});
