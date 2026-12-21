// SPDX-License-Identifier: Apache-2.0

// The query of an address of the app — its `?…` — read and written in one
// place. The router reads it, and hands it to the page: a page never reads
// the bar. A page writes it when it moves elsewhere — to the Search with a
// question, to a focus — through `address`.
//
// The browser's own reader and writer are used (`URLSearchParams`): the
// whole grammar of a query is theirs, not ours. They are mutable built-ins,
// so they stay out of the modules with runes — where the lint asks for
// their reactive twins, made for state that lives. Here nothing has to
// react: the query is read into a record nothing can change.
//
// The address of a note's page is built here too, and nowhere else: the
// card, a row of a queue, the note that corrected another, a shortcut that
// opens one.

/** The query of an address, as a page reads it: each key once, with its first value, frozen, without a prototype. */
export type Query = Readonly<Record<string, string>>;

/**
 * The query of `search` — the `?…` of an address — as a page reads it:
 * each key once, with its first value, as a reader of `URLSearchParams`
 * would have it; frozen, so no page changes what the bar says; and
 * without a prototype, like the parameters of a route. A key called
 * `__proto__` is a key.
 */
export function queryOf(search: string): Query {
  const query: Record<string, string> = Object.create(null);
  for (const [name, value] of new URLSearchParams(search)) {
    if (!(name in query)) query[name] = value;
  }
  return Object.freeze(query);
}

/**
 * `path` with a query built from `query`, encoded as a browser's own
 * `URLSearchParams` writes it. A value that is not said (`undefined`,
 * `null`) is left out — never written as the word.
 */
export function address(path: string, query: Record<string, string | undefined>): string {
  const said: string[][] = [];
  for (const [name, value] of Object.entries(query)) {
    if (value !== undefined && value !== null) said.push([name, value]);
  }
  const search = new URLSearchParams(said).toString();
  return search ? `${path}?${search}` : path;
}

/**
 * The address of the page of a note: its id, one encoded segment — an id
 * may not pass for the slashes of the address.
 */
export function noteAddress(id: string): string {
  return `/notes/${encodeURIComponent(id)}`;
}

/**
 * The address of a document in the viewer, with optional `page`, `passage`,
 * and non-default `cell` query parameters.
 */
export function documentAddress(
  id: string,
  options: { project?: string | undefined; page?: number | null | undefined; passage?: string | null | undefined; cell?: string | null | undefined } = {},
): string {
  return address(`/documents/${encodeURIComponent(id)}`, {
    project: options.project,
    page: options.page != null ? String(options.page) : undefined,
    passage: options.passage ?? undefined,
    cell: options.cell ?? undefined,
  });
}
