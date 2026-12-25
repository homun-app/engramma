// SPDX-License-Identifier: Apache-2.0

// The fake answers of the tests, typed as the document types them: a
// memory of two thousand notes and three hundred tags, an empty one, an
// update and none; proposals in every shape the queue has; a note with its
// story and the one it corrected; the registry; the other sections of the
// app — the assistants, the grants, the devices, the policy, the reviewers,
// the models — with their clients, requests, concessions and tools; the
// constructs of the changelog, and the hostile strings the review asks
// about. Only two people are in it, Claudio and Gaia, and the notes are
// written in English: the Italian of the app lives in `it.json` alone.
// Nothing here reaches the page the binary serves — the tests import it,
// the build does not.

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

/**
 * The islands of a SMALL memory, dense: the twenty-four tag islands the
 * map draws — short names, accents among them («tè», «caffè»), counts from
 * 1 to 7 —, the seven types beside it (two with a single note), and
 * twenty-six bridges. It is the answer a root of test gave — thirty-odd
 * notes of Claudio and Gaia, tags on two and three of a note —, the shape
 * of the islands map an eye looked at in a browser and found labels
 * touching: as the server lists them, the count descending, then the key
 * ascending (`a < b` on a bridge). Nothing here is larger than the map
 * draws.
 */
