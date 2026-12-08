// SPDX-License-Identifier: Apache-2.0

// The one shape of a write — a decision, a restore, a cancellation, the
// bulk one —, which every page repeated in its own spelling. `send` sends
// it with the signal of the request, and what comes back is one of three
// things: the answer; the server's refusal, in its words; or nothing —
// `null` — when the request no longer counts, because the page stopped
// waiting (its signal says so): nothing is shown of it, and nothing is
// read again. What the client throws that is not its one shape is a
// mistake of the app: thrown back, never dressed as a server that said
// something.
//
// The busy state stays the page's — its shape differs by design: the ids
// in flight, a boolean, an operation, a preview or a run — and the page
// clears it as it always did. `request` is whatever carries the signal: an
// `AbortController`, or a `{ signal }` a page hands on — a bare
// `AbortSignal` is neither.

import { ApiError, api, type Method } from '../api/client';
import type { Answer, Answering, Body, TypedPath } from '../api/paths';

/**
 * What a write leaves on the page: the answer; the server's message; or
 * `null`, when the request was aborted — before the call or after it.
 */
export type Written<T> = { ok: true; answer: T } | { ok: false; message: string } | null;

/** Write to a path of the document, with a method it has: the body is the document's, and so is what it answers. */
export async function write<M extends Method, P extends Answering<Lowercase<M>>>(
  request: { readonly signal: AbortSignal },
  method: M,
  path: TypedPath<P>,
  body: Body<Lowercase<M>, P>,
): Promise<Written<Answer<Lowercase<M>, P>>> {
  // the page stopped waiting before anything was sent: nothing is sent
  if (request.signal.aborted) return null;
  try {
    const answer = await api.send(method, path, body, { signal: request.signal });
    // …or while the answer was on its way: it is nobody's now
    return request.signal.aborted ? null : { ok: true, answer };
  } catch (error) {
    // what the client throws that is not its one shape is a mistake of the app: thrown back — whatever became of the page meanwhile, it is never swallowed
    if (!(error instanceof ApiError)) throw error;
    // …or the refusal was on its way when the page stopped waiting: it is nobody's now
    if (request.signal.aborted) return null;
    return { ok: false, message: error.message };
  }
}
