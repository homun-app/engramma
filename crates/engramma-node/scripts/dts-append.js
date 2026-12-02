// SPDX-License-Identifier: Apache-2.0

// v0.6.2 (S2): `napi build` regenerates index.d.ts from the Rust doc
// comments, but a TS UNION cannot come out of napi-derive — the sync
// event's shape is appended here, after every build, idempotently.

const fs = require('node:fs');

const UNION = `/**
 * One event of the sync service (a union on \`type\`). Nothing here carries
 * note text, a ticket or a short code.
 *
 * - \`pass\`: a pass of the continuous service finished;
 * - \`arrived\`: new operations landed — update the view and call
 *   \`embedPending\` (the vectors do not travel, they are computed here);
 * - \`device\`: a device entered or left the list, heard from another;
 * - \`removed\`: THIS device was removed — the service stops by itself,
 *   the new keys will not arrive;
 * - \`unsent\`: operations that could not be sealed (R4);
 * - \`error\`: an error of the cycle that does not stop it.
 */
export type SyncEvent =
  | {
      type: 'pass'
      devices: Array<{
        name: string
        device: string
        reached: boolean
        whyNot?: string
        via?: string
      }>
      cells: Array<{
        cell: string
        sent: number
        received: number
        refused: number
        conflicts: number
        unsent: number
        head: number
        frontier: number
      }>
    }
  | { type: 'arrived'; cell: string; count: number }
  | { type: 'device'; name: string; short: string; added: boolean }
  | { type: 'removed' }
  | { type: 'unsent'; cell: string; count: number }
  | { type: 'error'; code: string; message: string }
`;

// v0.7.0 (tappa 3): the grants' event is a union on `type` too — the
// same road, idempotent.
const GRANTS_UNION = `/**
 * One event of the concessions (a union on \`type\`). Nothing here carries
 * the text of a note.
 *
 * - \`grant_requested\`: a tool asked — the queue has a new request;
 * - \`grant_expiring\`: a concession ends within the window (3 days by
 *   default) — said once per concession;
 * - \`grant_revoked\`: a revocation or a restriction arrived, from the sync
 *   or from another process; the open cells followed it.
 */
export type GrantsEvent =
  | { type: 'grant_requested'; request: AskView }
  | { type: 'grant_expiring'; grant: GrantView; windowMs: number }
  | {
      type: 'grant_revoked'
      kind: 'revoca' | 'restringi'
      id: string
      subject?: string
      cell?: string
      grant?: string
      by: string
      at: string
    };
`;

const path = 'index.d.ts';
let text = fs.readFileSync(path, 'utf8');
// v0.7.0 (tappa 3): the anchor is the FIRST LINE of `version`'s doc
// comment — napi writes it as a multi-line comment, and the single-line
// form this script used to look for never matched: the unions were never
// appended, and the log said «appended» all the same. Now a missing
// anchor fails the build.
const ANCHOR = '/**\n * The engine version, so the host can log what it loaded.';
function append(union, name) {
  if (text.includes(`export type ${name}`)) return;
  if (!text.includes(ANCHOR)) {
    throw new Error(
      `index.d.ts: the anchor of ${name} (the doc of version()) is not there — napi changed its output`,
    );
  }
  text = text.replace(ANCHOR, `${union}\n${ANCHOR}`);
  fs.writeFileSync(path, text);
  console.log(`index.d.ts: ${name} appended`);
}
append(GRANTS_UNION, 'GrantsEvent');
append(UNION, 'SyncEvent');
