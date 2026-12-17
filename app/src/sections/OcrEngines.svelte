<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { documentAddress } from '../lib/address';
  import { navigate } from '../router.svelte';

  type Page = { name: string; group: string; page: number; expected: string; source: string; queries: string[] };
  type Reading = { layout?: string[]; tables?: number; extraTables?: number; controls?: number; tableFP?: number; linked?: number; values?: number; structure?: number; header?: number; numeric?: boolean; cells?: number; total?: number; full?: boolean | number; added?: number; raw: string; action: string; ms: number; target: string; cite: Record<string, string>; cer: number | null };
  type Engine = {
    model: string; controlled?: number[]; cold: number; warm: number; median: number; cpu: number; rss: number;
    reads: Reading[]; stats: Record<string, Record<string, number>>;
  };
  const names: Record<string, string> = {
    tessdata_fast: 'Tesseract Fast', tessdata: 'Tesseract standard', tessdata_best: 'Tesseract Best',
    sla: 'Selezione · SLANet_plus', ruling: 'Selezione · separatori',
    auto_sla: 'Localizzatore · SLANet_plus', heron_sla: 'Heron · SLANet_plus',
    localized: 'Latin · localizzatore', selected: 'Latin · selezione ideale',
    separatori: 'Latin · separatori', tatr: 'Latin · Table Transformer',
    tract_direct: 'DB · Python diretto', tract_db: 'DB · Rust', tract_trunc: 'Rust · troncamento',
    tract_pca: 'Rust · asse principale', tract_rows: 'Rust · righe allineate',
    tract_crop: 'Latin · ritagli Rust', tract_retry: 'Latin + Tiny selettivo',
    tract_mix: 'Tiny → Latin 960 · tract',
    tract_tiny: 'Tiny 960 · tract', ort_tiny: 'Tiny 960 · ORT',
    tract_latin: 'v5 Latin 960 · tract', ort_latin: 'v5 Latin 960 · ORT',
    mobile: 'PP-OCRv5 Latin 960', tiny960: 'Tiny 960', small: 'Small 960', medium: 'Medium 960', tiny: 'Tiny predefinito',
  };
  let { data }: { data: string } = $props();
  type Sampling = { mode: string; input_changed?: number; input_shape?: number; input_max?: number; text: number; numeric: number; passages: number };
  const labels: Record<string, string> = {
    crop: 'Rust rispetto a OpenCV', float: 'Coordinate continue', nearest: 'Dimensioni arrotondate',
    linear: 'Bilineare', white: 'Bordo bianco', resize: 'Ridimensionamento Rust', db: 'DB · espansione diretta',
  };
  type Sample = { at: string; cpu: number; available: number; swap: number; disk: number; pressure: number; swapOut: number };
  const results: { trials?: number; roi?: { model: string; stats: Record<string, number>; drafts: string[] }[]; sample?: Sample; advice?: string; sampling?: Sampling[]; pages: Page[]; engines: Engine[] } = $derived(JSON.parse(data));
  const regions = $derived(!!results.engines[0]?.stats.Regioni);
  const matrices = $derived(regions || !!results.engines[0]?.stats.Matrici);
  const geometry = $derived(!!results.engines[0]?.stats.Griglie);
  const replay = $derived(geometry || results.engines[0]?.model === 'frozen_crop');
  function engineName(model: string) {
    if (model === 'frozen_crop') return 'Base Rust';
    return names[model] ?? labels[model.replace(/^frozen_/, '')] ?? model;
  }
  let group = $state('Tutti');
  let index = $state(0);
  const pages = $derived(results.pages.filter(p => group === 'Tutti' || p.group === group));
  const page = $derived(results.pages[index]);
  let budget = $state<number | undefined>();
  const profiles = $derived([geometry || matrices ? 'tract_rows' : 'tract_crop', 'tessdata_fast'].map(id => results.engines.find(e => e.model === id)));
  const suggested = $derived(profiles.find(e => e && budget != null && e.rss <= budget));
</script>

