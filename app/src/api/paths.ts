// SPDX-License-Identifier: Apache-2.0

// The paths of the API are the document's, and nobody writes them. `paths`
// names the ones the app asks for — each a key of `paths` in the document,
// so a path the document does not have does not compile (the client's own
// `/session` is checked the same way, where it lives) — and the builders
// fill them: `apiPath` here, for every path outside the memory, and
// `cellPath` (`cell.ts`), for the memory under THE cell the server names.
//
// What a path asks for is typed from the path itself: its `{name}` are
// the keys of the call, no more and no less. And a built path carries
// its key in its type, for the client to read the document through it:
// what the path answers, and what a write to it takes. So a page writes
// `api.get(cellPath(paths.overview))` and has `OverviewOut`, with no
// type written twice. The query is the document's too (`QueryOf`): the
// keys of the path's operation(s), typed as the server reads them — a
// key the operation does not have does not compile, and one it requires
// cannot be forgotten.
//
// What is free by nature is any JSON in the document — the `entry` of an
// assistant (whatever the client's file holds), the `review` of a
// proposal and of a decision — and `Record<string, never>` here: it is
// read as the `unknown` it is, and never a cast is written around it.
// Everything else is typed on the server, and the copy is regenerated:
// what a page needs that the document types as nothing is a change of
// the server's, never a cast in the app.
//
// This module reads the document and strings: nothing of the app.

import type { paths as document } from './schema';

/** Every path of the document, by its key. */
export type ApiPath = keyof document & string;

/** The paths of the memory: under THE cell, `/api/v1/cells/{cell}/…`. */
export type CellPath = Extract<ApiPath, `/api/v1/cells/{cell}${string}`>;

/** Every other path: the server's own — the session, the capabilities, the updates. */
export type OtherPath = Exclude<ApiPath, CellPath>;

/** The `{name}` of a path, each once. */
type Placeholders<P extends string> = P extends `${string}{${infer Name}}${infer Rest}`
  ? Name | Placeholders<Rest>
  : never;

/** What a path asks to be filled, beside its cell: a string for each of its `{name}`. */
export type PathParams<P extends ApiPath> = { [Name in Exclude<Placeholders<P>, 'cell'>]: string };

/**
 * The parameters of a call, as the call is made: a path that asks for
 * none is called without — one that asks for any is not called without.
 * It distributes over the path, so that a path the document does not
 * have is refused as that — not as a parameter the call does not give.
 */
export type PathArgs<P extends ApiPath> = P extends unknown
  ? PathParams<P> extends Record<string, never>
    ? []
    : [params: PathParams<P>]
  : never;

declare const key: unique symbol;

/** A path built from the document: a string, to `fetch` — carrying its key for the client. */
export type TypedPath<P extends ApiPath = ApiPath> = string & { readonly [key]: P };

/**
 * An address that is not a path of the document — the caller's own. The
 * client's untyped calls take it, and only it: a path of the document
 * never falls to them. So a path read or written with a method it does
 * not have does not compile — it does not quietly come back `unknown`.
 */
export type Address = string & { readonly [key]?: never };

/** The methods of the document, as its keys spell them. */
export type Verb = 'get' | 'post' | 'put' | 'patch' | 'delete';

/** The operation of `verb` on a path — `never` when the path has no such method. */
type Operation<V extends Verb, P extends ApiPath> = NonNullable<document[P][V]>;

/**
 * What an operation answers with 200, in JSON — `never` when it does
 * not. A conditional on a type parameter distributes, so `never` in is
 * `never` out: written on the operation itself it would ask `never
 * extends …`, which is true, and the answer of a path that has no such
 * method would be `unknown` — the path would pass for one that answers.
 */
type Answered<O> = O extends { responses: { 200: { content: { 'application/json': infer T } } } }
  ? T
  : never;

/** What an operation takes as its JSON body: `undefined` when it takes none, `never` when it is none. */
type Taken<O> = O extends { requestBody: { content: { 'application/json': infer T } } }
  ? T
  : O extends { requestBody?: { content: { 'application/json': infer T } } }
    ? T | undefined
    : undefined;

/** What `verb` on a path answers with 200, in JSON — `never` when it answers nothing. */
export type Answer<V extends Verb, P extends ApiPath> = Answered<Operation<V, P>>;

/** What `verb` on a path takes as its JSON body — `undefined` when it takes none. */
export type Body<V extends Verb, P extends ApiPath> = Taken<Operation<V, P>>;

/** The paths that answer 200 in JSON to `verb`. */
export type Answering<V extends Verb> = {
  [P in ApiPath]: [Answer<V, P>] extends [never] ? never : P;
}[ApiPath];

/**
 * The paths the app uses, named. A path the document does not have does
 * not compile; and the pages to come add theirs here, each with its
 * task — nothing is named that nobody calls.
 */
