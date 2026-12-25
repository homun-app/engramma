<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Document Viewer (`/documents/:id`, optional `?page=4&passage=<id>`):
     left pane renders PDFs via pdfjs-dist with interactive normalised passage
     bounding-box overlays (or a download link for Office/HTML, or "Original
     not on this device" when the blob is absent locally); right pane lists the
     passages in reading order. Clicking a passage jumps to its page and lights
     its bounding box, and vice versa. Each passage can be corrected in place
     while keeping the original highlighted on the left, shows a "Corrected by
     you" badge with a History panel reusing `NoteStory` (no duplication of
     history/restore), and the document title can be renamed in place. -->

<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import Failed from '../components/Failed.svelte';
  import Icon from '../components/Icon.svelte';
  import Markdown from '../components/Markdown.svelte';
  import NoteStory from '../components/NoteStory.svelte';
  import InvoiceTable from '../components/InvoiceTable.svelte';
  import { initialReading, reviewedPage, selectionStructure, type Reading } from '../lib/ocrReview';
  import GridEditor from '../components/GridEditor.svelte';
  import { incompleteGroups, groupRows, spacingGroups, selectedRows, toggleGroup, type SpacingGroups } from '../lib/spacing';
  import { invoiceRows, suggestedHeaders, gridText, readGrid } from '../lib/invoice';
  import { browserFast } from '../lib/browserFast';
  import type { Region } from '../lib/region';
  import PdfViewer from '../components/PdfViewer.svelte';
  import { ApiError, api } from '../api/client';
  import { defaultDocsCell, docsCellPath } from '../api/cell';
  import { apiPath, paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { dayInWords, t, tCount } from '../i18n';
  import PdfFolders from './PdfFolders.svelte';
  import { copyIndex, folderLabels } from '../lib/folderVersions';
  import Orbit from '../components/six/Orbit.svelte';
  import type { Point } from '../lib/scene';
  import { address, documentAddress, noteAddress } from '../lib/address';
  import {
    ocrPages,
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
  import { write } from '../lib/write';
  import { opened } from '../opened.svelte';
  import { navigate, router } from '../router.svelte';
  import type { PageProps } from '../sections';

  type NoteDetailOut = components['schemas']['NoteDetailOut'];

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

  /** Inline document title rename state. */
  let renamingTitle = $state(false);
  let renameDraft = $state('');
  let savingRename = $state(false);
  let renameError = $state<string | null>(null);
  let renameBtn = $state<HTMLButtonElement>();
  let renameInput = $state<HTMLInputElement>();

  /** Inline passage correction state. */
  let editingPassageId = $state<string | null>(null);
  let editDraft = $state('');
  let savingEdit = $state(false);
  let editError = $state<string | null>(null);
  let editTextarea = $state<HTMLTextAreaElement>();
  const editButtons = $state<Record<string, HTMLButtonElement | undefined>>({});

  /** Inline passage history panel state (reusing `NoteStory`). */
  let historyPassageId = $state<string | null>(null);
  let historyDetail = $state<NoteDetailOut | null>(null);
  let historyLoading = $state(false);
  let historyError = $state<string | null>(null);
  const historyButtons = $state<Record<string, HTMLButtonElement | undefined>>({});

  const project = $derived(query.project);
  const originalUrl = $derived(detail ? withQuery(docsCellPath(cell, paths.documentOriginal, { id: detail.document.id }), {project_id:project}) : '');
  let filterText = $state('');
  let processing = $state(false);
  let processMessage = $state('');
  let processError = $state('');
  let editMode = $state(false);
  const protectedEdits = $derived(detail?.passages.some((p) => p.corrected));
  let onlyFields = $state(false);
  const fields = $derived(detail?.passages.filter(isField).length ?? 0);
  function isField(p: PassageOut): boolean {
    return p.anchor?.primary.locator?.startsWith('field:') === true && p.anchor.primary.page != null;
  }
  function fieldParts(p: PassageOut): { key: string; value: string } | null {
    if (!isField(p)) return null;
    const split = p.text.indexOf(': ');
    if (split <= 0 || !p.text.slice(split + 2).trim()) return null;
    return { key: p.text.slice(0, split), value: p.text.slice(split + 2) };
  }
  const needle = $derived(filterText.trim().toLocaleLowerCase());
  const isWeb = $derived(detail?.document.kind === 'html');
  function matches(p: PassageOut): boolean {
    if (onlyFields && !isField(p)) return false;
    return !needle || [p.section, p.text].some((s) => s?.toLocaleLowerCase().includes(needle));
  }
  const isPdf = $derived(detail?.document.mime === 'application/pdf');
  function tableOf(p: PassageOut) {
    return p.anchor?.primary.locator?.startsWith('table:') ? invoiceRows(p.text) : null;
  }
  const structured = $derived(isPdf && (fields > 0 || detail?.passages.some((p) => tableOf(p))));
  const preview = $derived(structured && !editMode);
  type Draft = { passage: PassageOut; text: string; rows: string[][] | null; headers?: number; shared: boolean };
  let drafts = $state<Draft[]>([]);
  let draftPage = $state(0);
  let pageBusy = $state(false);
  let pageError = $state('');
  const hasOcr = $derived(detail?.passages.some(p => p.anchor?.primary.locator?.startsWith('ocr:')));
  const fullPages = $derived(new Set(detail?.passages.flatMap(p => {
    const a = p.anchor?.primary;
    return a?.page && !a.bbox && a.locator?.startsWith('ocr:') ? [a.page] : [];
  })));
  let selecting = $state(false);
  let region = $state<Region | null>(null);
  function closeSelection() {
    selecting = false;
    region = null;
  }
  const candidates = $derived(ocrPages(detail?.document.page_kinds).filter(n => !fullPages.has(n)));
  let tableRequested = $state<components['schemas']['Structure']>();
  let alignedHeaders = $state(1);
  let headers = $state(1);
  let groups = $state<SpacingGroups>([]);
  let headerDepths: Record<string, number> = {};

  function toggleRows(index: number, gap?: number) {
    if (!pending[0]?.grid || accepting) return;
    if (reading === 'aligned') {
      const next = toggleGroup(groups, index, alignedHeaders, headerDepths, gap);
      pending[0].aligned_grid = next.rows;
      alignedHeaders = next.headers;
      return;
    }
    const next = toggleGroup(groups, index, headers, headerDepths, gap);
    pending[0].grid = next.rows;
    headers = next.headers;
  }

  let reading = $state<Reading>('text');
  const useGrid = $derived(reading === 'grid');
  let pending = $state<components['schemas']['OcrPage'][]>([]);
  let progress = $state<{ page: number; index: number; total: number } | null>(null);
  let accepting = $state(false);
  const reviewing = $derived(!!progress || !!pending.length || accepting);
  const locked = $derived(!!drafts.length || reviewing || selecting);
  let viewer = $state<ReturnType<typeof PdfViewer>>();
  const ocrPath = $derived(docsCellPath(cell, paths.documentOcr, { id }));

  function showScan(page: number) {
    activePassageId = null;
    currentPage = page;
    syncAddress(page, null);
  }

  function cancelOcr() {
    requests.abort('ocr');
    pending = [];
    progress = null;
    processError = processMessage = '';
  }

  async function recognize(pages: number[], bounds?: Region, method?: components['schemas']['Structure'] | 'auto') {
    if (!detail || reviewing || drafts.length || processing || selecting !== !!bounds) return;
    tableRequested = undefined;
    groups = [];
    headerDepths = {};
    reading = 'text';
    headers = 1;
    const request = requests.begin('ocr');
    const hash = detail.document.hash;
    processError = processMessage = '';
    try {
      for (const [i, page] of pages.entries()) {
        progress = { page, index: i + 1, total: pages.length };
        showScan(page);
        const table = method === 'auto' ? selectionStructure(await api.send('POST', apiPath(paths.ocr),
          { action: 'verify' }, { signal: request.signal, timeoutMs: 135000, unreachable: false })) : method;
        if (request.signal.aborted) return;
        tableRequested = table;
        const result = await api.send('POST', ocrPath, { page, hash, ...(table ? { table } : {}), ...(bounds ? {region: bounds} : {}) }, { signal: request.signal, timeoutMs: 135000, unreachable: false });
        if (request.signal.aborted) return;
        if (result.browser) {
          const currentViewer = viewer;
          if (!currentViewer) throw new Error(t('documents.viewer.pdfError'));
          result.text = await browserFast((n, signal) => currentViewer.raster(n, signal, result.region as Region | undefined), page, request.signal);
          if (request.signal.aborted) return;
        }
        if (result.grid) {
          headers = suggestedHeaders(result.grid);
          if (result.aligned_grid) alignedHeaders = suggestedHeaders(result.aligned_grid);
          reading = initialReading(result);
          if (result.grid_source === 'sparse') {
            groups = spacingGroups(result.grid);
            result.grid = selectedRows(groups);
          } else if (result.column_text && !result.open_border) {
            groups = incompleteGroups(result.aligned_grid ?? result.grid);
            if (groups.length) {
              if (result.aligned_grid) result.aligned_grid = selectedRows(groups);
              else result.grid = selectedRows(groups);
            }
          }
        }
        pending.push(result);
      }
    } catch (error) {
      if (!request.signal.aborted) processError = t('documents.ocr.failed') + (error instanceof Error ? ' ' + error.message : '');
    } finally {
      if (!request.signal.aborted) {
        progress = null;
        if (pending[0]) showScan(pending[0].page);
      }
    }
  }

  function nextScan() {
    pending.shift();
    if (pending[0]) showScan(pending[0].page);
  }

  const activeGrid = $derived(reading === 'aligned' ? pending[0]?.aligned_grid : useGrid ? pending[0]?.grid : null);
  const canAccept = $derived(activeGrid
    ? activeGrid.flat().some(v => v.trim() && !['←', '↑'].includes(v.trim()))
    : !!(reading === 'columns' ? pending[0]?.column_text : pending[0]?.text)?.trim());

  async function acceptScan() {
    const draft = pending[0];
    if (!draft || !canAccept) return;
    const result = reviewedPage(draft, reading, reading === 'aligned' ? alignedHeaders : headers);
    if (!result?.text.trim() || accepting || progress) return;
    const request = requests.begin('ocr');
    accepting = true;
    processError = processMessage = '';
    try {
      await api.send('PUT', ocrPath, result, { signal: request.signal, timeoutMs: 60000 });
      if (request.signal.aborted) return;
      filterText = '';
      onlyFields = false;
      const previous = new Set(detail?.passages.map(p => p.id));
      closeSelection();
      await readDocument(true);
      if (request.signal.aborted) return;
      processMessage = t('documents.ocr.saved', { n: result.page });
      nextScan();
      if (!pending.length) {
        const saved = detail?.passages.find(p => !previous.has(p.id) && p.anchor?.primary.page === result.page && p.anchor.primary.locator?.startsWith('ocr:'));
        if (saved) {
          selectPassage(saved);
          void scrollPassageIntoView(saved.id);
        }
      }
    } catch (error) {
      if (!request.signal.aborted) processError = error instanceof Error ? error.message : t('documents.ocr.saveFailed');
    } finally {
      if (!request.signal.aborted) accepting = false;
    }
  }

  const kind = $derived(detail?.document.page_kinds?.[currentPage - 1]);
  const pageItems = $derived(detail?.passages.filter((p) => p.anchor && [p.anchor.primary, ...p.anchor.extra].some((a) => a.page === currentPage)) ?? []);
  const changes = $derived(drafts.flatMap((d) => {
    const body = d.rows ? gridText(d.rows, d.headers ?? 1) : d.text;
    return d.shared || body === d.passage.text ? [] : [{ id: d.passage.id, original: d.passage.text, body }];
  }));

  function savedGrid(p: PassageOut) {
    return p.anchor?.primary.locator?.startsWith('ocr:') && p.anchor.primary.bbox ? readGrid(p.text) : null;
  }

  function beginPage() {
    draftPage = currentPage;
    processMessage = processError = pageError = '';
    drafts = pageItems.map((p) => ({
      passage: p, text: p.text, rows: tableOf(p), ...savedGrid(p),
      shared: !p.anchor || [p.anchor.primary, ...p.anchor.extra].some((a) => a.page !== currentPage),
    }));
  }

  async function savePage() {
    if (!detail || !changes.length || pageBusy) return;
    const request = requests.begin('page-save');
    pageBusy = true;
    pageError = '';
    try {
      const updated = await api.send('PUT', docsCellPath(cell, paths.documentPage, { id: detail.document.id }),
        { page: draftPage, edits: changes }, { signal: request.signal });
      if (request.signal.aborted) return;
      const byId = new Map(updated.map((p) => [p.id, p]));
      detail = { ...detail, passages: detail.passages.map((p) => byId.get(p.id) ?? p) };
      filterText = '';
      onlyFields = editMode = false;
      drafts = [];
      processMessage = t('documents.pageSaved');
    } catch (error) {
      if (!request.signal.aborted) pageError = t('documents.pageError') + (error instanceof Error ? ' ' + error.message : '');
    } finally {
      if (!request.signal.aborted) pageBusy = false;
    }
  }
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

  let origins = $state<components['schemas']['DocumentsOut']>();
  let copied = $state<{id:string; ok:boolean}>();
  async function copyExcerpt(id:string, text:string){
    try{
      await navigator.clipboard.writeText(text);
      copied={id,ok:true};
    }catch{copied={id,ok:false};}
  }
  let citationOpen = $state(false);
  const excerpt = $derived(citationOpen && query.passage ? detail?.passages.find(p=>p.id===activePassageId) : undefined);
  const neighbours = $derived.by<Point[]>(()=>{
    if(!detail || !excerpt) return [];
    const points:Point[]=[];
    if(project) points.push({label:t('type.project'),kind:t('six.related'),icon:'note',href:noteAddress(project)});
    else {
      points.push({label:cell,kind:t('documents.cell'),icon:'cell',href:address('/documents',{cell})});
      if(origins){
        const labels=folderLabels(origins);
        const sources=new Set(origins.versions.filter(v=>v.document===id).map(v=>v.source));
        for(const f of origins.folders) if(sources.has(f.source)) points.push({
          label:labels.get(f.source) || t('six.folder'),kind:t('six.folder'),icon:'folder',
          href:address('/documents',{cell,folder:f.generation})
        });
      }
    }
    const index=detail.passages.indexOf(excerpt);
    for(const passage of detail.passages.slice(Math.max(index-2,0),index+3)){
      if(passage.id!==excerpt.id) points.push({label:passage.text.slice(0,85),kind:t('nav.document'),icon:'documents',
        href:documentAddress(id,{cell,project,passage:passage.id})});
    }
    return points;
  });
  let originError = $state(false);
  const copies = $derived(copyIndex(origins?.versions ?? [], origins?.folders ?? []));
  async function loadOrigins() {
    const request = requests.begin('origins');
    originError = false;
    try {
      const out = await api.get(withQuery(docsCellPath(cell, paths.documents), {project_id:project}), {signal:request.signal, unreachable:false});
      if (!request.signal.aborted) origins = out;
    } catch {
      if (!request.signal.aborted) {
        origins = undefined;
        originError = true;
      }
    }
  }

  async function readDocument(preserveSelection = false): Promise<void> {
    const docId = id;
    const docCell = cell;
    missing = null;
    if (!preserveSelection) {
      filterText = '';
      onlyFields = false;
      askingForget = false;
      forgetError = null;
    }
    const request = requests.begin('document');
    try {
      const out = await api.get(withQuery(docsCellPath(docCell, paths.document, { id: docId }), {project_id:project}), {
        signal: request.signal,
      });
      if (request.signal.aborted) return;
      detail = out;
      void loadOrigins();
      opened.name = out.document.title;
      if (!preserveSelection) {
        applyQuerySelection(out);
      }
      read.land();
      if (!preserveSelection) citationOpen = !!query.passage;
      if (!preserveSelection && activePassageId && !citationOpen) {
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
    void project;
    detail = null;
    opened.name = null;
    closeSelection();
    drafts = [];
    pending = [];
    progress = null;
    accepting = false;
    pageBusy = false;
    processing = false;
    processMessage = processError = '';
    editMode = false;
    renamingTitle = false;
    renameError = null;
    editingPassageId = null;
    editError = null;
    historyPassageId = null;
    historyDetail = null;
    historyError = null;
    read.begin();
    origins = undefined;
    originError = false;
    void readDocument();
    return () => requests.abort();
  });

  // Follow query changes on the same document (e.g. clicking another citation).
  $effect(() => {
    const current = detail;
    const qPage = query.page;
    const qPassage = query.passage;
    if (!current || current.document.id !== id || locked) return;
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
    const cellParam = cell !== defaultDocsCell() ? cell : undefined;
    router.go(
      documentAddress(id, {
        page: detail?.document.pages != null ? nextPage : undefined,
        passage: nextPassage,
        cell: project ? cell : cellParam,
        project,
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
    const passage = detail?.passages.find((p) => p.id === passageId);
    if (passage && !matches(passage)) {
      if (!isField(passage)) onlyFields = false;
      if (!matches(passage)) filterText = '';
    }
    activePassageId = passageId;
    syncAddress(currentPage, passageId);
    void scrollPassageIntoView(passageId);
  }

  function changePage(nextPage: number): void {
    currentPage = nextPage;
    syncAddress(nextPage, activePassageId);
  }

  // --- Inline document title rename -----------------------------------------

  async function startRename(): Promise<void> {
    if (!detail || savingRename) return;
    renamingTitle = true;
    renameDraft = detail.document.title;
    renameError = null;
    await tick();
    renameInput?.focus();
    renameInput?.select();
  }

  async function cancelRename(): Promise<void> {
    renamingTitle = false;
    renameError = null;
    await tick();
    renameBtn?.focus();
  }

  function onRenameKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' && !event.isComposing) {
      event.preventDefault();
      void cancelRename();
    }
  }

  async function saveRename(): Promise<void> {
    if (!detail || savingRename) return;
    const trimmed = renameDraft.trim();
    if (!trimmed) return;
    const request = requests.begin('rename');
    savingRename = true;
    renameError = null;
    try {
      const written = await write(
        request,
        'PATCH',
        docsCellPath(cell, paths.document, { id: detail.document.id }),
        { title: trimmed },
      );
      if (written === null) return;
      if (!written.ok) {
        renameError = written.message;
        return;
      }
      detail = { ...detail, document: written.answer.document };
      opened.name = written.answer.document.title;
      renamingTitle = false;
    } finally {
      if (!request.signal.aborted) savingRename = false;
    }
    await tick();
    renameBtn?.focus();
  }

  // --- Inline passage correction --------------------------------------------

  async function startEditPassage(passage: PassageOut): Promise<void> {
    if (savingEdit) return;
    // Keep the original highlighted on the left pane while editing.
    selectPassage(passage);
    editingPassageId = passage.id;
    editDraft = passage.text;
    editError = null;
    await tick();
    if (editTextarea) {
      editTextarea.focus();
      const end = editTextarea.value.length;
      editTextarea.setSelectionRange(end, end);
    }
  }

  async function cancelEditPassage(): Promise<void> {
    const pid = editingPassageId;
    editingPassageId = null;
    editError = null;
    await tick();
    if (pid) editButtons[pid]?.focus();
  }

  function onEditKeydown(passage: PassageOut, event: KeyboardEvent): void {
    if (event.isComposing) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      void cancelEditPassage();
      return;
    }
    if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      void saveEditPassage(passage);
    }
  }

  async function saveEditPassage(passage: PassageOut): Promise<void> {
    if (!detail || savingEdit) return;
    if (editDraft.trim().length === 0) return;
    const request = requests.begin('correct');
    savingEdit = true;
    editError = null;
    let savedPassage: PassageOut | null = null;
    try {
      const written = await write(
        request,
        'PUT',
        docsCellPath(cell, paths.documentPassage, { id: detail.document.id, pid: passage.id }),
        { body: editDraft },
      );
      if (written === null) return;
      if (!written.ok) {
        editError = written.message;
        return;
      }
      savedPassage = written.answer.passage;
      detail = {
        ...detail,
        passages: detail.passages.map((p) => (p.id === savedPassage!.id ? savedPassage! : p)),
      };
      editingPassageId = null;
    } finally {
      if (!request.signal.aborted) savingEdit = false;
    }
    if (savedPassage && historyPassageId === savedPassage.id) {
      void loadPassageHistory(savedPassage.id);
    }
    await tick();
    editButtons[passage.id]?.focus();
  }

  // --- Passage history & restore (reusing `NoteStory`) ----------------------

  async function loadPassageHistory(passageId: string): Promise<void> {
    const request = requests.begin('passage-history');
    historyLoading = true;
    historyError = null;
    try {
      const answer = await api.get(docsCellPath(cell, paths.note, { id: passageId }), {
        signal: request.signal,
      });
      if (request.signal.aborted) return;
      historyDetail = answer;
    } catch (error) {
      if (request.signal.aborted) return;
      historyError = error instanceof ApiError ? error.message : t('documents.viewer.history.failed');
    } finally {
      if (!request.signal.aborted) historyLoading = false;
    }
  }

  async function toggleHistory(passage: PassageOut): Promise<void> {
    if (historyPassageId === passage.id) {
      historyPassageId = null;
      historyDetail = null;
      historyError = null;
      await tick();
      historyButtons[passage.id]?.focus();
      return;
    }
    selectPassage(passage);
    historyPassageId = passage.id;
    historyDetail = null;
    historyError = null;
    await loadPassageHistory(passage.id);
  }

  async function reloadAfterRestore(passageId: string): Promise<void> {
    await readDocument(true);
    if (historyPassageId === passageId) {
      await loadPassageHistory(passageId);
    }
  }

  // --- Forget document ------------------------------------------------------

  async function reprocess(): Promise<void> {
    if (!detail || processing || protectedEdits || hasOcr || locked) return;
    const request = requests.begin('reprocess');
    const before = detail.passages.length;
    processing = true;
    processMessage = processError = '';
    try {
      const updated = await api.send('POST', docsCellPath(cell, paths.documentReprocess, { id: detail.document.id }), {}, { signal: request.signal, timeoutMs: 180000 });
      if (request.signal.aborted) return;
      historyPassageId = activePassageId = null;
      editMode = false;
      syncAddress(1, null);
      await readDocument();
      if (!request.signal.aborted) processMessage = before === updated.passages
        ? t('documents.sameCount')
        : t('documents.processed', { before, after: updated.passages });
    } catch (error) {
      if (!request.signal.aborted) processError = t('documents.processFailed') + (error instanceof Error ? ' ' + error.message : '');
    } finally {
      if (!request.signal.aborted) processing = false;
    }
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
  {#if project}<a class="back" href={noteAddress(project)} onclick={navigate}>← {t('project.back')}</a>{/if}
  <a class="back" href={address('/documents',{cell})} onclick={navigate}>← {t('documents.viewer.all')}</a>
  {#if detail && !selecting && !reviewing}
    {#if detail.document.original_present}
      <button type="button" class="button" disabled={locked || processing || !!hasOcr || protectedEdits || askingForget || forgetting || renamingTitle || !!editingPassageId || !!historyPassageId} onclick={reprocess}>
        {processing ? t('documents.processing') : t('documents.reprocess')}
      </button>
    {/if}
    <button
      type="button"
      class="button-quiet"
      disabled={locked || processing || askingForget || forgetting}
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
    <h2>{project?t('project.missing'):t('documents.viewer.missing.title')}</h2>
    <p>{project?t('project.changed'):t('documents.viewer.missing.body')}</p>
    <span>{missing}</span>
    <a href={address('/documents',{cell})} onclick={navigate}>{t('documents.viewer.all')}</a>
  </section>
{:else if detail}
  {#if excerpt}
    <section class="six-split citation">
      <div class="quote">
        <small>{t('nav.document')} · {cell}</small>
        <h2 dir="auto">{detail.document.title}{copies.get(id)?.suffix ?? ''}</h2>
        <blockquote dir="auto"><small>{t('six.excerpt')}</small>{excerpt.text}</blockquote>
        <h3>{t('nav.document')}</h3>
        <p dir="auto">{detail.document.title} · {cell}</p>
        <button class="button" onclick={()=>{const selected=excerpt.id; citationOpen=false; void scrollPassageIntoView(selected);}}>{t('six.openDoc')} ↓</button>
        <button class="button-quiet" onclick={()=>copyExcerpt(excerpt.id,excerpt.text)}>{t('six.copyQuote')}</button>
        {#if copied?.id===excerpt.id}<p role="status">{t(copied.ok?'six.copied':'six.copyFailed')}</p>{/if}
        <h3>{t('six.related')} · {neighbours.length}</h3>
        {#each neighbours as point,i (i)}
          <a href={point.href} onclick={navigate}>{point.label} · {point.kind} →</a>
        {/each}
      </div>
      <div class="constellation"><Orbit label={detail.document.title} kind={t('nav.document')} points={neighbours}/></div>
    </section>
  {/if}
  <header class="doc-head">
    {#if renamingTitle}
      <form
        class="rename-form"
        onsubmit={(event) => {
          event.preventDefault();
          void saveRename();
        }}
      >
        <label class="sr-only" for="doc-rename-input">{t('documents.viewer.rename.label')}</label>
        <input
          id="doc-rename-input"
          type="text"
          class="rename-input"
          dir="auto"
          bind:this={renameInput}
          bind:value={renameDraft}
          disabled={savingRename}
          onkeydown={onRenameKeydown}
        />
        <div class="acts">
          <button
            type="submit"
            class="button"
            disabled={savingRename || renameDraft.trim().length === 0}
            aria-busy={savingRename}
          >
            {t('documents.viewer.rename.save')}
          </button>
          <button
            type="button"
            class="button-quiet"
            disabled={savingRename}
            onclick={() => void cancelRename()}
          >
            {t('action.cancel')}
          </button>
        </div>
        {#if renameError}
          <p class="failed" role="alert" lang="en">{renameError}</p>
        {/if}
      </form>
    {:else}
      <div class="doc-title-row">
        <h2 dir="auto">{detail.document.title}{copies.get(id)?.suffix ?? ''}</h2>
        <button
          type="button"
          class="icon-btn"
          aria-label={t('documents.viewer.rename.ask')}
          title={t('documents.viewer.rename.ask')}
          disabled={processing || locked}
          bind:this={renameBtn}
          onclick={() => void startRename()}
        >
          <Icon name="pencil" size="sm" />
        </button>
        <span class="chip doc-kind">{detail.document.kind.toUpperCase()}</span>
      </div>
    {/if}
    {#if detail.document.full_title && detail.document.full_title !== detail.document.title}
      <p class="doc-full-title" dir="auto">{detail.document.full_title}</p>
    {/if}
    {#if selecting || reviewing}
      <p class="availability">{t('documents.ocr.device')}</p>
    {:else}
      <p class="doc-meta">
        {#if detail.document.pages != null}
          <span>{tCount(detail.document.pages, 'documents.add.pages')}</span>
        {/if}
        <span>{tCount(detail.passages.length, 'documents.add.passages')}</span>
        <span>{formatBytes(detail.document.size)}</span>
        <span>{dayInWords(detail.document.created_at)}</span>
        {#if candidates.length > 0}
          <span class="ocr-warn">
            {tCount(candidates.length, 'documents.add.ocr')}
          </span>
        {/if}
      </p>
      {#if isPdf && kind}
        <div class="assessment">
          <span aria-live="polite">
            <strong>{t('documents.pageNo', { n: currentPage })}</strong> ·
            {#if fullPages.has(currentPage)}{t('documents.ocr.done')}
            {:else if kind === 'scan'}{t('documents.scan')}
            {:else if kind === 'marginal'}{t('documents.marginal')}
            {:else if kind === 'digital'}{t('documents.digital')}
            {:else if kind === 'blank'}{t('documents.blank')}
            {:else}{t('documents.graphic')}{/if}
          </span>
          {#if candidates.length}
            <details>
              <summary>{t('documents.reviewScans')} ({candidates.length})</summary>
              <div class="scan-links">
              {#each candidates as n (n)}
                <button type="button" class="button-quiet" aria-current={currentPage === n ? 'page' : undefined}
                  disabled={locked} onclick={() => changePage(n)}>{t('documents.pageNo', { n })}</button>
              {/each}
              </div>
            </details>
          {/if}
        </div>
      {:else if isPdf && !detail.document.page_kinds?.length}
        <p class="availability">{t('documents.unassessed')}</p>
      {/if}
      {#if detail.passages.length}
        <p class="availability">{t('documents.indexed')} <a href="/search" onclick={navigate}>{t('notes.unified')} →</a></p>
      {/if}
      {#if isPdf && detail.document.original_present}
        <div class="mode-bar">
          <span>OCR · {t('documents.ocr.local')}</span>
          <button type="button" class="button-quiet" disabled={locked || processing || askingForget || forgetting || renamingTitle || !!editingPassageId || !!historyPassageId}
            onclick={() => { selecting = true; processMessage = processError = ''; }}>{t('documents.ocr.select')}</button>
          {#if candidates.includes(currentPage)}
            <button type="button" class="button" disabled={locked || processing || askingForget || forgetting || renamingTitle || !!editingPassageId || !!historyPassageId}
              onclick={() => recognize([currentPage])}>{t('documents.ocr.start')}</button>
          {/if}
          {#if candidates.length > 1 || (candidates.length && !candidates.includes(currentPage))}
            <button type="button" class="button-quiet" disabled={locked || processing || askingForget || forgetting || renamingTitle || !!editingPassageId || !!historyPassageId}
              onclick={() => recognize(candidates)}>{t('documents.ocr.all', { n: candidates.length })}</button>
          {/if}
        </div>
      {/if}
      {#if hasOcr}<p class="availability">{t('documents.ocr.protected')}</p>{/if}
      {#if protectedEdits}<p class="availability">{t('documents.protected')}</p>{/if}
    {/if}
    {#if processMessage}<p role="status">{processMessage}</p>{/if}
    {#if processError}<p class="failed" role="alert">{processError}</p>{/if}
  </header>

  {#if originError}<p role="status">{t('folders.unavailable')}</p>{/if}
  {#if origins && !selecting && !reviewing && !(project && (editingPassageId || renamingTitle || drafts.length))}
    {#key cell + '/' + id}
      <PdfFolders {copies} viewer={id} picker={false} {cell} folders={origins.folders ?? []} versions={origins.versions ?? []}
        reload={project ? () => readDocument(true) : loadOrigins} href={other=>documentAddress(other,{cell:query.cell,project})}/>
    {/key}
  {/if}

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

  <div class="viewer-grid" inert={processing}>
    <section class="pane original-pane" aria-label={t('documents.viewer.original')}>
      <h3>{isWeb ? t('documents.reader') : t('documents.viewer.original')}</h3>
      {#if isWeb}
        <article class="reader" dir="auto">
          {#each detail.passages as passage (passage.id)}
            <Markdown source={passage.text} level={4} />
          {/each}
        </article>
      {/if}
      {#if !detail.document.original_present}
        <div class="empty">
          <p>{t('documents.missingOriginal')}</p>
        </div>
      {:else if isPdf}
        <PdfViewer bind:this={viewer}
          {selecting} bind:region frozen={reviewing} cancelSelection={closeSelection}
          url={originalUrl}
          {locked}
          page={currentPage}
          totalPages={detail.document.pages ?? null}
          boxes={pageBoxes}
          {activePassageId}
          onPageChange={changePage}
          onSelectPassage={selectFromPdf}
        />
      {:else}
        <div class="download-box">
          {#if !isWeb}<p>{t('documents.viewer.noPreview')}</p>{/if}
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
      {#if progress}
        <div class="mode-bar">
          <span role="status">{t('documents.ocr.progress', { n: progress.page, index: progress.index, total: progress.total })}</span>
          <button type="button" class="button-quiet" onclick={cancelOcr}>{t('action.cancel')}</button>
        </div>
        <progress max={progress.total} value={progress.index - 1} aria-label={t('documents.ocr.start')}></progress>
      {:else if pending[0]}
        <h3 class="review-title">{activeGrid ? t('documents.ocr.reviewTable', { n: pending[0].page }) : t('documents.ocr.review', { n: pending[0].page })}</h3>
        {#if hasOcr || kind === 'marginal' || (selecting && detail.passages.some(p => p.anchor?.primary.page === currentPage))}
          <p class="ocr-warn">{t('documents.ocr.marginal')}</p>
        {/if}
        {#if useGrid && pending[0].grid_source === 'aligned' && !headers}
          <p class="ocr-warn">{t('documents.ocr.sourceAligned')}</p>
        {/if}
        {#if pending[0].open_border}
          <p class="ocr-warn" role="status">{t('documents.ocr.openBorder')}</p>
        {/if}
        {#if pending[0].column_text != null}
          <fieldset disabled={accepting}>
            <legend>{t('documents.ocr.order')}</legend>
            {#if pending[0].aligned_grid}
              <p class="ocr-warn" role="status">{pending[0].grid_source === 'aligned' ? t('documents.ocr.offset') : t('documents.ocr.conflict')}</p>
            {:else}
              <p>{t('documents.ocr.orderHint')}</p>
            {/if}
            {#if (pending[0].aligned_grid ?? pending[0].grid)?.some(row => row.includes(''))}
              <p class="ocr-warn">{t('documents.ocr.emptyCheck')}</p>
            {/if}
            <label><input type="radio" bind:group={reading} value="text" /> {t('documents.ocr.originalOrder')}</label>
            <label><input type="radio" bind:group={reading} value="columns" /> {t('documents.ocr.byColumn')}</label>
            {#if pending[0].grid}
              <label><input type="radio" bind:group={reading} value="grid" /> {pending[0].aligned_grid && pending[0].grid_source === 'slanet' ? t('documents.ocr.layout') : t('documents.ocr.gridOrder')}</label>
              {#if pending[0].aligned_grid}
                <label><input type="radio" bind:group={reading} value="aligned" /> {t('documents.ocr.pairs')}</label>
              {/if}
            {/if}
          </fieldset>
        {/if}
        {#if groups.length && (pending[0]?.aligned_grid ? reading === 'aligned' : useGrid || pending[0]?.column_text == null)}
          {#if pending[0]?.grid_source === 'sparse'}
            <p class="ocr-warn">{t('documents.ocr.reviewSparse')}</p>
          {/if}
            {#each groups as group, i (i)}
              {@const ambiguous = group.separate.length > 1}
              {#if ambiguous || (!activeGrid && groupRows(group)[0]!.some(v => !v.trim() || /\s/.test(v)))}
                <div class="row-choice" role="group" aria-label={t('documents.ocr.group', { n: i + 1 })}>
                  <div aria-live="polite">
                    {#each groupRows(group) as row, line (line)}
                      <div>{row.map(v => v.trim() || '□').join(' | ')}</div>
                    {/each}
                  </div>
                  {#if activeGrid && ambiguous}
                    <button type="button" class="button-quiet" disabled={accepting}
                      onclick={() => toggleRows(i)}>{group.cuts.every(Boolean) ? t('documents.ocr.join') : t('documents.ocr.separate')}</button>
                    {#if group.cuts.length > 1}
                      <div class="line-cuts">
                        {#each group.cuts as cut, gap (gap)}
                          <label>
                            <input type="checkbox" disabled={accepting} checked={cut}
                              onchange={() => toggleRows(i, gap)} />
                            {t('documents.ocr.breakBefore', { line: group.separate[gap + 1]!.map(v => v || '□').join(' | ') })}
                          </label>
                        {/each}
                      </div>
                    {/if}
                  {/if}
                </div>
              {/if}
            {/each}
        {/if}
        {#if reading === 'aligned' && pending[0].aligned_grid}
          <GridEditor allowDrop={!groups.length} bind:rows={pending[0].aligned_grid} bind:headers={alignedHeaders} disabled={accepting}
            change={(r,c,v) => { pending[0]!.aligned_grid![r]![c] = v; }} />
        {:else if useGrid && pending[0].grid}
          <GridEditor allowDrop={!groups.length || !!pending[0].aligned_grid} bind:rows={pending[0].grid} bind:headers disabled={accepting}
            change={(r,c,v) => { pending[0]!.grid![r]![c] = v; }} />
        {:else if reading === 'columns' && pending[0].column_text != null}
          <textarea class="passage-textarea" rows="16" disabled={accepting} aria-label={t('documents.ocr.byColumn')}
            bind:value={pending[0].column_text}></textarea>
        {:else}
        {#if tableRequested && !pending[0].grid}<p class="ocr-warn">{t('documents.ocr.noGrid')}</p>{/if}
        <textarea class="passage-textarea" rows="16" disabled={accepting} aria-label={t('documents.ocr.text')}
          placeholder={t('documents.ocr.empty')} bind:value={pending[0].text}></textarea>
        {/if}
        {#if pending[0].grid && pending[0].column_text == null}
            <label><input type="checkbox" disabled={accepting} checked={useGrid}
              onchange={e => reading = e.currentTarget.checked ? 'grid' : 'text'} /> {t('documents.ocr.useGrid')}</label>
        {/if}
        <details>
          <summary>{t('documents.ocr.details')}</summary>
          {#if activeGrid}<pre>{pending[0].text}</pre>{/if}
          <p>{pending[0].latin ? 'PP-OCRv5 Latin' : 'Tesseract Fast'}</p>
          {#if pending[0].grid && (useGrid || pending[0].column_text == null)}
            {@const source = pending[0].grid_source}
            <strong>{source === 'lines' ? t('documents.ocr.sourceLines')
              : source === 'aligned' ? t('documents.ocr.sourceAligned')
              : source === 'sparse' ? t('documents.ocr.sourceSparse')
              : t('documents.ocr.sourcePlus')}</strong>
          {/if}
        </details>
        <p class="availability">{t('documents.ocr.notice')}</p>
        <button type="button" class="button" disabled={accepting || !canAccept} onclick={acceptScan}>{t('documents.ocr.accept')}</button>
        <button type="button" class="button-quiet" disabled={accepting} onclick={nextScan}>{selecting ? t('documents.ocr.retry') : t('documents.ocr.discard')}</button>
        {#if pending.length > 1}
          <button type="button" class="button-quiet" disabled={accepting} onclick={cancelOcr}>{t('documents.ocr.stop', { n: pending.length })}</button>
        {/if}
      {:else if selecting}
        <h3>{t('documents.ocr.select')} · {t('documents.pageNo', {n:currentPage})}</h3>
        <p>{t('documents.ocr.guide')}</p>
        <button type="button" class="button" disabled={!region} onclick={() => region && recognize([currentPage], region, 'auto')}>{t('documents.ocr.readRegion')}</button>
        <button type="button" class="button-quiet" onclick={closeSelection}>{t('action.cancel')}</button>
        <details>
          <summary>{t('documents.ocr.more')}</summary>
          <p>{t('documents.ocr.keys')}</p>
          <div class="mode-bar">
            <button type="button" class="button-quiet" disabled={!region} onclick={() => region && recognize([currentPage], region)}>{t('documents.ocr.textOnly')}</button>
            <button type="button" class="button-quiet" disabled={!region} onclick={() => region && recognize([currentPage], region, 'lines')}>{t('documents.ocr.grid')}</button>
            <button type="button" class="button-quiet" disabled={!region} onclick={() => region && recognize([currentPage], region, 'slanet')}>SLANet_plus (Latin)</button>
          </div>
        </details>
      {:else if drafts.length}
        <div class="mode-bar">
          <h3>{t('documents.pageNo', { n: draftPage })}</h3>
          <button type="button" class="button-quiet" disabled={pageBusy} onclick={() => (drafts = [])}>{t('action.cancel')}</button>
          <button type="button" class="button" disabled={pageBusy || !changes.length} onclick={savePage}>{t('documents.savePage')}</button>
        </div>
        {#if pageError}<p class="failed" role="alert">{pageError}</p>{/if}
        <ol class="passages page-editor" bind:this={passageList} inert={pageBusy}>
          {#each drafts as d, i (d.passage.id)}
            <li data-passage={d.passage.id} class:selected={activePassageId === d.passage.id}
                onfocusin={() => (activePassageId = d.passage.id)}>
              {#if d.shared}
                <p>{t('documents.sharedPage')}</p>
                <Markdown source={d.text} level={4} />
              {:else if d.rows && d.headers !== undefined}
                <GridEditor bind:rows={d.rows} bind:headers={d.headers}
                  change={(r,c,v) => { d.rows![r]![c] = v; }} />
              {:else if d.rows}
                <InvoiceTable rows={d.rows} editing change={(r, c, value) => { d.rows![r]![c] = value; }} />
              {:else}
                <textarea class="passage-textarea" aria-label={t('documents.viewer.correct.aria', { n: i + 1 })}
                  rows={Math.min(18, d.text.split('\n').length + 1)} bind:value={d.text}></textarea>
              {/if}
            </li>
          {/each}
        </ol>
      {:else}
      <div class="mode-bar">
        <h3>{structured ? t('documents.extracted') : t('documents.viewer.passages')}</h3>
        {#if structured}
          <button type="button" class="button-quiet" aria-pressed={preview} disabled={!!editingPassageId || !!historyPassageId} onclick={() => (editMode = false)}>{t('documents.preview')}</button>
          <button type="button" class="button-quiet" aria-pressed={editMode} onclick={() => (editMode = true)}>{t('documents.viewer.passages')}</button>
        {/if}
        {#if isPdf && pageItems.length}
          <button type="button" class="button" disabled={askingForget || renamingTitle || !!editingPassageId || !!historyPassageId} onclick={beginPage}>
            {t('documents.editPage')} · {currentPage}
          </button>
        {/if}
      </div>
      {#if detail.passages.length === 0}
        <p class="no-passages">{t('documents.viewer.passages.empty')}</p>
      {:else}
        {#if fields > 0}
          <label class="fields-filter">
            <input type="checkbox" bind:checked={onlyFields} disabled={editingPassageId !== null} />
            {t('documents.fields', { n: fields })}
          </label>
        {/if}
        <input type="search" aria-label={t('documents.find')} placeholder={t('documents.find')} bind:value={filterText} disabled={editingPassageId !== null} />
        {#if needle && !detail.passages.some(matches)}
          <p role="status">{t('documents.none')}</p>
        {/if}
        <ol class="passages" class:preview bind:this={passageList}>
          {#each detail.passages as passage, idx (passage.id)}
            {@const loc = anchorLocation(passage.anchor)}
            {@const field = fieldParts(passage)}
            {@const rows = tableOf(passage)}
            {@const isSelected = activePassageId === passage.id}
            {@const isEditing = editingPassageId === passage.id}
            {@const isHistoryOpen = historyPassageId === passage.id}
            <li hidden={!matches(passage)} data-passage={passage.id} class:selected={isSelected} class:editing={isEditing}>
              <div class="passage-card">
                <button
                  type="button"
                  class="passage-btn"
                  aria-current={isSelected ? 'true' : undefined}
                  onclick={() => selectPassage(passage)}
                >
                  <div class="passage-meta" hidden={preview}>
                    {#if isWeb}
                      <span class="loc">{t('documents.number', { n: idx + 1 })}</span>
                    {:else if loc}
                      <span class="loc">{loc}</span>
                    {/if}
                    {#if passage.section}
                      <span class="sec" dir="auto">{passage.section}</span>
                    {/if}
                  </div>
                  {#if !isEditing}
                    <div class="passage-body" dir="auto">
                      {#if passage.anchor?.primary.locator?.startsWith('ocr:')}
                        {@const grid = savedGrid(passage)}
                        {#if grid}
                          <InvoiceTable rows={grid.rows} headers={grid.headers} merge />
                        {:else}
                          <span class="ocr-text">{passage.text}</span>
                        {/if}
                      {:else if rows}
                        <InvoiceTable {rows} />
                      {:else if field}
                        <div class="field-pair">
                          <span class="field-key" dir="auto">{field.key}</span>
                          <strong dir="auto">{field.value}</strong>
                        </div>
                      {:else}
                        <Markdown source={passage.text} level={4} />
                      {/if}
                    </div>
                  {/if}
                </button>

                {#if isEditing}
                  <div class="passage-editor-box">
                    <label class="sr-only" for="passage-edit-{passage.id}">
                      {t('documents.viewer.correct.label')}
                    </label>
                    <textarea
                      id="passage-edit-{passage.id}"
                      class="passage-textarea"
                      dir="auto"
                      rows={Math.max(4, Math.min(14, editDraft.split('\n').length + 2))}
                      bind:this={editTextarea}
                      bind:value={editDraft}
                      disabled={savingEdit}
                      onkeydown={(event) => onEditKeydown(passage, event)}
                    ></textarea>
                    <p class="editor-hint">{t('documents.viewer.correct.hint')}</p>
                    {#if editError}
                      <p class="failed" role="alert" lang="en">{editError}</p>
                    {/if}
                    <div class="acts">
                      <button
                        type="button"
                        class="button"
                        disabled={savingEdit || editDraft.trim().length === 0}
                        aria-busy={savingEdit}
                        onclick={() => void saveEditPassage(passage)}
                      >
                        {t('documents.viewer.correct.save')}
                      </button>
                      <button
                        type="button"
                        class="button-quiet"
                        disabled={savingEdit}
                        onclick={() => void cancelEditPassage()}
                      >
                        {t('action.cancel')}
                      </button>
                    </div>
                  </div>
                {:else}
                  <div class="passage-footer" hidden={preview}>
                    <div class="passage-badges">
                      {#if passage.corrected}
                        <span class="corrected-label">{t('documents.viewer.correctedByYou')}</span>
                      {/if}
                      {#if passage.corrected || passage.has_history}
                        <button
                          type="button"
                          class="history-link"
                          aria-expanded={isHistoryOpen}
                          bind:this={historyButtons[passage.id]}
                          onclick={() => void toggleHistory(passage)}
                        >
                          {isHistoryOpen ? t('documents.viewer.history.close') : t('documents.viewer.history')}
                        </button>
                      {/if}
                    </div>
                    <button
                      type="button"
                      class="correct-btn"
                      aria-label={t('documents.viewer.correct.aria', { n: idx + 1 })}
                      title={t('documents.viewer.correct')}
                      bind:this={editButtons[passage.id]}
                      onclick={() => void startEditPassage(passage)}
                    >
                      <Icon name="pencil" size="sm" />
                      <span>{t('documents.viewer.correct')}</span>
                    </button>
                  </div>
                {/if}

                {#if isHistoryOpen}
                  <div class="passage-history">
                    {#if historyLoading && !historyDetail}
                      <p class="history-loading">{t('app.loading')}</p>
                    {:else if historyError}
                      <p class="failed" role="alert" lang="en">{historyError}</p>
                    {:else if historyDetail}
                      <NoteStory
                        detail={historyDetail}
                        restorePath={docsCellPath(cell, paths.restore, { id: passage.id })}
                        reload={() => reloadAfterRestore(passage.id)}
                        resetKey={passage.id}
                        headingLevel={4}
                        headingId="passage-story-{passage.id}"
                        stripPassageRelations={true}
                      />
                    {/if}
                  </div>
                {/if}
              </div>
            </li>
          {/each}
        </ol>
      {/if}
      {/if}
    </section>
  </div>
{/if}

<style>
  .citation{border-bottom:1px solid var(--line)}
  .constellation{height:calc(100dvh - var(--bar) - var(--trail));min-height:360px;position:sticky;top:var(--bar)}
  .quote{padding:clamp(20px,3vw,48px);overflow-wrap:anywhere;min-width:0}
  .quote h2{font-size:clamp(23px,2vw,32px);letter-spacing:-.04em;margin:8px 0}
  .quote small,.quote h3{color:var(--muted);font-size:12px;font-weight:620;letter-spacing:.08em;text-transform:uppercase}
  .quote h3{margin:28px 0 8px;padding-top:20px;border-top:1px solid var(--line)}
  .quote a{display:block;color:var(--link);padding:12px 0;text-decoration:none}
  .quote button{margin:4px 4px 4px 0}
  blockquote{margin:28px 0;padding:16px;border:1px solid var(--thread);border-radius:14px;background:var(--accent-soft);white-space:pre-wrap;max-height:38vh;overflow:auto;line-height:1.6;font-size:16px}
  blockquote small{display:block;color:var(--link);margin-bottom:8px}
  @media(max-width:940px){.constellation{position:relative;top:auto;height:42dvh}}
  .crumb-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  .back {
    margin-right: auto;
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
    gap: 8px;
    flex-wrap: wrap;
  }
  .doc-title-row h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    flex-shrink: 0;
  }
  .icon-btn:hover {
    background: var(--hover);
    color: var(--ink);
    border-color: var(--line);
  }
  .icon-btn:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
    color: var(--ink);
  }
  .rename-form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .rename-input {
    flex: 1 1 280px;
    max-width: 640px;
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
  .assessment {
    font-size: 13px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 16px;
  }
  .scan-links {
    display: flex;
    align-items: center;
    white-space: nowrap;
    overflow-x: auto;
    gap: 6px;
  }
  .scan-links [aria-current] {
    background: var(--accent-soft);
    color: var(--blue);
  }
  .ocr-text { white-space: pre-wrap; overflow-wrap: anywhere; }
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
  .line-cuts { flex-basis: 100%; display: grid; gap: 4px; overflow-wrap: anywhere; }
  .row-choice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 12px;
    padding: 6px 0;
    border-bottom: 1px solid var(--line);
    overflow-wrap: anywhere;
    font-variant-numeric: tabular-nums;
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
  .pane h3.review-title { font-size: 15px; color: inherit; }
  .passages-pane pre { white-space: pre-wrap; overflow-wrap: anywhere; }
  .assessment summary, .passages-pane summary { cursor: pointer; color: var(--muted); font-size: 13px; }
  .pane h3 {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }
  .availability {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
  }
  .reader {
    overflow: auto;
    max-height: 60vh;
    overflow-wrap: anywhere;
    line-height: 1.6;
  }
  .passages li[hidden] { display: none; }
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
  .passage-card {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
  }
  .passages li.selected .passage-card {
    border-color: var(--blue);
    background: var(--accent-soft);
    box-shadow: inset 3px 0 0 var(--blue);
  }
  .passage-btn {
    width: 100%;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px 6px;
    border: 0;
    background: transparent;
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
  .page-editor li { min-width: 0; padding: 6px; border-left: 3px solid transparent; }
  .page-editor li.selected { border-color: var(--blue); background: var(--accent-soft); }
  .mode-bar {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }
  .mode-bar h3 { margin-right: auto; }
  .mode-bar [aria-pressed="true"] { background: var(--accent-soft); color: var(--link); }
  .preview { gap: 0; background: var(--surface); padding: 8px; }
  .preview .passage-card { border: 0; border-radius: 0; border-bottom: 1px solid var(--line); }
  .preview .passage-btn { padding: 10px 12px; }
  .preview .passage-body { width: 100%; }
  .preview .field-pair { grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr); gap: 16px; }
  .preview .field-pair strong { text-align: end; }
  .preview [hidden] { display: none; }
  .fields-filter {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .field-pair {
    display: grid;
    gap: 4px;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  .field-key {
    color: var(--muted);
    font-size: 13px;
  }
  .field-pair strong {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .passage-body {
    max-width: 100%;
    min-width: 0;
  }
  .passage-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    padding: 2px 10px 8px 12px;
  }
  .passage-badges {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    font-size: 12px;
  }
  .corrected-label {
    display: inline-flex;
    align-items: center;
    padding: 1px 8px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--ink);
    font-size: 11.5px;
    font-weight: 500;
  }
  .history-link {
    padding: 2px 4px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--link);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .history-link:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
  }
  .correct-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--muted);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
    opacity: 0;
    transition: opacity 0.12s ease;
  }
  .passage-card:hover .correct-btn,
  .passage-card:focus-within .correct-btn,
  .passages li.selected .correct-btn,
  .correct-btn:focus-visible {
    opacity: 1;
  }
  @media (hover: none) {
    .correct-btn {
      opacity: 1;
    }
  }
  .correct-btn:hover {
    background: var(--hover);
    color: var(--ink);
  }
  .correct-btn:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
    color: var(--ink);
  }
  .passage-editor-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 4px 12px 12px;
  }
  .passage-textarea {
    width: 100%;
    box-sizing: border-box;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
    line-height: 1.5;
    resize: vertical;
  }
  .passage-textarea:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 1px;
    border-color: var(--blue);
  }
  .editor-hint {
    margin: 0;
    color: var(--muted);
    font-size: 11.5px;
  }
  .passage-history {
    padding: 0 12px 12px;
  }
  .history-loading {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: 12.5px;
  }

  .viewer-grid .pane{border-radius:18px;background:var(--surface);border:1px solid var(--line)}
  .doc-head{padding-bottom:18px;border-bottom:1px solid var(--line)}

</style>
