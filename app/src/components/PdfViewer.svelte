<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- PDF page viewer backed by pdfjs-dist (self-hosted worker served from this
     origin — never a CDN) with normalised [0..1] SVG bounding-box overlays for
     passages on the current page. No inline `style=` attribute is ever written:
     all positioning uses SVG viewBox coordinates and CSS classes under the
     strict CSP of `serve`. -->

<script lang="ts">
  import { onDestroy } from 'svelte';
  import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
  import type { PDFDocumentLoadingTask, PDFDocumentProxy, RenderTask } from 'pdfjs-dist';
  import { t } from '../i18n';
  import type { PageBox } from '../lib/documents';

  interface Props {
    /** Same-origin URL of the original PDF (`/api/v1/cells/{cell}/documents/{id}/original`). */
    url: string;
    /** 1-based page number currently shown. */
    page: number;
    /** Total page count from metadata (refined once PDF.js opens the file). */
    totalPages?: number | null;
    /** Normalised [0..1] passage bounding boxes lying on `page`. */
    boxes: PageBox[];
    /** Currently highlighted passage id, if any. */
    activePassageId: string | null;
    /** Called when the user navigates to another page via the toolbar. */
    onPageChange: (page: number) => void;
    /** Called when the user clicks or activates a bounding box on the page. */
    onSelectPassage: (passageId: string) => void;
  }

  let {
    url,
    page,
    totalPages = null,
    boxes,
    activePassageId,
    onPageChange,
    onSelectPassage,
  }: Props = $props();

  let canvas = $state<HTMLCanvasElement>();
  let pdfDoc = $state<PDFDocumentProxy | null>(null);
  let loadedUrl = $state<string | null>(null);
  let numPages = $state<number | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let activeTask: PDFDocumentLoadingTask | null = null;
  let activeRender: RenderTask | null = null;
  let loadController: AbortController | null = null;

  const pageCount = $derived(numPages ?? totalPages ?? 1);
  const clampedPage = $derived(Math.min(Math.max(1, page), Math.max(1, pageCount)));

  async function destroyTask(task: PDFDocumentLoadingTask | null): Promise<void> {
    if (!task) return;
    try {
      await task.destroy();
    } catch {
      // ignore teardown errors
    }
  }

  async function openPdf(targetUrl: string): Promise<void> {
    loadController?.abort();
    const controller = new AbortController();
    loadController = controller;
    loading = true;
    error = null;
    const prevTask = activeTask;
    activeTask = null;
    pdfDoc = null;
    numPages = null;
    if (prevTask) await destroyTask(prevTask);

    try {
      const response = await fetch(targetUrl, {
        credentials: 'same-origin',
        signal: controller.signal,
      });
      if (!response.ok) {
        throw new Error(`HTTP ${response.status}`);
      }
      const bytes = new Uint8Array(await response.arrayBuffer());
      if (controller.signal.aborted) return;

      const pdfjs = await import('pdfjs-dist');
      if (controller.signal.aborted) return;
      pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

      const task = pdfjs.getDocument({
        data: bytes,
        disableFontFace: true,
        useWasm: false,
        useWorkerFetch: false,
      });
      activeTask = task;
      const doc = await task.promise;
      if (controller.signal.aborted) {
        await destroyTask(task);
        return;
      }
      pdfDoc = doc;
      loadedUrl = targetUrl;
      numPages = doc.numPages;
    } catch (err) {
      if (controller.signal.aborted) return;
      error = err instanceof Error ? err.message : t('documents.viewer.pdfError');
    } finally {
      if (loadController === controller) loading = false;
    }
  }

  async function renderPage(doc: PDFDocumentProxy, pageNum: number, targetCanvas: HTMLCanvasElement): Promise<void> {
    if (activeRender) {
      activeRender.cancel();
      activeRender = null;
    }
    try {
      const pdfPage = await doc.getPage(pageNum);
      const baseViewport = pdfPage.getViewport({ scale: 1 });
      const targetWidth = Math.max(320, targetCanvas.parentElement?.clientWidth || 640);
      const scale = targetWidth / Math.max(1, baseViewport.width);
      const viewport = pdfPage.getViewport({ scale });
      const dpr = Math.min(window.devicePixelRatio || 1, 2);

      targetCanvas.width = Math.max(1, Math.floor(viewport.width * dpr));
      targetCanvas.height = Math.max(1, Math.floor(viewport.height * dpr));

      const task = pdfPage.render({
        canvas: targetCanvas,
        viewport,
        transform: dpr === 1 ? undefined : [dpr, 0, 0, dpr, 0, 0],
      });
      activeRender = task;
      await task.promise;
    } catch (err) {
      if (err instanceof Error && err.name === 'RenderingCancelledException') return;
      error = err instanceof Error ? err.message : t('documents.viewer.pdfError');
    } finally {
      activeRender = null;
    }
  }

  $effect(() => {
    const target = url;
    if (target && target !== loadedUrl) {
      void openPdf(target);
    }
  });

  $effect(() => {
    const doc = pdfDoc;
    const targetCanvas = canvas;
    const targetPage = clampedPage;
    if (doc && targetCanvas) {
      void renderPage(doc, targetPage, targetCanvas);
    }
  });

  onDestroy(() => {
    loadController?.abort();
    activeRender?.cancel();
    void destroyTask(activeTask);
  });

  function goPrev(): void {
    if (clampedPage > 1) onPageChange(clampedPage - 1);
  }

  function goNext(): void {
    if (clampedPage < pageCount) onPageChange(clampedPage + 1);
  }

  function boxKey(event: KeyboardEvent, passageId: string): void {
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      onSelectPassage(passageId);
    }
  }
