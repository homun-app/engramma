<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import type { components } from '../api/schema';
  import { t } from '../i18n';
  import { assistantRow, describe, type Target, type State } from '../lib/assistantAccess';
  import LaunchRepair from './LaunchRepair.svelte';
  import GroupEditor from './GroupEditor.svelte';
  import SessionAccess from './SessionAccess.svelte';
  type Out = components['schemas'];
  let {
    clients,
    view,
    refresh,
  }: { clients: Out['StatusRow'][]; view: Out['GrantsView']; refresh: () => Promise<void> } = $props();
  let selected = $state<string[]>([]);
  let editing = $state<Target[]>([]);
  let filter = $state<State | ''>('');
  let saved = $state('');
  let repairing = $state<Target>();
  let repaired = $state('');
  let busy = $state(false);
  const rows = $derived(clients.map((c) => assistantRow(c, view)));
  const visible = $derived(rows.filter((r) => !filter || r.state === filter));
  const targets = $derived(visible.flatMap((r) => (r.target ? [r.target] : [])));
  const pending = $derived(visible.flatMap((r) => (r.state === 'pending' && r.target ? [r.target] : [])));
  const states = $derived([...new Set(rows.map((r) => r.state))]);
  function start(group: Target[]) {
    saved = repaired = '';
    editing = group;
  }
  async function reload() {
    busy = true;
    selected = [];
    filter = '';
    try {
      await refresh();
    } finally {
      busy = false;
    }
  }
  async function done() {
    saved = editing.map((e) => e.client.name).join(', ');
    editing = [];
    await reload();
  }
</script>

