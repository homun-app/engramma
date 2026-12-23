<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Documents section: lists every document in the active documents cell
     (title, kind, pages, passages, date, and an icon when the original blob is
     not on this device), and lets the person drag-and-drop one or more files or
     paste a URL — ingested sequentially, one at a time, with live visible
     status (reading, passages created, pages waiting for OCR). -->

<script lang="ts">
  import Orbit from '../components/six/Orbit.svelte';
  import { pending } from '../lib/pending.svelte';
  import { untrack, onDestroy } from 'svelte';
  import { copyIndex } from '../lib/folderVersions';
  import CopyOrigin from './CopyOrigin.svelte';
  import CopyStatus from './CopyStatus.svelte';
  import PdfFolders from './PdfFolders.svelte';
  import OcrSeries from './OcrSeries.svelte';
  import OcrEngines from './OcrEngines.svelte';
  import OcrLab from './OcrLab.svelte';
  import Failed from '../components/Failed.svelte';
  import { ApiError, UPLOAD_TIMEOUT_MS, api } from '../api/client';
  import { defaultDocsCell, docsCellPath } from '../api/cell';
  import { apiPath, paths } from '../api/paths';
  import type { components } from '../api/schema';
  import { dayInWords, t, tCount } from '../i18n';
  import { documentAddress } from '../lib/address';
  import { ocrPages, isHttpUrl, type DocumentSummaryOut } from '../lib/documents';
  import { Read } from '../lib/read.svelte';
  import { Requests, load } from '../lib/requests';
  import { navigate, router } from '../router.svelte';
  import type { PageProps } from '../sections';
  import { session } from '../session.svelte';

  type Out = components['schemas'];

  let { section, query }: Partial<PageProps> = $props();

  type UploadItem = {
    id: number;
    label: string;
    cell: string;
    file?: File;
    url?: string;
    state: 'queued' | 'reading' | 'done' | 'error';
    result?: Out['DocumentAddedOut'];
    error?: string;
  };

  const requests = new Requests();
  const read = new Read(() => void readDocuments());

  let title = $state<HTMLHeadingElement>();
  let fileInput = $state<HTMLInputElement>();

  /** Available documents cells reported by capabilities. */
  const knownCells = $derived(session.capabilities?.documents_cells ?? []);
  /** Selected documents cell name (defaults to first existing cell, else `docs`). */
  let chosenCell = $state<string | null>(null);
  $effect(() => {
    void query?.cell;
    if (router.path==='/documents') chosenCell=null;
  });
  const activeCell = $derived(
    chosenCell && (knownCells.length === 0 || knownCells.includes(chosenCell))
      ? chosenCell
      : query?.cell && knownCells.includes(query.cell) ? query.cell : defaultDocsCell(),
  );
  const cellExists = $derived(knownCells.includes(activeCell));

  let docs = $state<DocumentSummaryOut[]>([]);
  let folders = $state<Out['FolderLinkOut'][]>([]);
  let versions = $state<Out['FolderVersionOut'][]>([]);
  const selectedFolder = $derived(folders.find(f=>f.generation===query?.folder));
  const shownDocs = $derived.by(()=>{
    if (!selectedFolder) return docs;
    const ids = new Set(versions.filter(v=>v.source===selectedFolder.source).map(v=>v.document));
    return docs.filter(doc=>ids.has(doc.id));
  });
  const copies = $derived(copyIndex(versions, folders));
  let picker=$state(false);
  let loadedCell = $state('');
  let dragging = $state(false);
  let dragDepth = 0;

  let urlInput = $state('');
  let urlError = $state<string | null>(null);

  let nextUploadId = 1;
  let uploads = $state<UploadItem[]>([]);
  let uploading = $state(false);
  let destroyed = false;

  /** Refresh capabilities quietly so CLI-created documents cells show up. */
  async function syncCapabilities(): Promise<void> {
    try {
      const fresh = await api.get(apiPath(paths.capabilities), {
        signal: requests.begin('caps').signal,
        unreachable: false,
      });
      if (!destroyed && session.state === 'ready') {
        session.capabilities = fresh;
      }
    } catch {
      // ignore background refresh failures
    }
  }

  function readDocuments(): Promise<void> {
    if (!cellExists) {
      docs = [];
      read.land();
      return Promise.resolve();
    }
    const cell = activeCell;
    return load(
      requests.begin('documents'),
      (signal) => api.get(docsCellPath(cell, paths.documents), { signal }),
      (out) => {
        docs = out.documents;
        folders = out.folders ?? [];
        versions = out.versions ?? [];
        picker=out.folder_picker;
        loadedCell = cell;
        read.land();
      },
      read.fail,
    );
  }

  $effect(() => {
    void syncCapabilities();
  });

  $effect(() => {
    // Re-read whenever the active cell or its existence changes.
    void activeCell;
    void cellExists;
    read.begin();
    void readDocuments();
    return () => requests.abort();
  });

  onDestroy(() => {
    destroyed = true;
    requests.abort();
  });

  $effect(() => {
    const batch = pending.batch;
    if (!batch) return;
    pending.batch = null;
    untrack(() => {
      chosenCell = batch.cell;
      if (activeCell === batch.cell) enqueueFiles(batch.files);
    });
  });

  function enqueueFiles(list: FileList | File[]): void {
    const files = Array.from(list);
    if (files.length === 0) return;
    const added: UploadItem[] = files.map((file) => ({
      id: nextUploadId++, cell: activeCell,
      label: file.name,
      file,
      state: 'queued',
    }));
    uploads = [...added, ...uploads];
    void drainQueue();
  }

  function submitUrl(event: SubmitEvent): void {
    event.preventDefault();
    const trimmed = urlInput.trim();
    if (!isHttpUrl(trimmed)) {
      urlError = t('documents.add.url.invalid');
      return;
    }
    urlError = null;
    urlInput = '';
    const item: UploadItem = {
      id: nextUploadId++, cell: activeCell,
      label: trimmed,
      url: trimmed,
      state: 'queued',
    };
    uploads = [item, ...uploads];
    void drainQueue();
  }

  function updateItem(id: number, patch: Partial<UploadItem>): void {
    uploads = uploads.map((it) => (it.id === id ? { ...it, ...patch } : it));
  }

  async function drainQueue(): Promise<void> {
    if (uploading) return;
    uploading = true;
    try {
      while (!destroyed) {
        // Process oldest queued item first, strictly one at a time.
        const next = [...uploads].reverse().find((it) => it.state === 'queued');
        if (!next) break;
        updateItem(next.id, { state: 'reading' });
        const targetCell = next.cell;
        try {
          const out = next.file
            ? await api.upload(
                docsCellPath(targetCell, paths.documents),
                next.file,
                next.file.name,
                { timeoutMs: UPLOAD_TIMEOUT_MS, unreachable: false },
              )
            : await api.send(
                'POST',
                docsCellPath(targetCell, paths.documents),
                { url: next.url! },
                { timeoutMs: UPLOAD_TIMEOUT_MS, unreachable: false },
              );
          if (destroyed) return;
          updateItem(next.id, { state: 'done', result: out });
          if (session.capabilities && !session.capabilities.documents_cells.includes(out.cell)) {
            session.capabilities = {
              ...session.capabilities,
              documents_cells: [...session.capabilities.documents_cells, out.cell].sort(),
            };
          }
          await readDocuments();
        } catch (err) {
          if (destroyed) return;
          const message =
            err instanceof ApiError
              ? err.message
              : err instanceof Error
                ? err.message
                : t('documents.failed.title');
          updateItem(next.id, { state: 'error', error: message });
        }
      }
    } finally {
      uploading = false;
    }
  }

  function onDragEnter(event: DragEvent): void {
    event.preventDefault();
    dragDepth += 1;
    dragging = true;
  }

  function onDragOver(event: DragEvent): void {
    event.preventDefault();
  }

  function onDragLeave(event: DragEvent): void {
    event.preventDefault();
    dragDepth = Math.max(0, dragDepth - 1);
    if (dragDepth === 0) dragging = false;
  }

  function onDrop(event: DragEvent): void {
    event.preventDefault();
    dragDepth = 0;
    dragging = false;
    if (event.dataTransfer?.files?.length) {
      enqueueFiles(event.dataTransfer.files);
    }
  }

  function onFilePick(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    if (input.files?.length) {
      enqueueFiles(input.files);
      input.value = '';
    }
  }

  function docHref(id: string, cell=activeCell): string {
    const cellParam = cell !== defaultDocsCell() ? cell : undefined;
    return documentAddress(id, { cell: cellParam });
  }

  function doneSummary(res: Out['DocumentAddedOut']): string {
    if (res.duplicate) return t('documents.add.duplicate');
    const parts: string[] = [];
    if (res.pages != null) parts.push(tCount(res.pages, 'documents.add.pages'));
    parts.push(tCount(res.passages, 'documents.add.passages'));
    if (ocrPages(res.page_kinds).length > 0) {
      parts.push(tCount(ocrPages(res.page_kinds).length, 'documents.add.ocr'));
    }
    if (res.passages > 0) parts.push(t('documents.indexed'));
    return parts.join(' · ');
  }
