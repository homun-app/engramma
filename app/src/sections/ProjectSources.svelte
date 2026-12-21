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
  let input = $state('');
  let query = $state('');
  function search(text: string) {
    input = text;
    query = text.trim();
    refresh++;
  }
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
      api.get(withQuery(docsCellPath(cell, paths.documents), { project_id, q:query || undefined }), {signal, unreachable:false})
    )).then(results => {
      if (signal.aborted) return;
      lists = results.flatMap(r => r.status === 'fulfilled' && r.value.folders.length ? [r.value] : []);
      failed = results.some(r => r.status === 'rejected');
      busy = false;
    });
    return () => controller.abort();
  });

  // Group by exact copy, even when titles or folder names are identical.
  function group(list: List) {
    const labels = new Map(list.folders.map(f =>
      [f.source, f.assistant_name || f.directory.split('/').pop() || list.cell]));
    const counts = new Map<string, number>();
    for (const label of labels.values()) counts.set(label, (counts.get(label) ?? 0) + 1);
    for (const f of list.folders) {
      const label = labels.get(f.source)!;
      if (counts.get(label)! > 1) labels.set(f.source, label+' …'+f.generation.slice(-6));
    }
    const names = new Map<string, Set<string>>();
    const empty = new Map(labels);
    for (const v of list.versions) {
      const label = labels.get(v.source);
      if (!label) continue;
      empty.delete(v.source);
      if (!names.has(v.document)) names.set(v.document, new Set());
      names.get(v.document)!.add(label);
    }
    return { names, empty: [...empty.values()].join(' · ') };
  }
</script>

<svelte:window onfocus={() => refresh++}/>
<section aria-label={t('project.sources')}>
  <header>
    <h3>{t('project.sources')}</h3>
    <button class="button-quiet" disabled={busy} onclick={() => refresh++}>{t('project.refresh')}</button>
  </header>
  <form role="search" aria-label={t('project.sources')} onsubmit={e=>{e.preventDefault();search(input)}}>
    <input type="search" aria-label={t('project.search')} placeholder={t('project.search')}
      bind:value={input} oninput={e=>{if(!e.currentTarget.value && query)search('')}}/>
    <button class="button" disabled={!input.trim()}>{t('project.go')}</button>
    {#if query}<button type="button" class="button-quiet" onclick={()=>search('')}>{t('project.clear')}</button>{/if}
  </form>
  {#if busy}<p role="status">{t('project.loading')}</p>
  {:else}
    {#if failed}<p role="alert">{t('project.failed')}</p>{/if}
    {#if !failed && !lists.length}<p>{t('project.empty')}</p>{/if}
    {#if query && lists.length}
      <p role="status">{t('project.results',{n:lists.reduce((n,list)=>n+list.documents.length,0),query})}</p>
    {/if}
    {#each lists as list (list.cell)}
      {@const sources = group(list)}
      {#each list.documents as doc (doc.id)}
        <a class="source" href={documentAddress(doc.id,{cell:list.cell,project,page:doc.match_page,passage:doc.match_passage})} onclick={navigate}>
          <strong dir="auto">{doc.title}</strong>
          {#if doc.match_excerpt}<span dir="auto">{doc.match_excerpt}</span>{/if}
          <small>{doc.match_page?'p. '+doc.match_page+' · ':''}{[...(sources.names.get(doc.id) ?? [])].join(' · ')} · {list.cell} · …{doc.id.slice(-8)}</small>
        </a>
      {/each}
      {#if !query && sources.empty}<p>{sources.empty} · {t('project.emptyFolder')}</p>{/if}
    {/each}
  {/if}
  <a href="/documents" onclick={navigate}>{t('project.manage')}</a>
</section>
<style>
  section{margin:20px 0;padding:14px 16px;border:1px solid var(--line);border-radius:var(--radius-lg);font-size:13px;overflow-wrap:anywhere}
  form{display:flex;gap:8px;flex-wrap:wrap;margin:12px 0}
  input{min-width:0;flex:1 1 200px;color:var(--ink);background:var(--surface);border:1px solid var(--line);border-radius:8px;padding:8px 10px;font:inherit}
  .source span{display:block;color:var(--ink);margin:5px 0;line-height:1.5}
  header{display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}
  h3{margin:0;font-size:15px}
  a{color:var(--link);text-decoration:none}
  a:hover{text-decoration:underline}
  .source{display:block;border-top:1px solid var(--line);padding:12px 0;margin-top:8px}
  small,p{color:var(--muted)}
  small{display:block;margin-top:4px}
</style>