</script>

<div class="pdf-viewer">
  <div class="toolbar">
    <button type="button" class="button-quiet" disabled={clampedPage <= 1} onclick={goPrev}>
      {t('documents.viewer.pagePrev')}
    </button>
    <span class="pager" aria-live="polite">
      {t('documents.viewer.page', { n: clampedPage, total: pageCount })}
    </span>
    <button type="button" class="button-quiet" disabled={clampedPage >= pageCount} onclick={goNext}>
      {t('documents.viewer.pageNext')}
    </button>
  </div>

  {#if error}
    <p class="pdf-note" role="status">{t('documents.viewer.pdfError')}</p>
  {:else if loading}
    <p class="pdf-note" role="status">{t('documents.viewer.pdfLoading')}</p>
  {/if}

  <div class="sheet" data-page={clampedPage}>
    <canvas class="page-canvas" bind:this={canvas}></canvas>
    <svg
      class="overlay"
      viewBox="0 0 1 1"
      preserveAspectRatio="none"
      aria-label={t('documents.viewer.original')}
    >
      {#each boxes as box (box.key)}
        <rect
          class="box"
          class:active={box.passageId === activePassageId}
          data-passage={box.passageId}
          data-active={box.passageId === activePassageId ? 'true' : 'false'}
          x={box.x}
          y={box.y}
          width={box.width}
          height={box.height}
          role="button"
          tabindex="0"
          aria-label={t('documents.viewer.selectPassage', { n: box.order + 1 })}
          onclick={() => onSelectPassage(box.passageId)}
          onkeydown={(event) => boxKey(event, box.passageId)}
        />
      {/each}
    </svg>
  </div>
</div>

<style>
  .pdf-viewer {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }
  .pager {
    color: var(--muted);
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
  }
  .pdf-note {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
  }
  .sheet {
    position: relative;
    width: 100%;
    min-height: 360px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
  }
  .page-canvas {
    display: block;
    width: 100%;
    height: auto;
  }
  .overlay {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .box {
    fill: color-mix(in srgb, var(--blue) 8%, transparent);
    stroke: color-mix(in srgb, var(--blue) 35%, transparent);
    stroke-width: 0.002;
    cursor: pointer;
    transition: fill 120ms ease, stroke 120ms ease;
  }
  .box:hover,
  .box:focus-visible {
    fill: color-mix(in srgb, var(--blue) 18%, transparent);
    stroke: var(--blue);
    outline: none;
  }
  .box.active {
    fill: color-mix(in srgb, var(--blue) 26%, transparent);
    stroke: var(--blue);
    stroke-width: 0.004;
  }
</style>
