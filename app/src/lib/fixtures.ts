// SPDX-License-Identifier: Apache-2.0

// The fake answers of the tests, typed as the document types them: a
// memory of two thousand notes and three hundred tags, an empty one, an
// update and none — and the hostile strings the review asks about. Only
// two people are in it, Claudio and Gaia, and the notes are written in
// English: the Italian of the app lives in `it.json` alone. Nothing here
// reaches the page the binary serves — the tests import it, the build
// does not.

import type { components } from '../api/schema';

type Out = components['schemas'];

/** The id of a note of the fixture: the shape of a ULID, its last five characters the number. */
export function noteId(n: number): string {
  return `01M96HRA5HXVPK04EKHPX${n.toString(16).toUpperCase().padStart(5, '0')}`;
}

/** A living note, as the API gives it: a fact said by the person, born on the same day. */
function note(n: number, title: string, tags: string[], more: Partial<Out['NoteOut']> = {}): Out['NoteOut'] {
  return {
    id: noteId(n),
    type: 'fact',
    title,
    body: title,
    tags,
    source: 'user',
    confidence: 'stated',
    status: 'active',
    supersedes: [],
    created_at: '2026-11-30T09:41:02Z',
    updated_at: '2026-11-30T09:41:02Z',
    lang: 'en',
    scope: null,
    valid_from: null,
    valid_to: null,
    x: [],
    ...more,
  };
}

const TEA = note(1, 'Gaia prefers green tea', ['tea', 'preferences']);
const COFFEE = note(2, 'Claudio drinks coffee, not tea', ['coffee', 'preferences']);
/** A fact that no longer holds: `valid_to` is past. */
const BLACK_TEA = note(3, 'Gaia drank black tea', ['tea'], {
  status: 'superseded',
  valid_from: '2020-01-01',
  valid_to: '2024-11-30',
});
const MILAN = note(4, 'Gaia lives in Milan', ['milano', 'gaia'], { valid_from: '2024-01-01' });
const MARCH = note(5, 'The Orione project starts in March', ['orione'], { supersedes: [noteId(6)] });
const FEBRUARY = note(6, 'The Orione project starts in February', ['orione'], {
  status: 'superseded',
  valid_to: '2026-11-15',
});
const TURIN = note(7, 'Claudio works in Turin', ['torino', 'claudio'], { valid_from: '2025-01-01' });
const LEADS = note(8, 'Gaia leads the Orione project', ['orione', 'gaia']);
const BOLOGNA = note(9, 'Claudio lived in Bologna', ['bologna', 'claudio'], {
  status: 'superseded',
  valid_to: '2024-12-31',
});
const SPRINT = note(10, 'Sprint 12 closes the release', ['orione']);

/** Three hundred tags, the count descending — the order the server lists them in. */
const TAGS: Out['GroupOut'][] = [
  { key: 'orione', count: 120 },
  { key: 'preferences', count: 96 },
  { key: 'tea', count: 74 },
  { key: 'milano', count: 61 },
  { key: 'torino', count: 55 },
  { key: 'bologna', count: 48 },
  ...Array.from({ length: 294 }, (_, at): Out['GroupOut'] => {
    return { key: `tag-${String(at + 7).padStart(3, '0')}`, count: 44 - Math.floor(at / 7) };
  }),
];

const ISLANDS: Out['IslandsOut'] = {
  by_type: [
    { key: 'fact', count: 1400 },
    { key: 'note', count: 400 },
    { key: 'preference', count: 110 },
    { key: 'person', count: 90 },
  ],
  by_tag: TAGS,
  // the bridges of the first tags by count — and two the map must not
  // draw: one to a tag beyond the cap, one between two beyond it
  bridges: [
    { a: 'orione', b: 'milano', shared: 38 },
    { a: 'orione', b: 'tea', shared: 21 },
    { a: 'preferences', b: 'tea', shared: 12 },
    { a: 'orione', b: 'torino', shared: 9 },
    { a: 'orione', b: TAGS[199]!.key, shared: 3 },
    { a: TAGS[298]!.key, b: TAGS[299]!.key, shared: 2 },
  ],
};

