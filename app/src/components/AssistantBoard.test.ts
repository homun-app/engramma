// SPDX-License-Identifier: Apache-2.0
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import { CLIENTS, GRANT_IN_FORCE } from '../lib/fixtures';
import { assistantRow, proposesOn } from '../lib/assistantAccess';
import { api } from '../api/client';
import { apiPath, paths } from '../api/paths';
import { comeIn, memory, stubServer } from '../test/server';
import { session } from '../session.svelte';
import AssistantBoard from './AssistantBoard.svelte';

const clients = CLIENTS.slice(0, 2).map((c) => ({ ...c, also_in: [] }));
const tools = clients.map((c) => ({ id: 'tool:' + c.id, label: c.id, actor: c.identity, source: 'stdio' }));
const settings = { cells: ['studio', 'docs'], direct: false, follow_grants: false, write: [] };
const agents = tools.map((tool, i) => ({
  tool: tool.id,
  unverified: false,
  sessions: [],
  saved: [{ client: clients[i]!.name, state: 'current', settings }],
}));
const view = { tools, access: { agents, checked: 1, incomplete: false }, grants: [], queue: [], preset: 'gestisci' };
const current = {
  rights: { studio: [], docs: [] },
  kinds: { studio: 'memory', docs: 'documents' },
  policies: { studio: 'propose', docs: 'off' },
};
const result = { cells: ['studio', 'docs'], current, planned: { studio: 'collaborative', docs: 'consultation' } };
afterEach(() => {
  cleanup();
  session.capabilities = null;
});

it('previews both identities, leaves cancellation inert and only applies the reviewed scope', async () => {
  comeIn();
  const sent: unknown[] = [];
  stubServer(
    memory(
      { assistants: { clients }, grants: view },
      [apiPath(paths.profile), result],
      [
        apiPath(paths.profiles),
        ({ body }) => {
          sent.push(body);
          return {
            tools: Object.fromEntries(tools.map((t) => [t.id, result])),
            review: 'seen',
            until_ms: sent.length === 1 ? 1800000000000 : 1800518400000,
            applied: sent.length === 3,
          };
        },
      ],
    ),
  );
  await api.start();
  const refresh = vi.fn(async () => {});
  render(AssistantBoard, { clients, view, refresh });
  expect(screen.getAllByText('Connected · No permissions')).toHaveLength(2);
  const click = async (name: string) => fireEvent.click(await screen.findByRole('button', { name }));
  await click('Configure together (2)');
  for (const step of [1, 2]) {
    if (step === 2) {
      for (const client of clients) await fireEvent.click(screen.getByLabelText(client.name));
      await click('Configure selected (2)');
    }
    await fireEvent.click(await screen.findByLabelText(/Read and propose notes/));
    await fireEvent.change(screen.getByLabelText('Cells'), { target: { value: 'all' } });
    await click(step === 1 ? '24 hours' : '7 days');
    await click('Review permissions');
    expect(await screen.findByText(/Expires on/)).toBeTruthy();
    expect(await screen.findByText('Confirm for 2 assistants')).toBeTruthy();
    expect(sent).toHaveLength(step);
    if (step === 1) await click('Cancel');
  }
  await click('Confirm for 2 assistants');
  await waitFor(() => expect(refresh).toHaveBeenCalledOnce());
  const plan = {
    on: ['studio', 'docs'],
    targets: tools.map((t) => ({ tool: t.label, key: t.id })),
    profile: 'collaborative',
  };
  expect(sent).toEqual([
    { ...plan, hours: 24, review: null },
    { ...plan, hours: 168, review: null },
    { ...plan, hours: 168, until_ms: 1800518400000, review: 'seen' },
  ]);
});

it('excludes stale, ambiguous, unverified and foreign identities', () => {
  const client = clients[0]!,
    a = agents[0]!;
  for (const agent of [
    { ...a, unverified: true },
    { ...a, saved: [...a.saved, ...a.saved] },
    { ...a, saved: [{ ...a.saved[0]!, state: 'obsolete' }] },
  ]) {
    expect(assistantRow(client, { ...view, access: { ...view.access, agents: [agent] } }).target).toBeUndefined();
  }
  expect(assistantRow({ ...client, root: 'another' }, view).target).toBeUndefined();
  expect(assistantRow({ ...client, anonymous: true }, view).target).toBeUndefined();
});

it('shows actual reads when proposals are disabled and avoids green until verified', () => {
  const a = agents[0]!,
    client = clients[0]!;
  const grants = [{ ...GRANT_IN_FORCE, subject: a.tool, cell: 'studio' }];
  const launch = {
    settings,
    instance: 'A',
    started: 1,
    version: '1',
    matches_saved: true,
    create: [],
    wildcard_create: false,
    available: settings.cells.map((cell) => ({ cell, actions: ['read'], limits: [], registry: ['read'] })),
  };
  const check = (matches_saved: boolean) =>
    assistantRow(client, {
      ...view,
      grants,
      access: { ...view.access, agents: [{ ...a, sessions: [{ ...launch, matches_saved }] }] },
    });
  expect(check(true).state).toBe('settings');
  expect(check(true).effective?.[0]?.actions).toEqual(['read']);
  expect(check(false).state).toBe('restart');
  expect(assistantRow(client, { ...view, grants }).state).toBe('settings');
  expect(assistantRow(client, { ...view, grants: [{ ...grants[0]!, actions: ['read'] }] }).state).toBe('check');
});

