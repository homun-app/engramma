// SPDX-License-Identifier: Apache-2.0

// The fake answers of the tests, typed as the document types them: a
// memory of two thousand notes and three hundred tags, an empty one, an
// update and none; proposals in every shape the queue has; a note with its
// story and the one it corrected; the registry; and the hostile strings the
// review asks about. Only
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
export const MARCH = note(5, 'The Orione project starts in March', ['orione'], { supersedes: [noteId(6)] });
export const FEBRUARY = note(6, 'The Orione project starts in February', ['orione'], {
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

/** A focus with its neighbours two steps out, and seventeen left out at the first step. Each step says where it starts (`from`: the centre at the first depth; at the second an entity of the first depth, the note that declares it, or an entity the walk left out) and, when a note declares it, the note's `title` — as the server gives both together. */
export const FOCUS: Out['NeighborsOut'] = {
  entity: 'Gaia',
  depth: 2,
  steps: [
    {
      depth: 1,
      entity: 'Orione',
      from: 'Gaia',
      rel: 'leads',
      direction: '->',
      note_id: noteId(8),
      title: 'Gaia leads the Orione project',
    },
    {
      depth: 1,
      entity: 'Claudio',
      from: 'Gaia',
      rel: 'knows',
      direction: '->',
      note_id: noteId(20),
      title: 'Gaia knows Claudio',
    },
    {
      depth: 1,
      entity: 'Milano',
      from: 'Gaia',
      rel: 'lives in',
      direction: '->',
      note_id: noteId(4),
      title: 'Gaia lives in Milan',
    },
    // a note is an entity too: `note:<id>`
    { depth: 1, entity: `note:${noteId(8)}`, from: 'Gaia', rel: 'declared by', direction: '<-' },
    // a fact that no longer holds
    {
      depth: 1,
      entity: 'Roma',
      from: 'Gaia',
      rel: 'lived in',
      direction: '->',
      note_id: noteId(21),
      title: 'Gaia lived in Roma',
      valid_from: '2018-01-01',
      valid_to: '2023-06-30',
    },
    // the same entity, another relation: one node, two edges
    {
      depth: 1,
      entity: 'Claudio',
      from: 'Gaia',
      rel: 'works with',
      direction: '<-',
      note_id: noteId(22),
      title: 'Claudio works with Gaia',
    },
    // the chain goes on — centre, entity, entity: Torino leaves the note that is a node of the graph
    {
      depth: 2,
      entity: 'Torino',
      from: `note:${noteId(8)}`,
      rel: 'works in',
      direction: '->',
      note_id: noteId(8),
      title: 'Gaia leads the Orione project',
    },
    // a note two steps out, reached from Orione: the timeline of the entity does not know it — its title does
    {
      depth: 2,
      entity: `note:${noteId(10)}`,
      from: 'Orione',
      rel: 'declared by',
      direction: '<-',
      note_id: noteId(10),
      title: 'Sprint 12 closes the release',
    },
    // its source is none of the nodes listed — one of the seventeen the first depth left out: it floats
    {
      depth: 2,
      entity: 'Bologna',
      from: 'Padova',
      rel: 'lived in',
      direction: '->',
      note_id: noteId(9),
      title: 'Claudio lived in Bologna',
    },
    // a manual edge from Orione: no note declares it, so no title names it
    { depth: 2, entity: 'Sprint 12', from: 'Orione', rel: 'part of', direction: '<-' },
  ],
  more: [{ depth: 1, omitted: 17 }],
};

/** What `GET …/tags` answers: the tags to choose among, the most notes first, as the server lists them. */
export const TAG_LIST: Out['TagsOut'] = {
  tags: [
    { name: 'orione', note_count: 120 },
    { name: 'preferences', note_count: 96 },
    { name: 'tea', note_count: 74 },
    { name: 'milano', note_count: 61 },
    { name: 'torino', note_count: 55 },
    { name: 'bologna', note_count: 48 },
    { name: 'gaia', note_count: 40, parent: 'people' },
    { name: 'claudio', note_count: 31, parent: 'people' },
    { name: 'coffee', note_count: 12 },
  ],
};

/**
 * The Orione note with its story: the two texts it had before the one it
 * has — the oldest first, as the server answers — and nobody corrected it.
 */
export const STORY: Out['NoteDetailOut'] = {
  note: MARCH,
  history: [
    {
      version: 1,
      op_id: noteId(51),
      // the proposal as it was decided: in quarantine, said by an assistant
      note: note(5, 'The Orione project starts on March 15', ['orione'], {
        source: 'mcp:codex',
        status: 'quarantined',
        confidence: 'external',
      }),
    },
    {
      version: 2,
      op_id: noteId(52),
      note: note(5, 'The Orione project starts in late March', ['orione'], { supersedes: [noteId(6)] }),
    },
  ],
  superseded_by: null,
};

/** The note the Orione note corrected: it says which one took its place. */
export const CORRECTED: Out['NoteDetailOut'] = {
  note: FEBRUARY,
  history: [
    {
      version: 1,
      op_id: noteId(53),
      // as it stood while it held
      note: note(6, 'The Orione project starts in February', ['orione'], { status: 'active', valid_to: null }),
    },
  ],
  superseded_by: MARCH.id,
};

/** The registry: who decided what, whether it still stands, and which operation cancelled the ones that do not. The instants are at midday, so the day is the same on every clock. */
export const DECISIONS: Out['DecisionsOut'] = {
  decisions: [
    {
      op_id: noteId(301),
      proposal: noteId(104),
      target: null,
      decision: 'accept',
      actor: 'user@app',
      decided_at: '2026-12-04T12:12:00Z',
      reason: 'Gaia said so',
      review: null,
      state: 'active',
      reverted_by: null,
    },
    {
      op_id: noteId(302),
      proposal: noteId(105),
      target: noteId(6),
      decision: 'reject',
      actor: 'user@cli',
      decided_at: '2026-12-04T14:30:00Z',
      reason: null,
      review: null,
      state: 'reverted',
      // the cancellation of that evening, by the person from the app
      reverted_by: noteId(401),
    },
    {
      op_id: noteId(303),
      proposal: noteId(106),
      target: null,
      decision: 'accept',
      actor: 'reviewer:local',
      decided_at: '2026-12-05T12:00:00Z',
      reason: null,
      review: null,
      state: 'active',
      reverted_by: null,
    },
  ],
};

/**
 * Proposals in every shape the queue has: a new fact through a client, a
 * correction with the text it replaces, a correction whose target is gone,
 * one whose automatic review failed, one waiting again after a cancellation,
 * and a note with no title of its own.
 */
export const SHAPES: Out['ProposalsOut'] = {
  proposals: [
    {
      id: noteId(111),
      mode: 'new',
      proposer: 'mcp:codex',
      client: 'codex',
      reason: 'Claudio asked to remember it',
      state: 'pending',
      proposed_at: '2026-12-06T09:41:02Z',
      auto_failed: false,
      note: note(11, 'Claudio takes the 8:05 train', ['claudio', 'trains'], {
        source: 'mcp:codex',
        status: 'quarantined',
        confidence: 'external',
      }),
    },
    {
      id: noteId(112),
      mode: 'supersede',
      proposer: 'mcp:claude-code',
      client: null,
      reason: 'Gaia moved',
      state: 'pending',
      proposed_at: '2026-12-06T10:02:00Z',
      auto_failed: false,
      note: note(12, 'Gaia lives in Turin', ['torino', 'gaia'], { supersedes: [noteId(4)] }),
      target: noteId(4),
      target_text: MILAN.body,
    },
    {
      id: noteId(113),
      mode: 'supersede',
      proposer: 'mcp:codex',
      client: null,
      reason: null,
      state: 'pending',
      proposed_at: '2026-12-06T11:15:40Z',
      auto_failed: false,
      note: note(13, 'Claudio lived in Rome', ['roma', 'claudio'], { supersedes: [noteId(99)] }),
      target: noteId(99),
      // the target was purged: nothing is left to compare with
      target_text: null,
    },
    {
      id: noteId(114),
      mode: 'new',
      proposer: 'mcp:grok',
      client: null,
      reason: 'the user asked to remember it',
      state: 'pending',
      proposed_at: '2026-12-06T11:20:00Z',
      auto_failed: true,
      review_error: 'the reviewer refused the write',
      note: note(14, 'Sprint 13 closes the release', ['orione'], {
        source: 'mcp:grok',
        status: 'quarantined',
        confidence: 'inferred',
      }),
    },
    {
      // decided, then cancelled: it waits again
      id: noteId(115),
      mode: 'new',
      proposer: 'mcp:cursor',
      client: null,
      reason: 'a change of mind brought it back',
      state: 'reverted',
      proposed_at: '2026-12-05T15:00:00Z',
      auto_failed: false,
      note: note(15, 'Gaia drinks espresso after lunch', ['coffee', 'gaia'], {
        source: 'mcp:cursor',
        status: 'quarantined',
      }),
    },
    {
      // no title: its first line is its name
      id: noteId(116),
      mode: 'new',
      proposer: 'mcp:codex',
      client: null,
      reason: 'found in a document',
      state: 'pending',
      proposed_at: '2026-12-07T08:00:00Z',
      auto_failed: false,
      note: {
        ...note(16, '', []),
        title: null,
        body: 'The studio closes on the 24th of December.\nIt opens again on the 7th of January.',
        type: 'note',
      },
    },
  ],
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
  /** The tags to choose among. */
  tags: Out['TagsOut'];
  /** The note with its story, and the one it corrected. */
  story: Out['NoteDetailOut'];
  corrected: Out['NoteDetailOut'];
  /** The registry of the decisions. */
  decisions: Out['DecisionsOut'];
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
  // the cursor is the id of the last note of the page, as the server answers it
  notes: { notes: [LEADS, MARCH, BOLOGNA, SPRINT], next_cursor: SPRINT.id },
  tags: TAG_LIST,
  story: STORY,
  corrected: CORRECTED,
  decisions: DECISIONS,
  updates: {
    installed: { version: '0.7.0', changelog: '- the app' },
    latest: null,
    state: 'current',
    command: 'engramma self update',
    checked_at: 1765027200,
  },
  // two assistants whose entry points at the root this server serves, and
  // one that is found with no entry (`root` is the route's alone)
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
        root: 'served',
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
        root: 'served',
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
  // three devices, as `devices list --json` lists them; the memory is not shared
  devices: {
    devices: [
      { name: 'laptop', device: '0d0158be', transport: '936aa2f2' },
      { name: 'studio', device: 'a3f0c1d2', transport: '7b8e9f01' },
      { name: 'phone', device: 'c4d5e6f7', transport: '1234abcd' },
    ],
    sync: null,
  },
};

/** A memory just after `init`: nothing in it, and nothing to update. */
const NOTHING: Out['NoteDetailOut'] = { note: note(1, '', [], { title: null }), history: [], superseded_by: null };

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
  tags: { tags: [] },
  story: NOTHING,
  corrected: NOTHING,
  decisions: { decisions: [] },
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
