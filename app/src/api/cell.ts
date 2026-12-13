// SPDX-License-Identifier: Apache-2.0

// The path of something in the memory: under THE cell, the one the
// server names in the capabilities — read there every time, and never
// written by hand. The path itself is the document's (`paths.ts`): this
// is the one function around the client that needs what the server said,
// so it lives apart from it: `client.ts` speaks to the server and knows
// nothing of the app.

import { session } from '../session.svelte';
import { fill, type ApiPath, type CellPath, type PathArgs, type TypedPath } from './paths';

/**
 * A path of the memory, `/api/v1/cells/<the cell>/<the rest>`, with the
 * cell read from the capabilities and every other `{name}` of the path
 * given by the call. Until the capabilities were read there is no cell:
 * said, never guessed.
 */
export function cellPath<P extends CellPath>(path: P, ...args: PathArgs<P>): TypedPath<P>;
export function cellPath<P extends ApiPath>(
  path: P,
  ...[params = {}]: [Record<string, string>?]
): TypedPath<P> {
  const cell = session.capabilities?.cell;
  if (!cell) throw new Error('the cell is not known: the capabilities were not read yet');
  // the cell comes last: it is the server's, whatever a parameter says
  return fill(path, { ...params, cell });
}

/**
 * A path under a specific documents cell (`/api/v1/cells/<cell>/<the rest>`),
 * keeping the OpenAPI path brand and compile-time parameter checking.
 */
export function docsCellPath<P extends CellPath>(
  cell: string,
  path: P,
  ...args: PathArgs<P>
): TypedPath<P>;
export function docsCellPath<P extends ApiPath>(
  cell: string,
  path: P,
  ...[params = {}]: [Record<string, string>?]
): TypedPath<P> {
  if (!cell) throw new Error('a documents cell name is required');
  return fill(path, { ...params, cell });
}

/** Default documents cell name used before the first documents cell exists. */
export const DEFAULT_DOCS_CELL = 'docs';

/** First documents cell reported by capabilities, falling back to `docs`. */
export function defaultDocsCell(): string {
  return session.capabilities?.documents_cells?.[0] ?? DEFAULT_DOCS_CELL;
}
