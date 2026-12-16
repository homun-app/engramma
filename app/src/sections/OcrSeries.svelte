<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { documentAddress } from '../lib/address';
  import { navigate } from '../router.svelte';

  type Reading = { raw: string; ms: number; rss: number; cite?: string };
  type Row = {
    axis: string; level: number; value: string; page: number;
    first: Reading; second: Reading; peak: number; both: number;
    action: 'rivedi' | 'astieni' | 'mantieni';
  };
  type Series = {
    label: string; split: string; expected: string; source: string;
    first: string; second: string; rows: Row[];
  };
  let { data }: { data: string } = $props();
  const series: Series[] = $derived(JSON.parse(data).series);
  let index = $state(0);
  let axis = $state<string>();
  const group = $derived(series[index]);
  const rows = $derived(group?.rows.filter(r => !r.level || r.axis === (axis ?? group?.rows[1]?.axis)) ?? []);

  function reason(r: Row) {
    if (!r.first.raw) return r.second.raw ? 'Testo solo al secondo tentativo' : 'Entrambi vuoti';
    if (r.both) return 'Almeno una parola supera entrambi i controlli';
    return r.action === 'rivedi' ? 'Nessuna parola soddisfa insieme i due criteri' : 'Nessuna parola idonea';
  }
</script>

{#if group}
  {#snippet reading(r: Reading, target: string, page: number)}
    <a href={documentAddress(target, { page })} onclick={navigate}>{r.raw || 'Vuoto'}</a>
    <small>{r.ms} ms · {r.rss} MiB</small>
    {#if group.expected}
      {#if r.cite}
        <a href={documentAddress(target, { page, passage: r.cite })} onclick={navigate}>Citazione p. {page}</a>
      {:else}
        <small>Nessuna citazione</small>
      {/if}
    {/if}
  {/snippet}
  <section lang="it" aria-label="Degradazione progressiva">
    <h2>Degradazione progressiva</h2>
    <label>Campione
      <select bind:value={index}>
        {#each series as s, i (s.source)}
          <option value={i}>{s.split} · {s.label}</option>
        {/each}
      </select>
    </label>
    <label>Fattore
      <select bind:value={axis}>
        {#each group.rows.filter(r => r.level === 1) as r (r.axis)}
          <option>{r.axis}</option>
        {/each}
      </select>
    </label>
    <p>Tesseract ita+eng · primo tentativo a blocco, secondo su una riga con contrasto e nitidezza.
      Se il primo contiene testo, il secondo serve solo al confronto.</p>
    <p><strong>Proposta senza riferimento</strong> · confidenza ≥ 70 e altezza ≤ 10% sulla stessa parola alfanumerica.
      Il testo comparso solo al secondo tentativo richiede revisione.</p>
    <p><strong>Atteso</strong> · {group.expected || 'nessun testo'}.
      Le citazioni cercano il testo atteso nella copia e nella pagina indicate.</p>
    <div>
      <table>
        <thead><tr><th>Livello</th><th>Primo</th><th>Secondo</th><th>Proposta</th><th>Con riferimento</th></tr></thead>
        <tbody>
          {#each rows as r (r.page)}
            <tr>
              <th><a href={documentAddress(group.source, { page: r.page })} onclick={navigate}>{r.level ? 'L' + r.level + ' · ' + r.value : 'Base'}</a></th>
              <td>{@render reading(r.first, group.first, r.page)}</td>
              <td>{@render reading(r.second, group.second, r.page)}</td>
              <td><strong>{r.action}</strong><small>{reason(r)}</small>
                {#if r.first.raw}<small>Picco {r.peak} · idonee {r.both}</small>{/if}
              </td>
              <td>{#if !group.expected}
                {r.first.raw || r.second.raw ? 'Rumore' : 'Pulito'}
              {:else if r.first.raw === group.expected}
                {r.second.raw === group.expected ? 'Entrambi esatti' : 'Il secondo peggiora'}
              {:else}
                {r.second.raw === group.expected ? 'Recupero esatto' : 'Nessuno esatto'}
              {/if}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <small>Livello → originale · testo → copia TSV · memoria di picco per processo. Misure statiche, non rielaborare le copie.</small>
  </section>
{/if}

<style>
  section { border: 1px solid currentColor; border-radius: 12px; padding: 1rem; margin-block: 1rem; }
  h2 { margin-top: 0; }
  select { font: inherit; max-width: 100%; margin-inline-end: 1rem; }
  div { overflow-x: auto; }
  table { width: 100%; text-align: left; border-collapse: collapse; }
  td, th { padding: .6rem; vertical-align: top; border-bottom: 1px solid color-mix(in srgb, currentColor 18%, transparent); }
  small { display: block; margin-block: .3rem; }
</style>
