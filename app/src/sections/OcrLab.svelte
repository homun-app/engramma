<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { documentAddress } from '../lib/address';
  import { navigate } from '../router.svelte';

  type Result = {
    target: string; after: string; raw?: string; error?: number | null;
    ms?: number; rss?: number; queries?: Record<string, string>; errors?: string[]; order?: boolean;
    checks?: {
      alerts: { kind: string; message: string }[];
      table: string | null; total: string | null; unit: boolean | null; sum: string | null;
    };
    quantities?: number; amounts?: number;
  };
  type Trial = Result & {
    name: string; page: number; mode: number; kind: string;
    source: string; before: string; expected?: string; render?: number; renderMem?: number;
    direct: Result & {
      retries?: (Result & {
        label: string; decision: 'primo' | 'rivedi' | 'astieni';
        proposal: { peak: number; eligible: number; both: number };
      })[];
      proposal?: {
        action: 'mantieni' | 'rivedi' | 'astieni';
        eligible: number; strong: number; small: number; both: number;
        peak: number; minHeight: number;
      };
      preview?: string; words?: [string, [number, number, number, number]][]; rotate?: number;
      confidence?: number | null; ink?: number[];
    };
  };
  let { data }: { data: string } = $props();
  const trials: Trial[] = $derived(JSON.parse(data));
  let index = $state(0);
  const trial = $derived(trials[index]);
  const direct = $derived(trial?.direct);
  const receipt = $derived(trial?.name.startsWith('ricevuta'));
  let boxes = $state(true);
</script>

