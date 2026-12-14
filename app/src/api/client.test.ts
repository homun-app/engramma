// SPDX-License-Identifier: Apache-2.0

// The client of the API, under a `fetch` of ours: jsdom has no `fetch`,
// and no test may reach a server. What is proved here is what the browser
// will send — the headers, the credentials, the body — and what the
// client does with what comes back, or with nothing coming back: the
// network that fails, the answer that runs out of time.

import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Capabilities } from '../session.svelte';
import { session } from '../session.svelte';
import { cellPath } from './cell';
import { ApiError, api } from './client';
import { paths } from './paths';

const SESSION = '/api/v1/session';
const CSRF = '7d1f0c9a3b5e8246a0c1d3e5f7b9a2c4';
const NO_SESSION = { error: { code: 'UNAUTHORIZED', message: 'no session' } };

const CAPABILITIES: Capabilities = {
  version: '0.7.0-beta.5',
  sections: ['memory', 'documents', 'grants', 'devices', 'updates', 'settings'],
  connection: { id: 'local', label: 'This Mac' },
  cell: 'default',
  documents_cells: [],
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
function headersOf(call: unknown[] | undefined): Headers {
  return new Headers((call?.[1] as RequestInit | undefined)?.headers);
}

/**
 * A request that never comes back — and ends when its signal says so, as
 * the browser's `fetch` does.
 */
function neverComesBack(init?: RequestInit): Promise<Response> {
  return new Promise<Response>((_resolve, reject) => {
    init?.signal?.addEventListener('abort', () => reject(init.signal?.reason));
  });
}

/** A server that answers nothing, ever. */
function neverAnswering(): void {
  vi.stubGlobal(
    'fetch',
    vi.fn((_input: RequestInfo | URL, init?: RequestInit) => neverComesBack(init)),
  );
}

/**
 * `AbortSignal.timeout` on the clock of the test. Under vitest the
 * `AbortSignal` is Node's, and its timeout keeps a timer of its own that
 * no fake clock moves: here it is one of ours, on `setTimeout` — as a
 * browser's is on the clock of the page.
 */
function timeoutOnTheFakeClock(): void {
  vi.spyOn(AbortSignal, 'timeout').mockImplementation((ms) => {
    const controller = new AbortController();
    setTimeout(() => controller.abort(new DOMException('Signal timed out', 'TimeoutError')), ms);
    return controller.signal;
  });
}

describe('the client of the API', () => {
  afterEach(() => {
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    vi.useRealTimers();
    vi.restoreAllMocks();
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
    // every call asks for JSON, and carries the cookie of the session
    for (const call of fetch_.mock.calls) {
      expect(headersOf(call).get('Accept')).toBe('application/json');
      expect(call[1]?.credentials).toBe('same-origin');
    }
  });

  it('client_turns_401_into_expired', async () => {
    session.state = 'ready';
    // a body that never arrives: the session must end before it is read
    const pending = new Response(null, { status: 401 });
    pending.text = vi.fn(() => new Promise<string>(() => undefined));
    vi.stubGlobal('fetch', vi.fn(() => Promise.resolve(pending)));

    let thrown: unknown = 'nothing yet';
    api.get('/api/v1/capabilities').catch((error: unknown) => {
      thrown = error;
    });
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(session.state).toBe('expired');
    // the body is still on its way, the error not thrown yet
    expect(pending.text).toHaveBeenCalled();
    expect(thrown).toBe('nothing yet');
  });

  it("the error of a 401 is the API's own", async () => {
    session.state = 'ready';
    network(() =>
      answer(401, {
        error: { code: 'UNAUTHORIZED', message: 'run `engramma app` again' },
      }),
    );

    const error: unknown = await api
      .get('/api/v1/capabilities')
      .catch((caught: unknown) => caught);

    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({
      code: 'UNAUTHORIZED',
      message: 'run `engramma app` again',
      status: 401,
    });
  });

  it("a 401 whose body is not the API's still ends the session, and quietly", async () => {
    network(() => new Response('<html>sign in</html>', { status: 401 }));

    await session.load();

    expect(session.state).toBe('expired');
    expect(session.capabilities).toBeNull();
  });

  it('the token of a session that ended goes with it: the next write is not sent', async () => {
    let over = false;
    const fetch_ = network(() => (over ? answer(401, NO_SESSION) : answer(200, {})));
    await api.start();

    over = true;
    await api.get('/api/v1/capabilities').catch(() => undefined);
    const error: unknown = await api
      .send('POST', '/api/v1/cells/x/proposals/1/decision', {})
      .catch((caught: unknown) => caught);

    expect(fetch_.mock.calls).toHaveLength(2);
    expect((error as Error).message).toContain('api.start()');
  });

  it('a write before the session was read is said before anything is sent', async () => {
    const fetch_ = network(() => answer(200, {}));

    const error: unknown = await api
      .send('POST', '/api/v1/grants/x/revoke', {})
      .catch((caught: unknown) => caught);

    expect(error).toBeInstanceOf(Error);
    expect((error as Error).message).toContain('api.start()');
    expect(fetch_).not.toHaveBeenCalled();
  });

  it('a load without a live session ends expired, and quietly', async () => {
    network(() => answer(401, NO_SESSION));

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
    network((path) =>
      path === SESSION
        ? answer(200, { csrf: CSRF, actor: 'user@app' })
        : answer(409, { error: { code: 'CONFLICT', message: 'decided already' } }),
    );
    await api.start();

    await expect(
      api.send('POST', '/api/v1/cells/x/proposals/1/decision', {}),
    ).rejects.toMatchObject({ code: 'CONFLICT', message: 'decided already', status: 409 });
    expect(session.state).toBe('ready');
  });

  it("an answer that is not the API's, or none at all, is an error of status 0", async () => {
    session.state = 'ready';
    network(() => new Response('<html>502 Bad Gateway</html>', { status: 502 }));

    await expect(api.get('/api/v1/capabilities')).rejects.toMatchObject({ status: 0 });
    // an answer outside the API is not the server's silence: the session stays
    expect(session.state).toBe('ready');

    vi.stubGlobal(
      'fetch',
      vi.fn(() => Promise.reject(new TypeError('Failed to fetch'))),
    );
    const error: unknown = await api
      .get('/api/v1/capabilities')
      .catch((caught: unknown) => caught);

    expect(error).toMatchObject({ code: 'NO_SERVER', status: 0 });
    // what went wrong on the road is kept
    expect((error as ApiError).cause).toBeInstanceOf(TypeError);
    // and the server that does not answer is the session's: the screen says so
    expect(session.state).toBe('unreachable');
    expect(session.error).toBe(error);
  });

  it('without AbortSignal.any the request still goes, on the deadline alone: a caller cannot cut it short any more', async () => {
    // a browser before the method, as Firefox before 124: the rest of AbortSignal is there — it stands in,
    // with everything the real one has but `any`
    const WithoutAny: typeof AbortSignal = Object.create(AbortSignal, { any: { value: undefined } });
    vi.stubGlobal('AbortSignal', WithoutAny);
    let respond!: (response: Response) => void;
    let sent: AbortSignal | null | undefined;
    const fetch_ = vi.fn((_input: RequestInfo | URL, init?: RequestInit) => {
      sent = init?.signal;
      return new Promise<Response>((resolve) => {
        respond = resolve;
      });
    });
    vi.stubGlobal('fetch', fetch_);
    session.state = 'ready';

    const page = new AbortController();
    const asking = api.get('/api/v1/capabilities', { signal: page.signal }).catch((error: unknown) => error);

    // the caller gives up: the request does not end with it — it holds the deadline's signal, and no other
    page.abort();
    expect(sent?.aborted).toBe(false);
    respond(answer(200, { notes_total: 2000 }));
    expect(await asking).toEqual({ notes_total: 2000 });
  });

  it('client_times_out_after_fifteen_seconds', async () => {
    session.state = 'ready';
    timeoutOnTheFakeClock();
    vi.useFakeTimers();
    neverAnswering();

    let thrown: unknown = 'nothing yet';
    api.get('/api/v1/capabilities').catch((error: unknown) => {
      thrown = error;
    });
    await vi.advanceTimersByTimeAsync(14_999);

    // fourteen seconds and 999 milliseconds: nothing has happened
    expect(thrown).toBe('nothing yet');
    expect(session.state).toBe('ready');

    await vi.advanceTimersByTimeAsync(1);

    expect(thrown).toMatchObject({
      code: 'TIMEOUT',
      message: 'the server did not answer within 15 seconds',
      status: 0,
    });
    expect(session.state).toBe('unreachable');
    expect(session.error).toBe(thrown);

    // on the way in too: a load that runs out of time is the server not answering
    const loading = session.load();
    await vi.advanceTimersByTimeAsync(15_000);
    await loading;

    expect(session.state).toBe('unreachable');
    expect(session.capabilities).toBeNull();
    expect(session.error).toMatchObject({ code: 'TIMEOUT', status: 0 });
  });

  it('an answer whose body never arrives runs out of time too', async () => {
    session.state = 'ready';
    timeoutOnTheFakeClock();
    vi.useFakeTimers();
    // the head of the answer comes; the body stops half way
    vi.stubGlobal(
      'fetch',
      vi.fn(
        (_input: RequestInfo | URL, init?: RequestInit) =>
          Promise.resolve(
            new Response(
              new ReadableStream<Uint8Array>({
                start(stream) {
                  stream.enqueue(new TextEncoder().encode('{"csrf":'));
                },
                pull() {
                  return new Promise((_resolve, reject) => {
                    init?.signal?.addEventListener('abort', () => reject(init.signal?.reason));
                  });
                },
              }),
            ),
          ),
      ),
    );

    const call = api.get('/api/v1/capabilities').catch((caught: unknown) => caught);
    await vi.advanceTimersByTimeAsync(15_000);

    expect(await call).toMatchObject({ code: 'TIMEOUT', status: 0 });
    expect(session.state).toBe('unreachable');
  });

  it('a_secondary_call_does_not_trip_the_screen', async () => {
    session.state = 'ready';
    vi.stubGlobal(
      'fetch',
      vi.fn(() => Promise.reject(new TypeError('Failed to fetch'))),
    );

    const error: unknown = await api
      .get('/api/v1/updates', { unreachable: false })
      .catch((caught: unknown) => caught);

    // the error is the caller's — and the session is not touched
    expect(error).toMatchObject({ code: 'NO_SERVER', status: 0 });
    expect(session.state).toBe('ready');
    expect(session.error).toBeNull();

    // and the same when it runs out of time
    timeoutOnTheFakeClock();
    vi.useFakeTimers();
    neverAnswering();
    const timedOut = api
      .get('/api/v1/updates', { unreachable: false })
      .catch((caught: unknown) => caught);
    await vi.advanceTimersByTimeAsync(15_000);

    expect(await timedOut).toMatchObject({ code: 'TIMEOUT', status: 0 });
    expect(session.state).toBe('ready');
  });

  it('a caller may wait less, and may give up first', async () => {
    session.state = 'ready';
    const timeout = vi.spyOn(AbortSignal, 'timeout');
    network(() => answer(200, {}));

    await api.get('/api/v1/capabilities', { timeoutMs: 1_000 });
    expect(timeout).toHaveBeenLastCalledWith(1_000);
    // fifteen seconds is what a request waits, when nothing is said
    await api.get('/api/v1/capabilities');
    expect(timeout).toHaveBeenLastCalledWith(15_000);

    // the caller gives up first: the call ends, and nothing is said of the server
    neverAnswering();
    const controller = new AbortController();
    const givenUp = api
      .get('/api/v1/updates', { signal: controller.signal })
      .catch((caught: unknown) => caught);
    controller.abort();

    expect(await givenUp).toMatchObject({ code: 'ABORTED', status: 0 });
    expect(session.state).toBe('ready');
  });

  it('a body that cannot be made JSON is a mistake of the app, said before anything is sent', async () => {
    session.state = 'ready';
    const fetch_ = network(() => answer(200, {}));
    await api.start();
    const circular: Record<string, unknown> = {};
    circular.itself = circular;

    const error: unknown = await api
      .send('POST', '/api/v1/cells/x/notes', circular)
      .catch((caught: unknown) => caught);

    // not a server that does not answer: thrown as it is, and nothing was sent
    expect(error).toBeInstanceOf(TypeError);
    expect(fetch_).toHaveBeenCalledTimes(1);
    expect(session.state).toBe('ready');
    expect(session.error).toBeNull();
  });

  it('the silence of a request older than the last load does not trip the screen again', async () => {
    session.state = 'ready';
    timeoutOnTheFakeClock();
    vi.useFakeTimers();
    // the server is slow — nothing comes back — and then it is in
    let slow = true;
    vi.stubGlobal(
      'fetch',
      vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
        if (slow) return neverComesBack(init);
        const path = new URL(String(input), 'http://localhost').pathname;
        const body = path === SESSION ? { csrf: CSRF, actor: 'user@app' } : CAPABILITIES;
        return Promise.resolve(answer(200, body));
      }),
    );

    // a primary request is in flight when the person gives up and tries again…
    const old = api.get('/api/v1/updates').catch((caught: unknown) => caught);
    // …and the server is in: the load is good
    slow = false;
    const loading = session.load();
    await vi.advanceTimersByTimeAsync(1);
    await loading;
    expect(session.state).toBe('ready');

    // fifteen seconds after it began, the old request runs out of time:
    // it speaks of a server that was, not of the one that just answered
    await vi.advanceTimersByTimeAsync(15_000);
    expect(await old).toMatchObject({ code: 'TIMEOUT' });
    expect(session.state).toBe('ready');
    expect(session.error).toBeNull();

    // a request begun after the load is listened to
    slow = true;
    const now = api.get('/api/v1/updates').catch((caught: unknown) => caught);
    await vi.advanceTimersByTimeAsync(15_000);
    expect(await now).toMatchObject({ code: 'TIMEOUT' });
    expect(session.state).toBe('unreachable');
    expect(session.error).toBe(await now);
  });

  it('a load whose server is not there ends unreachable, and does not reject', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(() => Promise.reject(new TypeError('Failed to fetch'))),
    );

    await expect(session.load()).resolves.toBeUndefined();

    expect(session.state).toBe('unreachable');
    expect(session.capabilities).toBeNull();
    expect(session.error).toMatchObject({ code: 'NO_SERVER', status: 0 });
  });

  it('a load the server fails is unreachable too, with the message of the server', async () => {
    network(() =>
      answer(500, { error: { code: 'ENGINE', message: 'the engine could not open the memory' } }),
    );

    await expect(session.load()).resolves.toBeUndefined();

    expect(session.state).toBe('unreachable');
    expect(session.error).toMatchObject({
      code: 'ENGINE',
      message: 'the engine could not open the memory',
      status: 500,
    });
  });

  it('the_cell_path_comes_from_capabilities', async () => {
    const fetch_ = network(() => answer(200, {}));
    session.state = 'ready';
    session.capabilities = { ...CAPABILITIES, cell: 'recipes' };

    expect(cellPath(paths.overview)).toBe('/api/v1/cells/recipes/overview');
    // a parameter is one segment, encoded: a slash in it is no slash of the address
    expect(cellPath(paths.note, { id: '01ABC/def x' })).toBe(
      '/api/v1/cells/recipes/notes/01ABC%2Fdef%20x',
    );

    await api.get(cellPath(paths.notes));

    expect(fetch_.mock.calls[0]?.[0]).toBe('/api/v1/cells/recipes/notes');
  });
});
