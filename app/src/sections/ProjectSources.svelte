<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { api } from '../api/client';
  import { docsCellPath } from '../api/cell';
  import { paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { t } from '../i18n';
  import { documentAddress } from '../lib/address';
  import { navigate } from '../router.svelte';
  import { session } from '../session.svelte';

  let { project }: { project: string } = $props();
  type List = components['schemas']['DocumentsOut'];
  let lists = $state<List[]>([]);
  let failed = $state(false);
  let busy = $state(true);
  let refresh = $state(0);
  $effect(() => {
    void refresh;
    const controller = new AbortController();
    const { signal } = controller;
    const cells = session.capabilities?.documents_cells ?? [];
    const project_id = project;
    busy = true;
    failed = false;
    lists = [];
    void Promise.allSettled(cells.map(cell =>
      api.get(withQuery(docsCellPath(cell, paths.documents), { project_id }), {signal, unreachable:false})
    )).then(results => {
      if (signal.aborted) return;
      lists = results.flatMap(r => r.status === 'fulfilled' && r.value.folders.length ? [r.value] : []);
      failed = results.some(r => r.status === 'rejected');
      busy = false;
    });
    return () => controller.abort();
  });

  function names(list: List, id?: string) {
    const sources = new Set(list.versions.filter(v => v.document === id).map(v => v.source));
    const populated = new Set(list.versions.map(v => v.source));
    return list.folders.filter(f => id ? sources.has(f.source) : !populated.has(f.source))
      .map(f => {
        const name = f.assistant_name || f.directory.split('/').pop();
        const duplicate = list.folders.filter(other => (other.assistant_name || other.directory.split('/').pop()) === name).length > 1;
        return duplicate ? name+' …'+f.generation.slice(-6) : name;
      }).join(' · ');
  }
</script>

<svelte:window onfocus={() => refresh++}/>
<section aria-label={t('project.sources')}>
  <header>
    <h3>{t('project.sources')}</h3>
    <button class="button-quiet" disabled={busy} onclick={() => refresh++}>{t('project.refresh')}</button>
  </header>
  {#if busy}<p role="status">{t('project.loading')}</p>
  {:else}
    {#if failed}<p role="alert">{t('project.failed')}</p>{/if}
    {#if !failed && !lists.length}<p>{t('project.empty')}</p>{/if}
    {#each lists as list (list.cell)}
      {#each list.documents as doc (doc.id)}
        <a class="source" href={documentAddress(doc.id,{cell:list.cell,project})} onclick={navigate}>
          <strong dir="auto">{doc.title}</strong>
          <small>{names(list,doc.id)} · {list.cell} · …{doc.id.slice(-8)}</small>
        </a>
      {/each}
      {#if names(list)}<p>{names(list)} · {t('project.emptyFolder')}</p>{/if}
    {/each}
  {/if}
  <a href="/documents" onclick={navigate}>{t('project.manage')}</a>
</section>
<style>
  section{margin:20px 0;padding:14px 16px;border:1px solid var(--line);border-radius:var(--radius-lg);font-size:13px;overflow-wrap:anywhere}
  header{display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}
  h3{margin:0;font-size:15px}
  a{color:var(--link);text-decoration:none}
  a:hover{text-decoration:underline}
  .source{display:block;border-top:1px solid var(--line);padding:12px 0;margin-top:8px}
  small,p{color:var(--muted)}
  small{display:block;margin-top:4px}
</style>
