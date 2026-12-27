<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { api } from '../api/client';
  import { failure } from '../lib/requests';
  import { apiPath, paths } from '../api/paths';
  import type { components } from '../api/schema';
  import { t } from '../i18n';
  import { session } from '../session.svelte';
  import { write } from '../lib/write';
  import { assistantRow, describe, proposesOn, type Target } from '../lib/assistantAccess';

  type Out = components['schemas'];
  let { targets, cancel, done }: { targets: Target[]; cancel: () => void; done: () => Promise<void> } = $props();
  const controller = new AbortController();
  onDestroy(() => controller.abort());
  const choices = ['consultation', 'collaborative', 'autonomous', 'deny'] as const;
  let profile = $state<(typeof choices)[number]>('consultation');
  let scope = $state<'some' | 'all' | 'except'>('some');
  let cells = $state<string[]>([]);
  let checked = $state<string[]>([]);
  let kinds = $state<Record<string, string>>({});
  let duration = $state<'once' | 24 | 168 | null>(null);
  let busy = $state(false);
  let error = $state('');
  let preview = $state<Out['GroupResult']>();
  let heading = $state<HTMLHeadingElement>();
  const on = $derived(cells.filter((c) => scope === 'all' || checked.includes(c) === (scope === 'some')));
  const canOnce = $derived(profile === 'consultation' && on.length === 1);
  const plan = $derived<Out['GroupRequest']>({
    targets: targets.map(({ tool }) => ({ tool: tool.label, key: tool.id })),
    on,
    ...(profile !== 'deny' && typeof duration === 'number' ? { hours: duration } : {}),
    profile: canOnce && duration === 'once' ? 'readonce' : profile,
  });

  function mode(cell: string) {
    return kinds[cell] === 'documents' && ['autonomous', 'collaborative'].includes(plan.profile)
      ? 'consultation'
      : plan.profile;
  }
  function limits(target: Target, result: Out['ProfileResult']) {
    const saved = target.saved.settings;
    const warnings: string[] = [];
    for (const cell of on) {
      const after = result.planned[cell];
      if (after === 'deny') continue;
      if (!saved.follow_grants && !saved.cells.includes(cell)) warnings.push(t('batch.missing') + ' · ' + cell);
      if (after === 'collaborative' || after === 'autonomous') {
        if (!proposesOn(saved, cell)) warnings.push(t('access.noProposals') + ' · ' + cell);
        if (result.current.policies[cell] === 'off') warnings.push(t('access.off') + ' · ' + cell);
        if (result.current.policies[cell] === 'auto') warnings.push(t('access.auto') + ' · ' + cell);
      }
      if (after === 'autonomous' && !saved.direct) warnings.push(t('access.noDirect') + ' · ' + cell);
    }
    return warnings;
  }

  // The registry checks its own revision atomically. Check the client
  // associations separately before submitting the reviewed identities.
  async function sameLaunchers() {
    const options = { signal: controller.signal };
    const [status, view] = await Promise.all([
      api.get(apiPath(paths.assistants), options),
      api.get(apiPath(paths.grants), options),
    ]);
    return targets.every((target) => {
      const client = status.clients.find((c) => c.id === target.client.id);
      const now = client && assistantRow(client, view).target;
      return now?.tool.id === target.tool.id && JSON.stringify(now.saved) === JSON.stringify(target.saved);
    });
  }

  async function send(action: 'open' | 'review' | 'apply') {
    if (busy) return;
    busy = true;
    error = '';
    try {
      if (action === 'open') {
        const first = targets[0]!.tool;
        const result = await write(controller, 'POST', apiPath(paths.profile), {
          key: first.id,
          tool: first.label,
          profile: 'consultation',
          on: [],
          all_future: false,
          exceptions: [],
        });
        if (!result) return;
        if (!result.ok) {
          error = result.message;
          return;
        }
        cells = result.answer.cells;
        kinds = result.answer.current.kinds;
        const primary = session.capabilities?.cell;
        checked = primary && cells.includes(primary) ? [primary] : [];
      } else {
        if (!on.length || (action === 'apply' && !preview?.review)) return;
        if (action === 'apply' && !(await sameLaunchers())) {
          preview = undefined;
          error = t('profile.changed');
          cells = [];
          return;
        }
        const result = await write(controller, 'POST', apiPath(paths.profiles), {
          ...plan,
          ...(preview?.until_ms ? { until_ms: preview.until_ms } : {}),
          review: action === 'apply' ? preview!.review : null,
        });
        if (!result) return;
        if (!result.ok) {
          error = result.message;
          preview = undefined;
          return;
        }
        if (result.answer.applied) {
          await done();
          return;
        }
        if (
          Boolean(plan.hours) !== Boolean(result.answer.until_ms) ||
          targets.some(({ tool }) => {
            const row = result.answer.tools[tool.id];
            return (
              !row ||
              row.cells.join() !== cells.join() ||
              on.some((c) => row.planned[c] !== mode(c) || row.current.kinds[c] !== kinds[c])
            );
          })
        ) {
          error = t('profile.changed');
          preview = undefined;
          return;
        }
        preview = result.answer;
      }
    } catch (cause) {
      preview = undefined;
      error = failure(controller.signal, cause) ?? '';
    } finally {
      busy = false;
      await tick();
      heading?.focus();
    }
  }
  let drawer: HTMLDialogElement;
  onMount(() => {
    if (drawer.showModal) drawer.showModal();
    else drawer.open = true;
    void send('open');
    return () => drawer.close?.();
  });
