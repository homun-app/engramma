<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { api } from '../../api/client';
  import { apiPath, paths } from '../../api/paths';
  import type { components } from '../../api/schema';
  import { t } from '../../i18n';
  import { simd } from '../../lib/browserFast';

  type Action = components['schemas']['OcrAction'];
  let status = $state<components['schemas']['OcrStatus']>();
  let busy = $state<Action>();
  let error = $state('');
  const controller = new AbortController();
  onDestroy(() => controller.abort());
  const supported = simd() && !!navigator.locks;
  const check = (found: boolean) => found ? t('ocr.ok') : t('ocr.missing');

  async function manage(action: Action) {
    if (busy) return;
    busy = action;
    error = '';
    const request = (a: Action) => api.send('POST', apiPath(paths.ocr), { action: a }, {
      signal: controller.signal, timeoutMs: 135000, unreachable: false,
    });
    try {
      status = await request(action);
    } catch (e) {
      error = t('ocr.error') + (e instanceof Error ? ' ' + e.message : '');
      if (action !== 'verify' && !controller.signal.aborted) status = await request('verify').catch(() => undefined);
      else status = undefined;
    } finally {
      busy = undefined;
    }
  }
</script>

<p>{t('ocr.intro')}</p>
<div class="actions">
  <button type="button" class="button-quiet" disabled={!!busy} onclick={() => manage('verify')}>{t('ocr.verify')}</button>
  {#if busy}<span role="status">{t(busy.startsWith('install') ? 'ocr.downloading' : 'ocr.busy')}</span>{/if}
</div>
{#if error}<p role="alert">{error}</p>{/if}
{#if status}
  {@const native = status.tesseract && status.poppler && status.native_languages}
  {@const complete = status.core && status.ita && status.eng}
  {@const latin = status.latin_detector && status.latin_recognizer}
  <p role="status"><strong>{t(status.mode === 'latin' ? latin && status.poppler ? 'ocr.latinActive' : 'ocr.latinMissing' : status.mode === 'invalid' ? 'ocr.error' : status.mode === 'off' ? 'ocr.off' : status.mode === 'browser'
    ? complete && supported ? 'ocr.active' : 'ocr.incomplete'
    : native ? 'ocr.system' : 'ocr.unavailable')}</strong></p>
  <details>
    <summary>{t('six.technical')}</summary>
  <div class="grid">
    <div>
      <h3>Fast · PDF.js</h3>
      <p>{t('ocr.package')}</p>
      <ul>
        <li>WebAssembly SIMD + Web Locks · {check(supported)}</li>
        <li>Tesseract.js-core 7.0.0 (5.1.0-288) · {check(status.core)}</li>
        <li>ita · {check(status.ita)} · eng · {check(status.eng)}</li>
      </ul>
      <div class="actions">
        {#if !complete}
          <button type="button" class="button" disabled={!!busy || !supported} onclick={() => manage('install')}>{t(status.managed ? 'ocr.repair' : 'ocr.install')}</button>
        {:else if status.mode !== 'browser'}
          <button type="button" class="button" disabled={!!busy || !supported} onclick={() => manage('browser')}>{t('ocr.use')}</button>
        {/if}
        {#if status.managed}
          <button type="button" class="button-quiet" disabled={!!busy} onclick={() => manage('remove')}>{t('ocr.remove')}</button>
        {/if}
      </div>
    </div>
    <div>
      <h3>Latin · PP-OCRv5</h3>
      <p>{t('ocr.latinPackage')}</p>
      <ul>
        <li>Poppler (pdftoppm) · {check(status.poppler)}</li>
        <li>{t('ocr.detector')} · {check(status.latin_detector)}</li>
        <li>{t('ocr.recognizer')} · {check(status.latin_recognizer)}</li>
      </ul>
      <div class="actions">
        {#if !latin}
          <button type="button" class="button" disabled={!!busy || !status.poppler} onclick={() => manage('installlatin')}>{t(status.latin_managed ? 'ocr.latinRepair' : 'ocr.latinInstall')}</button>
        {:else if status.mode !== 'latin'}
          <button type="button" class="button" disabled={!!busy || !status.poppler} onclick={() => manage('latin')}>{t('ocr.latinUse')}</button>
        {/if}
        {#if status.latin_managed}
          <button type="button" class="button-quiet" disabled={!!busy} onclick={() => manage('removelatin')}>{t('ocr.latinRemove')}</button>
        {/if}
      </div>
    </div>
    <div>
      <h3>SLANet_plus</h3>
      <p>{t('ocr.plusPackage')}</p>
      <ul>
        <li>SHA-256 · {t(status.slanet ? 'ocr.verified' : status.slanet_managed ? 'ocr.damaged' : 'ocr.absent')}</li>
        {#if !latin || !status.poppler || status.mode !== 'latin'}<li>{t('ocr.plusNeedsLatin')}</li>{/if}
      </ul>
      <div class="actions">
        {#if !status.slanet}
          <button type="button" class="button" disabled={!!busy} onclick={() => manage('installslanet')}>{t(status.slanet_managed ? 'ocr.plusRepair' : 'ocr.plusInstall')}</button>
        {/if}
        {#if status.slanet_managed}
          <button type="button" class="button-quiet" disabled={!!busy} onclick={() => manage('removeslanet')}>{t('ocr.plusRemove')}</button>
        {/if}
      </div>
    </div>
    <div>
      <h3>{t('ocr.native')}</h3>
      <p>{t('ocr.external')}</p>
      <ul>
        <li>Tesseract · {check(status.tesseract)}</li>
        <li>Poppler (pdftoppm) · {check(status.poppler)}</li>
        <li>Fast ita + eng · {check(status.native_languages)}</li>
      </ul>
      {#if native && status.mode !== 'native'}
        <button type="button" class="button-quiet" disabled={!!busy} onclick={() => manage('native')}>{t('ocr.select')}</button>
      {/if}
    </div>
  </div>
  <p>{t('ocr.hardware', { cpu: status.threads, ram: status.ram_mib ?? '—', disk: status.free_mib ?? '—' })}</p>
  <p>{t(status.pressure == null ? 'ocr.unknown' : status.pressure ? 'ocr.pressure' : 'ocr.normal')}
    {t(status.free_mib != null && status.free_mib < 13 ? 'ocr.disk' : status.pressure || status.threads < 3 ? 'ocr.wait' : 'ocr.try')}</p>
  </details>
  {#if status.mode !== 'off'}
    <button type="button" class="button-quiet" disabled={!!busy} onclick={() => manage('disable')}>{t('ocr.disable')}</button>
  {/if}
{/if}

<style>
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 19rem), 1fr)); gap: 1rem; }
  .actions { display: flex; flex-wrap: wrap; align-items: center; gap: .6rem; }
  h3 { font-size: 1rem; margin: 0; }
  p, li { font-size: .92rem; line-height: 1.5; }
  ul { padding-left: 1.1rem; }
</style>