</script>

<div class="six-split collection">
  <div class="shelf">
<h1 tabindex="-1" bind:this={title}>{section ? t(`nav.${section.id}`) : t('documents.title')}</h1>

{#if import.meta.env.VITE_OCR_ENGINES}
  <OcrEngines data={import.meta.env.VITE_OCR_ENGINES} />
{:else if import.meta.env.VITE_OCR_LAB}
  {#if import.meta.env.VITE_OCR_LAB.startsWith('{')}
    <OcrSeries data={import.meta.env.VITE_OCR_LAB} />
  {:else}
    <OcrLab data={import.meta.env.VITE_OCR_LAB} />
  {/if}
{/if}

{#if selectedFolder}
  <p>{t('six.folder')} · {selectedFolder.assistant_name || selectedFolder.directory}
    <a href={'/documents?cell='+encodeURIComponent(activeCell)} onclick={navigate}>{t('six.view')}</a>
  </p>
{/if}
<section
  class="docs-page"
  class:dragging
  aria-label={t('documents.add.label')}
  ondragenter={onDragEnter}
  ondragover={onDragOver}
  ondragleave={onDragLeave}
  ondrop={onDrop}
>
  {#if knownCells.length > 1}
    <div class="cell-bar">
      <div class="field">
        <label for="docs-cell">{t('documents.cell')}</label>
        <select
          id="docs-cell"
          value={activeCell}
          onchange={(e) => {
            const cell=e.currentTarget.value;
            chosenCell=cell;
            if (router.path==='/documents') router.go('/documents?cell='+encodeURIComponent(cell));
          }}
        >
          {#each knownCells as name (name)}
            <option value={name}>{name}</option>
          {/each}
        </select>
      </div>
    </div>
  {/if}

  <div class="dropzone" class:active={dragging}>
    <p class="drop-hint">{t('documents.add.drop')}</p>
    <div class="add-controls">
      <input
        class="file-input"
        type="file"
        multiple
        accept=".pdf,.docx,.pptx,.xlsx,.html,.htm,.xhtml,.txt,.md,.markdown,.csv"
        bind:this={fileInput}
        onchange={onFilePick}
      />
      <button type="button" class="button" onclick={() => fileInput?.click()}>
        {t('documents.add.button')}
      </button>

      <form class="url-form" onsubmit={submitUrl}>
        <label class="sr-only" for="doc-url">{t('documents.add.url.label')}</label>
        <input
          id="doc-url"
          type="text"
          inputmode="url"
          placeholder={t('documents.add.url.placeholder')}
          bind:value={urlInput}
        />
        <button type="submit" class="button-quiet">{t('documents.add.url.button')}</button>
      </form>
    </div>
    {#if urlError}
      <p class="url-error" role="alert">{urlError}</p>
    {/if}
  </div>

  {#if cellExists && activeCell === loadedCell}
    {#key activeCell}
      <PdfFolders {copies} {picker} cell={activeCell} {folders} {versions} reload={readDocuments} href={docHref} />
    {/key}
  {/if}

  {#if uploads.length > 0}
    <ul class="queue" aria-label={t('documents.add.label')} aria-live="polite">
      {#each uploads as item (item.id)}
        <li class="job" class:job-error={item.state === 'error'}>
          <span
            class="job-name"
            dir="auto"
            title={item.result?.full_title ?? item.result?.title ?? item.label}
          >{item.result?.title ?? item.label}</span>
          <span class="job-status">
            {#if item.state === 'queued'}
              {t('documents.add.queued')}
            {:else if item.state === 'reading'}
              {t('documents.add.reading')}
            {:else if item.state === 'done' && item.result}
              {doneSummary(item.result)}
              <a class="job-open" href={docHref(item.result.id,item.cell)} onclick={navigate}>
                {t('documents.add.open')}
              </a>
            {:else if item.state === 'error'}
              {item.error}
            {/if}
          </span>
        </li>
      {/each}
    </ul>
  {/if}

  <Failed
    title={t('documents.failed.title')}
    message={read.failed}
    again={read.again}
    onGone={() => title?.focus()}
  />

  {#if read.failed === null && read.answered}
    {#if shownDocs.length === 0}
      <div class="empty">
        <h2>{t('documents.empty.title')}</h2>
        <p>{t('documents.empty.body')}</p>
      </div>
    {:else}
      <div class="table-wrap">
        <table class="docs-table" class:with-origins={copies.size > 0} aria-label={t('documents.list')}>
          <thead>
            <tr>
              <th scope="col">{t('documents.col.title')}</th>
              {#if copies.size}
                <th scope="col">{t('folders.origins')}</th>
                <th scope="col">{t('folders.status')}</th>
              {:else}
                <th scope="col">{t('documents.col.type')}</th>
                <th scope="col" class="num">{t('documents.col.pages')}</th>
                <th scope="col" class="num">{t('documents.col.passages')}</th>
                <th scope="col">{t('documents.col.date')}</th>
              {/if}
            </tr>
          </thead>
          <tbody>
            {#each shownDocs as doc (doc.id)}
              {@const copy = copies.get(doc.id)}
              <tr>
                <td class="doc-title">
                  <div class="doc-title-inner">
                    <a
                      href={docHref(doc.id)}
                      dir="auto"
                      title={doc.full_title ?? doc.title}
                      onclick={navigate}
                    >{doc.title}{copy?.suffix ?? ''}</a>
                    {#if !doc.original_present}
                      <span
                        class="missing-original"
                        title={t('documents.missingOriginal')}
                        aria-label={t('documents.missingOriginal')}
                        role="img"
                      >
                        <svg viewBox="0 0 24 24" width="15" height="15" aria-hidden="true">
                          <path
                            d="M6.5 18h11a4 4 0 0 0 .5-7.95A5.5 5.5 0 0 0 7.3 8.4M4 4l16 16"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.8"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                          />
                        </svg>
                      </span>
                    {/if}
                    {#if ocrPages(doc.page_kinds).length > 0}
                      <span class="ocr-note">{tCount(ocrPages(doc.page_kinds).length, 'documents.ocr.original')}</span>
                    {/if}
                  </div>
                  {#if copies.size}
                    <small class="metadata">
                      {doc.kind.toUpperCase()} · {dayInWords(doc.created_at)}
                      {#if doc.pages != null} · {tCount(doc.pages, 'documents.add.pages')}{/if}
                      · {tCount(doc.passages, 'documents.add.passages')}
                    </small>
                  {/if}
                </td>
                {#if copies.size}
                  <td class="origins">
                    {#if copy}
                      {#each copy.origins as [source, origin] (source)}
                        <CopyOrigin name={origin.name} directory={origin.link?.directory}/>
                      {:else}
                        {t('folders.past')}
                      {/each}
                    {:else}—{/if}
                  </td>
                  <td class="copy-status">{#if copy}<CopyStatus {copy}/>{:else}—{/if}</td>
                {:else}
                  <td class="doc-kind-cell"><span class="chip doc-kind">{doc.kind.toUpperCase()}</span></td>
                  <td class="num" data-caption={t('documents.col.pages')}>{doc.pages ?? '—'}</td>
                  <td class="num" data-caption={t('documents.col.passages')}>{doc.passages}</td>
                  <td class="date">{dayInWords(doc.created_at)}</td>
                {/if}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/if}
</section>

  </div>
  <div class="orbit-box">
    <Orbit label={activeCell} kind={t('nav.documents')} points={read.answered && !read.failed ? shownDocs.map(doc=>({
      label:doc.title+(copies.get(doc.id)?.suffix ?? ''),kind:doc.kind.toUpperCase(),icon:'documents',href:docHref(doc.id),reason:tCount(doc.passages,'documents.add.passages')
    })) : []}/>
  </div>
</div>

<style>
  .docs-page {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }
  .cell-bar {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .dropzone {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px;
    border: 1px dashed var(--line);
    border-radius: var(--radius-lg);
    background: var(--panel);
  }
  .dropzone.active,
  .docs-page.dragging .dropzone {
    border-color: var(--blue);
    background: var(--accent-soft);
  }
  .drop-hint {
    margin: 0;
    color: var(--muted);
    font-size: 13px;
  }
  .add-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 14px;
  }
  .file-input {
    display: none;
  }
  .url-form {
    display: flex;
    flex: 1;
    min-width: 240px;
    max-width: 520px;
    gap: 6px;
  }
  .url-form input {
    flex: 1;
    min-width: 0;
  }
  .url-error {
    margin: 0;
    color: var(--warn);
    font-size: 12.5px;
  }
  .queue {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .job {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 6px 12px;
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    font-size: 13px;
  }
  .job-name {
    font-weight: 500;
    overflow-wrap: anywhere;
  }
  .job-status {
    color: var(--muted);
    display: inline-flex;
    align-items: center;
    gap: 10px;
  }
  .job-error .job-status {
    color: var(--warn);
  }
  .job-open {
    color: var(--link);
    text-decoration: none;
    font-weight: 500;
  }
  .job-open:hover {
    text-decoration: underline;
  }
  .table-wrap {
    overflow-x: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--surface);
  }
  .docs-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }
  .docs-table th,
  .docs-table td {
    padding: 10px 12px;
    text-align: left;
    border-bottom: 1px solid var(--line);
    vertical-align: middle;
  }
  .docs-table tbody tr:last-child td {
    border-bottom: 0;
  }
  .docs-table th {
    color: var(--muted);
    font-size: 12px;
    font-weight: 500;
    background: var(--panel);
  }
  .docs-table tbody tr:hover {
    background: var(--hover);
  }
  .docs-table .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .docs-table .date {
    color: var(--muted);
    white-space: nowrap;
  }
  .metadata {display:block;margin-top:4px;font-size:12px;color:var(--muted)}
  .with-origins .doc-title {width:36%}
  .origins,.copy-status {min-width:145px;overflow-wrap:anywhere}
  .doc-title {
    min-width: 180px;
  }
  .doc-title-inner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .docs-table .doc-kind-cell {
    width: 1%;
    min-width: 68px;
    white-space: nowrap;
  }
  .doc-kind {
    display: inline-block;
    min-width: 44px;
    text-align: center;
    white-space: nowrap;
    overflow-wrap: normal;
    word-break: keep-all;
  }
  .doc-title a {
    color: var(--ink);
    font-weight: 500;
    text-decoration: none;
    min-width: 0;
    max-width: 100%;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .doc-title a:hover {
    text-decoration: underline;
  }
  .missing-original {
    display: inline-flex;
    align-items: center;
    color: var(--warn);
  }
  .ocr-note {
    color: var(--muted);
    font-size: 12px;
  }
  @media(max-width:760px) {
    .with-origins tbody,.with-origins tr {display:block}
    .with-origins thead {position:absolute;clip-path:inset(100%)}
    .with-origins tr {padding:10px 12px;border-bottom:1px solid var(--line)}
    .with-origins td {display:block;border:0;padding:4px 0}
    .with-origins .doc-title {width:auto}
  }
</style>