</script>

<dialog bind:this={drawer} aria-label={t('six.who')} oncancel={(event)=>{event.preventDefault();if(!busy) cancel();}}>
<div class="editor">
  <div class="bar">
    <button
      class="back"
      disabled={busy}
      onclick={() => {
        if (preview) preview = undefined;
        else cancel();
      }}>‹ {preview ? t('profile.back') : t('nav.assistants')}</button
    >
    <span>{t('batch.step', { n: preview ? 2 : 1 })}</span>
  </div>
  <h2 tabindex="-1" bind:this={heading}>
    {preview ? t('batch.review') : targets.length === 1 ? t('batch.one') : t('batch.many', { n: targets.length })}
  </h2>
  <div class="recipients">
    {#each targets as target (target.tool.id)}
      <span>{target.client.name}</span>
    {/each}
  </div>
  {#if error}<p role="alert">{error}</p>{/if}
  {#if preview}
    <div class="box">
      {#each targets as target (target.tool.id)}
        {@const result = preview.tools[target.tool.id]!}
        {@const warnings = limits(target, result)}
        <section>
          <strong>{target.client.name}</strong> · <small>{target.tool.actor}</small>
          {#each on as c (c)}
            <div class="delta">
              <span>{c}</span>
              <small
                >{t('profile.now')} · {result.current.rights[c]?.map(describe).join(', ') || t('profile.deny')}</small
              >
              <strong>{t('profile.after')} · {describe(result.planned[c]!)}</strong>
            </div>
          {/each}
          {#if warnings.length}<p class="warn">{warnings.join(' · ')}</p>{/if}
        </section>
      {/each}
    </div>
    <h3>{t('batch.changes')}</h3>
    <p>{t('batch.warning')} {t('batch.other')}</p>
    {#if preview.until_ms}<p><strong>{t('six.until')} {new Date(preview.until_ms).toLocaleString()}</strong> · {t('six.replace')}</p>
    {:else if plan.profile !== 'deny'}<p>{plan.profile === 'readonce' ? t('batch.onceInfo') : t('batch.always')}</p>{/if}
    <p>
      {t('batch.launch')}
      {#if targets.some((target) => limits(target, preview!.tools[target.tool.id]!).length)}{t('batch.fix')}{/if}
    </p>
  {:else if cells.length}
    <fieldset disabled={busy}>
      <legend>{t('batch.what')}</legend>
      <div class="box">
        {#each choices as choice (choice)}
          <label class="choice">
            <input type="radio" name="profile" value={choice} bind:group={profile} onchange={() => { if (duration === 'once') duration = null; }} />
            <span><strong>{describe(choice)}</strong><small>{t(`batch.${choice}`)}</small></span>
          </label>
        {/each}
      </div>
      <div class="bar">
        <h3>{t('batch.where')}</h3>
        <select
          aria-label={t('profile.scope')}
          bind:value={scope}
          onchange={() => {
            checked = [];
            if (duration === 'once') duration = null;
          }}
        >
          <option value="some">{t('profile.selected')}</option>
          <option value="all">{t('profile.current')}</option>
          <option value="except">{t('batch.except')}</option>
        </select>
      </div>
      {#if scope === 'except'}<p>{t('batch.exclude')}</p>{/if}
      <div class="box">
        {#each cells as c (c)}
          <div class="bar cell">
            {#if scope === 'all'}<span>{c}</span>
            {:else}<label
                ><input type="checkbox" value={c} bind:group={checked} onchange={() => { if (duration === 'once') duration = null; }} />{c}</label
              >{/if}
            <small>{on.includes(c) ? describe(mode(c)) : t('batch.keep')}</small>
          </div>
        {/each}
      </div>
      {#if profile !== 'deny'}
        <div class="bar">
          <h3 class="duration">{t('batch.duration')}</h3>
          <div class="segment" role="group" aria-label={t('batch.duration')}>
            {#if canOnce}<button aria-pressed={duration === 'once'} onclick={()=>duration='once'}>{t('batch.once')}</button>{/if}
            <button aria-pressed={duration===24} onclick={()=>duration=24}>{t('six.day')}</button>
            <button aria-pressed={duration===168} onclick={()=>duration=168}>{t('six.week')}</button>
            <button aria-pressed={duration===null} onclick={()=>duration=null}>{t('batch.always')}</button>
          </div>
        </div>
        {#if canOnce && duration === 'once'}<p>{t('batch.onceInfo')}</p>{/if}
        {#if on.some((c) => kinds[c] === 'documents')}<p>{t('batch.docs')}</p>{/if}
      {/if}
      <p>{t('batch.other')}</p>
    </fieldset>
  {/if}
  <div class="bar end">
    <button class="button-quiet" onclick={cancel} disabled={busy}>{t('profile.cancel')}</button>
    <button class="button" disabled={busy || !on.length} onclick={() => send(preview ? 'apply' : 'review')}>
      {preview
        ? targets.length === 1
          ? t('batch.confirmOne')
          : t('batch.confirm', { n: targets.length })
        : t('profile.preview')}
    </button>
  </div>
</div>

</dialog>
<style>
  .segment { flex-wrap:wrap; }
  fieldset .box .choice,fieldset .box .cell{padding:12px;border:1px solid var(--line);border-radius:14px;background:var(--surface)}
  fieldset .box .choice:has(:checked),fieldset .box .cell:has(:checked){background:var(--accent-soft);border-color:var(--link)}
  fieldset .choice,fieldset .cell label{cursor:pointer}
  fieldset legend::before,fieldset h3::before{display:inline-grid;place-items:center;border-radius:20px;background:var(--accent-soft);color:var(--link);width:25px;height:25px;margin-right:8px;content:"1"}
  fieldset h3::before{content:"2"}
  fieldset .duration::before{content:"3"}
  .editor {
    width: 100%;
    max-width: 800px;
    margin: 0 auto;
    overflow-wrap: anywhere;
  }
  .bar,
  label {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .bar {
    justify-content: space-between;
    flex-wrap: wrap;
  }
  h2 {
    margin: 12px 0 0;
    font-size: 20px;
    outline: none;
  }
  h3,
  legend {
    font-size: 14px;
    font-weight: 600;
    margin: 0;
    padding: 0;
  }
  .back {
    border: none;
    background: none;
    cursor: pointer;
    font: inherit;
    padding: 5px 0;
  }
  .back,
  .bar > span,
  .delta strong {
    color: var(--link);
  }
  p,
  small {
    display: block;
    color: var(--muted);
    margin: 4px 0 0;
  }
  small {
    font-size: 12.5px;
  }
  fieldset {
    margin: 20px 0 0;
    min-width: 0;
    border: none;
    padding: 0;
  }
  .box {
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface);
    margin: 10px 0 18px;
    overflow: hidden;
  }
  section,
  .choice,
  .cell {
    padding: 12px 16px;
  }
  .choice + .choice,
  .cell + .cell,
  section + section {
    border-top: 1px solid var(--line);
  }
  label,
  input,
  select {
    cursor: pointer;
  }
  input {
    width: 16px;
    height: 16px;
    flex-shrink: 0;
    margin: 0;
    accent-color: var(--blue);
  }
  .choice:has(:checked) {
    background: var(--accent-soft);
  }
  .choice {
    align-items: flex-start;
  }
  .choice input {
    margin-top: 3px;
  }
  select {
    font: inherit;
    background: var(--surface);
    color: var(--ink);
    border: 1px solid var(--line);
    padding: 6px;
    border-radius: var(--radius);
    max-width: 100%;
  }
  .end {
    border-top: 1px solid var(--line);
    margin-top: 16px;
    padding: 14px 0;
  }
  .warn,
  [role='alert'] {
    color: var(--warn);
  }
  .delta {
    display: grid;
    grid-template-columns: 1fr 1.4fr 1.5fr;
    gap: 10px;
    margin-top: 8px;
  }
  .delta small {
    margin: 0;
  }
  section > small {
    display: inline;
  }
  @media (max-width: 740px) {
    .delta {
      grid-template-columns: 1fr;
      gap: 3px;
    }
  }

  dialog{position:fixed;inset:0 0 0 auto;margin:0;width:min(540px,100%);height:100dvh;max-width:none;max-height:none;box-sizing:border-box;padding:20px;border:0;background:var(--surface);color:var(--ink);overflow-y:auto}
  dialog::backdrop{background:#10182b55;backdrop-filter:blur(3px)}
  .editor .end{position:sticky;bottom:-20px;background:var(--panel);margin:18px -20px -20px;padding:18px 20px;border-top:1px solid var(--line)}
  fieldset .box{border:none;background:none;display:grid;grid-template-columns:repeat(auto-fit,minmax(min(190px,100%),1fr));gap:8px}
  fieldset .box .choice,fieldset .box .cell{padding:10px;margin:0}


  dialog .editor{display:flex;flex-direction:column;min-height:calc(100dvh - 40px)}
  dialog .editor .end{margin-top:auto}
  dialog .editor fieldset{margin-bottom:20px}
  dialog .editor .choice{align-items:flex-start}
  dialog .editor .choice input{margin-top:3px}


  .recipients{display:flex;flex-wrap:wrap;gap:8px;margin:12px 0}
  .recipients span{background:var(--accent-soft);border:1px solid var(--thread);border-radius:24px;padding:5px 12px;font-weight:550}

</style>
