<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The whole memory in one file: out of this Engramma, and into a new one.
     Each way is two steps. Out: the server writes the file, then the person
     saves it — a plain link, so the browser asks or keeps it where it always
     does, and a memory is never held in the page. In: the server checks the
     file and says what it holds, and only the person's word puts it in its
     place. A memory that is not empty is never written over: the page says
     which one is in the way, and offers nothing to press. -->

<script lang="ts">
  import { onDestroy } from 'svelte';
  import { ApiError, api } from '../../api/client';
  import { apiPath, paths } from '../../api/paths';
  import type { components } from '../../api/schema';
  import { lang, momentInWords, t, tCount } from '../../i18n';

  type Out = components['schemas'];

  /** As long as a big memory on a slow disk may take. */
  const HOURS = 2 * 60 * 60 * 1000;

  let busy = $state<'export' | 'check' | 'import'>();
  let error = $state<{ of: 'export' | 'import'; message: string }>();
  let ready = $state<Out['TransferExportOut']>();
  let saved = $state(false);
  let found = $state<Out['TransferImportOut']>();
  let imported = $state(false);
  let picker = $state<HTMLInputElement>();

  const controller = new AbortController();
  onDestroy(() => controller.abort());
  const options = { signal: controller.signal, timeoutMs: HOURS, unreachable: false };

  const taken = $derived(found?.cells.filter((cell) => cell.place === 'taken') ?? []);

  /** One act at a time; what goes wrong is said under the half it belongs to. */
  async function act(step: 'export' | 'check' | 'import', work: () => Promise<void>): Promise<void> {
    if (busy) return;
    busy = step;
    error = undefined;
    try {
      await work();
    } catch (e) {
      if (!(e instanceof ApiError)) throw e;
      if (!controller.signal.aborted) error = { of: step === 'export' ? 'export' : 'import', message: e.message };
    } finally {
      busy = undefined;
    }
  }

  const prepare = (): Promise<void> =>
    act('export', async () => {
      ready = undefined;
      saved = false;
      ready = await api.send('POST', apiPath(paths.transferExport), {}, options);
    });

  /** The link is good once: the server hands the file over and forgets it. */
  function taking(): void {
    setTimeout(() => {
      ready = undefined;
      saved = true;
    });
  }

  function choose(event: Event & { currentTarget: HTMLInputElement }): void {
    const file = event.currentTarget.files?.[0];
    // the same file can be chosen again after a refusal
    event.currentTarget.value = '';
    if (!file) return;
    void act('check', async () => {
      found = undefined;
      imported = false;
      found = await api.upload(apiPath(paths.transferImport), file, file.name, options);
    });
  }

  const apply = (): Promise<void> =>
    act('import', async () => {
      await api.send('POST', apiPath(paths.transferApply), {}, options);
      found = undefined;
      imported = true;
    });

  function size(bytes: number): string {
    const figures = (value: number): string => value.toLocaleString(lang.current, { maximumFractionDigits: 1 });
    return bytes >= 1_000_000_000
      ? t('settings.models.size.gb', { n: figures(bytes / 1_000_000_000) })
      : t('settings.models.size.mb', { n: figures(Math.max(bytes / 1_000_000, 0.1)) });
  }
</script>

{#snippet contents(cells: Out['TransferCellOut'][])}
  <ul>
    {#each cells as cell (cell.name)}
      <li><strong dir="auto">{cell.name}</strong> · {tCount(cell.count, cell.kind === 'documents' ? 'six.documents' : 'home.sky.notes')}</li>
    {/each}
  </ul>
{/snippet}

<p class="said">{t('settings.transfer.intro')}</p>

<div class="half">
  <h3>{t('settings.transfer.export')}</h3>
  <p class="hint">{t('settings.transfer.exportHint')}</p>
  {#if ready}
    {@render contents(ready.cells)}
    {#if ready.missing_originals > 0}
      <p class="said">{tCount(ready.missing_originals, 'settings.transfer.missing')}</p>
    {/if}
    <div>
      <a class="button" href={apiPath(paths.transferFile)} download={ready.file} onclick={taking}>
        {t('settings.transfer.save', { size: size(ready.bytes) })}
      </a>
    </div>
  {:else}
    <div>
      <button type="button" class="button" disabled={!!busy} onclick={prepare}>{t('settings.transfer.export')}</button>
    </div>
  {/if}
  {#if busy === 'export'}<p role="status">{t('settings.transfer.preparing')}</p>{/if}
  {#if saved}<p role="status">{t('settings.transfer.saved')}</p>{/if}
  {#if error?.of === 'export'}<p role="alert">{t('settings.transfer.exportFailed')} <span lang="en">{error.message}</span></p>{/if}
  <p class="hint warn">{t('settings.transfer.plain')}</p>
</div>

<div class="half">
  <h3>{t('settings.transfer.import')}</h3>
  <p class="hint">{t('settings.transfer.importHint')}</p>
  {#if found}
    <p class="said">{t('settings.transfer.from', { device: found.device, when: momentInWords(found.made_at) })}</p>
    {@render contents(found.cells)}
    {#if taken.length > 0}
      <p role="alert">{t('settings.transfer.taken', { names: taken.map((cell) => cell.name).join(', ') })}</p>
    {:else if !found.ready}
      <p role="status">{t('settings.transfer.same')}</p>
    {/if}
  {/if}
  <div class="actions">
    {#if found?.ready}
      <button type="button" class="button" disabled={!!busy} onclick={apply}>{t('settings.transfer.apply')}</button>
    {/if}
    <input type="file" accept=".engramma" aria-label={t('settings.transfer.choose')} bind:this={picker} onchange={choose} hidden />
    <button type="button" class="button-quiet" disabled={!!busy} onclick={() => picker?.click()}>
      {t(found ? 'settings.transfer.another' : 'settings.transfer.choose')}
    </button>
  </div>
  {#if busy === 'check'}<p role="status">{t('settings.transfer.checking')}</p>{/if}
  {#if busy === 'import'}<p role="status">{t('settings.transfer.importing')}</p>{/if}
  {#if imported}
    <!-- a whole load on purpose: every page reads the memory that arrived -->
    <p role="status">{t('settings.transfer.imported')} <a href="/">{t('settings.transfer.open')} →</a></p>
  {/if}
  {#if error?.of === 'import'}<p role="alert">{t('settings.transfer.importFailed')} <span lang="en">{error.message}</span></p>{/if}
</div>

<style>
  .half {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
    min-width: 0;
  }
  h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .said {
    font-size: 13.5px;
  }
  ul {
    margin: 0;
    padding-left: 18px;
    font-size: 13.5px;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
