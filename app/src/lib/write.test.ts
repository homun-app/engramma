// SPDX-License-Identifier: Apache-2.0

// The one shape of a write, with no page, under the one fake server: the
// answer; the server's refusal, in its words; nothing — `null` — for a
// page that stopped waiting, before the call or after it; and what the
// client throws that is not its one shape, thrown back.

import { afterEach, describe, expect, it } from 'vitest';
import { api, SESSION_PATH } from '../api/client';
import { cellPath } from '../api/cell';
import { paths } from '../api/paths';
import { noteId } from './fixtures';
import { session } from '../session.svelte';
import { comeIn, refused, REFUSALS, refusal, stubServer } from '../test/server';
import { write } from './write';

const ID = noteId(101);
/** The address of the decision: built as the app builds it, once the session is in. */
const decision = (): string => cellPath(paths.decision, { id: ID });

/** The write a page sends: a decision accepted, on the note of the fixture. */
const taking = (page: { readonly signal: AbortSignal }) =>
  write(page, 'POST', cellPath(paths.decision, { id: ID }), { decision: 'accept' });

describe('the one shape of a write', () => {
  afterEach(() => {
    session.state = 'loading';
    session.capabilities = null;
  });

  it('the answer comes as it is, and the write is the client’s: to the path of the document, with the body', async () => {
    comeIn();
    const answer = { decision: 'accept', op: noteId(201) };
    const server = stubServer([[decision(), answer]]);
    // a write needs the csrf: the way in is read first, as the app does before any page
    await api.start();

    const written = await taking(new AbortController());

    expect(written).toEqual({ ok: true, answer });
    // the way in was read first; the write is the only thing asked after it
    expect(server.fetch.mock.calls.map(([asked]) => asked)).toEqual([SESSION_PATH, decision()]);
    const [, sent] = server.fetch.mock.calls.find(([asked]) => asked === decision()) ?? [];
    expect(sent).toMatchObject({
      method: 'POST',
      body: JSON.stringify({ decision: 'accept' }),
    });
  });

  it('a refusal is the server’s words', async () => {
    comeIn();
    stubServer([[decision(), () => refusal('decided')]]);
    await api.start();

    const written = await taking(new AbortController());

    expect(written).toEqual({ ok: false, message: REFUSALS.decided.message });
  });

  it('a page that stopped waiting before the call sends nothing, and hears nothing', async () => {
    comeIn();
    const server = stubServer([[decision(), { decision: 'accept', op: noteId(201) }]]);
    await api.start();
    const page = new AbortController();
    page.abort();

    const before = server.fetch.mock.calls.length;

    expect(await taking(page)).toBeNull();
    // nothing was asked beyond the way in
    expect(server.fetch.mock.calls.length).toBe(before);
    expect(server.asked).not.toContain(decision());
  });

  it('a page that stops waiting while the answer is on its way hears nothing of it — nor of a refusal', async () => {
    comeIn();
    let release!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    stubServer([
      [
        decision(),
        async () => {
          await inFlight;
          return { decision: 'accept', op: noteId(201) };
        },
      ],
    ]);
    await api.start();
    const page = new AbortController();

    const writing = taking(page);
    page.abort();
    release();
    // the answer comes all the same — to a page that stopped waiting: nobody's
    expect(await writing).toBeNull();

    let answer!: () => void;
    const later = new Promise<void>((resolve) => {
      answer = resolve;
    });
    stubServer([
      [
        decision(),
        async () => {
          await later;
          return refusal('decided');
        },
      ],
    ]);
    const gone = new AbortController();
    const refusing = taking(gone);
    gone.abort();
    answer();
    expect(await refusing).toBeNull();
  });

  it('what the client throws that is not its one shape is thrown back', async () => {
    comeIn();
    // no session was read — its way in failed —: the client refuses a write before anything is sent, in its own words. Not its one shape: thrown back, never dressed as a server that said something
    stubServer([[SESSION_PATH, refused(500, 'ENGINE', 'the session could not be read')]]);
    await expect(api.start()).rejects.toThrow('the session could not be read');

    await expect(taking(new AbortController())).rejects.toThrow('a write before the session was read');
  });

  it('what the client throws that is not its one shape is thrown back on a page that went meanwhile: a mistake of the app is never swallowed', async () => {
    comeIn();
    stubServer([[SESSION_PATH, refused(500, 'ENGINE', 'the session could not be read')]]);
    await expect(api.start()).rejects.toThrow('the session could not be read');

    // the page stops waiting while the mistake is on its way: thrown all the same — not dressed as nobody’s answer
    const page = new AbortController();
    const writing = taking(page);
    page.abort();
    await expect(writing).rejects.toThrow('a write before the session was read');
  });
});
