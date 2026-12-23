<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { tick } from 'svelte';
  import { api } from '../../api/client';
  import { paths } from '../../api/paths';
  import { cellPath, defaultDocsCell } from '../../api/cell';
  import { router } from '../../router.svelte';
  import { noteAddress } from '../../lib/address';
  import { session } from '../../session.svelte';
  import { t } from '../../i18n';
  import Icon from '../Icon.svelte';
  import { pending } from '../../lib/pending.svelte';

  let dialog: HTMLDialogElement;
  let files = $state.raw<File[]>([]);
  let cell = $state('');
  let note = $state(true);
  let title = $state(''), body = $state('');
  let busy = $state(false), error = $state(false), dragging = $state(false);
  const memory = $derived(session.capabilities?.sections.includes('memory'));
  const documents = $derived(session.capabilities?.sections.includes('documents'));
  function shortcut(event:KeyboardEvent) {
    if (event.key.toLowerCase()!=='n'||event.defaultPrevented||event.ctrlKey||event.metaKey||event.altKey||event.shiftKey) return;
    if (document.querySelector('dialog[open]') || !(memory||documents)) return;
    if (event.target instanceof Element && event.target.closest('input,textarea,select,[contenteditable]')) return;
    event.preventDefault();
    open();
  }
  function open(list: File[] = []) {
    if (busy) return;
    if (!dialog.open) {
      note = !!memory && !list.length;
      cell = defaultDocsCell();
      files = [];
      error = false;
      dialog.showModal();
    }
    if (list.length && documents) { files = list; note = false; }
  }
  function over(e: DragEvent) {
    if (!e.dataTransfer?.types.includes('Files') || e.defaultPrevented) return;
    e.preventDefault();
    dragging = !!documents && !dialog.open;
  }
  function drop(e: DragEvent) {
    dragging = false;
    if (e.defaultPrevented || !e.dataTransfer?.files.length) return;
    e.preventDefault();
    if (documents) open(Array.from(e.dataTransfer.files));
  }
  async function save() {
    if (busy || (note ? !body.trim() : !files.length)) return;
    if (!note) {
      if (!documents) return;
      pending.batch = { files, cell };
      dialog.close();
      router.go('/documents?cell='+encodeURIComponent(cell));
      await tick();
      pending.batch = null;
      return;
    }
    if (!memory) return;
    busy = true;
    error = false;
    try {
      const out = await api.send('POST',cellPath(paths.notes),{ body, title:title.trim() || null });
      title = body = '';
      dialog.close();
      router.go(noteAddress(out.id));
    } catch { error = true; }
    finally { busy = false; }
  }
</script>

<svelte:window onkeydown={shortcut} ondragover={over} ondragleave={(e)=>{if (!e.relatedTarget) dragging=false;}} ondrop={drop}/>
{#if dragging}<div class="veil">{t('documents.add.drop')}</div>{/if}
{#if memory || documents}
  <button class="add" onclick={()=>open()} aria-label={t('six.add')}><b>＋</b><span>{t('six.add')}</span><kbd aria-hidden="true">N</kbd></button>
{/if}
<dialog bind:this={dialog} aria-label={t('six.add')} oncancel={(e)=>{if (busy) e.preventDefault();}} onclose={()=>files=[]}>
  <div class="choices">
    {#if memory}<button disabled={busy} aria-pressed={note} onclick={()=>note=true}><Icon name="pencil"/>{t('six.note')}</button>{/if}
    {#if documents}<button disabled={busy} aria-pressed={!note} onclick={()=>note=false}><Icon name="documents"/>{t('nav.document')}</button>{/if}
    <button class="close" disabled={busy} aria-label={t('six.close')} onclick={()=>dialog.close()}>×</button>
  </div>
  {#if note}
    <p>{t('documents.cell')} · <strong>{session.capabilities?.cell}</strong></p>
    <input disabled={busy} bind:value={title} aria-label={t('six.title')} placeholder={t('six.title')}/>
    <textarea disabled={busy} bind:value={body} rows="7" placeholder={t('six.body')} aria-label={t('six.body')}></textarea>
    {#if error}<p role="alert">{t('six.failed')}</p>{/if}
  {:else}
    <label>{t('documents.cell')}
      <select bind:value={cell}>
        {#each session.capabilities?.documents_cells.length ? session.capabilities.documents_cells : [defaultDocsCell()] as name (name)}
          <option value={name}>{name}</option>
        {/each}
      </select>
    </label>
    <label class="picker">{t('documents.add.drop')}
      <input type="file" multiple onchange={e=>files=Array.from(e.currentTarget.files ?? [])}/>
    </label>
    {#each files as file,i (i)}<p dir="auto">{file.name}</p>{/each}
  {/if}
  <button class="button" disabled={busy || (note ? !body.trim() : !files.length)} onclick={save}>{note?t('six.save'):t('six.import')}</button>
</dialog>
<style>
  kbd{background:#ffffff30;color:white;border:0;font:inherit;font-size:12px}
  @media(max-width:1190px){kbd{display:none}}

  .add,.choices button{display:inline-flex;align-items:center;justify-content:center;gap:6px;padding:8px 14px;border:0;border-radius:22px;font:inherit;font-weight:580;cursor:pointer;background:var(--panel);color:var(--ink)}
  .add,.choices [aria-pressed=true]{color:white;background:var(--blue)}
  dialog{width:min(480px,88vw);border:1px solid var(--line);background:var(--surface);color:var(--ink);border-radius:20px;padding:22px;box-shadow:0 12px 70px #11225835;box-sizing:border-box;overflow-wrap:anywhere}
  dialog::backdrop{background:#0d183d52;backdrop-filter:blur(4px)}
  .choices{display:flex;gap:6px;margin-bottom:16px}
  .close{margin-left:auto}
  label,input,textarea,select{display:block;width:100%;margin-bottom:14px;box-sizing:border-box;font:inherit;color:inherit}
  input,textarea,select,.picker{padding:10px;border:1px solid var(--line);border-radius:10px;background:var(--panel)}
  .picker{border:2px dashed var(--thread)}
  .veil{position:fixed;inset:10px;display:grid;place-items:center;pointer-events:none;background:var(--accent-soft);border:2px dashed var(--blue);border-radius:20px;z-index:90}
  @media(max-width:720px){.add span{display:none}.add{padding:8px 10px}.choices button{padding:6px 8px}}
</style>
