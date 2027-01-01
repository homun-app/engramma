<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- Impostazioni — the Settings: four parts under the title of the page,
      each a section of its own component — the Policy (editable), the
      Reviewers (read-only), the Embedding model, the Appearance (the language and the theme). A page that
      had grown past one file, as Decisions did: the reads, the one alert
      and the boxed sections stay here.
      EACH PART IS READ ONLY WHEN THE SERVER SERVES THE PAGE: the
      capability is the section's, as the registry says it — never a
      string of this page's. A server that does not serve it gets the
      part, its heading, and a sentence: nothing is asked.
      The three reads are the policy (`GET`/`PUT …/policy`, under THE
      cell), the reviewers and the models — outside the memory. Each
      fails alone, and ONE alert says the first of them, as on the Home
      (`Read`, `Failed`): a first read that fails shows the alert alone
      over its part; the one that follows a save leaves what was held
      under it; «Try again» asks each part again, the same addresses; and
      when the alert goes with the focus inside it, the title of the page
      takes it. Every request carries the signal of this page
      (`Requests`). -->

<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Failed from '../components/Failed.svelte';
  import { api } from '../api/client';
  import { cellPath, docsCellPath } from '../api/cell';
  import { apiPath, paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { t, tCount } from '../i18n';
  import { Read } from '../lib/read.svelte';
  import { Requests, load } from '../lib/requests';
  import { session } from '../session.svelte';
  import type { PageProps } from '../sections';
  import Appearance from './settings/Appearance.svelte';
  import Models from './settings/Models.svelte';
  import Ocr from './settings/Ocr.svelte';
  import Policy from './settings/Policy.svelte';
  import Reviewers from './settings/Reviewers.svelte';
  import Transfer from './settings/Transfer.svelte';

  type Out = components['schemas'];

  /** The page is handed where it is: its section says what the server has to serve for it. */
  let { section, query }: { section: PageProps['section']; query?: PageProps['query'] } = $props();
  const health = $derived(query?.tab === 'health');
  const preferences = $derived(query?.tab === 'preferences');
  import { write } from '../lib/write';
  const auditRequest = new AbortController();
  onDestroy(() => auditRequest.abort());
  let auditing = $state('');
  async function audit(row: Cell) {
    if (auditing) return;
    auditing = row.label;
    row.audit = undefined;
    row.failure = '';
    try {
      const result = await write(auditRequest, 'POST', apiPath(paths.audit), { cell: row.label });
      if (result?.ok) row.audit = result.answer;
      else if (result) row.failure = result.message;
    } catch { row.failure = t('six.unexpected'); }
    finally { auditing = ''; }
  }
  type Cell = {audit?:Out['AuditOut']; failure?:string; label:string; href:string; count?:number; error?:boolean};
  let cells = $state<Cell[]>([]);
  import {address} from '../lib/address';
  import {navigate} from '../router.svelte';
  $effect(()=>{
    const cap=session.capabilities;
    if (!health || !served || !cap) return;
    const controller=new AbortController();
    const options={signal:controller.signal,unreachable:false};
    const targets = [
      ...(cap.sections.includes('memory') ? [{label:cap.cell,href:'/notes', read:async()=> (await api.get(withQuery(cellPath(paths.overview),{since:new Date().toISOString().slice(0,10)}),options)).notes_total}] : []),
      ...(cap.sections.includes('documents') ? cap.documents_cells.map(cell=>({label:cell,href:address('/documents',{cell}),read:async()=> (await api.get(docsCellPath(cell,paths.documents),options)).documents.length})) : [])
    ];
    cells=targets.map(({label,href})=>({label,href}));
    let next=0;
    async function check(){
      while(!controller.signal.aborted && next<targets.length){
        const index=next++;
        try{
          const count=await targets[index]!.read();
          if(!controller.signal.aborted) cells[index]!.count=count;
        }catch{if(!controller.signal.aborted) cells[index]!.error=true;}
      }
    }
    void check(); void check();
    return ()=>controller.abort();
  });

  /** Whether the server serves what this page reads: the capability of the section, among the ones the server names. */
  const served = $derived(session.capabilities?.sections.includes(section.capability) ?? false);

  const requests = new Requests();
  onDestroy(() => requests.abort());

  let policy = $state<Out['PolicyShowOut'] | null>(null);
  let reviewers = $state<Out['ReviewersOut'] | null>(null);
  let models = $state<Out['ModelsOut'] | null>(null);
  /** The three reads: each fails alone, and one alert says the first of them — in the order of the page. «Try again» asks each of them again (`lib/read.svelte.ts`). */
  const reads = {
    policy: new Read(() => void readPolicy()),
    reviewers: new Read(() => void readReviewers()),
    models: new Read(() => void readModels()),
  };
  /** What the one alert says: the words of the first read that failed, or nothing. */
  const failed = $derived(reads.policy.failed ?? reads.reviewers.failed ?? reads.models.failed);
  /** The title of the page: it takes the focus when the alert of a failed read goes with the focus inside it. */
  let title = $state<HTMLHeadingElement>();
  /** The heading of the policy: it takes the focus after a save, when the way that held it closes. */
  let policyHeading = $state<HTMLHeadingElement>();

  function readPolicy(): Promise<void> {
    return load(
      requests.begin('policy'),
      (signal) => api.get(cellPath(paths.policy), { signal }),
      (answer) => {
        policy = answer;
        reads.policy.land();
      },
      reads.policy.fail,
    );
  }

  function readReviewers(): Promise<void> {
    return load(
      requests.begin('reviewers'),
      (signal) => api.get(apiPath(paths.reviewers), { signal }),
      (answer) => {
        reviewers = answer;
        reads.reviewers.land();
      },
      reads.reviewers.fail,
    );
  }

  function readModels(): Promise<void> {
    return load(
      requests.begin('models'),
      (signal) => api.get(apiPath(paths.models), { signal }),
      (answer) => {
        models = answer;
        reads.models.land();
      },
      reads.models.fail,
    );
  }

  /** «Try again»: the three parts are read again — the same addresses. */
  function again(): void {
    for (const read of Object.values(reads)) read.again();
  }

  onMount(() => {
    // each part is read only when the server serves the page
    if (!served) return;
    void readPolicy();
    void readReviewers();
    void readModels();
  });
</script>

<h1 tabindex="-1" bind:this={title}>{t(health?'six.health':preferences?'six.preferences':'nav.settings')}</h1>

<p class="intro">{t(health?'six.healthIntro':'six.prefIntro')}</p>
{#if !health}
<section class="part" aria-labelledby="settings-appearance">
  <h2 id="settings-appearance">{t('settings.appearance')}</h2>
  <Appearance />
</section>

{#if served}
  <section class="part" aria-labelledby="settings-transfer">
    <h2 id="settings-transfer">{t('settings.transfer.title')}</h2>
    <Transfer />
  </section>
{/if}

{/if}
<Failed title={t('settings.failed.title')} message={failed} {again} onGone={() => title?.focus()} />

{#if health}
  <section class="part">
    <h2>{t('six.cells')}</h2>
    {#each cells as row (row.href)}
      <a class="cell-state" href={row.href} onclick={navigate}>
        <strong>{row.label}</strong>
        <span>{row.error?t('six.unexpected'):row.count===undefined?'…': t('six.readable')+' · '+tCount(row.count,row.href==='/notes'?'home.sky.notes':'six.documents')}</span>
      </a>
      <button class="button-quiet audit" disabled={!!auditing} onclick={()=>audit(row)}>
        {auditing===row.label?t('six.checking'):t('six.audit')} · {row.label}
      </button>
      {#if row.failure}<p role="alert">{row.failure}</p>{/if}
      {#if row.audit}
        {@const report=row.audit}
        <div class="report" role="status">
          <strong>{t(report.ok?'six.passed':'six.failed')}</strong> · {t('six.operations')} {report.ops}
          <p>{t('six.chain')} {report.hash_chain_ok?'✓':'✗'} · {t('six.index')} {report.fts_ok?'✓':'✗'} · {t('six.snap')} {report.snapshot_ok?'✓':'✗'}</p>
          <p>{report.replay==='chain'?t('six.auditChain'):t(report.replay==='full'?'six.auditFull':'six.auditSnapshot')+(report.replay_ok?' ✓':' ✗')}</p>
          {#if report.awaits_catch_up}<p>{t('six.pendingIndex')}</p>{/if}
          {#each report.coverage as c (c.model)}
            <p>{t('six.vectors')} · {c.covered}/{c.living} · {c.model} ({c.state})</p>
          {:else}<p>{t('six.noVectors')}</p>{/each}
        </div>
      {/if}
    {/each}
  </section>
{:else}
<section class="part" aria-labelledby="settings-policy">
  <!-- it takes the focus after a save, when the way that held it closes -->
  <h2 id="settings-policy" tabindex="-1" bind:this={policyHeading}>{t('settings.policy')}</h2>
  <Policy {served} {policy} answered={reads.policy.answered} onSaved={readPolicy} heading={policyHeading} />
</section>

<section class="part" aria-labelledby="settings-reviewers">
  <h2 id="settings-reviewers">{t('settings.reviewers')}</h2>
  <Reviewers {served} {reviewers} answered={reads.reviewers.answered} />
</section>

{/if}
{#if !preferences}
<div class="model-section" class:secondary={!health}>
<section class="part" aria-labelledby="settings-models">
  <h2 id="settings-models">{t('settings.models.title')}</h2>
  <Models refresh={()=>{for(const row of cells) row.audit=undefined; return readModels();}} {served} {models} answered={reads.models.answered} />
</section>

{#if served}
  <section class="part" aria-labelledby="settings-ocr">
    <h2 id="settings-ocr">{t('ocr.title')}</h2>
    <Ocr />
  </section>
{/if}
</div>
{/if}
  {#if session.capabilities?.sections.includes('grants') && health}
    <a href="/assistants" onclick={navigate}>{t('six.who')} →</a>
  {/if}
  {#if !health}
    <div class="more">
      {#each ['devices','updates'] as sub (sub)}
        {#if session.capabilities?.sections.includes(sub)}
          <a href={'/'+sub} onclick={navigate}>{t(sub==='devices'?'nav.devices':'nav.updates')} →</a>
        {/if}
      {/each}
    </div>
  {/if}
<style>
  .model-section{display:grid;gap:16px;min-width:0}
  .model-section.secondary{order:1}

  .more{display:flex;flex-wrap:wrap;gap:18px}
  .intro{margin:-8px 0 6px;font-size:15px;color:var(--muted)}
  .cell-state strong:before{content:'';display:inline-block;width:9px;height:9px;border-radius:20px;background:var(--blue);margin-right:8px}
  .cell-state:nth-child(odd) strong:before{background:#865adc}
  .cell-state:nth-child(4n) strong:before{background:#16887a}

  .report{margin:.5rem 0 1rem;padding:1rem;background:var(--panel);border-radius:14px;overflow-wrap:anywhere}
  .report p{margin:.3rem 0}
  .cell-state{display:flex;flex-wrap:wrap;gap:8px;justify-content:space-between;width:100%;padding:12px 0;border-top:1px solid var(--line);text-decoration:none;color:var(--link)}
  .cell-state span{color:var(--muted)}
  /* a part: a boxed section under its heading — what its content looks like is the part's own */
  .part {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 12px;
    padding: 20px;
    border-radius: 20px;
    background: var(--surface);
    border: 1px solid var(--line);
    min-width: 0;
  }
  .part h2 {
    margin: 0;
    color:var(--muted);letter-spacing:.1em;text-transform:uppercase;font-size:12px;
    font-weight: 650;
  }
  /* what the parts share: a line of the page's own, quieter; a hint under a field */
  .part :global(.muted),
  .part :global(.hint) {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .part :global(.label) {
    color: var(--muted);
    font-size: 12.5px;
  }
</style>
