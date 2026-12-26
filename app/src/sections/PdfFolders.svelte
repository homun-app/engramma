<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { api, UPLOAD_TIMEOUT_MS } from '../api/client';
  import { cellPath, docsCellPath } from '../api/cell';
  import { allNotes, PAGE } from '../lib/allnotes';
  import { paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { t, momentInWords } from '../i18n';
  import CopyOrigin from './CopyOrigin.svelte';
  import CopyStatus from './CopyStatus.svelte';
  import { type Copy, remaining, groupVersions } from '../lib/folderVersions';
  import { navigate } from '../router.svelte';

  type Out=components['schemas'];
  type Link=Out['FolderLinkOut'];
  let {copies,viewer,picker,cell,folders,versions,reload,href}:{
    copies:Map<string,Copy>;viewer?:string;picker:boolean;cell:string;folders:Link[];versions:Out['FolderVersionOut'][];
    reload:()=>Promise<void>;href:(id:string)=>string;
  }=$props();
  let dialog=$state<HTMLDialogElement>();
  let allFormats=$state(true);
  let directory=$state(''), actor=$state(''), scope=$state('once');
  let preview=$state<Out['FolderOut']>(), result=$state<Out['FolderOut']>();
  let busy=$state(false), error=$state(''), removing=$state<Link>();
  let projectLink=$state<Link>(), projects=$state<Out['NoteOut'][]>([]);
  async function chooseProject(link:Link){
    start(undefined,undefined,link);
    busy=true;projects=[];
    try {
      const notes=await allNotes(cursor=>api.get(withQuery(cellPath(paths.notes),{type:'project',limit:PAGE,cursor})),Number.MAX_SAFE_INTEGER);
      projects=notes.filter(n=>n.type==='project'&&n.status==='active');
    }catch{error=t('folders.failed')}
    finally{busy=false}
  }
  let naming=$state<Link>(), alias=$state('');
  const invalidName=$derived(!!alias.trim() && (!/^[\p{L}\p{N} _&'’()-]+$/u.test(alias.trim()) || !/[\p{L}\p{N}]/u.test(alias.trim()) || [...alias.trim()].length>64));
  let removed=$state(false);
  const groups=$derived(viewer ? [] : groupVersions(versions));
  const links=$derived(new Map(folders.map(f=>[f.source,f])));
  const current=$derived(viewer ? copies.get(viewer) : undefined);
  const affected=$derived.by(()=>{
    const source=removing?.source;
    return source ? [...copies.values()].filter(c=>c.origins.get(source)?.link) : [];
  });
  function start(link?:Link,edit?:Link,project?:Link){
    projectLink=project;
    naming=edit;alias=edit?.assistant_name??'';
    allFormats=true;directory='';actor='';scope='once';preview=undefined;error='';removing=link;
    dialog?.showModal();
  }
  async function run(action:string,link?:Link,project_id?:string){
    if(busy)return;
    busy=true;error='';result=undefined;removed=false;
    try{
      const answer=await api.send('POST',docsCellPath(cell,paths.documentFolder),
        {action,all_formats:link?.all_formats??allFormats,project_id,directory,assistant_name:action==='name'||action==='link'?alias.trim():undefined,source:link?.source??null,actor:action==='link'?actor.trim():null,preview:link?.generation??preview?.preview??null},
        {timeoutMs:UPLOAD_TIMEOUT_MS,unreachable:false});
      if(action==='choose'){if(answer.selected){directory=answer.selected;preview=undefined}return}
      if(action==='preview'){preview=answer;return}
      removed=action==='revoke';
      if(!removed&&!project_id&&action!=='name') result=answer;
      dialog?.close();
      await reload();
    }catch(e){
      error=t('folders.failed')+' '+(e instanceof Error?e.message:'');
      if(action==='link'||action==='once')preview=undefined;
      if(action!=='preview'&&action!=='choose')await reload();
    }finally{busy=false}
  }
</script>

{#if viewer}
  {#if current}
    <article class="copy">
      <CopyStatus copy={current}/>
      {#if !remaining(current).length}<p>{t('folders.readable')}</p>{/if}
      {#if current.origins.size>1}<p>{t('folders.shared')}</p>{/if}
      {#each current.origins as [source,origin] (source)}
        {@const link=origin.link}
        <div class="bar row">
          <div class="grow"><CopyOrigin name={origin.name} directory={link?.directory}/></div>
          {#if link}<button class="button-quiet" disabled={busy} onclick={()=>start(link)}>{t('folders.revoke')}</button>{/if}
        </div>
      {:else}
        <small>{t('folders.past')}</small>
      {/each}
      {#if current.siblings.length>1}
        <div class="bar"><small>{t('folders.others')}</small>
          {#each current.siblings as other (other)}
            {#if other!==viewer}
              <a href={href(other)} onclick={navigate}>{copies.get(other)?.label}{copies.get(other)?.suffix}</a>
            {/if}
          {/each}
        </div>
      {/if}
      {#if removed}<p role="status">{t('folders.removed')}</p>{/if}
    </article>
  {/if}
{:else}
<section aria-label={t('folders.title')}>
  <div class="bar">
    <button class="button-quiet" disabled={busy} onclick={()=>start()}>{t('folders.add')}</button>
    <span>{t('documents.cell')} · {cell}</span>
    <a href="/grants" onclick={navigate}>{t('folders.permissions')}</a>
  </div>
  {#if busy}<p role="status">{t('folders.busy')}</p>{/if}
  {#if error && !dialog?.open}<p role="alert">{error}</p>{/if}
  {#if removed}<p role="status">{t('folders.removed')}</p>{/if}
  {#if result}
    <p role="status">{t('folders.result',{stored:result.stored,linked:result.linked,unchanged:result.unchanged,skipped:result.skipped})}</p>
    {#each result.errors as problem (problem)}<p role="alert">{problem}</p>{/each}
    {#each result.missing as file (file)}<p class="warning">{file} · {t('folders.missing')}</p>{/each}
  {/if}
  {#if folders.length}
    <h2>{t('folders.title')}</h2>
    {#each folders as link (link.generation)}
      <div class="bar row">
        <div class="grow"><strong title={link.directory}>{link.directory.split('/').pop()}</strong>
          <small>{link.actor==='user@app'?t('folders.owner'):link.actor+' · '+link.source} · {link.all_formats?t('folders.all'):t('folders.pdfOnly')} · {t('folders.onDemand')}</small>
        </div>
        <button class="button-quiet" disabled={busy} onclick={()=>chooseProject(link)}>{t('folders.projects')}{link.project_ids?.length?' · '+link.project_ids.length:''}</button>
        <button class="button-quiet" disabled={busy} onclick={()=>start(undefined,link)}>{t('folders.assistantName')}{link.assistant_name?' · '+link.assistant_name:''}</button>
        <button class="button-quiet" disabled={busy} onclick={()=>run('refresh',link)}>{t('folders.refresh')}</button>
        <button class="button-quiet" disabled={busy} onclick={()=>start(link)}>{t('folders.revoke')}</button>
      </div>
    {/each}
  {/if}
  {#if groups.length}
    <h2>{t('folders.versions')}</h2>
    {#each groups as group (group.history[0]!.item)}
      {@const divergent=new Set(group.current.filter(v=>links.has(v.source)).map(v=>v.document)).size>1}
      <details open={divergent}>
        <summary>{group.history[0]!.label} · {t('folders.copies',{n:group.copies.length})}
          {#if divergent}<strong class="warning"> · {t('folders.divergent')}</strong>{/if}
        </summary>
        <div class="grid">
          {#each group.current.filter(v=>links.has(v.source)) as v (v.item)}
            <article><strong title={links.get(v.source)?.directory}>{v.folder||v.source}</strong>
              <small>{v.label} · {t('folders.latest')}</small>
              <a href={href(v.document)} onclick={navigate}>{t('folders.open')} · v{group.copies.indexOf(v.document)+1}</a>
            </article>
          {/each}
        </div>
        <strong>{t('folders.history')}</strong>
        {#each group.history as v (v)}
          <div class="bar row">
            <span>{momentInWords(v.created.replace(' ','T')+'Z')}</span>
            <span class="grow">{v.folder||v.source} / {v.label}{links.has(v.source)?'':' · '+t('folders.saved')}</span>
            <a href={href(v.document)} onclick={navigate}>{t('folders.open')} · v{group.copies.indexOf(v.document)+1}</a>
          </div>
        {/each}
      </details>
    {/each}
  {/if}
</section>
{/if}
{#snippet nameField()}
  <label class="field">{t('folders.assistantName')}
    <input bind:value={alias} disabled={busy} aria-invalid={invalidName} aria-describedby="folder-name-help"/>
  </label>
  <small id="folder-name-help">{t('folders.nameHelp')}</small>
  {#if invalidName}<p role="alert">{t('folders.nameInvalid')}</p>{/if}
{/snippet}
<dialog bind:this={dialog} oncancel={e=>{if(busy)e.preventDefault()}}>
  <h2>{projectLink?t('folders.projects'):naming?t('folders.assistantName'):removing?t('folders.revoke'):t('folders.add')}</h2>
  {#if projectLink}
    <strong>{projectLink.directory}</strong>
    <p>{t('folders.projectHelp')}</p>
    {#if busy}<p role="status">{t('folders.busy')}</p>
    {:else}
      <div class="project-list">
        {#each projects as project (project.id)}
          {@const attached=projectLink.project_ids.includes(project.id)}
          <div class="bar row">
            <div class="grow">{project.title||project.body.slice(0,80)}<small>…{project.id.slice(-8)}</small></div>
            <button class="button-quiet" onclick={()=>run(attached?'detach':'attach',projectLink,project.id)}>{t(attached?'folders.detach':'folders.attach')}</button>
          </div>
        {:else}
          {#if !error}<p>{t('folders.noProject')}</p>{/if}
        {/each}
        {#each projectLink.project_ids.filter(id=>!projects.some(n=>n.id===id)) as id (id)}
          <div class="bar row"><span class="grow">{t('folders.unavailable')} · …{id.slice(-8)}</span>
            <button class="button-quiet" onclick={()=>run('detach',projectLink,id)}>{t('folders.detach')}</button>
          </div>
        {/each}
      </div>
    {/if}
  {:else if naming}
    <strong>{naming.directory}</strong>
    {@render nameField()}
  {:else if removing}
    <strong>{removing.directory}</strong><p>{t('folders.confirm')}</p>
    {#if affected.length}
      <strong>{t('folders.impact')} · {affected.length}</strong>
      <ul>
        {#each affected as copy (copy)}
          {@const names=remaining(copy,removing.source)}
          <li>{copy.label}{copy.suffix}
            <small>{names.length?t('folders.still',{names:names.join(', ')}):t('folders.keep')}</small>
          </li>
        {/each}
      </ul>
    {/if}
  {:else}
    <p>{t('documents.cell')} · <strong>{cell}</strong></p>
    <label class="field">{t('folders.path')}
      <input bind:value={directory} disabled={busy} oninput={()=>preview=undefined} placeholder={navigator.userAgent.includes('Windows')?'C:\\Users\\…\\Acquisti':'/Users/…/Acquisti'} />
    </label>
    {#if picker}<button class="button-quiet" disabled={busy} onclick={()=>run('choose')}>{t('folders.choose')}</button>{/if}
    <label class="field">{t('folders.formats')}
      <select bind:value={allFormats} disabled={busy} onchange={()=>preview=undefined}>
        <option value={true}>{t('folders.all')}</option>
        <option value={false}>{t('folders.pdfOnly')}</option>
      </select>
    </label>
    {#if allFormats}<small>PDF · Word (.docx) · Excel (.xlsx) · PowerPoint (.pptx) · HTML · TXT · Markdown (.md, .markdown) · CSV</small>{/if}
    <p>{t('folders.scope')}</p>
    {#if preview}
      <details><summary>{t('folders.found',{n:preview.files.length,skipped:preview.skipped})}</summary>
        {#each preview.files as file (file)}<small>{file}</small>{/each}
      </details>
      <label><input type="radio" bind:group={scope} value="once"/> {t('folders.once')}</label>
      <label><input type="radio" bind:group={scope} value="link"/> {t('folders.always')}</label>
      {#if scope==='link'}
        {@render nameField()}
        <p>{t('folders.future')}</p>
        <label class="field">{t('folders.actor')}<input bind:value={actor}/></label>
      {/if}
      <p>{t('folders.readers')}</p>
    {/if}
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
  <div class="bar actions">
    <button class="button-quiet" disabled={busy} onclick={()=>{error='';dialog?.close()}}>{t('folders.cancel')}</button>
    {#if !projectLink}
    <button class="button" disabled={busy||((!!naming||scope==='link')&&invalidName)||(!naming&&!removing&&(!directory||(!preview?.files.length&&scope==='once'&&!!preview)))}
      onclick={()=>run(naming?'name':removing?'revoke':preview?scope:'preview',naming??removing)}>
      {busy?t('folders.busy'):naming?t('folders.saveName'):removing?t('folders.revoke'):preview?scope==='link'?t('folders.link'):t('folders.import'):t('folders.preview')}
    </button>
    {/if}
  </div>
</dialog>
<style>
  section,dialog{overflow-wrap:anywhere;font-size:13px}
  .bar{display:flex;align-items:center;gap:12px;flex-wrap:wrap}
  .grow{flex:1;min-width:150px}
  .row,details{padding:10px 0;border-bottom:1px solid var(--line)}
  h2{font-size:15px;margin:18px 0 6px}
  summary{cursor:pointer;font-weight:500}
  small,.bar span{color:var(--muted)}
  small{display:block;font-size:12px;margin:5px 0}
  a{color:var(--link);text-decoration:none}a:hover{text-decoration:underline}
  .warning,[role=alert]{color:var(--warn)}
  .grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(240px,100%),1fr));gap:10px;margin:12px 0}
  article,dialog{border:1px solid var(--line);border-radius:var(--radius-lg);padding:14px;background:var(--surface);color:var(--ink)}
  dialog{width:min(94vw,480px);padding:22px}
  dialog::backdrop{background:#12132055}
  dialog h2{margin-top:0;font-size:18px}
  dialog label{display:block;margin:12px 0}
  dialog details{max-height:160px;overflow:auto}
  .copy{margin:12px 0;font-size:13px;overflow-wrap:anywhere}
  ul{max-height:30vh;overflow:auto;padding-left:18px}
  .project-list{max-height:45vh;overflow:auto}
  .actions{margin-top:18px;justify-content:flex-end}
</style>
