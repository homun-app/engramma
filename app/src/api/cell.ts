// SPDX-License-Identifier: Apache-2.0

// The path of something in the memory: under THE cell, the one the
// server names in the capabilities — read there every time, and never
// written by hand. This is the one function around the client that needs
// what the server said, so it lives apart from it: `client.ts` speaks to
// the server and knows nothing of the app.

import { session } from '../session.svelte';

/** `/api/v1/cells/<the cell>/<parts…>`: each part is one segment of the address. */
export function cellPath(...parts: string[]): string {
  const cell = session.capabilities?.cell;
  if (!cell) throw new Error('the cell is not known: the capabilities were not read yet');
  return `/${['api', 'v1', 'cells', cell, ...parts].map(encodeURIComponent).join('/')}`;
}