{#if repairing}
  <LaunchRepair target={repairing} grants={view.grants} cancel={() => (repairing = undefined)}
    done={async (backup) => {
      repaired = repairing!.client.name + ' · ' + t('repair.done') + ' ' + backup;
      repairing = undefined;
      await reload();
    }} />
{:else if editing.length}
  <GroupEditor targets={editing} {done} cancel={() => (editing = [])} />
{:else}
  <div class="bar">
    <div>
      <h2>{t('batch.title')}</h2>
      <p>{t('batch.info')}</p>
    </div>
    <button
      class="button-quiet"
      onclick={() => {
        saved = '';
        void reload();
      }}
      disabled={busy}>{t('access.refresh')}</button
    >
  </div>
  {#if repaired}<p role="status">{repaired}</p>{/if}
  {#if saved}<p role="status">{saved} · {t('batch.done')}</p>{/if}
  {#if view.access?.incomplete}<p>{t('batch.partial')}</p>{/if}
  {#if pending.length && !selected.length}
    <div class="bar notice">
      <div>
        <strong>{pending.length === 1 ? t('batch.pendingOne') : t('batch.pendingMany', { n: pending.length })}</strong
        >
        <p>{t('batch.blocked')}</p>
      </div>
      <button class="button" disabled={busy} onclick={() => start(pending)}
        >{pending.length === 1 ? t('batch.configure') : t('batch.together', { n: pending.length })}</button
      >
    </div>
  {/if}
  <div class="bar">
    <select aria-label={t('assistants.state')} bind:value={filter} onchange={() => (selected = [])}>
      <option value="">{t('batch.all')} ({rows.length})</option>
      {#each states as state (state)}<option value={state}
          >{t(`batch.${state}`)} ({rows.filter((r) => r.state === state).length})</option
        >{/each}
    </select>
    {#if selected.length}
      <div class="bar">
        <button class="button-quiet" onclick={() => (selected = [])}>{t('batch.clear')}</button>
        <button
          class="button"
          disabled={busy}
          onclick={() => start(targets.filter((x) => selected.includes(x.client.id)))}
          >{t('batch.selected', { n: selected.length })}</button
        >
      </div>
    {:else if targets.length > 1}<small>{t('batch.select')}</small>{/if}
  </div>
  <div class="board">
    <div class="line heading">
      <input
        type="checkbox"
        aria-label={t('batch.pick')}
        disabled={!targets.length || busy}
        checked={targets.length > 0 && selected.length === targets.length}
        indeterminate={selected.length > 0 && selected.length < targets.length}
        onchange={(e) => (selected = e.currentTarget.checked ? targets.map((x) => x.client.id) : [])}
      />
      <span>{t('batch.assistant')}</span><span>{t('assistants.state')}</span><span>{t('batch.effective')}</span>
    </div>
    {#each visible as row (row.client.id)}
      {@const client = row.client}
      {@const target = row.target}
      <div class="line" class:chosen={selected.includes(client.id)}>
        {#if target}
          <input type="checkbox" aria-label={client.name} value={client.id} bind:group={selected} disabled={busy} />
        {:else}<span></span>{/if}
        <strong dir="auto">{client.name}</strong>
        <div>
          <span class="state" data-state={row.state}>{t(`batch.${row.state}`)}</span><small>{t(row.detail)}</small>
          {#if target && (row.state === 'settings' || row.detail === 'repair.alternative') && !target.saved.settings.source}
            <button class="button-quiet" disabled={busy} onclick={() => {
              saved = repaired = '';
              repairing = target;
            }}>{t(row.detail === 'repair.alternative' ? 'repair.switch' : 'repair.title')}</button>
          {/if}
        </div>
        <div class="effective">
          {#if row.state === 'pending' || row.state === 'offline'}
            {t('profile.deny')}
          {:else if row.effective?.length}
            {#each row.effective as cell (cell.cell)}
              <div>
                {cell.cell} · {cell.limits.includes('unknown')
                  ? t('access.unknown')
                  : cell.actions.map(describe).join(' · ') || t('profile.deny')}
              </div>
            {/each}
          {:else}{t('access.unknown')}{/if}
        </div>
        {#if target}<button class="button-quiet" disabled={busy} onclick={() => start([target])}
            >{t(row.state === 'pending' ? 'batch.configure' : 'batch.edit')}</button
          >{/if}
        {#if row.state !== 'pending'}
          <details>
            <summary>{t('batch.show')}</summary>
            {#if row.agent && view.access}<SessionAccess agent={row.agent} checked={view.access.checked} />{/if}
            {#if row.state === 'settings'}<p>{t('batch.fix')}</p>{/if}
            {#if !client.connected}<code>engramma connect --client {client.id}</code>{/if}
          </details>
        {/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }
  h2 {
    font-size: 20px;
    letter-spacing: -0.02em;
    margin: 0;
  }
  p {
    margin: 3px 0 0;
  }
  small,
  p,
  summary,
  .heading {
    font-size: 12.5px;
    color: var(--muted);
  }
  small {
    display: block;
    margin-top: 2px;
  }
  select {
    font: inherit;
    background: var(--surface);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 7px;
    max-width: 100%;
  }
  .board,
  .notice {
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface);
    overflow: hidden;
  }
  .notice {
    color: var(--warn);
    padding: 14px 17px;
    border-color: color-mix(in srgb, var(--warn) 30%, var(--surface));
    background: color-mix(in srgb, var(--warn) 6%, var(--surface));
  }
  .line {
    display: grid;
    grid-template-columns: 20px minmax(110px, 1fr) minmax(160px, 1.3fr) minmax(110px, 1fr) auto;
    gap: 4px 12px;
    align-items: center;
    padding: 14px 17px;
    overflow-wrap: anywhere;
  }
  .line + .line {
    border-top: 1px solid var(--line);
  }
  .heading {
    background: var(--panel);
    padding-block: 10px;
  }
  .chosen {
    background: var(--accent-soft);
  }
  input {
    accent-color: var(--blue);
    width: 16px;
    height: 16px;
    margin: 0;
    cursor: pointer;
  }
  .line > button {
    justify-self: end;
  }
  .state,
  strong {
    font-weight: 600;
  }
  .state {
    color: var(--muted);
  }
  .state:before {
    content: '';
    display: inline-block;
    width: 7px;
    height: 7px;
    background: currentColor;
    border-radius: 50%;
    margin-right: 7px;
  }
  [data-state='pending'],
  [data-state='limited'],
  [data-state='settings'] {
    color: var(--warn);
  }
  [data-state='restart'] {
    color: var(--link);
  }
  [data-state='ready'] {
    color: var(--hue-2);
  }
  [data-state='problem'] {
    color: var(--hue-6);
  }
  details {
    grid-column: 2/-1;
    min-width: 0;
  }
  summary {
    cursor: pointer;
    color: var(--link);
  }
  @media (max-width: 950px) {
    .line {
      grid-template-columns: 18px 1fr auto;
      padding: 12px;
      gap: 6px 9px;
    }
    .line > div {
      grid-column: 2/-1;
    }
    .line > button {
      grid-area: 1/3;
    }
    .heading span:nth-child(n + 3) {
      display: none;
    }
  }
</style>
