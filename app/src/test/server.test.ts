// SPDX-License-Identifier: Apache-2.0

// The one fake server: it answers by path and by query, through a `fetch`
// of ours — the client speaks to it as it would to the server, and no
// request leaves the test.

import { afterEach, describe, expect, it } from 'vitest';
import { api, ApiError, SESSION_PATH } from '../api/client';
import { cellPath } from '../api/cell';
import { apiPath, paths, withQuery } from '../api/paths';
import { BIG } from '../lib/fixtures';
import { session } from '../session.svelte';
import { CSRF, comeIn, memory, refused, stubServer } from './server';

describe('the fake server', () => {
  afterEach(() => {
    session.state = 'loading';
    session.capabilities = null;
  });

  it('answers by path and by query, the exact handler before the one of the path', async () => {
    comeIn();
    const server = stubServer([
      [withQuery(cellPath(paths.notes), { tag: 'orione', limit: 40 }), { notes: [], next_cursor: 'after' }],
      ...memory(BIG),
    ]);

    const exact = await api.get(withQuery(cellPath(paths.notes), { limit: 40, tag: 'orione' }));
    const any = await api.get(withQuery(cellPath(paths.notes), { type: 'fact' }));
    const overview = await api.get(withQuery(cellPath(paths.overview), { since: '2026-12-01' }));

    // the query is the same pairs, whatever their order; a handler without a query answers them all
    expect(exact.next_cursor).toBe('after');
    expect(any).toEqual(BIG.notes);
    expect(overview).toEqual(BIG.overview);
    expect(server.asked).toEqual([
      withQuery(cellPath(paths.notes), { limit: 40, tag: 'orione' }),
      withQuery(cellPath(paths.notes), { type: 'fact' }),
      withQuery(cellPath(paths.overview), { since: '2026-12-01' }),
    ]);
  });

  it('answers the way in always, and a path nobody handles as the server does', async () => {
    comeIn();
    const decision = cellPath(paths.decision, { id: '01M96HRA5HXVPK04EKHPX9ZKP4' });
    const server = stubServer([[decision, { decision: 'reject', op: '01M96HRA5HXVPK04EKHPX9ZK000' }]]);

    await api.start();
    const missing = await api.get(apiPath(paths.updates), { unreachable: false }).catch((error: unknown) => error);

    expect(missing).toMatchObject({ code: 'NOT_FOUND', status: 404 });
    expect(server.asked).toEqual([SESSION_PATH, apiPath(paths.updates)]);
    // the write carries the csrf the fake session gave
    await api.send('POST', decision, { decision: 'reject' });
    const [, init] = server.fetch.mock.calls.at(-1)!;
    expect(new Headers(init?.headers).get('X-Engramma-CSRF')).toBe(CSRF);
    expect(init?.body).toBe(JSON.stringify({ decision: 'reject' }));
  });

  it('a handler may refuse, or wait as long as its request lives', async () => {
    comeIn();
    stubServer([
      [cellPath(paths.timeline), refused(500, 'ENGINE', 'the engine could not read')],
      [
        cellPath(paths.search),
        (call) =>
          new Promise<Response>((_resolve, reject) => {
            call.signal?.addEventListener('abort', () => reject(call.signal?.reason));
          }),
      ],
    ]);

    const failed = await api.get(withQuery(cellPath(paths.timeline), { entity: 'Gaia' })).catch((error: unknown) => error);
    expect(failed).toBeInstanceOf(ApiError);
    expect(failed).toMatchObject({ code: 'ENGINE', status: 500 });

    const controller = new AbortController();
    const waiting = api
      .get(withQuery(cellPath(paths.search), { q: 'tea' }), { signal: controller.signal })
      .catch((error: unknown) => error);
    controller.abort();
    expect(await waiting).toMatchObject({ code: 'ABORTED' });
  });
});
