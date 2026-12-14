// SPDX-License-Identifier: Apache-2.0

// The one client of the API: nothing else in the app speaks to the
// server. Every call carries the session's cookie (`same-origin`); the
// csrf of `GET /session` — kept here, in memory, never in `localStorage`
// — goes on every write in `X-Engramma-CSRF`; and every answer that is
// not a 2xx becomes an `ApiError`, in the one shape of the API.
//
// A 401 ends the session before anything else happens: the token dies
// with it, and `onUnauthorized` is called — before the body is read,
// whatever the body says. A write asked before the session was read is
// refused here, before anything is sent: it is a mistake of the app, not
// a refusal of the server.
//
// Every request waits fifteen seconds, and no longer. The silence of the
// server is of two kinds — the network that fails (`NO_SERVER`) and the
// answer that does not come in time (`TIMEOUT`) — and both call
// `onUnreachable`, unless the call said that its silence is the page's
// own business (`unreachable: false`). Each request is numbered, and its
// silence is told by that number: one that began before the last load
// speaks of a server that was, and the store does not listen to it.
// Everything else is thrown as it is: the API's `code`, `message` and
// `status`. This module knows nothing of the app: the session store is
// the one that tells it, through those two hooks, what the end of a
// session is and what a server that does not answer is.
//
// A path built from the document (`paths.ts`) brings its answer with
// it: `api.get(cellPath(paths.overview))` is `OverviewOut`. A string
// stays what it was — the answer is the caller's to type.

import type { Address, Answer, Answering, ApiPath, Body, TypedPath, Verb } from './paths';
import type { components } from './schema';

type SessionOut = components['schemas']['SessionOut'];

/** The methods of a write: everything but GET, HEAD and OPTIONS. */
export type Method = Uppercase<Exclude<Verb, 'get'>>;

/** What the app asks first: the csrf of its session — a path of the document. */
export const SESSION_PATH = '/api/v1/session' satisfies ApiPath;

/** How long a request waits for its answer, unless the caller says otherwise. */
export const TIMEOUT_MS = 15_000;

/** Default timeout for document uploads / URL ingestion (above the 120 s reader timeout). */
export const UPLOAD_TIMEOUT_MS = 130_000;

const CSRF_HEADER = 'X-Engramma-CSRF';
const FILENAME_HEADER = 'X-Engramma-Filename';

/** Encode a filename safely for an HTTP header (ISO-8859-1 ByteString). */
function encodeFilenameHeader(name: string): string {
  if (/^[\x20-\x7e]+$/.test(name) && !name.includes('%')) return name;
  return encodeURIComponent(name);
}

/**
 * A refusal — the API's (`status` is its own) or the road's (`status` is
 * `0`: `NO_SERVER`, `TIMEOUT`, `ABORTED`, or `BAD_ANSWER` when what
 * answered was not the server). `options.cause` keeps what went wrong on
 * the road.
 */
export class ApiError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly status: number,
    options?: ErrorOptions,
  ) {
    super(message, options);
    this.name = 'ApiError';
  }
}

/** What a call may say about itself. */
export interface RequestOptions {
  /**
   * Whether the silence of the server on this call is the session's —
   * the screen that says the server does not answer — or the page's own
   * business: a secondary call, whose error the page handles. The
   * default is `true`.
   */
  unreachable?: boolean;
  /** How long to wait for the answer, in milliseconds. The default is fifteen seconds. */
  timeoutMs?: number;
  /**
   * A signal of the caller. When it aborts, the call ends — `ABORTED` —
   * and nothing is said of the server: the caller gave up, not the server.
   */
  signal?: AbortSignal;
}

/** What the app has to say to the client: the one thing it cannot know alone. */
export interface Api {
  /** Called when the server answers 401: the session is over. The session store sets it. */
  onUnauthorized: (() => void) | null;
  /**
   * Called when the server does not answer — the network failed, or the
   * request ran out of time — with the error the call throws and the
   * number of its request. The session store sets it, and listens to
   * nothing older than the load it shows.
   */
  onUnreachable: ((error: ApiError, id: number) => void) | null;
  /** How many requests have begun — the number of the last one. */
  readonly requests: number;
  /** Come in: read the csrf of the session and keep it for every write. */
  start(): Promise<void>;
  /** Read a path of the document: what it answers comes with it. */
  get<P extends Answering<'get'>>(path: TypedPath<P>, options?: RequestOptions): Promise<Answer<'get', P>>;
  /** Read any other address: the answer is the caller's to type. */
  get<T>(path: Address, options?: RequestOptions): Promise<T>;
  /**
   * Write to a path of the document, with a method it has: the body is
   * the document's, and so is what it answers.
   */
  send<M extends Method, P extends Answering<Lowercase<M>>>(
    method: M,
    path: TypedPath<P>,
    body: Body<Lowercase<M>, P>,
    options?: RequestOptions,
  ): Promise<Answer<Lowercase<M>, P>>;
  /** Write to any other address: the body and the answer are the caller's. */
  send<T>(method: Method, path: Address, body?: unknown, options?: RequestOptions): Promise<T>;
  /** Upload raw bytes (`application/octet-stream`) with `X-Engramma-Filename` and CSRF. */
  upload<P extends Answering<'post'>>(
    path: TypedPath<P>,
    body: Blob | ArrayBuffer | Uint8Array,
    filename: string,
    options?: RequestOptions,
  ): Promise<Answer<'post', P>>;
  upload<T>(
    path: Address,
    body: Blob | ArrayBuffer | Uint8Array,
    filename: string,
    options?: RequestOptions,
  ): Promise<T>;
}