<section lang="it" aria-label="Confronto motori OCR">
  <h2>Confronto motori OCR</h2>
  {#if geometry || matrices}
    {#if results.engines[0]?.stats.Unioni}
      <p>Unioni contiene dieci pagine nuove. Sviluppo e Regioni sono già note. La selezione simula i rettangoli ideali. Il localizzatore e Heron decidono in automatico. Le due righe Latin senza nome del modello di struttura usano Table Transformer.</p>
      <small>Il giudizio «mantieni» riguarda il testo OCR. Una citazione può aprire una tabella con celle spostate. Le unioni sono misurate prima della conversione in Markdown, che le mostra come spazi vuoti.</small>
    {:else if regions}
      <p>Sviluppo riprende Matrici. Regioni contiene dieci pagine nuove. Il localizzatore cerca le tabelle. La selezione ideale simula chi indica tutte e sole le tabelle con i riquadri esatti. Entrambi usano Table Transformer dopo Latin.</p>
    {:else if matrices}
      <p>Quattro pagine di sviluppo da Griglie. Matrici contiene otto tabelle nuove e due moduli chiave-valore. Le tre varianti Latin condividono il testo OCR. Cambia la ricostruzione delle celle.</p>
    {:else}
    <p>218 pagine già esaminate e 12 nuove in Griglie. Le varianti Latin usano le stesse mappe del rilevatore. Fast legge le immagini originali. Il riallineamento cambia solo il raggruppamento delle righe.</p>
    {/if}
    <details>
      <summary>Risorse e profilo locale</summary>
      <p><strong>{results.advice}</strong></p>
      {#if results.sample}
        {@const m = results.sample}
        <p>Rilevazione locale del {m.at} · CPU occupata {m.cpu}% · {m.available} MiB disponibili · {m.swap} MiB di swap in uso · {m.disk} MiB liberi su disco.</p>
      {/if}
      <small>Fotografia del laboratorio Mac, senza aggiornamento in tempo reale. Con pressione normale, CPU fino al 50%, almeno 1 GiB su disco e nessuna nuova scrittura in swap, la prova riserva 1 GiB e il doppio del picco del lotto. Margini sperimentali. Puoi scegliere Fast, Latin o continuare senza OCR. Nessun profilo applicato, API disattivate.</small>
      <div><table>
        <thead><tr><th>Profilo</th><th>Freddo ms</th><th>Seconda ms</th><th>Terza ms</th><th>CPU s</th><th>Picco MiB</th></tr></thead>
        <tbody>{#each results.engines as e (e.model)}
          {#if e.controlled}<tr><th>{engineName(e.model)}</th>{#each e.controlled as value, i (i)}<td>{value}</td>{/each}</tr>{/if}
        {/each}</tbody>
      </table></div>
      <small>{results.trials === 1 ? 'Un solo processo per profilo sotto il 50% di CPU di sistema. Repliche interrotte per carico elevato.' : 'Mediane di tre processi.'} Stessa fattura, rilevamento incluso. Il simulatore usa i picchi del lotto completo di {results.pages.length} pagine.</small>
    </details>
  {:else if replay}
    <p>Latin · replay su CPU. Poligoni congelati per le varianti di ritaglio. Solo DB ricalcola i poligoni dalle mappe salvate. Prova contiene le 12 pagine di validazione. Nessun invio remoto.</p>
  {:else}
  <p>Misure locali su CPU · Tesseract, PP-OCRv5 e PP-OCRv6 · 960 indica il lato massimo del rilevatore in pixel.</p>
  {#if results.engines[0]?.stats.Prova}
    <p>Prova contiene 12 pagine di validazione separate dalle 206 già esaminate. Latin usa OpenCV come riferimento. Tiny cerca celle mancanti dopo i ritagli Rust. Ogni secondo tentativo richiede revisione.</p>
    {#if results.sampling}
      <details>
        <summary>Ritagli e geometria · tutte le pagine</summary>
        <p>La prima riga confronta Rust con OpenCV. Le altre cambiano un solo passaggio rispetto a Rust. Solo DB ricalcola i poligoni.</p>
        <div><table>
          <thead><tr><th>Variante</th><th>Pixel diversi</th><th>Scarto massimo</th><th>Formati diversi</th><th>Testo</th><th>Numeri</th><th>Passaggi</th></tr></thead>
          <tbody>{#each results.sampling as s (s.mode)}
            <tr><th>{labels[s.mode]}</th><td>{s.input_changed ?? '—'}</td><td>{s.input_max ?? '—'}</td>
              <td>{s.mode === 'db' ? '—' : s.input_shape ?? 0}</td><td>{s.text}</td><td>{s.numeric}</td><td>{s.passages}</td></tr>
          {/each}</tbody>
        </table></div>
        <small>Pixel confrontati dopo il ridimensionamento solo a parità di formato. Le ultime tre colonne contano pagine cambiate. I passaggi includono le coordinate.</small>
      </details>
    {/if}
  {:else if results.engines[0]?.stats.Riserva}
    <p>Riserva contiene le 12 nuove pagine di verifica. Gli altri campioni sono già stati esaminati. Tiny → Latin usa il rilevatore v6 e il riconoscitore v5. Nessun invio remoto.</p>
  {:else if results.engines[0]?.stats.Collaudo}
    <p>Collaudo separato su 12 pagine sintetiche. ORT indica ONNX Runtime. I due runtime condividono ritagli e ricostruzione delle tabelle. Nessun invio remoto.</p>
  {/if}
  {/if}
  {#if matrices || geometry || (!replay && results.engines[0]?.stats.Prova)}
    <details>
      <summary>Simula la scelta del profilo locale</summary>
      <label>Memoria riservata al solo processo OCR (MiB)
        <input type="number" min="0" step="1" bind:value={budget} />
      </label>
      <p aria-live="polite">
        {#if budget == null || budget < 0}Inserisci un budget dopo aver lasciato spazio per sistema, visore e altre attività.
        {:else if suggested}Da provare sul dispositivo → {names[suggested.model]} · picco misurato {suggested.rss} MiB.
        {:else}Puoi continuare senza OCR e rimandare il riconoscimento.{/if}
      </p>
      <small>Simulazione sui picchi di questo lotto. A parità di budget privilegia Latin per le citazioni, poi Fast per i consumi. Nessun requisito minimo stabilito. La scelta resta manuale. Nessuna API attiva o trasmissione.</small>
    </details>
  {/if}
  <label>Campione
    <select bind:value={group} onchange={e => index = results.pages.findIndex(p => e.currentTarget.value === 'Tutti' || p.group === e.currentTarget.value)}>
      {#each Object.keys(results.engines[0]?.stats ?? {}) as g (g)}<option value={g}>{g === 'Nuovi' && results.engines[0]?.stats.Collaudo ? 'Nuovi (serie precedente)' : g}</option>{/each}
    </select>
  </label>
  {#if results.roi && group === 'Unioni' && page}
    <details>
      <summary>Prova esplorativa · rettangolo intero</summary>
      <p>Dopo la validazione abbiamo mantenuto anche i bordi della regione. Le altre tabelle del confronto usano il ritaglio sui testi. Questa prova separata non è indicizzata.</p>
      <div><table>
        <thead><tr><th>Metodo</th><th>Griglie esatte</th><th>Intestazioni</th><th>Tabelle complete</th><th>Valori</th><th>Moduli scambiati</th><th>Passaggi p. {page.page}</th></tr></thead>
        <tbody>{#each results.roi as trial (trial.model)}
          {@const s = trial.stats}
          <tr><th>{engineName(trial.model)}</th><td>{s.structure}/{s.tables}</td><td>{s.header}/{s.tables}</td><td>{s.full}/{s.tables}</td><td>{s.linked}/{s.values}</td><td>{s.tableFP}/{s.controls}</td><td><pre>{trial.drafts[page.page-1]}</pre></td></tr>
        {/each}</tbody>
      </table></div>
    </details>
  {/if}
  {#if matrices}
    <h3>Struttura delle tabelle</h3>
    <div><table>
      <thead><tr><th>Metodo</th><th>Griglie esatte</th><th>Adiacenze corrette / proposte / attese</th><th>Intestazioni</th><th>Valori nella riga e colonna giuste</th><th>Moduli scambiati per tabelle</th><th>Tabelle senza riscontro</th>{#if regions}<th>Tabelle in eccesso</th>{/if}</tr></thead>
      <tbody>{#each results.engines as e (e.model)}
        {@const s = e.stats[group]}
        {#if s}<tr><th>{engineName(e.model)}</th><td>{s.structure}/{s.tables}</td><td>{s.adj} / {s.pred} / {s.edges}</td><td>{s.header}/{s.tables}</td><td>{s.linked}/{s.values}</td><td>{s.controls ? s.tableFP + '/' + s.controls : '—'}</td><td>{s.tableFN}/{s.tables}</td>{#if regions}<td>{s.extraTables}</td>{/if}</tr>{/if}
      {/each}</tbody>
    </table></div>
    <small>La griglia comprende le unioni. Le copie Markdown mostrano uno spazio vuoto nella colonna coperta. I valori sono verificati per nome della riga anche quando manca il titolo. I controlli usano risposte note solo nel laboratorio.</small>
    <h3>Testo, ricerca e contenuto</h3>
  {/if}
  <div>
    <table>
      <thead><tr><th>Motore</th><th>Esatti</th><th>CER</th><th>Silenziosi</th><th>Numeri esatti</th><th>Errori numerici silenziosi</th><th>FP</th><th>FN</th><th>Revisioni</th><th>Citazioni</th><th>Celle</th><th>Tabelle esatte</th><th>IoU</th></tr></thead>
      <tbody>
        {#each results.engines as e (e.model)}
          {@const s = e.stats[group]}
          {#if s}
            <tr><th>{engineName(e.model)}</th><td>{s.exact}/{s.n}</td><td>{s.cer}%</td><td>{s.silent}</td>
              <td>{s.num}/{s.nums}</td><td>{s.silentNum}</td><td>{s.neg ? s.fp + '/' + s.neg : '—'}</td><td>{s.fn}/{s.n}</td><td>{s.review}</td>
              <td>{s.hits}/{s.queries}</td><td>{s.total ? s.cells + '/' + s.total : '—'}</td><td>{s.total ? s.full : '—'}</td><td>{s.iou == null ? '—' : s.iou + '%'}</td></tr>
          {/if}
        {/each}
      </tbody>
    </table>
  </div>
  <small>Simulazione con soglia comune, confidenze non calibrate. Silenziosi = pagine positive errate mantenute. FP = negativi mantenuti. FN = positivi scartati. {#if regions}Un modulo conta se contiene il centro di una griglia proposta. Abbinamento delle tabelle uno a uno con IoU almeno 50%. IoU media dei passaggi, zero per tabelle senza riscontro. Una posizione imprecisa può contare sia come mancanza sia come eccesso.{:else if matrices}FP testo senza controlli negativi. IoU sul riquadro delle otto tabelle di Matrici, zero se assenti.{:else}IoU sulle righe con riferimento visivo.{/if} Ricerca su tutte le letture.</small>
  {#if !replay}
  <details>
    <summary>Tempi e risorse sull’intera prova</summary>
    <div><table>
      <thead><tr><th>Motore</th><th>Freddo ms</th><th>Caldo ms</th><th>Mediana ms</th><th>CPU s</th><th>Picco OCR MiB</th></tr></thead>
      <tbody>{#each results.engines as e (e.model)}
        <tr><th>{engineName(e.model)}</th><td>{e.cold}</td><td>{e.warm}</td><td>{e.median}</td><td>{e.cpu}</td><td>{e.rss}</td></tr>
      {/each}</tbody>
    </table></div>
  </details>
  {/if}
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
          <tr><th><a href={documentAddress(r.target, { page: page.page })} onclick={navigate}>{engineName(e.model)}</a></th>
            <td><pre>{r.raw || '—'}</pre></td><td>{r.action}
              {#if regions}
                {#each r.layout ?? [] as description, i (i)}<small>Tabella {i+1} · {description}</small>{/each}
                {#if r.controls}<small>Moduli scambiati per tabelle {r.tableFP}/{r.controls}</small>{/if}
                {#if r.extraTables}<small>Tabelle in eccesso {r.extraTables}</small>{/if}
                {#if r.tables}<small>Griglie {r.structure}/{r.tables} · intestazioni {r.header}/{r.tables} · valori associati {r.linked}/{r.values}</small>
                  <small>Celle {r.cells}/{r.total} · tabelle esatte {r.full}/{r.tables}</small>{/if}
              {:else}
              {#if r.tableFP != null}<small>{r.tableFP ? 'Modulo scambiato per tabella' : 'Modulo senza tabella'}</small>{/if}
              {#if r.values}<small>Griglia {r.structure ? 'esatta' : 'errata o assente'} · intestazione {r.header ? 'esatta' : 'errata o assente'} · valori associati {r.linked}/{r.values}</small>{/if}
              {#if r.total}<small>Celle {r.cells}/{r.total} · tabella {r.full ? 'esatta' : 'incompleta o errata'}</small>{/if}
              {/if}
              {#if r.numeric != null}<small>Sequenza numerica {r.numeric ? 'esatta' : 'diversa'}</small>{/if}
              {#if r.added != null}<small>Seconda detection Tiny · celle aggiunte {r.added}</small>{/if}
              <small>{#if !replay}{r.ms} ms · {/if}{r.cer == null ? 'controllo' : 'CER ' + r.cer + '%'}</small></td>
            <td>{#each page.queries as q (q)}
              {#if r.cite[q]}<a href={documentAddress(r.target, { page: page.page, passage: r.cite[q] })} onclick={navigate}>{q}</a>
              {:else}<small>{q} assente</small>{/if}
            {/each}</td></tr>
        {/if}
      {/each}</tbody>
    </table></div>
    {#if geometry}<small>Il confronto di numeri e celle usa le risposte attese, disponibili solo nel laboratorio. La decisione simulata usa esclusivamente i segnali OCR.</small>{/if}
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
