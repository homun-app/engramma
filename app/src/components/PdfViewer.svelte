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

  import RegionEditor from './RegionEditor.svelte';
  import { pixels, type Region } from '../lib/region';

  interface Props {
    selecting?: boolean;
    frozen?: boolean;
    region?: Region | null;
    cancelSelection?: () => void;
    /** Same-origin URL of the original PDF (`/api/v1/cells/{cell}/documents/{id}/original`). */
    url: string;
    /** 1-based page number currently shown. */
    page: number;
    locked?: boolean;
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
    locked = false,
    selecting = false,
    frozen = false,
    region = $bindable(null),
    cancelSelection = () => {},
    totalPages = null,
    boxes,
    activePassageId,
    onPageChange,
    onSelectPassage,
  }: Props = $props();

  const ZOOM_STEPS = [50, 75, 100, 125, 150, 175, 200] as const;
  const FIT_WIDTH_INDEX = 2;

  let viewportEl = $state<HTMLDivElement>();
  let viewportWidth = $state(0);
  let zoomIndex = $state<number>(FIT_WIDTH_INDEX);
  let canvas = $state<HTMLCanvasElement>();
  let pdfDoc = $state<PDFDocumentProxy | null>(null);
  let loadedUrl = $state<string | null>(null);
  let numPages = $state<number | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let activeTask: PDFDocumentLoadingTask | null = null;
  let activeRender: RenderTask | null = null;
  let loadController: AbortController | null = null;

  /** A separate raster, independent of zoom, highlights and screen density. */
  export async function raster(n: number, signal: AbortSignal, bounds?: Region): Promise<ArrayBuffer> {
    if (!pdfDoc || loadedUrl !== url) throw new Error(t('documents.viewer.pdfError'));
    const sheet = await pdfDoc.getPage(n);
    signal.throwIfAborted();
    const base = sheet.getViewport({ scale: 1 });
    const viewport = sheet.getViewport({ scale: 2100 / Math.max(base.width, base.height) });
    const surface = document.createElement('canvas');
    const [left,top,right,bottom] = pixels(bounds ?? [0,0,1,1], Math.ceil(viewport.width), Math.ceil(viewport.height));
    surface.width = right-left;
    surface.height = bottom-top;
    const task = sheet.render({ canvas: surface, viewport, transform: [1,0,0,1,-left,-top] });
    const stop = () => task.cancel();
    signal.addEventListener('abort', stop);
    try {
      await task.promise;
      return await new Promise<ArrayBuffer>((resolve, reject) => {
        surface.toBlob(blob => blob ? resolve(blob.arrayBuffer()) : reject(new Error(t('documents.viewer.pdfError'))));
      });
    } finally {
      signal.removeEventListener('abort', stop);
      surface.width = surface.height = 0;
    }
  }

  const pageCount = $derived(numPages ?? totalPages ?? 1);
  const clampedPage = $derived(Math.min(Math.max(1, page), Math.max(1, pageCount)));
  const zoomPct = $derived(ZOOM_STEPS[zoomIndex]!);
  const isFitWidth = $derived(zoomIndex === FIT_WIDTH_INDEX);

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

  let generation = 0;
  let renderedPage = $state(0);

  async function renderPage(
    doc: PDFDocumentProxy,
    pageNum: number,
    targetCanvas: HTMLCanvasElement,
    widthPx: number,
    zoomPercent: number,
  ): Promise<void> {
    const version = ++generation;
    renderedPage = 0;
    if (activeRender) {
      activeRender.cancel();
      activeRender = null;
    }
    try {
      const pdfPage = await doc.getPage(pageNum);
      if (version !== generation || doc !== pdfDoc) return;
      const baseViewport = pdfPage.getViewport({ scale: 1 });
      const columnWidth = Math.max(320, widthPx || viewportEl?.clientWidth || 640);
      const targetWidth = Math.max(240, columnWidth * (zoomPercent / 100));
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
      if (version === generation) renderedPage = pageNum;
    } catch (err) {
      if (err instanceof Error && err.name === 'RenderingCancelledException') return;
      error = err instanceof Error ? err.message : t('documents.viewer.pdfError');
    } finally {
      if (version === generation) activeRender = null;
    }
  }

  $effect(() => {
    const target = url;
    if (target && target !== loadedUrl) {
      zoomIndex = FIT_WIDTH_INDEX;
      void openPdf(target);
    }
  });

  $effect(() => {
    const el = viewportEl;
    if (!el) return;
    const measure = () => {
      const next = Math.floor(el.clientWidth);
      if (next > 0 && Math.abs(next - viewportWidth) >= 2) {
        viewportWidth = next;
      }
    };
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  });

  $effect(() => {
    const doc = pdfDoc;
    const targetCanvas = canvas;
    const targetPage = clampedPage;
    const width = viewportWidth;
    const pct = zoomPct;
    if (doc && targetCanvas) {
      void renderPage(doc, targetPage, targetCanvas, width, pct);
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

  function zoomOut(): void {
    if (zoomIndex > 0) zoomIndex -= 1;
  }

  function zoomIn(): void {
    if (zoomIndex < ZOOM_STEPS.length - 1) zoomIndex += 1;
  }

  function fitWidth(): void {
    zoomIndex = FIT_WIDTH_INDEX;
  }

  let pan: { id: number; x: number; y: number; left: number; top: number } | null = null;
  let dragging = $state(false);
  let dragged = false;

  function startPan(event: PointerEvent): void {
    if (selecting && !frozen) return;
    // Let the browser handle touch scrolling and pinch gestures.
    if (!event.isPrimary || event.button !== 0) return;
    dragged = false;
    const view = viewportEl;
    if (event.pointerType === 'touch' || !view || zoomPct <= 100 || !(event.target instanceof Element)) return;
    // Capture on the original target so a stationary click still selects a box.
    event.target.setPointerCapture(event.pointerId);
    pan = { id: event.pointerId, x: event.clientX, y: event.clientY, left: view.scrollLeft, top: view.scrollTop };
  }

  function movePan(event: PointerEvent): void {
    if (!pan || pan.id !== event.pointerId || !viewportEl) return;
    const dx = event.clientX - pan.x;
    const dy = event.clientY - pan.y;
    if (!dragging && Math.hypot(dx, dy) < 5) return;
    dragging = dragged = true;
    viewportEl.scrollLeft = pan.left - dx;
    viewportEl.scrollTop = pan.top - dy;
  }

  function endPan(event: PointerEvent): void {
    if (pan?.id !== event.pointerId) return;
    pan = null;
    dragging = false;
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
    <div class="pager-controls">
      <button type="button" class="button-quiet" disabled={locked || clampedPage <= 1} onclick={goPrev}>
        {t('documents.viewer.pagePrev')}
      </button>
      <span class="pager" aria-live="polite">
        {t('documents.viewer.page', { n: clampedPage, total: pageCount })}
      </span>
      <button type="button" class="button-quiet" disabled={locked || clampedPage >= pageCount} onclick={goNext}>
        {t('documents.viewer.pageNext')}
      </button>
    </div>
    <div class="zoom-controls" role="group" aria-label={t('documents.viewer.zoom')}>
      <button
        type="button"
        class="button-quiet zoom-step"
        disabled={zoomIndex <= 0}
        aria-label={t('documents.viewer.zoomOut')}
        onclick={zoomOut}
      >−</button>
      <span class="zoom-value" aria-live="polite">{zoomPct}%</span>
      <button
        type="button"
        class="button-quiet zoom-step"
        disabled={zoomIndex >= ZOOM_STEPS.length - 1}
        aria-label={t('documents.viewer.zoomIn')}
        onclick={zoomIn}
      >+</button>
      <button
        type="button"
        class="button-quiet"
        aria-pressed={isFitWidth}
        onclick={fitWidth}
      >{t('documents.viewer.fitWidth')}</button>
    </div>
  </div>

  {#if error}
    <p class="pdf-note" role="status">{t('documents.viewer.pdfError')}</p>
  {:else if loading}
    <p class="pdf-note" role="status">{t('documents.viewer.pdfLoading')}</p>
  {/if}

  <div class="viewport" class:zoomed={zoomPct > 100} class:dragging bind:this={viewportEl}>
    <div class="sheet" data-page={clampedPage} data-zoom={zoomPct}
      role="presentation"
      onpointerdown={startPan}
      onpointermove={movePan}
      onpointerup={endPan}
      onpointercancel={endPan}
      onlostpointercapture={endPan}
    >
      <canvas class="page-canvas" bind:this={canvas}></canvas>
      {#if selecting}
        {#if renderedPage === page && loadedUrl === url && !loading && !error}
          <RegionEditor bind:region {frozen} cancel={cancelSelection}/>
        {/if}
      {:else}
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
            onclick={(event) => {
              if (!dragged || event.detail === 0) onSelectPassage(box.passageId);
            }}
            onkeydown={(event) => boxKey(event, box.passageId)}
          />
        {/each}
      </svg>
      {/if}
    </div>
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
    gap: 8px 12px;
    flex-wrap: wrap;
  }
  .pager-controls,
  .zoom-controls {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .pager,
  .zoom-value {
    color: var(--muted);
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .zoom-value {
    min-width: 3.4em;
    text-align: center;
  }
  .zoom-step {
    min-width: 30px;
    padding: 5px 8px;
  }
  .pdf-note {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
  }
  .viewport {
    width: 100%;
    min-height: 360px;
    overflow: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .viewport.zoomed {
    max-height: 72vh;
    user-select: none;
  }
  .zoomed .sheet, .zoomed .box { cursor: grab; }
  .dragging .sheet, .dragging .box { cursor: grabbing; }
  .sheet {
    position: relative;
    width: 100%;
    margin: 0 auto;
  }
  .sheet[data-zoom='50'] {
    width: 50%;
  }
  .sheet[data-zoom='75'] {
    width: 75%;
  }
  .sheet[data-zoom='100'] {
    width: 100%;
  }
  .sheet[data-zoom='125'] {
    width: 125%;
  }
  .sheet[data-zoom='150'] {
    width: 150%;
  }
  .sheet[data-zoom='175'] {
    width: 175%;
  }
  .sheet[data-zoom='200'] {
    width: 200%;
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
    fill: transparent;
    stroke: transparent;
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