{#snippet result(row: Result, title: string)}
  <div>
    <h3><a href={documentAddress(row.target, { page: trial?.page })} onclick={navigate}>{title}</a></h3>
    {#if row.raw !== undefined}
      <strong>{row.error == null ? (row.raw ? 'Testo spurio' : 'Nessun testo') : 'Errore caratteri ' + row.error + '%'}</strong>
      · {row.ms} ms / {row.rss} MiB
      <details><summary>Testo grezzo</summary><pre>{row.raw || '—'}</pre></details>
    {/if}
    <pre>{row.after || '—'}</pre>
    {#if row.checks}
      {@const checks = row.checks}
      <h4>Controlli senza valori attesi</h4>
      {#if checks.alerts.length}
        <ul class="warnings">
          {#each checks.alerts as alert, i (i)}
            <li>{alert.message}</li>
          {/each}
        </ul>
      {:else}
        <p>Nessuna anomalia rilevata nei controlli eseguiti.</p>
      {/if}
      {#if checks.unit === false}
        <p>Senza prezzi unitari il calcolo non verifica le quantità.</p>
      {/if}
      {#if checks.sum === null}<p>Somma non verificabile.</p>{:else}<p>Somma degli importi letti · {checks.sum}</p>{/if}
      {#if checks.table}
        <a href={documentAddress(row.target, { page: trial?.page, passage: checks.table })} onclick={navigate}>Apri tabella</a>
      {/if}
      {#if checks.total}
        <a href={documentAddress(row.target, { page: trial?.page, passage: checks.total })} onclick={navigate}>Apri totale</a>
      {/if}
      <h4>Confronto con i valori attesi</h4>
    {/if}
    {#if row.order !== undefined}
      <p>Valori presenti una sola volta · quantità {row.quantities}/3 · prezzi e importi di riga {row.amounts}/6</p>
      <p>Ordine delle etichette · {row.order ? 'corretto' : 'da verificare'}</p>
    {/if}
    {#if row.errors}
      {#if row.errors.length}
        <ul>{#each row.errors as error, i (i)}<li>{error}</li>{/each}</ul>
      {:else}
        <p>{receipt ? 'Campi e tabella corretti (16 celle)' : 'Tabella corretta (9 celle)'}</p>
      {/if}
    {/if}
    <strong>Citazioni</strong>
    {#each Object.entries(row.queries ?? {}) as [term, passage] (term)}
      <a href={documentAddress(row.target, { page: trial?.page, passage })} onclick={navigate}>{term}</a>
    {:else}
      nessuna
    {/each}
  </div>
{/snippet}

{#if trial && direct}
  <section lang="it" aria-label="Prova OCR">
    <h2>Tesseract · italiano + inglese</h2>
    <p>Risultati al primo import. Apri una citazione per vedere il passaggio nel lettore.</p>
    <label>Documento e modalità PDF
      <select bind:value={index}>
        {#each trials as row, i (i)}
          <option value={i}>{row.name} · p. {row.page} · {row.raw === undefined ? row.kind : row.mode === 6 ? 'Blocco unico' : 'Automatica'}</option>
        {/each}
      </select>
    </label>
    {#if receipt}
      <p>Ricevuta sintetica · cerca LAGUNA583, 17/09/2026, Borea, Vaso, Piatto e 158,50.
        {#if trial.name === 'ricevuta-livello.pdf'}
          Il livello invisibile ripete LAGUNA583 e aggiunge Olmo. Entrambi sono attesi una sola volta.
        {:else if trial.name !== 'ricevuta.pdf'}
          Foto simulata con prospettiva, illuminazione irregolare e compressione.
        {/if}
      </p>
    {/if}
    {#if trial.raw !== undefined}
      <p>Rendering {trial.render} ms / {trial.renderMem} MiB · TSV con blocco unico ·
        {direct.confidence == null ? 'Orientamento ignoto, nessuna rotazione' : 'Correzione oraria ' + direct.rotate + '° · confidenza OSD ' + direct.confidence}</p>
      {#if trial.kind === 'digital'}<p>OCR forzato per la prova. Solo la copia TSV conserva anche il livello incompleto.</p>{/if}
    {:else}
      <p>Pagina esclusa dall’OCR · {trial.kind}</p>
    {/if}
    {#if direct.proposal}
      {@const decision = direct.proposal}
      <section aria-label="Astensione TSV">
        <h3>Proposta TSV · {decision.action === 'mantieni' ? 'Mantieni il testo' :
          decision.action === 'rivedi' ? 'Revisione manuale' : 'Astieniti dall’indicizzazione OCR'}</h3>
        <p>Senza riferimento · Riquadri con lettere o cifre · {decision.eligible}.
          {#if decision.eligible}
            Punteggio ≥ 70 · {decision.strong} (massimo {decision.peak.toLocaleString('it-IT')}).
            Altezza ≤ 10% della pagina orientata · {decision.small} (minima {decision.minHeight.toLocaleString('it-IT')}%).
            Riquadri che soddisfano entrambi i criteri · {decision.both}.
          {:else if direct.raw}
            Solo simboli.
          {:else}
            Nessun testo riconosciuto. La pagina potrebbe essere illeggibile.
          {/if}
        </p>
        <small>Basta un riquadro con entrambi i segnali per mantenere il testo.
          Se i segnali sono separati o ne compare uno solo, proponiamo la revisione.
          Soglie sperimentali. La simulazione lascia invariati i passaggi.</small>
        <h4>Testo riconosciuto · TSV</h4>
        <pre>{direct.raw || '—'}</pre>
        <p>Con riferimento · {trial.expected ? 'testo presente' : 'immagine senza testo'} ·
          {decision.action === 'rivedi' ? 'da verificare' :
            decision.action === 'astieni' ? (trial.expected ? 'rischio di perdere testo valido' : 'astensione corretta') :
            (trial.expected ? 'pagina conservata, verificare la trascrizione' : 'testo spurio accettato')}</p>
      </section>
    {/if}
    {#if direct.retries}
      <section aria-label="Recupero OCR">
        <h3>Secondo tentativo · confronto tra strategie</h3>
        <p>Solo il laboratorio indicizza ogni prova su una copia separata.
          Le proposte usano il testo grezzo senza consultare i valori attesi.</p>
        <div class="columns">
          <div>
            <h4>Primo risultato · TSV</h4>
            <pre>{direct.raw || 'Nessun testo'}</pre>
            <p>{direct.ms} ms / {direct.rss} MiB · orientamento incluso</p>
          </div>
          <div>
            <h4>Con riferimento · testo atteso</h4>
            <pre>{trial.expected || 'Nessun testo'}</pre>
          </div>
        </div>
        {#key trial}
          {#each direct.retries as retry, i (retry.label)}
            <details open={i === 0}>
              <summary>{retry.label} · {retry.decision === 'primo' ? 'Conserva la proposta iniziale' :
                retry.decision === 'rivedi' ? 'Revisione manuale' : 'Astensione'}</summary>
              <p>{retry.decision === 'primo' ? 'Il primo TSV contiene già testo. Prova forzata solo per confronto.' :
                retry.decision === 'rivedi' ? 'Solo il secondo tentativo produce testo. Serve conferma prima di usarlo.' :
                'Entrambi i tentativi sono vuoti. Una scansione illeggibile resta possibile.'}</p>
              <pre>{retry.raw || 'Nessun testo'}</pre>
              {#if retry.proposal.eligible}
                <p>Punteggio massimo alfanumerico {retry.proposal.peak.toLocaleString('it-IT')} ·
                  riquadri che rispettano entrambe le soglie sperimentali (≥ 70 e altezza ≤ 10%) · {retry.proposal.both}.
                  Questi segnali da soli non confermano la lettura.</p>
              {/if}
              {@render result(retry, 'Apri copia del secondo tentativo')}
            </details>
          {/each}
        {/key}
        <small>Costo aggiuntivo per variante, preparazione inclusa. Si riusa la pagina orientata.</small>
      </section>
    {/if}
    {#if direct.checks}
      <p>Una tabella per pagina, senza sconti o imposte aggiuntive. Solo nel TSV segnaliamo
        punteggi sotto 70/100 per valori identificabili una sola volta. Il punteggio non è
        una probabilità. I controlli lasciano invariato il testo.</p>
    {/if}
    <div class="columns">
      {@render result(trial, 'PDF intermedio')}
      {@render result(direct, 'TSV diretto')}
    </div>
    <div class="columns">
      <div>
        <h3><a href={documentAddress(trial.source, { page: trial?.page })} onclick={navigate}>Apri originale</a></h3>
        <pre>{trial.before || '—'}</pre>
        {#if trial.raw !== undefined}
          Testo atteso<pre>{trial.expected || '—'}</pre>
        {/if}
      </div>
      {#if direct.preview}
        <div>
          <label><input type="checkbox" bind:checked={boxes} /> Riquadri TSV · {direct.words?.length} parole</label>
          {#if direct.ink}<p>Sovrapposizione con l’inchiostro (IoU) · media {direct.ink[1]}% · minima {direct.ink[0]}%</p>{/if}
          <svg viewBox="0 0 1500 2100" role="img" aria-label="Riquadri delle parole sulla pagina originale">
            <image href={'/' + direct.preview} width="1500" height="2100" />
            {#if boxes}
              {#each direct.words ?? [] as [word, b], i (i)}
                <rect x={1500*b[0]} y={2100*b[1]} width={1500*(b[2]-b[0])} height={2100*(b[3]-b[1])}
                  fill="none" stroke="#0072db" stroke-width="3"><title>{word}</title></rect>
              {/each}
            {/if}
          </svg>
        </div>
      {/if}
    </div>
    <small>Errore sul testo grezzo con spazi normalizzati. Picco per processo. I passaggi PDF possono includere pagine adiacenti.</small>
  </section>
{/if}

<style>
  section { border: 1px solid currentColor; border-radius: 12px; padding: 1rem; margin-block: 1rem; }
  .warnings { border-inline-start: 3px solid #c88621; padding-inline-start: 1.5rem; }
  h2 { margin: 0; }
  summary { cursor: pointer; padding-block: .5rem; }
  select { max-width: 100%; font: inherit; }
  .columns { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 22rem), 1fr)); gap: .75rem; }
  a { margin-inline-end: .5rem; }
  svg { display: block; width: 100%; }
  pre { background: color-mix(in srgb, currentColor 5%, transparent); padding: .75rem; white-space: pre-wrap; overflow-wrap: anywhere; max-height: 15rem; overflow: auto; }
</style>