export const paths = {
  // the memory, under the cell the server names
  overview: '/api/v1/cells/{cell}/overview',
  islands: '/api/v1/cells/{cell}/islands',
  proposals: '/api/v1/cells/{cell}/proposals',
  decision: '/api/v1/cells/{cell}/proposals/{id}/decision',
  search: '/api/v1/cells/{cell}/search',
  neighbors: '/api/v1/cells/{cell}/neighbors',
  timeline: '/api/v1/cells/{cell}/timeline',
  notes: '/api/v1/cells/{cell}/notes',
  note: '/api/v1/cells/{cell}/notes/{id}',
  tags: '/api/v1/cells/{cell}/tags',
  restore: '/api/v1/cells/{cell}/notes/{id}/restore',
  decisions: '/api/v1/cells/{cell}/decisions',
  revertOne: '/api/v1/cells/{cell}/decisions/{op}/revert',
  revertMany: '/api/v1/cells/{cell}/decisions/revert',
  // the cell's policy: read and written
  policy: '/api/v1/cells/{cell}/policy',
  // the documents, under a documents cell
  documentFolder: '/api/v1/cells/{cell}/documents/folders',
  documents: '/api/v1/cells/{cell}/documents',
  document: '/api/v1/cells/{cell}/documents/{id}',
  documentPage: '/api/v1/cells/{cell}/documents/{id}/page',
  documentOcr: '/api/v1/cells/{cell}/documents/{id}/ocr',
  documentReprocess: '/api/v1/cells/{cell}/documents/{id}/reprocess',
  documentOriginal: '/api/v1/cells/{cell}/documents/{id}/original',
  documentPassage: '/api/v1/cells/{cell}/documents/{id}/passages/{pid}',
  // the server's own
  capabilities: '/api/v1/capabilities',
  updates: '/api/v1/updates',
  assistants: '/api/v1/assistants',
  devices: '/api/v1/devices',
  // the concessions: the view, and the four acts on a concession or a request
  grants: '/api/v1/grants',
  profile: '/api/v1/grants/profile',
  profiles: '/api/v1/grants/profiles',
  repair: '/api/v1/assistants/repair',
  linkClient: '/api/v1/assistants/link',
  restrict: '/api/v1/grants/{id}/restrict',
  revoke: '/api/v1/grants/{id}/revoke',
  approve: '/api/v1/asks/{id}/approve',
  deny: '/api/v1/asks/{id}/deny',
  // the settings
  reviewers: '/api/v1/reviewers',
  audit: '/api/v1/verify',
  pullModel: '/api/v1/models/pull',
  useModel: '/api/v1/models/use',
  indexing: '/api/v1/indexing',
  models: '/api/v1/models',
  ocr: '/api/v1/ocr',
  // the whole memory in one file, out and in
  transferExport: '/api/v1/transfer/export',
  transferFile: '/api/v1/transfer/file',
  transferImport: '/api/v1/transfer/import',
  transferApply: '/api/v1/transfer/apply',
  ocrAsset: '/api/v1/ocr/assets/{file}',
} satisfies Record<string, ApiPath>;

/**
 * `path` with each of its `{name}` replaced by `values[name]`, one
 * encoded segment: a value may not pass for the slashes of the address.
 * A name nobody gave — or gave empty — is a mistake of the app: said
 * here, before anything is sent, not written as `undefined` nor left
 * blank.
 */
export function fill<P extends ApiPath>(path: P, values: Record<string, string>): TypedPath<P> {
  const filled = path.replace(/\{(\w+)\}/g, (_hole: string, name: string) => {
    const value = values[name];
    if (!value) throw new Error(`${path}: no value for {${name}}`);
    return encodeURIComponent(value);
  });
  return filled as TypedPath<P>;
}

/**
 * A path of the document outside the memory, with its `{name}` filled.
 * The memory is `cellPath`'s: a cell path here does not compile.
 */
export function apiPath<P extends OtherPath>(path: P, ...args: PathArgs<P>): TypedPath<P>;
export function apiPath<P extends ApiPath>(
  path: P,
  ...[values = {}]: [Record<string, string>?]
): TypedPath<P> {
  return fill(path, values);
}

/** A value of the query: whatever is not a string becomes one. */
export type QueryValue = string | number | boolean | null | undefined;

/**
 * The query an operation takes, as the document types it — `undefined`
 * when it takes none (the document writes `query?: never` there). The
 * key is optional in the operation when no key is required, and required
 * when one is: matched as it may be.
 */
type AskedOf<O> = O extends { parameters: { query?: infer Q } } ? Q : undefined;

/** The queries of several operations as one: a key of either, typed as both read it. */
type Together<U> = (U extends unknown ? (query: U) => void : never) extends (query: infer Q) => void ? Q : never;

/** What the operations of a path take in the query: `never` for a path whose operations take none. */
type Asked<P extends ApiPath> = Exclude<{ [V in Verb]: AskedOf<Operation<V, P>> }[Verb], undefined>;

/** The keys of a query, each value also allowed `null` or `undefined` — left out, as `withQuery` does; an optional key stays optional, a required one required. */
type Loosened<Q> = { [K in keyof Q]: Q[K] | null | undefined };

/**
 * The query of a path, as the document types it: the keys of its
 * operation(s), each typed as the server reads it — and also `null` or
 * `undefined`, which `withQuery` leaves out. A key the server requires
 * stays required: the call cannot forget it. A path that takes no query
 * takes none: no key compiles.
 */
export type QueryOf<P extends ApiPath> = [Asked<P>] extends [never] ? Record<string, never> : Loosened<Together<Asked<P>>>;

/**
 * `path` with a query string appended. A key whose value is `undefined`
 * or `null` is left out — not asked for; the rest is encoded, as a
 * browser's own `URLSearchParams` does it. The path keeps its type, and
 * the query is the path's (`QueryOf`): no key the document does not have.
 */
export function withQuery<P extends ApiPath>(path: TypedPath<P>, query: QueryOf<P>): TypedPath<P> {
  const search = new URLSearchParams();
  for (const [name, given] of Object.entries(query)) {
    const value: QueryValue = given;
    if (value !== undefined && value !== null) search.set(name, String(value));
  }
  const text = search.toString();
  // only the new string needs the brand: the path without a query is the one given
  return text ? (`${path}?${text}` as TypedPath<P>) : path;
}
