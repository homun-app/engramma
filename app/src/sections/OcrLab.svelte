<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { documentAddress } from '../lib/address';
  import { navigate } from '../router.svelte';

  type Trial = {
    name: string; page: number; mode: number; kind: string;
    source: string; target: string; before: string; after: string;
    raw?: string; expected?: string; error?: number | null;
    ms?: number; rss?: number; render?: number; renderMem?: number;
    queries?: string[];
  };
  let { data }: { data: string } = $props();
  const trials: Trial[] = $derived(JSON.parse(data));
  let index = $state(0);
  const trial = $derived(trials[index]);
</script>

{#if trial}
  <section lang="it" aria-label="Prova OCR">
    <h2>Tesseract · italiano + inglese</h2>
    <p>Risultati al primo import. Le modifiche successive sono visibili nel lettore.</p>
    <label>Documento e modalità
      <select bind:value={index}>
        {#each trials as row, i (i)}
          <option value={i}>{row.name} · p. {row.page} · {row.raw === undefined ? row.kind : row.mode === 6 ? 'Blocco unico' : 'Automatica'}</option>
        {/each}
      </select>
    </label>
    {#if trial.raw !== undefined}
      <p><strong>{trial.error == null ? (trial.raw ? 'Testo spurio' : 'Nessun testo') : 'Errore caratteri ' + trial.error + '%'}</strong>
        · OCR {trial.ms} ms / {trial.rss} MiB · Rendering {trial.render} ms / {trial.renderMem} MiB</p>
    {:else}
      <p>Pagina esclusa dall’OCR · {trial.kind}</p>
    {/if}
    <p>Ricerche con citazione di questa pagina dopo la prova · <strong>{trial.queries?.join(' · ') || 'nessuna'}</strong></p>
    <div class="columns">
      {#if trial.raw !== undefined}
        <div>Testo atteso<pre>{trial.expected || '—'}</pre></div>
        <div>Testo di Tesseract<pre>{trial.raw || '—'}</pre></div>
      {/if}
      <div><a href={documentAddress(trial.source, { page: trial.page })} onclick={navigate}>Apri originale</a><pre>{trial.before || '—'}</pre></div>
      <div><a href={documentAddress(trial.target, { page: trial.page })} onclick={navigate}>{trial.source === trial.target ? 'Documento invariato' : 'Apri copia OCR'}</a><pre>{trial.after || '—'}</pre></div>
    </div>
    <small>I passaggi indicizzati possono includere pagine adiacenti. Errore sul testo grezzo con spazi normalizzati. Memoria di picco per processo.</small>
  </section>
{/if}

<style>
  section { border: 1px solid currentColor; border-radius: 12px; padding: 1rem; margin-block: 1rem; }
  h2 { margin: 0; }
  select { max-width: 100%; font: inherit; }
  .columns { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 22rem), 1fr)); gap: .75rem; }
  pre { background: color-mix(in srgb, currentColor 5%, transparent); padding: .75rem; white-space: pre-wrap; overflow-wrap: anywhere; max-height: 15rem; overflow: auto; }
</style>
