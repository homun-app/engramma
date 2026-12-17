<script lang="ts">
  import { onDestroy } from 'svelte';
  import { apiPath, paths } from '../api/paths';
  import type { components } from '../api/schema';
  import { t } from '../i18n';
  import { write } from '../lib/write';

  type Profile = components['schemas']['Profile'];
  type Tool = components['schemas']['ToolOut'];
  let { tool, refresh }: { tool: Tool; refresh: () => Promise<void> } = $props();
  const controller = new AbortController();
  onDestroy(() => controller.abort());
  const profiles: Profile[] = ['consultation', 'collaborative', 'autonomous'];
  let profile = $state<Profile>('consultation');
  let cells = $state<string[]>([]);
  let scope = $state<'current' | 'future' | 'selected'>('current');
  let overrides = $state<Record<string, string>>({});
  let selected = $state<string[]>([]);
  let busy = $state(false);
  let opened = $state(false);
  let error = $state('');
  let saved = $state(false);
  let review = $state('');
  const included = $derived(scope === 'selected' ? selected : cells);
  const exceptions = $derived(included.filter(c => Object.hasOwn(overrides, c) && overrides[c]).map(c => c+'='+overrides[c]));
  const plan = $derived({
    tool: tool.label, key: tool.id, profile, on: scope === 'future' ? [] : included,
    all_future: scope === 'future', exceptions
  });

  async function send(mode: 'open' | 'preview' | 'apply') {
    if (busy) return;
    busy = true;
    saved = false;
    error = '';
    try {
      const result = await write(controller, 'POST', apiPath(paths.profile), mode === 'open'
        ? { ...plan, all_future: false, on: [], exceptions: [] }
        : { ...plan, review: mode === 'apply' ? review : null });
      if (!result) return;
      if (!result.ok) {
        error = result.message;
        review = '';
      } else if (mode === 'open') {
        cells = result.answer.cells;
        opened = true;
      } else if (result.answer.applied) {
        review = '';
        opened = false;
        saved = true;
        await refresh();
      } else review = result.answer.review;
    } finally {
      busy = false;
    }
  }
</script>

{#if !opened}
  <button class="button-quiet" type="button" disabled={busy} onclick={() => void send('open')}>{t('profile.open')}</button>
{:else}
  <fieldset disabled={busy}>
    <legend>{t('profile.open')} · {tool.label}</legend>
    {#if review}
      <strong>{t(`profile.${profile}`)} · {t(`profile.${scope}`)}</strong>
      <p>{included.join(', ')}</p>
      {#each exceptions as exception (exception)}
        {@const [cell, choice] = exception.split('=')}
        <div>{cell} → {choice === 'deny' ? t('profile.deny') : t(`profile.${choice as Profile}`)}</div>
      {/each}
      <p>{t('profile.warning')}</p>
      <button type="button" class="button-quiet" onclick={() => review = ''}>{t('profile.back')}</button>
      <button type="button" class="button" onclick={() => void send('apply')}>{t('profile.apply')}</button>
    {:else}
      {#each profiles as option (option)}
        <label><input type="radio" bind:group={profile} value={option} /> {t(`profile.${option}`)}</label>
      {/each}
      <label>{t('profile.scope')}
        <select bind:value={scope}>
          <option value="current">{t('profile.current')}</option>
          <option value="future">{t('profile.future')}</option>
          <option value="selected">{t('profile.selected')}</option>
        </select>
      </label>
      {#if scope === 'selected'}
        {#each cells as cell (cell)}
          <label><input type="checkbox" value={cell} bind:group={selected} /> {cell}</label>
        {/each}
      {/if}
      <details>
        <summary>{t('profile.advanced')} ({exceptions.length})</summary>
        {#each included as cell (cell)}
          <label>{cell}
            <select value={Object.hasOwn(overrides,cell) ? overrides[cell] : ''} onchange={(e) => overrides = { ...overrides, [cell]: e.currentTarget.value }}>
              <option value="">{t('profile.inherit')}</option>
              {#each profiles as option (option)}
                <option value={option}>{t(`profile.${option}`)}</option>
              {/each}
              <option value="deny">{t('profile.deny')}</option>
            </select>
          </label>
        {/each}
      </details>
      <p>{t('profile.limits')}</p>
      <button type="button" class="button" disabled={!included.length} onclick={() => void send('preview')}>{t('profile.preview')}</button>
    {/if}
    <button type="button" class="button-quiet" onclick={() => { opened = false; review = ''; error = ''; }}>{t('profile.cancel')}</button>
  </fieldset>
{/if}
{#if error}<p role="alert">{error}</p>{/if}
{#if saved}<p role="status">{t('profile.saved')}</p>{/if}

<style>
  fieldset { margin: 12px 0; min-width: 0; border: 1px solid var(--line); border-radius: 10px; padding: 14px; overflow-wrap: anywhere; }
  label, summary { display: block; padding: 6px 0; cursor: pointer; }
  select { max-width: 100%; color: inherit; background: var(--surface); padding: 5px; border: 1px solid var(--line); border-radius: 6px; }
  summary { display: list-item; }
  p { color: var(--muted); line-height: 1.5; }
</style>
