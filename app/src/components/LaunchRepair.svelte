<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { apiPath, paths } from '../api/paths';
  import type { components } from '../api/schema';
  import { t } from '../i18n';
  import { write } from '../lib/write';
  import type { Target } from '../lib/assistantAccess';

  type Out = components['schemas'];
  let { target, grants, cancel, done }: {
    target: Target;
    grants: Out['GrantsView']['grants'];
    cancel: () => void;
    done: (backup: string) => Promise<void>;
  } = $props();
  const controller = new AbortController();
  onDestroy(() => controller.abort());
  const actions = $derived(grants.filter(g => g.in_force && g.subject === target.tool.id).flatMap(g => g.actions));
  const edits = $derived(actions.some(a => ['add', 'update', 'trash'].includes(a)));
  const proposals = $derived(actions.includes('propose'));
  let preview = $state<Out['RepairResult']>();
  let direct = $state(false);
  let busy = $state(false);
  let error = $state(false);
  let title: HTMLHeadingElement;
  async function review(mode: boolean, token?: string) {
    if (busy) return;
    busy = true;
    direct = mode;
    error = false;
    preview = undefined;
    try {
      const result = await write(controller, 'POST', apiPath(paths.repair), {
        client: target.client.id, tool: target.tool.id, direct: mode, review: token ?? null,
      });
      if (!result) return;
      if (!result.ok) error = true;
      else if (result.answer.applied) await done(result.answer.backup ?? '');
      else preview = result.answer;
    } finally { busy = false; }
  }
  onMount(() => {
    title.focus();
    void review(edits && (!target.saved.settings.direct || !proposals));
  });
</script>

<section>
  <h2 tabindex="-1" bind:this={title}>{t('repair.title')} · {target.client.name}</h2>
  <p>{t('repair.description')}</p>
  {#if edits && proposals}
    <p>{t('repair.choice')}</p>
    <div>
      <button class="button-quiet" aria-pressed={!direct} disabled={busy} onclick={() => review(false)}>{t('profile.propose')}</button>
      <button class="button-quiet" aria-pressed={direct} disabled={busy} onclick={() => review(true)}>{t('access.direct')}</button>
    </div>
  {/if}
  {#if preview}
    <div class="compare">
      {#each [preview.before, preview.after] as launch, i (i)}
        <article>
          <strong>{t(i ? 'repair.after' : 'repair.before')}</strong>
          <p>{t('repair.cells')} · {launch.cells.join(', ')} {launch.follow_grants ? t('access.follows') : ''}</p>
          <p>{t('profile.propose')} · {launch.write.join(', ') || '—'}</p>
          <p>{t('access.direct')} · {launch.direct ? launch.cells.join(', ') : '—'}</p>
        </article>
      {/each}
    </div>
    {#if preview.after.follow_grants && !preview.before.follow_grants}<p>{t('repair.follows')}</p>{/if}
    <p>{t('repair.reaches')} · {preview.reaches.join(', ') || '—'}</p>
    {#if preview.after.direct}<p>{t('repair.direct')}</p>{/if}
    {#if preview.after.write.length}<p>{t('repair.policy')}</p>{/if}
    <p>{t('repair.backup')}</p>
  {:else if error}
    <p role="alert">{t('repair.failed')}</p>
  {/if}
  <div>
    <button class="button-quiet" disabled={busy} onclick={cancel}>{t('profile.cancel')}</button>
    {#if preview}
      <button class="button" disabled={busy} onclick={() => review(direct, preview?.review)}>{t('repair.save')}</button>
    {:else if error}
      <button class="button-quiet" onclick={() => review(direct)}>{t('repair.retry')}</button>
    {/if}
  </div>
</section>
<style>
  section { border: 1px solid var(--line); background: var(--surface); padding: 18px; border-radius: 10px; }
  h2 { font-size: 20px; margin: 0; }
  div { display: flex; gap: 12px; flex-wrap: wrap; }
  article { flex: 1 1 220px; min-width: 0; padding: 14px; border: 1px solid var(--line); border-radius: 8px; overflow-wrap: anywhere; }
  article p { margin: 6px 0 0; }
  .compare { margin: 16px 0; }
  [aria-pressed=true] { outline: 2px solid currentColor; }
  [role=alert] { color: var(--warn); }
</style>
