<!-- SPDX-License-Identifier: Apache-2.0 -->

<script lang="ts">
  import type { components } from '../../api/schema';
  import { lang, t, tCount } from '../../i18n';

  import { onDestroy } from 'svelte';
  import { api } from '../../api/client';
  import { apiPath, paths } from '../../api/paths';
  type Out = components['schemas'];

  interface Props {
    refresh: () => Promise<void>;
    /** Whether the server serves this part: it is read, and drawn, only then. */
    served: boolean;
    /** The models — null until an answer is held. */
    models: Out['ModelsOut'] | null;
    /** Whether a good answer is held: the part is drawn then, and stays under an alert. */
    answered: boolean;
  }

  let { served, models, answered, refresh }: Props = $props();
  let selected = $state('');
  let activating = $state(false);
  let busy = $state(false);
  let success = $state('');
  let error = $state('');
  const controller = new AbortController();
  onDestroy(() => controller.abort());
  async function run(id: string) {
    if (busy || selected !== id) return;
    busy = true;
    try {
      if (activating) await api.send('POST', apiPath(paths.useModel), {id}, {signal: controller.signal, timeoutMs: 180000});
      else await api.send('POST', apiPath(paths.pullModel), {id}, {signal: controller.signal, timeoutMs: 1800000});
      success = id;
      await refresh();
    } catch { error = id; }
    finally { busy = false; selected = ''; }
  }

  /** The size of a model in words — megabytes, or gigabytes from a thousand million —, in the figures of the language. */
  function sizeInWords(bytes: number): string {
    const figures = (value: number): string => value.toLocaleString(lang.current, { maximumFractionDigits: 2 });
    return bytes >= 1_000_000_000
      ? t('settings.models.size.gb', { n: figures(bytes / 1_000_000_000) })
      : t('settings.models.size.mb', { n: figures(bytes / 1_000_000) });
  }
</script>

{#if !served}
  <p class="muted">{t('settings.notServed')}</p>
{:else if answered && models}
  <details><summary>{t('six.technical')}</summary>
  <p class="muted">{t('six.modelHelp')}</p>
  <p class="where"><span>{t('settings.models.root')}</span> <code dir="auto">{models.model_root}</code></p>
  </details>

  {#if models.warnings.length > 0}
    <div class="warnings">
      <p class="label">{t('settings.models.warnings')}</p>
      <!-- the server's words, as they are: English, whatever the language of the page -->
      <ul lang="en">
        {#each models.warnings as warning, at (at)}
          <li dir="auto">{warning}</li>
        {/each}
      </ul>
    </div>
  {/if}

  {#if models.models.length === 0}
    <p>{t('settings.models.none')}</p>
  {:else}
    <ul class="models">
      {#each models.models as model (model.id)}
        <li>
          <p class="who"><b dir="auto">{model.id}</b></p>
          <dl class="facts">
            <div>
              <dt>{t('settings.models.bytes')}</dt>
              <dd dir="auto">{sizeInWords(model.bytes)}</dd>
            </div>
            <div>
              <dt>{t('settings.models.onThisComputer')}</dt>
              <dd>{model.downloaded ? t('settings.models.downloaded') : t('settings.models.notDownloaded')}</dd>
            </div>
            <div>
              <dt>{t('settings.models.state')}</dt>
              <dd>
                {#if model.state}<span lang="en" dir="auto">{model.state}</span>{:else}{t('settings.models.state.none')}{/if}
              </dd>
            </div>
          </dl>
          {#if models.builtin?.includes(model.id)}
            {#if selected===model.id}
              <p>{t(activating?'six.useInfo':'six.pullInfo')}</p>
              <button class="button" disabled={busy} onclick={()=>run(model.id)}>{t(activating?(busy?'six.using':'six.useConfirm'):(busy?'six.pulling':'six.pullConfirm'))}</button>
              <button class="button-quiet" disabled={busy} onclick={()=>selected=''}>{t('profile.cancel')}</button>
            {:else}
              <button class="button-quiet" class:pull={!model.downloaded} class:activate={model.downloaded} disabled={busy} onclick={()=>{activating=model.downloaded;selected=model.id;error=success='';}}>{t(model.downloaded?'six.use':'six.pull')}</button>
            {/if}
          {/if}
          {#if success===model.id}<p role="status">{t(activating?'six.scheduled':'six.pulled')}</p>{/if}
          {#if error===model.id}<p role="alert">{t(activating?'six.useFailure':'six.pullFailure')}</p>{/if}
          {#if model.state==='building'}
            <button class="button-quiet" disabled={busy} onclick={()=>refresh()}>{t('six.refreshModels')}</button>
          {/if}
          <details>
            <summary>{t('six.technical')}</summary>
            <dl class="facts">
            <div>
              <dt>{t('settings.models.identifier')}</dt>
              <dd><code dir="auto">{model.model_id}</code></dd>
            </div>
            <div>
              <dt>{t('settings.models.vectors')}</dt>
              <dd dir="auto">{tCount(model.dim, 'settings.models.dimensions')}</dd>
            </div>
            </dl>
          <!-- the CLI's own commands: to download it, when it is not there; to use it -->
          <p class="commands">
            {#if !model.downloaded}
              <span><span class="label">{t('settings.models.pull')}</span> <code>engramma model pull {model.id}</code></span>
            {/if}
            <span><span class="label">{t('settings.models.use')}</span> <code>engramma model use {model.id}</code></span>
          </p>
          </details>
        </li>
      {/each}
    </ul>
  {/if}
{/if}

<style>
  .where {
    margin: 0;
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .warnings p {
    margin: 0 0 2px;
  }
  .warnings ul {
    margin: 0;
    padding: 0 0 0 18px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-width: 100%;
    color: var(--ink);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .models {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .models li {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 5px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--paper-light);
    min-width: 0;
  }
  .who {
    margin: 0;
    font-size: 13.5px;
    overflow-wrap: anywhere;
  }
  .facts {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 18px;
  }
  .facts div {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    max-width: 100%;
  }
  .facts dt {
    color: var(--muted);
    font-size: 11.5px;
  }
  .facts dd {
    margin: 0;
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  /* the commands to copy: the page's words, then each command in code */
  .commands {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 2px 14px;
    font-size: 13px;
  }
  .commands code {
    padding: 2px 8px;
    border-radius: 7px;
    background: var(--surface);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }

  ul.models{width:100%;gap:0}
  ul.models li{padding:14px 0;border-radius:0;border-top:1px solid var(--line);background:transparent}
  .models .facts{gap:16px}

</style>
