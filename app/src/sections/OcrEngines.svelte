<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { documentAddress } from '../lib/address';
  import { navigate } from '../router.svelte';

  type Page = { name: string; group: string; page: number; expected: string; source: string; queries: string[] };
  type Reading = { raw: string; action: string; ms: number; target: string; cite: Record<string, string>; cer: number | null };
  type Engine = {
    model: string; cold: number; warm: number; median: number; cpu: number; rss: number;
    reads: Reading[]; stats: Record<string, Record<string, number>>;
  };
  const names: Record<string, string> = {
    tessdata_fast: 'Tesseract Fast', tessdata: 'Tesseract standard', tessdata_best: 'Tesseract Best',
    tract_mix: 'Tiny → Latin 960 · tract',
    tract_tiny: 'Tiny 960 · tract', ort_tiny: 'Tiny 960 · ORT',
    tract_latin: 'v5 Latin 960 · tract', ort_latin: 'v5 Latin 960 · ORT',
    mobile: 'PP-OCRv5 Latin 960', tiny960: 'Tiny 960', small: 'Small 960', medium: 'Medium 960', tiny: 'Tiny predefinito',
  };
  let { data }: { data: string } = $props();
  const results: { pages: Page[]; engines: Engine[] } = $derived(JSON.parse(data));
  let group = $state('Tutti');
  let index = $state(0);
  const pages = $derived(results.pages.filter(p => group === 'Tutti' || p.group === group));
  const page = $derived(results.pages[index]);
</script>

<section lang="it" aria-label="Confronto motori OCR">
  <h2>Confronto motori OCR</h2>
  <p>Misure locali su CPU · Tesseract, PP-OCRv5 e PP-OCRv6 · 960 indica il lato massimo del rilevatore in pixel.</p>
  {#if results.engines[0]?.stats.Riserva}
    <p>Riserva contiene le 12 nuove pagine di verifica. Gli altri campioni sono già stati esaminati. Tiny → Latin usa il rilevatore v6 e il riconoscitore v5. Nessun invio remoto.</p>
  {:else if results.engines[0]?.stats.Collaudo}
    <p>Collaudo separato su 12 pagine sintetiche. ORT indica ONNX Runtime. I due runtime condividono ritagli e ricostruzione delle tabelle. Nessun invio remoto.</p>
  {/if}
  <label>Campione
    <select bind:value={group} onchange={e => index = results.pages.findIndex(p => e.currentTarget.value === 'Tutti' || p.group === e.currentTarget.value)}>
      {#each Object.keys(results.engines[0]?.stats ?? {}) as g (g)}<option value={g}>{g === 'Nuovi' && results.engines[0]?.stats.Collaudo ? 'Nuovi (serie precedente)' : g}</option>{/each}
    </select>
  </label>
  <div>
    <table>
      <thead><tr><th>Motore</th><th>Esatti</th><th>CER</th><th>Silenziosi</th><th>Numeri esatti</th><th>Errori numerici silenziosi</th><th>FP</th><th>FN</th><th>Revisioni</th><th>Citazioni</th><th>Celle</th><th>Tabelle esatte</th><th>IoU</th></tr></thead>
      <tbody>
        {#each results.engines as e (e.model)}
          {@const s = e.stats[group]}
          {#if s}
            <tr><th>{names[e.model]}</th><td>{s.exact}/{s.n}</td><td>{s.cer}%</td><td>{s.silent}</td>
              <td>{s.num}/{s.nums}</td><td>{s.silentNum}</td><td>{s.fp}/{s.neg}</td><td>{s.fn}/{s.n}</td><td>{s.review}</td>
              <td>{s.hits}/{s.queries}</td><td>{s.total ? s.cells + '/' + s.total : '—'}</td><td>{s.total ? s.full : '—'}</td><td>{s.iou == null ? '—' : s.iou + '%'}</td></tr>
          {/if}
        {/each}
      </tbody>
    </table>
  </div>
  <small>Simulazione con soglia comune, confidenze non calibrate. Silenziosi = pagine positive errate mantenute. FP = negativi mantenuti. FN = positivi scartati. IoU sulle righe con riferimento visivo. Ricerca su tutte le letture.</small>
  <details>
    <summary>Tempi e risorse sull’intera prova</summary>
    <div><table>
      <thead><tr><th>Motore</th><th>Freddo ms</th><th>Caldo ms</th><th>Mediana ms</th><th>CPU s</th><th>Picco OCR MiB</th></tr></thead>
      <tbody>{#each results.engines as e (e.model)}
        <tr><th>{names[e.model]}</th><td>{e.cold}</td><td>{e.warm}</td><td>{e.median}</td><td>{e.cpu}</td><td>{e.rss}</td></tr>
      {/each}</tbody>
    </table></div>
  </details>
  {#if page}
    <label>Pagina
      <select bind:value={index}>
        {#each pages as p (p)}<option value={results.pages.indexOf(p)}>{p.name} · p. {p.page} · {p.expected.split('\n')[0] || 'Senza testo'}</option>{/each}
      </select>
    </label>
    <a href={documentAddress(page.source, { page: page.page })} onclick={navigate}>Apri originale</a>
    <pre>{page.expected || 'Nessun testo atteso'}</pre>
    <div><table>
      <thead><tr><th>Apri copia</th><th>Testo riconosciuto</th><th>Simulazione</th><th>Citazioni p. {page.page}</th></tr></thead>
      <tbody>{#each results.engines as e (e.model)}
        {@const r = e.reads[index]}
        {#if r}
          <tr><th><a href={documentAddress(r.target, { page: page.page })} onclick={navigate}>{names[e.model]}</a></th>
            <td><pre>{r.raw || '—'}</pre></td><td>{r.action}<small>{r.ms} ms · {r.cer == null ? 'controllo' : 'CER ' + r.cer + '%'}</small></td>
            <td>{#each page.queries as q (q)}
              {#if r.cite[q]}<a href={documentAddress(r.target, { page: page.page, passage: r.cite[q] })} onclick={navigate}>{q}</a>
              {:else}<small>{q} assente</small>{/if}
            {/each}</td></tr>
        {/if}
      {/each}</tbody>
    </table></div>
    <small>Risultati statici. Rielaborando le copie si perdono i passaggi sperimentali.</small>
  {/if}
</section>
<style>
  section { border: 1px solid currentColor; border-radius: 12px; padding: 1rem; margin-block: 1rem; }
  h2 { margin-top: 0; }
  select { font: inherit; max-width: 100%; margin-inline-end: 1rem; }
  details { margin-block: 1rem; }
  div { overflow-x: auto; }
  table { width: 100%; text-align: left; border-collapse: collapse; font-variant-numeric: tabular-nums; }
  td, th { padding: .5rem; vertical-align: top; border-bottom: 1px solid color-mix(in srgb, currentColor 18%, transparent); }
  small, td a { display: block; margin-block: .3rem; }
  pre { white-space: pre-wrap; overflow-wrap: anywhere; min-width: 15ch; }
</style>
