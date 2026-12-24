<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import Icon from '../Icon.svelte';
  import { onMount } from 'svelte';
  import { api } from '../../api/client';
  import { apiPath, paths } from '../../api/paths';
  import { t } from '../../i18n';
  import { indexing } from '../../indexing.svelte';

  const cells = $derived(indexing.data?.cells ?? []);
  const total = $derived(cells.reduce((sum,c)=>sum+c.total,0));
  const ready = $derived(total-indexing.missing);
  const percent = $derived(indexing.missing ? Math.min(99,Math.round(100*ready/total)) : 100);
  let dialog: HTMLDialogElement;
  let show = $state(30);
  onMount(()=>{
    let timer: ReturnType<typeof setTimeout>;
    let request: AbortController | undefined;
    async function read(){
      clearTimeout(timer);
      request?.abort();
      const controller = new AbortController();
      request = controller;
      try{
        const data = await api.get(apiPath(paths.indexing),{signal:controller.signal});
        if(!controller.signal.aborted){
          indexing.data = data;
          indexing.unavailable = false;
        }
      }catch{
        if(!controller.signal.aborted) indexing.unavailable = true;
      }finally{
        if(!controller.signal.aborted) timer=setTimeout(()=>{if(document.hidden) return; void read();},indexing.missing ? 1800 : 12000);
      }
    }
    const resume=()=>{if(!document.hidden) void read();};
    document.addEventListener('visibilitychange',resume);
    indexing.open=()=>{show=30;dialog.showModal();void read();};
    indexing.refresh=resume;
    void read();
    return ()=>{
      document.removeEventListener('visibilitychange',resume);
      request?.abort();
      clearTimeout(timer);
      indexing.open=undefined;
      indexing.refresh=undefined;
      indexing.data=null;
      indexing.unavailable=false;
    };
  });
  const modelName=$derived(indexing.model?.replace(/^granite-embedding-(\d+)m-multilingual-r(\d+)@/,'Granite $1M · r$2 · '));
  const waiting=$derived(cells.flatMap(c=>c.pending.map(item=>({...item,cell:c.name,failed:c.failed,active:c.active}))));
</script>