it('takes a memory given after the launch as served when the entry follows the grants', () => {
  const a = agents[0]!,
    client = clients[0]!;
  const given = ['read', 'propose'];
  const grants = ['studio', 'later'].map((cell) => ({ ...GRANT_IN_FORCE, subject: a.tool, cell, actions: given }));
  const row = (follow_grants: boolean, direct = false, gone = '') => {
    const saved = { cells: ['studio'], direct, write: [], follow_grants };
    const launch = {
      settings: saved,
      instance: 'A',
      started: 1,
      version: '1',
      matches_saved: true,
      create: [],
      wildcard_create: false,
      available: grants
        .filter((g) => g.cell !== gone)
        .map((g) => ({ cell: g.cell, actions: given, limits: [], registry: given })),
    };
    const agent = { ...a, saved: [{ ...a.saved[0]!, settings: saved }], sessions: [launch] };
    return assistantRow(client, { ...view, grants, access: { ...view.access, agents: [agent] } });
  };
  expect(row(true).state).toBe('ready');
  expect(row(true).effective?.map((c) => c.cell)).toEqual(['studio', 'later']);
  // an entry of before is still limited to its cells, and a direct one never proposes
  expect(row(false).detail).toBe('batch.missing');
  expect(row(true, true).detail).toBe('access.noProposals');
  // a granted memory that is not there is never «verified»
  expect(row(true, false, 'later').state).toBe('limited');
  const entry = { cells: ['studio'], direct: false, write: [], follow_grants: true };
  expect(proposesOn(entry, 'later')).toBe(true);
  expect(proposesOn({ ...entry, follow_grants: false }, 'later')).toBe(false);
  expect(proposesOn({ ...entry, direct: true }, 'later')).toBe(false);
});

it('stops the batch if a launcher changes after review', async () => {
  comeIn();
  const changed = clients.map((c) => ({ ...c, identity: null }));
  const request = vi.fn(() => ({
    tools: Object.fromEntries(tools.map((t) => [t.id, { ...result, planned: { studio: 'consultation' } }])),
    review: 'seen',
    applied: false,
  }));
  stubServer(
    memory(
      { assistants: { clients: changed }, grants: view },
      [apiPath(paths.profile), result],
      [apiPath(paths.profiles), request],
    ),
  );
  await api.start();
  render(AssistantBoard, { clients, view, refresh: async () => {} });
  await fireEvent.click(screen.getByText('Configure together (2)'));
  await screen.findByLabelText('studio');
  await fireEvent.click(screen.getByText('Review permissions'));
  await fireEvent.click(await screen.findByText('Confirm for 2 assistants'));
  expect(await screen.findByRole('alert')).toBeTruthy();
  expect(request).toHaveBeenCalledOnce();
});

it('requires a separate launch review and never posts a grant to repair the client', async () => {
  comeIn();
  const agent = agents[0]!;
  const grants = [{ ...GRANT_IN_FORCE, subject: agent.tool, cell: 'studio', actions: ['read', 'propose'] }];
  const sent: unknown[] = [];
  stubServer(memory({ assistants: { clients }, grants: { ...view, grants } }, [
    apiPath(paths.repair), ({ body }) => {
      sent.push(body);
      return { before: settings, after: { ...settings, write: ['studio'] }, reaches: ['studio', 'docs'], review: 'launch', applied: sent.length === 3, backup: 'original.bak' };
    },
  ]));
  await api.start();
  const refresh = vi.fn(async () => {});
  render(AssistantBoard, { clients, view: { ...view, grants }, refresh });
  const click = async (name: string) => fireEvent.click(await screen.findByRole('button', { name }));
  await click('Fix launch');
  await screen.findByText('After restart');
  await click('Cancel');
  const plan = { client: clients[0]!.id, tool: agent.tool, direct: false, review: null };
  expect(sent).toEqual([plan]);
  await click('Fix launch');
  await click('Save launch');
  await waitFor(() => expect(refresh).toHaveBeenCalledOnce());
  expect(sent).toEqual([plan, plan, { ...plan, review: 'launch' }]);
  expect(await screen.findByText(/original.bak/)).toBeTruthy();
});

it('groups saved permissions by their current scope without including expired or future rights', async () => {
  const grant = { ...GRANT_IN_FORCE, subject: tools[0]!.id, tracts: [
    { ...GRANT_IN_FORCE.tracts[0]!, cells: 'expired' },
    { ...GRANT_IN_FORCE.tracts[1]!, cells: 'studio' },
    { ...GRANT_IN_FORCE.tracts[1]!, from: '2027-01-01T00:00:00Z', cells: 'future' },
  ] };
  const registry = { ...view, access: { ...view.access, checked: Date.parse('2026-12-10T00:00:00Z') }, grants: [grant] };
  render(AssistantBoard, { clients, view: registry, refresh: vi.fn() });
  await fireEvent.click(screen.getByRole('button', { name: 'By cell' }));
  expect(screen.getByRole('heading', { name: 'studio' })).toBeTruthy();
  expect(screen.queryByText('expired')).toBeNull();
  expect(screen.queryByText('future')).toBeNull();
  await fireEvent.click(screen.getByRole('button', { name: 'By assistant' }));
  expect(screen.getByLabelText(clients[0]!.name)).toBeTruthy();
});