export const DENSE: Out['IslandsOut'] = {
  by_type: [
    { key: 'fact', count: 22 },
    { key: 'place', count: 5 },
    { key: 'event', count: 2 },
    { key: 'person', count: 2 },
    { key: 'project', count: 2 },
    { key: 'note', count: 1 },
    { key: 'preference', count: 1 },
  ],
  by_tag: [
    { key: 'lavoro', count: 7 },
    { key: 'orione', count: 6 },
    { key: 'tè', count: 6 },
    { key: 'claudio', count: 5 },
    { key: 'gaia', count: 3 },
    { key: 'green tea', count: 3 },
    { key: 'programmazione', count: 3 },
    { key: 'ricerca', count: 3 },
    { key: 'studio', count: 3 },
    { key: 'treni', count: 3 },
    { key: 'lettura', count: 2 },
    { key: 'pausa', count: 2 },
    { key: 'persone', count: 2 },
    { key: 'python', count: 2 },
    { key: 'caffè', count: 1 },
    { key: 'cucina', count: 1 },
    { key: 'fotografia', count: 1 },
    { key: 'libri', count: 1 },
    { key: 'milano', count: 1 },
    { key: 'musica', count: 1 },
    { key: 'running', count: 1 },
    { key: 'teatro', count: 1 },
    { key: 'viaggi', count: 1 },
    { key: 'weekend', count: 1 },
  ],
  bridges: [
    { a: 'lavoro', b: 'orione', shared: 5 },
    { a: 'green tea', b: 'tè', shared: 3 },
    { a: 'claudio', b: 'treni', shared: 2 },
    { a: 'pausa', b: 'tè', shared: 2 },
    { a: 'caffè', b: 'claudio', shared: 1 },
    { a: 'claudio', b: 'musica', shared: 1 },
    { a: 'claudio', b: 'persone', shared: 1 },
    { a: 'fotografia', b: 'gaia', shared: 1 },
    { a: 'fotografia', b: 'weekend', shared: 1 },
    { a: 'gaia', b: 'lettura', shared: 1 },
    { a: 'gaia', b: 'persone', shared: 1 },
    { a: 'gaia', b: 'treni', shared: 1 },
    { a: 'gaia', b: 'weekend', shared: 1 },
    { a: 'green tea', b: 'pausa', shared: 1 },
    { a: 'lavoro', b: 'programmazione', shared: 1 },
    { a: 'lavoro', b: 'python', shared: 1 },
    { a: 'lavoro', b: 'ricerca', shared: 1 },
    { a: 'lavoro', b: 'studio', shared: 1 },
    { a: 'lettura', b: 'libri', shared: 1 },
    { a: 'lettura', b: 'treni', shared: 1 },
    { a: 'orione', b: 'programmazione', shared: 1 },
    { a: 'orione', b: 'python', shared: 1 },
    { a: 'orione', b: 'ricerca', shared: 1 },
    { a: 'orione', b: 'studio', shared: 1 },
    { a: 'programmazione', b: 'python', shared: 1 },
    { a: 'programmazione', b: 'ricerca', shared: 1 },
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
      title: 'Gaia prefers green tea',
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

// ---- the other sections of the app

/**
 * The clients of the page of Assistants, one of each group — connected to
 * this memory, connected to another one, found and not connected — and
 * what a row carries apart: an entry of before the identities (`gemini`),
 * a binary that is gone (`vscode`), an entry that hides it (`claude-code`,
 * in a project of its own), a file that cannot be read (`zcode`). A client
 * that holds an entry says which root it points at; one without an entry
 * says nothing.
 */
export const CLIENTS: Out['StatusRow'][] = [
  {
    id: 'cursor',
    name: 'Cursor',
    connected: true,
    identity: 'mcp:cursor',
    anonymous: false,
    binary_exists: true,
    entry: { command: '/home/gaia/.cargo/bin/engramma', args: ['mcp', '--cells', 'studio', '--actor', 'cursor'] },
    file: '/home/gaia/.cursor/mcp.json',
    via: 'file',
    how: '~/.cursor/mcp.json',
    grants: { studio: ['read', 'propose'] },
    error: null,
    also_in: [],
    root: 'served',
  },
  {
    id: 'claude-code',
    name: 'Claude Code',
    connected: true,
    identity: 'mcp:claude-code',
    anonymous: false,
    binary_exists: true,
    entry: { command: '/home/gaia/.cargo/bin/engramma', args: ['mcp', '--cells', 'studio', '--actor', 'claude-code'] },
    file: '/home/gaia/.claude.json',
    via: 'cli',
    how: 'via `claude mcp add`, user scope',
    grants: { studio: ['read', 'propose'] },
    error: null,
    // a project of Gaia keeps a local scope: its entry wins, there
    also_in: ['~/studio/site'],
    root: 'served',
  },
  {
    id: 'gemini',
    name: 'Gemini CLI',
    connected: true,
    identity: null,
    // an entry of before 0.7.0: no `--actor`, and nothing of its own
    anonymous: true,
    binary_exists: true,
    entry: { command: '/home/gaia/.cargo/bin/engramma', args: ['mcp', '--cells', 'studio'] },
    file: '/home/gaia/.gemini/settings.json',
    via: 'cli',
    how: 'via `gemini mcp add`, user scope',
    grants: null,
    error: null,
    also_in: [],
    root: 'served',
  },
  {
    id: 'vscode',
    name: 'VS Code',
    connected: true,
    identity: 'mcp:vscode',
    anonymous: false,
    // the entry starts a binary that is not there any more
    binary_exists: false,
    entry: { command: '/gone/place/engramma', args: ['mcp', '--cells', 'studio', '--actor', 'vscode'] },
    file: '/home/gaia/.config/Code/User/mcp.json',
    via: 'cli',
    how: 'via `code --add-mcp`',
    grants: { studio: ['read'] },
    error: null,
    also_in: [],
    root: 'served',
  },
  {
    // connected — to another memory of the same computer
    id: 'opencode',
    name: 'OpenCode',
    connected: true,
    identity: 'mcp:opencode',
    anonymous: false,
    binary_exists: true,
    entry: { command: '/home/gaia/.cargo/bin/engramma', args: ['mcp', '--root', '/home/gaia/.engramma-work', '--cells', 'default', '--actor', 'opencode'] },
    file: '/home/gaia/.config/opencode/opencode.json',
    via: 'cli',
    how: 'via `opencode mcp add --global`',
    grants: null,
    error: null,
    also_in: [],
    root: 'another',
  },
  {
    // found on the computer, with no entry
    id: 'codex',
    name: 'Codex',
    connected: false,
    identity: null,
    anonymous: false,
    binary_exists: null,
    file: null,
    via: 'cli',
    how: 'via `codex mcp add`',
    grants: null,
    error: null,
    also_in: [],
    root: null,
  },
  {
    // found, and its file is one connect cannot read
    id: 'zcode',
    name: 'Z Code',
    connected: false,
    identity: null,
    anonymous: false,
    binary_exists: null,
    file: '/home/gaia/.zcode/cli/config.json',
    via: 'file',
    how: '~/.zcode/cli/config.json',
    grants: null,
    error: '~/.zcode/cli/config.json is not plain JSON: connect leaves it alone — a comment is enough',
    also_in: [],
    root: null,
  },
];

/** A request that waits: Grok asks, for Claudio, to read and propose on the cell until the end of January. The instants are at midday, so the day is the same on every clock. */
export const ASK: Out['AskOut'] = {
  id: noteId(501),
  subject: 'mcp:grok',
  cell: 'studio',
  actions: ['read', 'propose'],
  until: '2027-01-31T12:00:00.000Z',
  note: 'Claudio asked Grok to remember his trips',
  at: '2026-12-08T12:00:00.000Z',
  closed: null,
};

/**
 * A concession in force: the tool of Cursor, bound to its actor, on every
 * cell — a restriction took `write` away on the first of December, so it
 * is cut in two tracts.
 */
export const GRANT_IN_FORCE: Out['GrantOut'] = {
  id: noteId(510),
  subject: 'tool:9a3f5c21',
  actor: 'mcp:cursor',
  cell: null,
  actions: ['read', 'propose'],
  in_force: true,
  tracts: [
    { from: '2026-11-02T12:00:00.000Z', until: '2026-12-01T12:00:00.000Z', actions: ['read', 'propose', 'write'], cells: '*' },
    { from: '2026-12-01T12:00:00.000Z', until: null, actions: ['read', 'propose'], cells: '*' },
  ],
  answers: null,
  note: 'linked by engramma connect',
};

/** A concession that ended with November: no tract is in force any more. */
export const GRANT_ENDED: Out['GrantOut'] = {
  id: noteId(511),
  subject: 'homun:story',
  actor: null,
  cell: 'studio',
  actions: [],
  in_force: false,
  tracts: [
    { from: '2026-11-03T12:00:00.000Z', until: '2026-11-30T12:00:00.000Z', actions: ['read', 'write'], cells: { except: ['journal'] } },
  ],
  answers: null,
  note: 'for the Orione import — Gaia gave it until the end of November',
};

/** The grants of the root: the free preset, a request, two concessions and a tool, as the three `grants … --json` print them. */
export const GRANTS: Out['GrantsView'] = {
  preset: 'libero',
  queue: [ASK],
  grants: [GRANT_IN_FORCE, GRANT_ENDED],
  tools: [{ id: 'tool:9a3f5c21', label: 'cursor', actor: 'mcp:cursor', source: 'stdio', client: null, oauth_grant: null }],
};

/** The sync of the served cell, as `sync status --json` gives it: three operations past the frontier, events not sent yet. */
export const SYNC: Out['SyncOut'] = { cell: 'studio', head: 4211, frontier: 4208, pending: 3, epoch: 2, unsent: 12, waiting: 0 };

/** Two devices of the root, and the sync of the cell they share. */
export const DEVICES: Out['DevicesOut'] = {
  devices: [
    { name: 'laptop', device: '0d0158be', transport: '936aa2f2' },
    { name: 'phone', device: 'c4d5e6f7', transport: '1234abcd' },
  ],
  sync: SYNC,
};

/** The policy of the cell as the engine reads it — the defaults, for no document was ever written. */
export const POLICY: Out['PolicyShowOut'] = {
  cell: 'studio',
  set: false,
  policy: { write: 'off', reviewer: null, min_confidence: 0.8, kinds: [], allow_supersede: 'none', max_auto_per_hour: 20 },
};

/** The reviewers of the root: one of each kind. */
export const REVIEWERS: Out['ReviewersOut'] = {
  file: true,
  reviewers: [
    { name: 'local', kind: 'command' },
    { name: 'cloud', kind: 'openai' },
  ],
};

/** The two builtin models: the small one is on this computer and serves the cell; the big one was never downloaded. */
export const MODELS: Out['ModelsOut'] = {
  builtin: ['granite-embedding-97m-multilingual-r2','granite-embedding-311m-multilingual-r2'],
  model_root: '/home/gaia/.cache/engramma/models',
  models: [
    {
      id: 'granite-embedding-97m-multilingual-r2',
      model_id: 'granite-embedding-97m-multilingual-r2@835ad140',
      dim: 384,
      max_tokens: 512,
      bytes: 420_640_101,
      downloaded: true,
      state: 'ready',
    },
    {
      id: 'granite-embedding-311m-multilingual-r2',
      model_id: 'granite-embedding-311m-multilingual-r2@44399559',
      dim: 768,
      max_tokens: 512,
      bytes: 1_277_802_118,
      downloaded: false,
      state: null,
    },
  ],
  warnings: [],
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
  /** The concessions, the requests and the tools. */
  grants: Out['GrantsView'];
  /** The policy of the cell. */
  policy: Out['PolicyShowOut'];
  reviewers: Out['ReviewersOut'];
  models: Out['ModelsOut'];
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
      { kind: 'note', cell: 'studio', score: 1, note: TEA },
      { kind: 'note', cell: 'studio', score: 0.62, note: COFFEE },
      { kind: 'note', cell: 'studio', score: 0.48, note: BLACK_TEA },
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
  grants: GRANTS,
  policy: POLICY,
  reviewers: REVIEWERS,
  models: MODELS,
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
  grants: { preset: 'libero', queue: [], grants: [], tools: [] },
  policy: POLICY,
  reviewers: { file: false, reviewers: [] },
  models: { ...MODELS, models: [], warnings: [] },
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
 * Three short excerpts of the constructs the changelog of the repository
 * uses — its head, a list within a list, a fence — written around Claudio
 * and Gaia: the real file stays out of the app, and these are what the
 * reader of Markdown is held to. The last item holds several blocks: a
 * paragraph, and a table — which the reader gives back as the text it is.
 */
export const CHANGELOG = [
  '# Changelog',
  '',
  'All notable changes to this project will be documented in this file.',
  '',
  'The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).',
  '',
  '## [Unreleased]',
  '',
  '### Added',
  '',
  '- **`engramma serve` and `engramma app`: the local JSON API for',
  '  the app.** `serve` listens on the loopback only, and Gaia opens the',
  '  one cell `--cell` names.',
  '- **A step of the graph says where it starts.** `engramma neighbors',
  '  --json` carries `from` on every step.',
  '',
  '### Fixed',
  '',
  '- `revert --by mcp:<actor>` was silently accepted and undid nothing:',
  '  decisions are signed by WHO DECIDES.',
  '',
  '## [0.7.0-beta.5] - 2026-12-06',
  '',
  'For the beta developers — **one command, and the assistants can',
  'propose**.',
  '',
  '- **`engramma connect` reaches the assistants of Claudio and Gaia.**',
  '  - Codex is found by its folder `~/.codex` too, not only by the',
  '    `codex` CLI.',
  '  - **Z Code**: `~/.zcode/cli/config.json`, under `mcp.servers`.',
  '- An automatic review that cannot run says why:',
  '  ``reviewer `local` is not configured``, a timeout — see',
  '  *What Engramma sends over the network*.',
  '',
  '---',
  '',
  '```console',
  '$ engramma connect --status',
  '✓ Cursor   mcp:cursor · ~/.cursor/mcp.json',
  '```',
  '',
  '- On the bench of Gaia, the time per note against 0.6.20:',
  '',
  '  | | 0.6.20 | 0.6.21 |',
  '  |---|---:|---:|',
  '  | new notes | +15% | +12% |',
  '',
  '  The load of the machine moves these figures by a few points.',
].join('\n');

/**
 * The notes of the release, as their author wrote them: Markdown and a
 * tag. They came from the network, and the page shows them as they are —
 * text, never markup.
 */
export const NOTES = [
  "What's new in 0.7.1:",
  '',
  '- **the map of the memory**, from the tags and the types',
  '- <i>the sync of the devices</i>, told in Settings',
  '- Claudio and Gaia read the changelog in the app',
].join('\n');

/** There is a version to move to, and the move changes the sync rules: every device updates together. Both changelogs are the fixtures' own. */
export const SYNC_CHANGE: Out['UpdatesOut'] = {
  installed: { version: '0.7.0', changelog: CHANGELOG },
  latest: { version: '0.8.0', notes: NOTES, sync_rules_changed: true },
  state: 'outdated',
  command: 'engramma self update',
  checked_at: 1765027200,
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