/** A focus with its neighbours two steps out, and seventeen left out at the first step. */
export const FOCUS: Out['NeighborsOut'] = {
  entity: 'Gaia',
  depth: 2,
  steps: [
    { depth: 1, entity: 'Orione', rel: 'leads', direction: '->', note_id: noteId(8) },
    { depth: 1, entity: 'Claudio', rel: 'knows', direction: '->', note_id: noteId(20) },
    { depth: 1, entity: 'Milano', rel: 'lives in', direction: '->', note_id: noteId(4) },
    // a note is an entity too: `note:<id>`
    { depth: 1, entity: `note:${noteId(8)}`, rel: 'declared by', direction: '<-' },
    // a fact that no longer holds
    {
      depth: 1,
      entity: 'Roma',
      rel: 'lived in',
      direction: '->',
      note_id: noteId(21),
      valid_from: '2018-01-01',
      valid_to: '2023-06-30',
    },
    // the same entity, another relation: one node, two edges
    { depth: 1, entity: 'Claudio', rel: 'works with', direction: '<-', note_id: noteId(22) },
    // its source is a node of the graph: the edge is drawn from it
    { depth: 2, entity: 'Torino', rel: 'works in', direction: '->', note_id: noteId(8) },
    // its source is no node of the graph: it floats
    { depth: 2, entity: 'Bologna', rel: 'lived in', direction: '->', note_id: noteId(9) },
    // a manual edge: no note declares it
    { depth: 2, entity: 'Sprint 12', rel: 'part of', direction: '<-' },
  ],
  more: [{ depth: 1, omitted: 17 }],
};

/** What a memory answers on every path the pages read. */
export interface Memory {
  overview: Out['OverviewOut'];
  islands: Out['IslandsOut'];
  proposals: Out['ProposalsOut'];
  search: Out['SearchOut'];
  neighbors: Out['NeighborsOut'];
  timeline: Out['TimelineOut'];
  notes: Out['NotesOut'];
  updates: Out['UpdatesOut'];
  assistants: Out['AssistantsOut'];
  devices: Out['DevicesOut'];
}