/** The csrf of the session: in memory, and nowhere else. */
let csrf: string | null = null;

/**
 * The requests, numbered as they are sent: a silence is told by the
 * number of the request that kept it, so that the session store can
 * tell the silence of a request the screen already replaced.
 */
let sent = 0;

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

/**
 * The signal a request waits on, when the caller may give up on it: the
 * caller's and the deadline's together — or, where `AbortSignal.any` is not
 * there (a browser before it: Firefox before 124), the deadline's alone.
 * What that gives up: the caller's giving up no longer ends the request on
 * the road, which runs to its answer or to its deadline; the page, which
 * checks its own signal, still shows nothing of an answer that comes after
 * it stopped waiting.
 */
function untilTheDeadline(caller: AbortSignal, deadline: AbortSignal): AbortSignal {
  return typeof AbortSignal.any === 'function' ? AbortSignal.any([caller, deadline]) : deadline;
}

/** The `{ code, message }` of an error answer, when the value is one. */
function refusal(value: unknown): { code: string; message: string } | null {
  if (typeof value !== 'object' || value === null || !('error' in value)) return null;
  const error = (value as { error: unknown }).error;
  if (typeof error !== 'object' || error === null) return null;
  const { code, message } = error as Record<string, unknown>;
  return typeof code === 'string' && typeof message === 'string' ? { code, message } : null;
}

async function request<T>(
  method: string,
  path: string,
  body?: unknown,
  options: RequestOptions = {},
  rawUpload?: { bytes: BodyInit; filename: string },
): Promise<T> {
  const write = method !== 'GET' && method !== 'HEAD' && method !== 'OPTIONS';
  const headers: Record<string, string> = { Accept: 'application/json' };
  if (rawUpload) {
    headers['Content-Type'] = 'application/octet-stream';
    headers[FILENAME_HEADER] = encodeFilenameHeader(rawUpload.filename);
    if (csrf !== null) headers[CSRF_HEADER] = csrf;
  } else if (write) {
    headers['Content-Type'] = 'application/json';
    if (csrf !== null) headers[CSRF_HEADER] = csrf;
  }
  // the body is made a string before anything is sent: one that cannot
  // be made (through the untyped `send`) is a mistake of the app — thrown
  // as it is, never dressed as a server that does not answer
  const payload: BodyInit | undefined = rawUpload
    ? rawUpload.bytes
    : write
      ? JSON.stringify(body ?? {})
      : undefined;
  const { unreachable = true, timeoutMs = TIMEOUT_MS, signal } = options;
  const deadline = AbortSignal.timeout(timeoutMs);
  const id = ++sent;

  /**
   * The error of a request that never came back, from what ended it: the
   * caller's own signal (`ABORTED`, and the server is not blamed), the
   * deadline (`TIMEOUT`), or the network (`NO_SERVER`). Both aborted —
   * the caller's signal and the deadline — the deadline wins: the request
   * ran out of time all the same, and the server's silence is said.
   */
  const notAnswered = (cause: unknown): ApiError => {
    if (signal?.aborted && !deadline.aborted) {
      return new ApiError('ABORTED', 'the request was cancelled', 0, { cause });
    }
    const seconds = timeoutMs / 1000;
    const error = deadline.aborted
      ? new ApiError(
          'TIMEOUT',
          `the server did not answer within ${seconds} second${seconds === 1 ? '' : 's'}`,
          0,
          { cause },
        )
      : new ApiError('NO_SERVER', 'the server did not answer', 0, { cause });
    if (unreachable) api.onUnreachable?.(error, id);
    return error;
  };

  let answer: Response;
  let text: string;
  try {
    answer = await fetch(path, {
      method,
      headers,
      credentials: 'same-origin',
      body: payload,
      signal: signal ? untilTheDeadline(signal, deadline) : deadline,
    });
    // the session is over, whatever the body says: the page must not
    // wait for it to know — and the token of that session is worth nothing now
    if (answer.status === 401) {
      csrf = null;
      api.onUnauthorized?.();
    }
    // the body is the request too: it may be the part that never arrives
    text = await answer.text();
  } catch (cause) {
    throw notAnswered(cause);
  }
  let value: unknown;
  try {
    value = JSON.parse(text);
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

export const api: Api = {
  onUnauthorized: null,
  onUnreachable: null,

  get requests(): number {
    return sent;
  },

  async start(): Promise<void> {
    csrf = null;
    csrf = (await request<SessionOut>('GET', SESSION_PATH)).csrf;
  },

  get(path: string, options?: RequestOptions) {
    return request<unknown>('GET', path, undefined, options);
  },

  async send(method: Method, path: string, body?: unknown, options?: RequestOptions) {
    // a write before the session was read is a mistake of the app, not
    // a refusal of the server dressed as one: said before anything is sent
    if (csrf === null) {
      throw new Error('a write before the session was read: api.start() comes first');
    }
    return request<unknown>(method, path, body, options);
  },

  async upload(
    path: string,
    body: Blob | ArrayBuffer | Uint8Array,
    filename: string,
    options: RequestOptions = {},
  ) {
    if (csrf === null) {
      throw new Error('a write before the session was read: api.start() comes first');
    }
    const bytes: BodyInit = body instanceof Uint8Array ? new Blob([body as Uint8Array<ArrayBuffer>]) : body;
    return request<unknown>(
      'POST',
      path,
      undefined,
      { timeoutMs: UPLOAD_TIMEOUT_MS, ...options },
      { bytes, filename },
    );
  },
};
