<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { SvelteMap } from 'svelte/reactivity';
  import type { components } from '../api/schema';
  import { navigate } from '../router.svelte';
  import { holderOf } from '../lib/holder';
  import { momentInWords, t } from '../i18n';
  import { assistantRow, describe, type Target, type State } from '../lib/assistantAccess';
  import AssistantLink from './AssistantLink.svelte';
  import LaunchRepair from './LaunchRepair.svelte';
  import GroupEditor from './GroupEditor.svelte';
  import SessionAccess from './SessionAccess.svelte';
  type Out = components['schemas'];
  let {
    clients,
    view,
    refresh,
  }: { clients: Out['StatusRow'][]; view: Out['GrantsView']; refresh: () => Promise<void> } = $props();
  let byCell = $state(false);
  const scopes = $derived.by(() => {
    const groups = new SvelteMap<string, {label:string; entries:{subject:string; holder:string; tract:Out['TractOut']; id:string}[]}>();
    const now = view.access?.checked;
    for (const grant of view.grants) {
      if (!grant.in_force) continue;
      const holder = holderOf(grant.subject,view.tools);
      for (const [i,tract] of grant.tracts.entries()) {
        if (now===undefined || !(Date.parse(tract.from)<=now && (!tract.until || now<Date.parse(tract.until)))) continue;
        const cells = tract.cells;
        const key = JSON.stringify(cells);
        const label = typeof cells==='string' ? cells==='*'?t('grants.tract.cells.every'):cells :
          t('grants.tract.cells.except',{cells:cells.except.join(', ')});
        if (!groups.has(key)) groups.set(key,{label,entries:[]});
        groups.get(key)!.entries.push({subject:grant.subject,holder:holder.kind==='everyone'?t('grants.holder.everyone'):holder.name,tract,id:grant.id+'-'+i});
      }
    }
    return groups;
  });
  let selected = $state<string[]>([]);
  let editing = $state<Target[]>([]);
  let filter = $state<State | ''>('');
  let saved = $state('');
  let repairing = $state<Target>();
  let linking = $state<Out['StatusRow']>();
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
{:else}
  {#if linking}
    <AssistantLink client={linking} cancel={() => (linking = undefined)} done={async (backup) => {
      repaired = linking!.name + ' · ' + t('six.linkDone') + ' ' + backup;
      linking = undefined;
      await reload();
    }} />
  {/if}
  {#if editing.length}
    <GroupEditor targets={editing} {done} cancel={() => (editing = [])} />
  {/if}
  <div class="bar">
    <div>
      <h2 class="sr-only">{t('batch.title')}</h2>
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
    <div class="segment">
      <button aria-pressed={!byCell} onclick={()=>byCell=false}>{t('six.byAgent')}</button>
      <button aria-pressed={byCell} onclick={()=>byCell=true}>{t('six.byCell')}</button>
    </div>
    <a class="registry" href="/grants" onclick={navigate}>{t('six.openRegistry')} →</a>
  </div>
  {#if byCell}
    <p>{t('six.recordHint')}</p>
    {#each scopes as [key,group] (key)}
      <section class="scope">
        <h2>{group.label}</h2>
        {#each group.entries as entry (entry.id)}
          <div class="bar">
            <strong>{entry.holder}</strong>
            <span>{entry.tract.actions.map(describe).join(' · ') || t('grants.tract.actions.none')}</span>
            <small>{entry.tract.until?t('grants.until',{when:momentInWords(entry.tract.until)}):t('grants.forever')}</small>
          </div>
        {/each}
      </section>
    {:else}
      <p>{t('grants.concessions.empty')}</p>
    {/each}
  {:else}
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
      <span>{t('batch.pick')}</span>
    </div>
    {#each visible as row (row.client.id)}
      {@const client = row.client}
      {@const target = row.target}
      <div class="line" class:chosen={selected.includes(client.id)}>
        {#if target}
          <input type="checkbox" aria-label={client.name} value={client.id} bind:group={selected} disabled={busy} />
        {:else}<span></span>{/if}
        <strong dir="auto">{client.name}</strong>
        <div class="status">
          <small>{client.connected?t('six.connected'):t('six.offline')}</small>
          <span class="state" data-state={row.state}>{t(`batch.${row.state}`)}</span><small>{t(row.detail)}</small>
          {#if (target || row.state === 'offline') && ['cursor','claude-desktop','codex','gemini','zcode','grok'].includes(client.id)}
            <button class="button-quiet" disabled={busy} onclick={()=>{saved=repaired=''; linking=client;}}>{t(client.connected ? 'six.unlink' : 'six.link')}</button>
          {/if}
          {#if target && (row.state === 'settings' || row.detail === 'repair.alternative') && !target.saved.settings.source}
            <button class="button-quiet" disabled={busy} onclick={() => {
              saved = repaired = '';
              repairing = target;
            }}>{t(row.detail === 'repair.alternative' ? 'repair.switch' : 'repair.title')}</button>
          {/if}
        </div>
        <div class="effective">
          <small>{t('batch.effective')}</small>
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
        {#if target}
          {@const assigned = Array.from(scopes.values()).flatMap(group => group.entries
              .filter(entry => entry.subject===target.tool.id)
              .map(entry => ({...entry,label:group.label})))}
          {#if assigned.length}
            <div class="rights">
              <small>{t('six.record')}</small>
              {#each assigned as entry (entry.id)}
                <div>
                  <strong>{entry.tract.actions.map(describe).join(' · ')}</strong> · {entry.label}
                  <small>{entry.tract.until?t('grants.until',{when:momentInWords(entry.tract.until)}):t('grants.forever')}</small>
                </div>
              {/each}
            </div>
          {/if}
        {/if}
        {#if row.state !== 'pending'}
          <details>
            <summary>{t('batch.show')}</summary>
            {#if row.agent && view.access}<SessionAccess agent={row.agent} checked={view.access.checked} />{/if}
            {#if row.state === 'settings'}<p>{t('batch.fix')}</p>{/if}
            {#if !client.connected}<code>engramma connect --client {client.id}</code>{:else if target}<code>engramma disconnect {client.id}</code>{/if}
          </details>
        {/if}
      </div>
    {/each}
  </div>
  {/if}
{/if}

<style>
  .scope{background:var(--surface);padding:20px;border:1px solid var(--line);border-radius:20px;overflow-wrap:anywhere}
  .scope .bar{margin-top:12px;padding-top:12px;border-top:1px solid var(--line)}
  .registry{color:var(--link);text-decoration:none;font-weight:550}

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
  .board{display:grid;gap:14px}
  .notice{border:1px solid var(--line);border-radius:16px}
  .notice {
    color: var(--warn);
    padding: 14px 17px;
    border-color: color-mix(in srgb, var(--warn) 30%, var(--surface));
    background: color-mix(in srgb, var(--warn) 6%, var(--surface));
  }
  .line{display:grid;grid-template-columns:20px 1fr 1fr auto;align-items:center;gap:12px;padding:20px;background:var(--surface);border:1px solid var(--line);border-radius:20px;overflow-wrap:anywhere}
  .line strong{font-size:18px;grid-column:2/4}
  .line .status,.line .effective{align-self:stretch;background:var(--panel);padding:12px 16px;grid-row:2;border-radius:12px}
  .line .status{grid-column:1/3}
  .line .effective{grid-column:3/-1}
  .heading{display:flex;padding:0 12px;border:0;background:transparent}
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
    justify-self: end;grid-area:1/4;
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
  @media(max-width:620px){
    .line{grid-template-columns:18px minmax(0,1fr) auto;padding:12px;gap:8px}
    .line strong{grid-column:2;font-size:16px}
    .line .status,.line .effective{grid-column:1/-1;grid-row:auto}
    .line > button{grid-area:1/3}
  }

  .line .rights{grid-column:1/-1}
  .line .rights strong{font-size:14px}
  .rights div{padding:9px 0;border-bottom:1px solid var(--line)}
  .rights small{display:inline}
  .rights div small{margin-left:8px}

</style>