/** The memory of two thousand notes and three hundred tags. */
export const BIG: Memory = {
  overview: {
    notes_by_type: { fact: 1400, note: 400, preference: 110, person: 90 },
    notes_total: 2000,
    notes_since: 12,
    proposals_pending: 3,
    proposals_by_actor: { 'mcp:claude-code': 1, 'mcp:codex': 1, 'mcp:grok': 1 },
    proposals_per_day: [
      { date: '2026-12-01', count: 0 },
      { date: '2026-12-02', count: 1 },
      { date: '2026-12-03', count: 0 },
      { date: '2026-12-04', count: 1 },
      { date: '2026-12-05', count: 0 },
      { date: '2026-12-06', count: 0 },
      { date: '2026-12-07', count: 1 },
    ],
  },
  islands: ISLANDS,
  // three proposals: a new fact, a correction with the text it replaces,
  // and one whose automatic review failed
  proposals: {
    proposals: [
      {
        id: noteId(101),
        mode: 'new',
        proposer: 'mcp:claude-code',
        client: null,
        reason: 'the user asked to remember it',
        state: 'pending',
        proposed_at: '2026-12-07T09:41:02Z',
        auto_failed: false,
        note: note(1, 'Gaia prefers green tea', ['tea', 'preferences'], { source: 'mcp:claude-code' }),
      },
      {
        id: noteId(102),
        mode: 'supersede',
        proposer: 'mcp:codex',
        client: null,
        reason: 'the date moved',
        state: 'pending',
        proposed_at: '2026-12-07T10:02:00Z',
        auto_failed: false,
        note: note(5, 'The Orione project starts in March', ['orione'], { source: 'mcp:codex' }),
        target: FEBRUARY.id,
        target_text: FEBRUARY.body,
      },
      {
        id: noteId(103),
        mode: 'new',
        proposer: 'mcp:grok',
        client: null,
        reason: null,
        state: 'pending',
        proposed_at: '2026-12-07T11:15:40Z',
        auto_failed: true,
        review_error: 'the reviewer did not answer within 30 seconds',
        note: { ...TURIN, source: 'mcp:grok' },
      },
    ],
  },
  search: {
    query: 'green tea',
    hits: [
      { score: 1, note: TEA },
      { score: 0.62, note: COFFEE },
      { score: 0.48, note: BLACK_TEA },
    ],
  },
  neighbors: FOCUS,
  timeline: { entity: 'Gaia', notes: [LEADS, MILAN, TEA] },
  notes: { notes: [LEADS, MARCH, BOLOGNA, SPRINT], next_cursor: noteId(900) },
  updates: {
    installed: { version: '0.7.0', changelog: '- the app' },
    latest: null,
    state: 'current',
    command: 'engramma self update',
    checked_at: 1765027200,
  },
  assistants: {
    clients: [
      {
        id: 'cursor',
        name: 'Cursor',
        connected: true,
        how: 'cli',
        via: 'cli',
        anonymous: false,
        also_in: [],
        identity: 'mcp:cursor',
        binary_exists: true,
      },
      {
        id: 'claude-code',
        name: 'Claude Code',
        connected: true,
        how: 'cli',
        via: 'cli',
        anonymous: false,
        also_in: [],
        identity: 'mcp:claude-code',
        binary_exists: true,
      },
      {
        id: 'codex',
        name: 'Codex',
        connected: false,
        how: 'cli',
        via: 'cli',
        anonymous: false,
        also_in: [],
        identity: null,
        binary_exists: null,
        error: 'no entry yet',
      },
    ],
  },
  // the document types a device as a bare object: the app counts them
  devices: { devices: [{}, {}, {}], sync: null },
};

/** A memory just after `init`: nothing in it, and nothing to update. */
export const EMPTY: Memory = {
  overview: {
    notes_by_type: {},
    notes_total: 0,
    notes_since: 0,
    proposals_pending: 0,
    proposals_by_actor: {},
    proposals_per_day: [],
  },
  islands: { by_type: [], by_tag: [], bridges: [] },
  proposals: { proposals: [] },
  search: { query: '', hits: [] },
  neighbors: { entity: '', depth: 1, steps: [] },
  timeline: { entity: '', notes: [] },
  notes: { notes: [], next_cursor: null },
  updates: BIG.updates,
  assistants: { clients: [] },
  devices: { devices: [], sync: null },
};

/** There is a version to move to. */
export const UPDATE: Out['UpdatesOut'] = {
  installed: { version: '0.7.0', changelog: '- the app' },
  latest: { version: '0.7.1', notes: '- the map of the memory', sync_rules_changed: false },
  state: 'outdated',
  command: 'engramma self update',
  checked_at: 1765027200,
};

/** The check is off: nothing was learned. */
export const OFF: Out['UpdatesOut'] = {
  installed: { version: '0.7.0', changelog: '- the app' },
  latest: null,
  state: 'off',
  reason: 'ENGRAMMA_NO_UPDATE_CHECK is set',
  command: 'engramma self update',
};

/** The check ran, and nothing came back. */
export const FAILED: Out['UpdatesOut'] = {
  installed: { version: '0.7.0', changelog: '- the app' },
  latest: null,
  state: 'failed',
  reason: 'the update check did not answer',
  command: 'engramma self update',
};

/**
 * The hostile text of the review: markup that must stay text, the holes
 * of a template, a sentence written from right to left, and a name no
 * map can hold whole.
 */
export const HOSTILE = {
  tag: '<img src=x onerror=alert(1)>',
  braces: '{{x}}',
  rtl: 'גאיה שותה תה ירוק',
  long: 'x'.repeat(10_000),
} as const;
