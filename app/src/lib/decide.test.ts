// SPDX-License-Identifier: Apache-2.0

// The one helper of a decision, with no page: the three decisions of the
// document through one call — the body is the document's, and an `edit`
// carries its text —; the id busy while the call is in flight; a refusal
// said, and the button back; the list read again after a decision or a
// refusal; and nothing at all, not even that, for a page that stopped
// waiting.

import { afterEach, describe, expect, it } from 'vitest';
import { api } from '../api/client';
import { cellPath } from '../api/cell';
import { paths } from '../api/paths';
import { noteId } from './fixtures';
import { session } from '../session.svelte';
import { comeIn, refused, stubServer } from '../test/server';
import { Decisions } from './decide.svelte';

const ID = noteId(101);
/** The address of the decision: built as the app builds it, once the session is in. */
const decision = (): string => cellPath(paths.decision, { id: ID });

/** What the helper last sent: the address, and the request. */
function sent(server: ReturnType<typeof stubServer>): [RequestInfo | URL | undefined, RequestInit | undefined] {
  const [address, init] = server.fetch.mock.calls.at(-1) ?? [];
  return [address, init];
}

describe('the one helper of a decision', () => {
  afterEach(() => {
    session.state = 'loading';
    session.capabilities = null;
  });

  it("an edit sends what the document says: the decision and its text", async () => {
    comeIn();
    const server = stubServer([[decision(), { decision: 'edit', op: noteId(201) }]]);
    await api.start();
    let again = 0;
    const decisions = new Decisions(() => {
      again += 1;
    });

    await decisions.take(ID, 'edit', { text: 'The Orione project starts in April' });

    expect(sent(server)[0]).toBe(decision());
    expect(sent(server)[1]?.method).toBe('POST');
    expect(sent(server)[1]?.body).toBe(JSON.stringify({ decision: 'edit', text: 'The Orione project starts in April' }));
    expect(again).toBe(1);
    expect(decisions.busy).toEqual([]);
  });

  it('a rejection may say why, and an accept sends the decision alone', async () => {
    comeIn();
    const server = stubServer([[decision(), { decision: 'reject', op: noteId(201) }]]);
    await api.start();
    const decisions = new Decisions(() => undefined);

    await decisions.take(ID, 'reject', { reason: 'it is not true' });
    expect(sent(server)[1]?.body).toBe(JSON.stringify({ decision: 'reject', reason: 'it is not true' }));

    await decisions.take(ID, 'accept');
    expect(sent(server)[1]?.body).toBe(JSON.stringify({ decision: 'accept' }));
  });

  it('a refusal is said beside the proposal, and the list is read again all the same', async () => {
    comeIn();
    stubServer([[decision(), refused(409, 'CONFLICT', 'decided already')]]);
    await api.start();
    let again = 0;
    const decisions = new Decisions(() => {
      again += 1;
    });

    await decisions.take(ID, 'accept');

    expect(decisions.refused[ID]).toBe('decided already');
    expect(decisions.busy).toEqual([]);
    expect(again).toBe(1);
  });

  it('a second decision on an id in flight writes nothing: the first goes on, alone', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    const server = stubServer([
      [
        decision(),
        async () => {
          await inFlight;
          return { decision: 'accept', op: noteId(201) };
        },
      ],
    ]);
    await api.start();
    let again = 0;
    const decisions = new Decisions(() => {
      again += 1;
    });

    const taking = decisions.take(ID, 'accept');
    expect(decisions.isBusy(ID)).toBe(true);

    // r on a row in flight, or a on it: the helper refuses the second itself, whoever asks
    await decisions.take(ID, 'reject');
    expect(server.fetch.mock.calls.filter(([asked]) => asked === decision())).toHaveLength(1);
    // the first was not aborted on the road — its buttons still wait
    expect(decisions.isBusy(ID)).toBe(true);

    release();
    await taking;

    expect(again).toBe(1);
    expect(decisions.busy).toEqual([]);
    expect(decisions.refused).toEqual({});
  });

  it('a page that stopped waiting hears nothing more: the list is not read again', async () => {
    comeIn();
    let release!: () => void;
    stubServer([
      [
        decision(),
        async () => {
          await new Promise<void>((resolve) => {
            release = resolve;
          });
          return { decision: 'accept', op: noteId(201) };
        },
      ],
    ]);
    await api.start();
    let again = 0;
    const decisions = new Decisions(() => {
      again += 1;
    });
    const page = new AbortController();

    const taking = decisions.take(ID, 'accept', { signal: page.signal });
    expect(decisions.isBusy(ID)).toBe(true);

    // the page goes while the decision is in flight: its request is aborted, and an answer that comes all the same is nobody's
    page.abort();
    release();
    await taking;

    expect(again).toBe(0);
    expect(decisions.busy).toEqual([]);
    expect(decisions.refused).toEqual({});
  });
});