{#if indexing.data?.model || indexing.unavailable}
  <button aria-label={indexing.failed?t('index.check'):indexing.missing?t('index.title')+' · '+percent+'%':t('index.ready')} class="indicator" class:issue={indexing.failed} class:done={!indexing.partial}
    aria-haspopup="dialog" onclick={()=>indexing.open?.()}>
    {#if indexing.failed}<b>!</b>{t('index.check')}
    {:else if indexing.missing}<i style:--progress={percent+'%'}></i><span>{t('index.title')} · </span>{percent}%
    {:else}✓ {t('index.ready')}{/if}
  </button>
{/if}
<dialog bind:this={dialog} aria-labelledby="index-title">
  <header><h2 id="index-title">{t('index.title')}</h2>
    <button class="dismiss" aria-label={t('index.close')} onclick={()=>dialog.close()}>×</button></header>
  <div class="content">
    {#if indexing.unavailable}
      <p role="alert">{t('index.unknown')}</p>
      <button class="button-quiet" onclick={()=>indexing.refresh?.()}>{t('index.refresh')}</button>
    {:else if indexing.data?.model}
      <section>
        <div class="line"><b>{t('index.available',{ready,total})}</b><strong>{percent}%</strong></div>
        <progress value={total?ready:1} max={total||1} aria-label={t('index.title')}></progress>
        <p>{indexing.failed?t('index.problem'):indexing.missing?t('index.explain'):t('index.complete')}</p>
      </section>
      <div class="line caption"><h3>{t('index.cells')}</h3><small dir="auto">{modelName}</small></div>
      {#each cells as cell (cell.name)}
        <div class="line item">
          <div class="source"><i><Icon name="cell" size="sm" /></i><div><b dir="auto">{cell.name}</b><small>{t('index.count',{ready:cell.total-cell.missing,total:cell.total})}</small></div></div>
          <span class:ok={!cell.missing&&!cell.failed} class:issue={cell.failed}>
            {cell.failed?t('index.error'):!cell.missing?'✓ '+t('index.finished'):cell.active?t('index.working'):t('index.waiting')}
          </span>
        </div>
      {/each}
      {#if waiting.length}
        <h3 class="caption">{t('index.excluded')} · {waiting.length}</h3>
        {#each waiting.slice(0,show) as entry, i (i)}
          <div class="item source"><Icon name="note" size="sm" /><div><b dir="auto">{entry.title||t('index.untitled')}</b>
            <small>{entry.cell} · {entry.failed?t('index.blocked'):entry.modified?t('index.changed'):entry.active?t('index.working'):t('index.waiting')}</small></div>
          </div>
        {/each}
        {#if show<waiting.length}<button class="button-quiet" onclick={()=>show+=30}>{t('index.more')}</button>{/if}
      {/if}
    {/if}
  </div>
</dialog>
<style>
  .indicator{margin-left:auto;display:inline-flex;align-items:center;gap:6px;border:none;border-radius:22px;white-space:nowrap;cursor:pointer;font:inherit;font-weight:600;background:light-dark(#fff6e2,#3a2a12);color:var(--warn);padding:5px 11px}
  .indicator i{width:15px;height:15px;border-radius:50%;background:conic-gradient(currentColor var(--progress),transparent 0);mask:radial-gradient(transparent 43%,black 47%)}
  .indicator.done,.ok{color:light-dark(#116754,#85e7c7)}
  .indicator.done{background:light-dark(#edf8f4,#14352e)}
  .issue{color:light-dark(#a33324,#ffa99c)}
  .indicator.issue{background:light-dark(#fff0ee,#42241d)}
  dialog{position:fixed;inset:0 0 0 auto;margin:0;padding:0;width:min(456px,100%);height:100dvh;max-height:100dvh;max-width:100%;border:0;border-radius:0;color:var(--ink);background:var(--surface);box-shadow:-10px 0 36px #0e1b4818;font-size:13px;overflow:auto;overflow-wrap:anywhere;box-sizing:border-box}
  dialog::backdrop{background:#18244729}
  header,.line{display:flex;align-items:center;justify-content:space-between;gap:12px}
  header{padding:17px 24px;border-bottom:1px solid var(--line);position:sticky;top:0;background:var(--surface);z-index:1}
  h2{margin:0;font-size:21px;letter-spacing:-.03em}
  .dismiss{border:none;border-radius:50%;cursor:pointer;color:var(--ink);background:var(--panel);height:32px;width:32px;font-size:21px}
  .content{padding:22px 24px}
  section{padding:16px;background:var(--accent-soft);border-radius:16px}
  section strong{white-space:nowrap;flex-shrink:0;font-size:30px;letter-spacing:-.05em}
  section p{margin:10px 0 0}
  progress{width:100%;height:9px;accent-color:var(--blue)}
  h3{margin:0;text-transform:uppercase;letter-spacing:.1em;color:var(--muted);font-size:11px}
  .caption{margin-top:24px}
  small{display:block;color:var(--muted);font-size:12px;margin-top:3px}
  .source{display:flex;align-items:center;gap:10px;min-width:0}
  .source i{display:grid;place-items:center;background:var(--accent-soft);color:var(--link);width:30px;height:30px;border-radius:9px;flex-shrink:0}
  .item{border-bottom:1px solid var(--line);padding:12px 0}
  .item span{font-size:12px;color:var(--warn)}
  .item span.ok{color:light-dark(#116754,#85e7c7)}
  .item span.issue{color:light-dark(#a33324,#ffa99c)}
  @media(max-width:720px){.indicator{padding:5px 8px;font-size:12px}.indicator span{display:none}.content,header{padding:15px 16px}}
</style>
