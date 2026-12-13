<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Document Viewer (`/documents/:id`, optional `?page=4&passage=<id>`):
     left pane renders PDFs via pdfjs-dist with interactive normalised passage
     bounding-box overlays (or a download link for Office/HTML, or "Original
     not on this device" when the blob is absent locally); right pane lists the
     passages in reading order. Clicking a passage jumps to its page and lights
     its bounding box, and vice versa. Includes "Forget this document" with the
     same preview as `engramma docs forget`. -->

<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import Failed from '../components/Failed.svelte';
  import Markdown from '../components/Markdown.svelte';
  import PdfViewer from '../components/PdfViewer.svelte';
  import { ApiError, api } from '../api/client';
  import { DEFAULT_DOCS_CELL, defaultDocsCell, docsCellPath } from '../api/cell';
  import { paths } from '../api/paths';
  import { dayInWords, t, tCount } from '../i18n';
  import { documentAddress } from '../lib/address';
  import {
    anchorLocation,
    boxesForPage,
    formatBytes,
    originalFilename,
    passagePage,
    type DocumentDetailOut,
    type PassageOut,
  } from '../lib/documents';
  import { Read } from '../lib/read.svelte';
  import { Requests } from '../lib/requests';
  import { opened } from '../opened.svelte';
  import { navigate, router } from '../router.svelte';
  import type { PageProps } from '../sections';

  let { params, query }: { params: PageProps['params']; query: PageProps['query'] } = $props();

  const id = $derived(params.id ?? '');
  const cell = $derived(query.cell || defaultDocsCell());

  const requests = new Requests();
  const read = new Read(() => void readDocument());

  let title = $state<HTMLHeadingElement>();
  let detail = $state<DocumentDetailOut | null>(null);
  let missing = $state<string | null>(null);
  let passageList = $state<HTMLOListElement>();

  /** Currently selected passage id and 1-based page number. */
  let activePassageId = $state<string | null>(null);
  let currentPage = $state<number>(1);

  /** Forget preview / confirmation state. */
  let askingForget = $state(false);
  let forgetting = $state(false);
  let forgetError = $state<string | null>(null);

  const originalUrl = $derived(detail ? docsCellPath(cell, paths.documentOriginal, { id: detail.document.id }) : '');
  const isPdf = $derived(detail?.document.mime === 'application/pdf');
  const pageBoxes = $derived(detail ? boxesForPage(detail.passages, currentPage) : []);

  function parsePageParam(raw: string | undefined): number | null {
    if (!raw) return null;
    const n = Number(raw);
    if (!Number.isInteger(n) || n < 1) return null;
    return n;
  }

  function applyQuerySelection(doc: DocumentDetailOut): void {
    const wantedPassage = query.passage ?? null;
    const matched = wantedPassage
      ? doc.passages.find((p) => p.id === wantedPassage)
      : undefined;
    activePassageId = matched ? matched.id : null;

    const wantedPage = parsePageParam(query.page);
    const derivedPage = wantedPage ?? passagePage(matched) ?? 1;
    const maxPage = doc.document.pages ?? 1;
    currentPage = Math.min(Math.max(1, derivedPage), Math.max(1, maxPage));
  }

  async function readDocument(): Promise<void> {
    const docId = id;
    const docCell = cell;
    missing = null;
    askingForget = false;
    forgetError = null;
    const request = requests.begin('document');
    try {
      const out = await api.get(docsCellPath(docCell, paths.document, { id: docId }), {
        signal: request.signal,
      });
      if (request.signal.aborted) return;
      detail = out;
      opened.name = out.document.title;
      applyQuerySelection(out);
      read.land();
      if (activePassageId) {
        void scrollPassageIntoView(activePassageId);
      }
    } catch (error) {
      if (request.signal.aborted) return;
      if (error instanceof ApiError && error.status === 404) {
        detail = null;
        opened.name = null;
        missing = error.message;
        read.land();
        return;
      }
      read.fail(error instanceof Error ? error.message : t('documents.viewer.failed'));
    }
  }

  $effect(() => {
    void id;
    void cell;
    read.begin();
    void readDocument();
    return () => requests.abort();
  });

  // Follow query changes on the same document (e.g. clicking another citation).
  $effect(() => {
    const current = detail;
    const qPage = query.page;
    const qPassage = query.passage;
    if (!current || current.document.id !== id) return;
    void qPage;
    void qPassage;
    applyQuerySelection(current);
  });

  onDestroy(() => {
    opened.name = null;
    requests.abort();
  });

  async function scrollPassageIntoView(passageId: string): Promise<void> {
    await tick();
    const item = passageList?.querySelector<HTMLElement>(`[data-passage="${CSS.escape(passageId)}"]`);
    item?.scrollIntoView?.({ block: 'nearest' });
  }

  function syncAddress(nextPage: number, nextPassage: string | null): void {
    const cellParam = cell !== defaultDocsCell() && cell !== DEFAULT_DOCS_CELL ? cell : undefined;
    router.go(
      documentAddress(id, {
        page: detail?.document.pages != null ? nextPage : undefined,
        passage: nextPassage,
        cell: cellParam,
      }),
      { replace: true },
    );
  }

  function selectPassage(passage: PassageOut): void {
    activePassageId = passage.id;
    const p = passagePage(passage);
    if (p !== null) {
      currentPage = p;
    }
    syncAddress(currentPage, passage.id);
  }

  function selectFromPdf(passageId: string): void {
    activePassageId = passageId;
    syncAddress(currentPage, passageId);
    void scrollPassageIntoView(passageId);
  }

  function changePage(nextPage: number): void {
    currentPage = nextPage;
    syncAddress(nextPage, activePassageId);
  }

  async function confirmForget(): Promise<void> {
    if (!detail || forgetting) return;
    forgetting = true;
    forgetError = null;
    try {
      await api.send('DELETE', docsCellPath(cell, paths.document, { id: detail.document.id }), {});
      router.go('/documents');
    } catch (err) {
      forgetError =
        err instanceof ApiError
          ? err.message
          : err instanceof Error
            ? err.message
            : t('documents.viewer.forget.failed');
    } finally {
      forgetting = false;
    }
  }
</script>

<h1 tabindex="-1" bind:this={title}>{t('nav.document')}</h1>

<nav class="crumb-bar" aria-label={t('documents.viewer.all')}>
  <a class="back" href="/documents" onclick={navigate}>← {t('documents.viewer.all')}</a>
  {#if detail}
    <button
      type="button"
      class="button-quiet"
      disabled={askingForget || forgetting}
      onclick={() => {
        askingForget = true;
        forgetError = null;
      }}
    >
      {t('documents.viewer.forget.ask')}
    </button>
  {/if}
</nav>

<Failed
  title={t('documents.viewer.failed')}
  message={read.failed}
  again={read.again}
  onGone={() => title?.focus()}
/>

{#if missing}
  <section class="empty">
    <h2>{t('documents.viewer.missing.title')}</h2>
    <p>{t('documents.viewer.missing.body')}</p>
    <span>{missing}</span>
    <a href="/documents" onclick={navigate}>{t('documents.viewer.all')}</a>
  </section>
{:else if detail}
  <header class="doc-head">
    <div class="doc-title-row">
      <h2 dir="auto">{detail.document.title}</h2>
      <span class="chip doc-kind">{detail.document.kind.toUpperCase()}</span>
    </div>
    {#if detail.document.full_title && detail.document.full_title !== detail.document.title}
      <p class="doc-full-title" dir="auto">{detail.document.full_title}</p>
    {/if}
    <p class="doc-meta">
      {#if detail.document.pages != null}
        <span>{tCount(detail.document.pages, 'documents.add.pages')}</span>
      {/if}
      <span>{tCount(detail.passages.length, 'documents.add.passages')}</span>
      <span>{formatBytes(detail.document.size)}</span>
      <span>{dayInWords(detail.document.created_at)}</span>
      {#if detail.document.pages_without_text.length > 0}
        <span class="ocr-warn">
          {tCount(detail.document.pages_without_text.length, 'documents.add.ocr')}
        </span>
      {/if}
    </p>
  </header>

  {#if askingForget}
    <section class="forget-panel" aria-label={t('documents.viewer.forget.ask')}>
      <h3>{t('documents.viewer.forget.title', { title: detail.document.title })}</h3>
      <p>{tCount(detail.passages.length, 'documents.viewer.forget.passages')}</p>
      <p>
        {#if !detail.document.original_present}
          {t('documents.viewer.forget.blobMissing')}
        {:else if detail.original_shared}
          {t('documents.viewer.forget.blobKept', { size: formatBytes(detail.document.size) })}
        {:else}
          {t('documents.viewer.forget.blobRemoved', { size: formatBytes(detail.document.size) })}
        {/if}
      </p>
      {#if forgetError}
        <p class="failed" role="alert">
          {t('documents.viewer.forget.failed')} <span>{forgetError}</span>
        </p>
      {/if}
      <div class="acts">
        <button type="button" class="button" disabled={forgetting} onclick={confirmForget}>
          {t('documents.viewer.forget.confirm')}
        </button>
        <button
          type="button"
          class="button-quiet"
          disabled={forgetting}
          onclick={() => (askingForget = false)}
        >
          {t('action.cancel')}
        </button>
      </div>
    </section>
  {/if}

  <div class="viewer-grid">
    <section class="pane original-pane" aria-label={t('documents.viewer.original')}>
      <h3>{t('documents.viewer.original')}</h3>
      {#if !detail.document.original_present}
        <div class="empty">
          <p>{t('documents.missingOriginal')}</p>
        </div>
      {:else if isPdf}
        <PdfViewer
          url={originalUrl}
          page={currentPage}
          totalPages={detail.document.pages ?? null}
          boxes={pageBoxes}
          {activePassageId}
          onPageChange={changePage}
          onSelectPassage={selectFromPdf}
        />
      {:else}
        <div class="download-box">
          <p>{t('documents.viewer.noPreview')}</p>
          <a
            class="button-quiet"
            href={originalUrl}
            download={originalFilename(detail.document)}
          >
            {t('documents.viewer.download')}
          </a>
        </div>
      {/if}
    </section>

    <section class="pane passages-pane" aria-label={t('documents.viewer.passages')}>
      <h3>{t('documents.viewer.passages')}</h3>
      {#if detail.passages.length === 0}
        <p class="no-passages">{t('documents.viewer.passages.empty')}</p>
      {:else}
        <ol class="passages" bind:this={passageList}>
          {#each detail.passages as passage (passage.id)}
            {@const loc = anchorLocation(passage.anchor)}
            {@const isSelected = activePassageId === passage.id}
            <li data-passage={passage.id} class:selected={isSelected}>
              <button
                type="button"
                class="passage-btn"
                aria-current={isSelected ? 'true' : undefined}
                onclick={() => selectPassage(passage)}
              >
                <div class="passage-meta">
                  {#if loc}
                    <span class="loc">{loc}</span>
                  {/if}
                  {#if passage.section}
                    <span class="sec" dir="auto">{passage.section}</span>
                  {/if}
                </div>
                <div class="passage-body" dir="auto">
                  <Markdown source={passage.text} level={4} />
                </div>
              </button>
            </li>
          {/each}
        </ol>
      {/if}
    </section>
  </div>
{/if}

<style>
  .crumb-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  .back {
    color: var(--link);
    text-decoration: none;
    font-size: 13px;
  }
  .back:hover {
    text-decoration: underline;
  }
  .doc-head {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--line);
  }
  .doc-title-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .doc-title-row h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .doc-kind {
    display: inline-block;
    flex-shrink: 0;
    min-width: 44px;
    text-align: center;
    white-space: nowrap;
    overflow-wrap: normal;
    word-break: keep-all;
  }
  .doc-full-title {
    margin: 0;
    color: var(--muted);
    font-size: 13px;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  .doc-meta {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px 14px;
    color: var(--muted);
    font-size: 12.5px;
  }
  .ocr-warn {
    color: var(--warn);
  }
  .forget-panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--panel);
  }
  .forget-panel h3,
  .forget-panel p {
    margin: 0;
  }
  .forget-panel h3 {
    font-size: 14px;
    font-weight: 600;
  }
  .forget-panel p {
    color: var(--muted);
    font-size: 13px;
  }
  .viewer-grid {
    display: grid;
    grid-template-columns: minmax(360px, 1.45fr) minmax(300px, 1fr);
    gap: 16px;
    align-items: start;
  }
  @media (max-width: 900px) {
    .viewer-grid {
      grid-template-columns: 1fr;
    }
  }
  .pane {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    padding: 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--panel);
  }
  .pane h3 {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }
  .download-box {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 18px 14px;
    border-radius: var(--radius);
    border: 1px solid var(--line);
    background: var(--surface);
  }
  .download-box p {
    margin: 0;
    color: var(--muted);
    font-size: 13px;
  }
  .no-passages {
    margin: 0;
    color: var(--muted);
    font-size: 13px;
  }
  .passages {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 760px;
    overflow-y: auto;
  }
  .passages li {
    margin: 0;
  }
  .passage-btn {
    width: 100%;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--ink);
    font: inherit;
    cursor: pointer;
  }
  .passage-btn:hover {
    background: var(--hover);
  }
  .passage-btn:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: -2px;
  }
  .passages li.selected .passage-btn {
    border-color: var(--blue);
    background: var(--accent-soft);
    box-shadow: inset 3px 0 0 var(--blue);
  }
  .passage-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--muted);
  }
  .loc {
    font-weight: 600;
    color: var(--link);
    font-variant-numeric: tabular-nums;
  }
  .sec {
    overflow-wrap: anywhere;
  }
  .passage-body {
    min-width: 0;
  }
</style>
