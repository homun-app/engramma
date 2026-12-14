// SPDX-License-Identifier: Apache-2.0

// The paths of the API are the document's, and nobody writes them: what
// a path asks for is typed from the path — its `{name}`, and the keys of
// its query —, and what it answers comes with it. Half of the proof is at compile time — this file is read by
// svelte-check like any other, so a line marked `@ts-expect-error` is red
// the day it compiles, and the mark is red the day the error is gone —
// and half is at run time: what the builders write on the wire.

import { afterEach, describe, expect, expectTypeOf, it } from 'vitest';
import type { Capabilities } from '../session.svelte';
import { session } from '../session.svelte';
import { cellPath } from './cell';
import { api } from './client';
import { apiPath, paths, withQuery, type TypedPath } from './paths';
import type { components } from './schema';

type Out = components['schemas'];

const ID = '01M96HRA5HXVPK04EKHPX9ZKP4';

/** The memory is not `default` here: the cell is read where the server says it. */
const CAPABILITIES: Capabilities = {
  version: '0.7.0-beta.5',
  sections: ['memory', 'documents', 'grants', 'devices', 'updates', 'settings'],
  connection: { id: 'local', label: 'This Mac' },
  cell: 'recipes',
  documents_cells: ['docs'],
};

describe('the paths of the document, typed', () => {
  it('a path is the document\'s, and asks for what it asks for — or it does not compile', () => {
    // looked at by the compiler, never made by the test
    const refusals = [
      // @ts-expect-error no such key in the document
      () => cellPath('/api/v1/cells/{cell}/nowhere'),
      // @ts-expect-error the updates are not of the memory: not under the cell
      () => cellPath(paths.updates),
      // @ts-expect-error a note is asked by its id, and the call does not give it
      () => cellPath(paths.note),
      // @ts-expect-error a note is asked by its id alone
      () => cellPath(paths.note, { id: ID, op: 'accept' }),
      // @ts-expect-error a path of the memory is `cellPath`'s, not `apiPath`'s
      () => apiPath(paths.overview),
      // @ts-expect-error no such key in the document
      () => apiPath('/api/v1/nowhere'),
      // @ts-expect-error nothing is read of a decision: it is written to
      () => api.get(cellPath(paths.decision, { id: ID })),
      // @ts-expect-error the body is the document's: no `accept`, it says `decision`
      () => api.send('POST', cellPath(paths.decision, { id: ID }), { accept: true }),
      // @ts-expect-error a decision is written with POST: `PUT` is no method of it
      () => api.send('PUT', cellPath(paths.decision, { id: ID }), { decision: 'accept' }),
      // @ts-expect-error a write gives the body the document asks for
      () => api.send('POST', cellPath(paths.decision, { id: ID })),
    ];

    expect(refusals).toHaveLength(10);
  });

  it('the answer comes with the path: no type is written again', () => {
    const overview = () => api.get(cellPath(paths.overview));
    expectTypeOf(overview).returns.resolves.toEqualTypeOf<Out['OverviewOut']>();

    // the query does not take it away
    const page = () => api.get(withQuery(cellPath(paths.notes), { limit: 24 }));
    expectTypeOf(page).returns.resolves.toEqualTypeOf<Out['NotesOut']>();

    // a path outside the memory carries it too
    const updates = () => api.get(apiPath(paths.updates));
    expectTypeOf(updates).returns.resolves.toEqualTypeOf<Out['UpdatesOut']>();

    // and a write: its body is the document's, and so is what it answers
    const decide = () => api.send('POST', cellPath(paths.decision, { id: ID }), { decision: 'accept' });
    expectTypeOf(decide).returns.resolves.toEqualTypeOf<Out['DecidedOut']>();

    // a string of the caller's stays what it was: the answer is the caller's to type
    const byHand = () => api.get<Capabilities>('/api/v1/capabilities');
    expectTypeOf(byHand).returns.resolves.toEqualTypeOf<Capabilities>();
  });

  it('the query is the document’s too: its keys, typed as it types them — or it does not compile', () => {
    // looked at by the compiler, never made by the test
    const refusals = [
      // @ts-expect-error no such key in the query of the search
      () => withQuery(cellPath(paths.search), { q: 'tea', lang: 'en' }),
      // @ts-expect-error a search says what it looks for: `q` cannot be forgotten
      () => withQuery(cellPath(paths.search), { limit: 24 }),
      // @ts-expect-error a walk says which entity it starts from
      () => withQuery(cellPath(paths.neighbors), { depth: 2 }),
      // @ts-expect-error how many steps out is a number
      () => withQuery(cellPath(paths.neighbors), { entity: 'Gaia', depth: 'two' }),
      // @ts-expect-error the proposals take no query at all
      () => withQuery(cellPath(paths.proposals), { limit: 24 }),
      // @ts-expect-error a tag is a text
      () => withQuery(cellPath(paths.notes), { tag: 7 }),
    ];
    expect(refusals).toHaveLength(6);

    // the rest is the document's: an optional key is left out — or `null`, or `undefined` —, a required one is given; the path keeps its type
    const nothing = () => withQuery(cellPath(paths.notes), {});
    expectTypeOf(nothing).returns.toEqualTypeOf<TypedPath<typeof paths.notes>>();
    const calls = [
      () => withQuery(cellPath(paths.notes), {}),
      () => withQuery(cellPath(paths.notes), { limit: null, cursor: undefined, tag: 'orione' }),
      () => withQuery(cellPath(paths.search), { q: 'tea', at: undefined, limit: null }),
      () => withQuery(cellPath(paths.neighbors), { entity: 'Gaia', depth: undefined }),
      () => withQuery(cellPath(paths.timeline), { entity: 'Gaia' }),
      () => withQuery(apiPath(paths.updates), {}),
    ];
    expect(calls).toHaveLength(6);
  });
});

describe('the paths of the document, built', () => {
  afterEach(() => {
    session.state = 'loading';
    session.capabilities = null;
  });

  it('a path outside the memory takes its parameters, each one encoded', () => {
    expect(apiPath(paths.updates)).toBe('/api/v1/updates');
    expect(apiPath('/api/v1/grants/{id}/revoke', { id: 'a b/c' })).toBe('/api/v1/grants/a%20b%2Fc/revoke');
  });

  it('the query is appended: a value left out is not asked, the rest is encoded', () => {
    session.state = 'ready';
    session.capabilities = CAPABILITIES;

    const notes = withQuery(cellPath(paths.notes), { limit: 24, q: 'a b', tag: undefined, cursor: null });
    expect(notes).toBe('/api/v1/cells/recipes/notes?limit=24&q=a+b');
    expect(withQuery(apiPath(paths.updates), {})).toBe('/api/v1/updates');
  });

  it('a parameter nobody gave is said before anything is sent — to untyped code too', () => {
    session.state = 'ready';
    session.capabilities = CAPABILITIES;
    const untyped = cellPath as unknown as (path: string, params: Record<string, string>) => string;

    // an empty one is none: `/notes/` is no note
    expect(() => cellPath(paths.note, { id: '' })).toThrow('no value for {id}');
    expect(() => untyped(paths.note, {})).toThrow('no value for {id}');
  });
});
