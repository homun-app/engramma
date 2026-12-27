// SPDX-License-Identifier: Apache-2.0
import type { components } from '../api/schema';
import { t, type Key } from '../i18n';

type Out = components['schemas'];
export type State = 'pending' | 'ready' | 'limited' | 'restart' | 'settings' | 'check' | 'problem' | 'offline';
export type Target = { client: Out['StatusRow']; tool: Out['ToolOut']; saved: Out['SavedLaunch'] };
export type Row = {
  client: Out['StatusRow'];
  state: State;
  detail: Key;
  target?: Target;
  agent?: Out['AgentAccess'];
  effective?: Out['CellAccess'][];
};

export function describe(code: string) {
  const key = 'profile.' + code;
  const labels = [
    'read',
    'write',
    'propose',
    'delete',
    'readonce',
    'consultation',
    'collaborative',
    'autonomous',
    'deny',
    'add',
    'update',
    'trash',
    'createcell',
    'addonce',
    'updateonce',
    'proposeonce',
    'importpdf',
    'importdocs',
  ];
  return labels.includes(code) ? t(key as Key) : code;
}

/** Whether a launch lets the assistant propose on a cell it is allowed to. */
export function proposesOn(launch: Out['LaunchSettings'], cell: string) {
  return launch.write.includes(cell) || (launch.follow_grants && !launch.direct);
}

// Connection, registry and observed session are independent. In particular
// a missing session is not evidence that the owner granted nothing.
export function assistantRow(client: Out['StatusRow'], view: Out['GrantsView']): Row {
  if (client.error || client.binary_exists === false)
    return { client, state: 'problem', detail: client.error ? 'assistants.unreadable' : 'assistants.binaryGone' };
  if (!client.connected) return { client, state: 'offline', detail: 'assistants.none' };
  if (client.root !== 'served')
    return { client, state: 'check', detail: client.root === 'another' ? 'assistants.another' : 'assistants.noRoot' };
  const tools = view.tools.filter((x) => x.actor === client.identity && x.source !== 'oauth' && !x.client);
  const tool = tools[0];
  const agent = view.access?.agents.find((a) => a.tool === tool?.id);
  if (
    !client.identity ||
    client.anonymous ||
    !tool ||
    tools.length !== 1 ||
    !agent ||
    client.identity !== 'mcp:' + tool.label ||
    agent.unverified ||
    client.also_in.length
  )
    return { client, agent, state: 'check', detail: client.also_in.length ? 'assistants.hidden' : 'access.unknown' };
  const saved = agent.saved[0];
  if (
    !saved ||
    saved.client !== client.name ||
    agent.saved.length !== 1 ||
    !['current', 'implicit'].includes(saved.state)
  )
    return {
      client,
      agent,
      state: 'check',
      detail:
        agent.saved.length > 1 ? 'access.shared' : saved?.state === 'obsolete' ? 'access.obsolete' : 'access.missing',
    };
  const base = { client, agent, target: { client, tool, saved } };
  const grants = view.grants.filter((g) => g.subject === tool.id && g.in_force);
  const sessions = agent.sessions;
  const available = sessions.flatMap((s) => s.available);
  const actions = [...new Set(available.flatMap((c) => c.actions))];
  if (!grants.length && !actions.length && !sessions.some((s) => s.create.length || s.wildcard_create))
    return { ...base, state: 'pending', detail: 'batch.linked' };
  if (sessions.some((s) => !s.matches_saved)) return { ...base, state: 'restart', detail: 'access.changed' };
  // A following session also serves the cells given after its launch: every
  // one must be there, unless the assistant is still to create it.
  const given = grants.flatMap((g) => (g.cell && !g.actions.includes('createcell') ? [g.cell] : []));
  const whole = (s: Out['ObservedLaunch']) => {
    const served = s.available.map((c) => c.cell);
    return s.settings.follow_grants
      ? [...s.settings.cells, ...given].every((c) => served.includes(c))
      : served.length === s.settings.cells.length;
  };
  // Never union different sessions or imply rights on every cell.
  const effective =
    sessions.length &&
    sessions.every(
      (s) =>
        whole(s) &&
        JSON.stringify(s.available) === JSON.stringify(sessions[0]!.available),
    )
      ? sessions[0]!.available
      : undefined;
  const launch = saved.settings;
  const follows = launch.follow_grants;
  const proposes = (cell: string) => proposesOn(launch, cell);
  const modes = grants.flatMap(g => g.actions);
  const both = modes.includes('propose') && modes.some(a => ['add', 'update', 'trash'].includes(a));
  for (const grant of grants) {
    if (!grant.cell) continue;
    if (!follows && !launch.cells.includes(grant.cell) && !grant.actions.includes('createcell'))
      return { ...base, effective, state: 'settings', detail: 'batch.missing' };
  }
  // Direct editing and proposals cannot coexist in one stdio launch.
  // A deliberate choice of one mode must not prompt an endless repair loop.
  if (both && (launch.direct || follows || launch.write.length > 0) &&
      (launch.direct || grants.every(g => !g.cell || !g.actions.includes('propose') || proposes(g.cell))))
    return { ...base, effective, state: 'limited', detail: 'repair.alternative' };
  for (const grant of grants) {
    if (!grant.cell) continue;
    if (grant.actions.includes('propose') && !proposes(grant.cell))
      return { ...base, effective, state: 'settings', detail: 'access.noProposals' };
    if (!launch.direct && grant.actions.some((a) => ['add', 'update', 'trash'].includes(a)))
      return { ...base, effective, state: 'settings', detail: 'access.noDirect' };
  }
  if (!sessions.length) return { ...base, state: 'check', detail: 'batch.noSession' };
  if (
    !effective ||
    !actions.length ||
    sessions.some((s) => !whole(s) || s.wildcard_create) ||
    available.some((c) =>
      c.limits.some((l) => ['unknown', 'noSource', 'noDirect', 'noProposals', 'spent', 'off', 'blocked'].includes(l)),
    )
  )
    return {
      ...base,
      state: 'limited',
      detail: available.some((c) => c.limits.includes('off')) ? 'access.off' : 'access.limited',
      effective,
    };
  return { ...base, state: 'ready', detail: 'batch.verified', effective };
}
