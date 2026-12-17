// SPDX-License-Identifier: Apache-2.0

// The Document Viewer: opens a synthetic minimal PDF fixture at `?page=&passage=`,
// highlights the selected passage's normalised bounding box, syncs clicks
// bidirectionally between passages and PDF boxes, offers a download link for
// non-PDF formats, and previews + executes "Forget this document".

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { api } from '../api/client';
import { docsCellPath } from '../api/cell';
import { apiPath, paths } from '../api/paths';
import { setLang } from '../i18n';
import { noteId } from '../lib/fixtures';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { comeIn, memory, stubServer } from '../test/server';
import DocumentViewer from './DocumentViewer.svelte';

/**
 * Minimal synthetic valid 2-page PDF fixture (pure ASCII, no external binary)
 * served by the stubbed `/original` endpoint in tests.
 */
const MINIMAL_PDF = new TextEncoder().encode(
  [
    '%PDF-1.4',
    '1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj',
    '2 0 obj << /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >> endobj',
    '3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >> endobj',
    '4 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >> endobj',
    'trailer << /Root 1 0 R >>',
    '%%EOF',
  ].join('\n'),
);

// Stub pdfjs-dist so jsdom tests verify workerSrc wiring and real PDF byte
// loading without requiring a browser canvas/WebWorker implementation.
const pdfRenderCalls: number[] = [];
const pdfRenderWidths: number[] = [];
const pdfWorkerSources: string[] = [];

vi.mock('pdfjs-dist', () => {
  const GlobalWorkerOptions = {
    _src: '',
    get workerSrc() {
      return this._src;
    },
    set workerSrc(val: string) {
      this._src = val;
      pdfWorkerSources.push(val);
    },
  };
  return {
    GlobalWorkerOptions,
    getDocument: ({ data }: { data: Uint8Array }) => {
      // Confirm real PDF header bytes reached PDF.js.
      const head = new TextDecoder().decode(data.slice(0, 8));
      if (!head.startsWith('%PDF-')) {
        return { promise: Promise.reject(new Error('invalid PDF header')) };
      }
      return {
        destroy: async () => {},
        promise: Promise.resolve({
          numPages: 2,
          getPage: async (pageNum: number) => ({
            getViewport: ({ scale }: { scale: number }) => ({ width: 612 * scale, height: 792 * scale }),
            render: ({ viewport }: { viewport: { width: number } }) => {
              pdfRenderCalls.push(pageNum);
              pdfRenderWidths.push(Math.round(viewport.width));
              return { promise: Promise.resolve(), cancel: () => {} };
            },
          }),
        }),
      };
    },
  };
});

describe('the Document Viewer', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    pdfRenderCalls.length = 0;
    pdfRenderWidths.length = 0;
    pdfWorkerSources.length = 0;
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    router.go('/');
    setLang('en');
  });

  it('reads saved web text without loading HTML and filters passages locally', async () => {
    comeIn();
    const id = noteId(801);
    const server = stubServer([
      [docsCellPath('docs', paths.document, { id }), {
        cell: 'docs',
        document: {
          id, title: 'Example', source: 'https://example.org/', mime: 'text/html', kind: 'html',
          hash: 'b'.repeat(64), size: 135, passages: 2, created_at: '2026-12-12T09:00:00Z',
          reader: 'html-reader@2', added_from: 'url', pages_without_text: [], original_present: true,
        },
        summary: 'Example',
        passages: ['Orion', 'Delta'].map((text, order) => ({
          id: noteId(802 + order), order, text, corrected: false, has_history: false,
          anchor: { primary: { order, locator: 'offset:' + order }, extra: [] },
        })),
      }],
      ...memory(),
    ]);
    render(DocumentViewer, { params: { id }, query: {} });
    const field = await screen.findByRole('searchbox', { name: 'Find in document' });
    expect(screen.queryByText(/offset:/)).toBeNull();
    expect(screen.getByText('Saved page text')).toBeTruthy();
    await fireEvent.input(field, { target: { value: 'DELTA' } });
    expect(screen.getAllByRole('listitem')).toHaveLength(1);
    await fireEvent.input(field, { target: { value: 'unknown' } });
    expect(screen.getByText('No passage contains this text.')).toBeTruthy();
    expect(server.asked).not.toContain(docsCellPath('docs', paths.documentOriginal, { id }));
  });

  it('lights the selected passage bounding box on the requested PDF page and syncs clicks both ways', async () => {
    comeIn();
    const docId = noteId(810);
    const p1Id = noteId(811);
    const p2Id = noteId(812);
    const p3Id = noteId(813);

    const server = stubServer([
      [
        docsCellPath('docs', paths.document, { id: docId }),
        {
          cell: 'docs',
          document: {
            id: docId,
            title: 'Orion Contract.pdf',
            source: 'file:orion-contract.pdf',
            mime: 'application/pdf',
            kind: 'pdf',
            hash: 'a'.repeat(64),
            size: MINIMAL_PDF.byteLength,
            pages: 2,
            passages: 3,
            created_at: '2026-12-12T09:00:00Z',
            reader: 'pdf-text@1',
            added_from: 'file',
            pages_without_text: [],
            page_kinds: ['digital', 'marginal'],
            original_present: true,
          },
          summary: 'Pages: 2\nPassages: 3',
          passages: [
            {
              id: p1Id,
              order: 0,
              section: 'Intro',
              anchor: {
                primary: { page: 1, bbox: [0.1, 0.12, 0.9, 0.25], locator: null, order: 0 },
                extra: [],
              },
              text: 'Orion energy agreement between Claudio and Gaia.',
              corrected: false,
              has_history: false,
            },
            {
              id: p2Id,
              order: 1,
              section: 'Cancellation',
              anchor: {
                primary: { page: 2, bbox: [0.1, 0.2, 0.9, 0.36], locator: null, order: 1 },
                extra: [],
              },
              text: 'Thirty days written notice is required to cancel.',
              corrected: false,
              has_history: false,
            },
            {
              id: p3Id,
              order: 2,
              section: 'Renewal',
              anchor: {
                primary: { page: 2, bbox: [0.1, 0.45, 0.9, 0.6], locator: null, order: 2 },
                extra: [],
              },
              text: 'Automatic renewal applies each January.',
              corrected: false,
              has_history: false,
            },
          ],
          original_shared: false,
        },
      ],
      [
        docsCellPath('docs', paths.documentOriginal, { id: docId }),
        () =>
          new Response(MINIMAL_PDF, {
            status: 200,
            headers: {
              'Content-Type': 'application/pdf',
              'Content-Security-Policy': 'sandbox',
              'X-Content-Type-Options': 'nosniff',
            },
          }),
      ],
      ...memory(),
    ]);

    render(DocumentViewer, {
      params: { id: docId },
      query: { page: '2', passage: p2Id },
    });

    // Page 2 is opened, PDF original was fetched, worker is self-hosted (never a CDN), and p2's box is active.
    expect(await screen.findByText('Page 2 of 2')).toBeTruthy();
    await waitFor(() => expect(pdfRenderCalls).toContain(2));
    expect(pdfWorkerSources.length).toBeGreaterThan(0);
    expect(pdfWorkerSources[0]).not.toMatch(/^https?:\/\//);
    expect(server.asked).toContain(docsCellPath('docs', paths.documentOriginal, { id: docId }));

    const activeBox = document.querySelector<SVGRectElement>(`rect[data-passage="${p2Id}"]`);
    const inactiveBox = document.querySelector<SVGRectElement>(`rect[data-passage="${p3Id}"]`);
    expect(activeBox).not.toBeNull();
    expect(activeBox?.dataset.active).toBe('true');
    expect(activeBox?.classList.contains('active')).toBe(true);
    expect(inactiveBox?.dataset.active).toBe('false');

    // Clicking box p3 on page 2 highlights passage p3 in the right pane.
    await fireEvent.click(inactiveBox!);
    expect(document.querySelector<SVGRectElement>(`rect[data-passage="${p3Id}"]`)?.dataset.active).toBe('true');
    const p3Item = document.querySelector<HTMLLIElement>(`li[data-passage="${p3Id}"]`);
    expect(p3Item?.classList.contains('selected')).toBe(true);

    // Clicking passage p1 in the right pane jumps back to page 1 and highlights p1's box.
    const p1Btn = document.querySelector<HTMLButtonElement>(`li[data-passage="${p1Id}"] button`)!;
    await fireEvent.click(p1Btn);
    await waitFor(() => expect(screen.getByText('Page 1 of 2')).toBeTruthy());
    expect(document.querySelector<SVGRectElement>(`rect[data-passage="${p1Id}"]`)?.dataset.active).toBe('true');

    // Zoom controls: starts fit-to-width (100%), zooms in/out cleanly, and keeps overlay aligned with zero inline styles.
    const sheet = document.querySelector<HTMLDivElement>('.sheet')!;
    const fitBtn = screen.getByRole('button', { name: 'Fit width' });
    expect(sheet.dataset.zoom).toBe('100');
    expect(fitBtn.getAttribute('aria-pressed')).toBe('true');
    const widthAt100 = pdfRenderWidths[pdfRenderWidths.length - 1]!;

    await fireEvent.click(screen.getByRole('button', { name: 'Zoom in' }));
    const viewport = sheet.parentElement!;
    const box = sheet.querySelector<SVGRectElement>('rect')!;
    box.setPointerCapture = vi.fn();
    const pointer = { pointerId: 7, isPrimary: true, pointerType: 'mouse', button: 0 };
    await fireEvent.pointerDown(box, { ...pointer, clientX: 120, clientY: 100 });
    await fireEvent.pointerMove(box, { ...pointer, clientX: 118, clientY: 99 });
    expect(viewport.scrollLeft).toBe(0);
    await fireEvent.pointerMove(box, { ...pointer, clientX: 70, clientY: 60 });
    expect([viewport.scrollLeft, viewport.scrollTop]).toEqual([50, 40]);
    await fireEvent.pointerCancel(box, pointer);
    await fireEvent.pointerMove(box, { ...pointer, clientX: 30, clientY: 20 });
    expect([viewport.scrollLeft, viewport.scrollTop]).toEqual([50, 40]);
    expect(viewport.classList.contains('dragging')).toBe(false);
    expect(sheet.dataset.zoom).toBe('125');
    expect(fitBtn.getAttribute('aria-pressed')).toBe('false');
    await waitFor(() => expect(pdfRenderWidths[pdfRenderWidths.length - 1]!).toBeGreaterThan(widthAt100));
    expect(sheet.querySelector<SVGRectElement>(`rect[data-passage="${p1Id}"]`)?.dataset.active).toBe('true');

    await fireEvent.click(screen.getByRole('button', { name: 'Zoom out' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Zoom out' }));
    expect(sheet.dataset.zoom).toBe('75');

    await fireEvent.click(fitBtn);
    expect(sheet.dataset.zoom).toBe('100');
    expect(fitBtn.getAttribute('aria-pressed')).toBe('true');
    expect(document.querySelector('.pdf-viewer [style]')).toBeNull();

    expect(screen.getByText(/Extractable digital text/)).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Page 2' }));
    expect(await screen.findByText('Page 2 of 2')).toBeTruthy();
    expect(screen.getByText(/sparse text only in the margins/)).toBeTruthy();
  });

  it('shows a download link for non-PDF documents and executes Forget with CLI-style preview', async () => {
    comeIn();
    const docId = noteId(820);
    let deleted = false;

    stubServer([
      [
        docsCellPath('docs', paths.document, { id: docId }),
        (call) => {
          if (call.method === 'DELETE') {
            deleted = true;
            return {
              forgotten: docId,
              title: 'Gaia Report.docx',
              passages_forgotten: 2,
              blob_hash: 'b'.repeat(64),
              blob_removed: true,
              scrubbed: true,
              pending: [],
            };
          }
          return {
            cell: 'docs',
            document: {
              id: docId,
              title: 'Gaia Report.docx',
              source: 'file:gaia-report.docx',
              mime: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
              kind: 'docx',
              hash: 'b'.repeat(64),
              size: 8192,
              pages: null,
              passages: 2,
              created_at: '2026-12-12T09:00:00Z',
              reader: 'docx@1',
              added_from: 'file',
              pages_without_text: [],
              original_present: true,
            },
            summary: 'Passages: 2',
            passages: [
              {
                id: noteId(821),
                order: 0,
                section: 'Summary',
                anchor: { primary: { page: null, bbox: null, locator: null, order: 0 }, extra: [] },
                text: 'First Word passage.',
                corrected: false,
                has_history: false,
              },
              {
                id: noteId(822),
                order: 1,
                section: 'Details',
                anchor: { primary: { page: null, bbox: null, locator: null, order: 1 }, extra: [] },
                text: 'Second Word passage.',
                corrected: false,
                has_history: false,
              },
            ],
            original_shared: false,
          };
        },
      ],
      ...memory(),
    ]);
    await api.start();

    render(DocumentViewer, { params: { id: docId }, query: {} });

    const download = await screen.findByRole('link', { name: 'Download original' });
    expect(download.getAttribute('href')).toBe(docsCellPath('docs', paths.documentOriginal, { id: docId }));
    expect(download.hasAttribute('download')).toBe(true);

    // Open the Forget preview and verify it reports passages + blob removal.
    await fireEvent.click(screen.getByRole('button', { name: 'Forget this document' }));
    expect(screen.getByText('This will permanently purge the document and its 2 passages.')).toBeTruthy();
    expect(screen.getByText('The original file (8.0 KB) will be permanently removed.')).toBeTruthy();

    await fireEvent.click(screen.getByRole('button', { name: 'Forget permanently' }));
    await waitFor(() => expect(deleted).toBe(true));
    await waitFor(() => expect(window.location.pathname).toBe('/documents'));
  });

  it('displays full_title in the document header when the title was shortened on ingest', async () => {
    comeIn();
    const docId = noteId(825);
    const shortTitle = 'General Data Protection Regulation';
    const fullTitle =
      'General Data Protection Regulation (Regulation (EU) 2016/679 of the European Parliament and of the Council of 27 April 2016)';

    stubServer([
      [
        docsCellPath('docs', paths.document, { id: docId }),
        {
          cell: 'docs',
          document: {
            id: docId,
            title: shortTitle,
            full_title: fullTitle,
            source: 'file:gdpr.pdf',
            mime: 'application/pdf',
            kind: 'pdf',
            hash: 'f'.repeat(64),
            size: 1024,
            pages: 1,
            passages: 0,
            created_at: '2026-12-13T10:00:00Z',
            reader: 'pdf-text@1',
            added_from: 'file',
            pages_without_text: [],
            original_present: false,
          },
          summary: 'Pages: 1\nPassages: 0',
          passages: [],
          original_shared: false,
        },
      ],
      ...memory(),
    ]);

    render(DocumentViewer, { params: { id: docId }, query: {} });
    expect(await screen.findByRole('heading', { level: 2, name: shortTitle })).toBeTruthy();
    expect(screen.getByText(fullTitle)).toBeTruthy();
  });

  /** A document with two passages, its detail mutable through a `current` holder the test updates between reads. */
  function correctableDocument(docId: string, p1Id: string, p2Id: string): { current: Record<string, unknown> } {
    const current: { current: Record<string, unknown> } = { current: {} };
    current.current = {
      cell: 'docs',
      document: {
        id: docId,
        title: 'Orion Agreement',
        source: 'file:orion-agreement.pdf',
        mime: 'application/pdf',
        kind: 'pdf',
        hash: 'c'.repeat(64),
        size: MINIMAL_PDF.byteLength,
        pages: 2,
        passages: 2,
        created_at: '2026-12-12T09:00:00Z',
        reader: 'pdf-text@1',
        added_from: 'file',
        pages_without_text: [],
        original_present: true,
        full_title: null,
      },
      summary: 'Pages: 2\nPassages: 2',
      passages: [
        {
          id: p1Id,
          order: 0,
          section: 'Notice',
          anchor: { primary: { page: 1, bbox: [0.1, 0.12, 0.9, 0.25], locator: null, order: 0 }, extra: [] },
          text: 'The agreement was signed in 2016.',
          corrected: false,
          has_history: false,
        },
        {
          id: p2Id,
          order: 1,
          section: 'Renewal',
          anchor: { primary: { page: 2, bbox: [0.1, 0.2, 0.9, 0.36], locator: null, order: 1 }, extra: [] },
          text: 'Renewal is automatic each January.',
          corrected: false,
          has_history: false,
        },
      ],
      original_shared: false,
    };
    return current;
  }

  it('protects accepted regions while keeping the full scan available', async () => {
    comeIn();
    const id = noteId(801);
    const doc = correctableDocument(id, noteId(802), noteId(803));
    const meta = doc.current.document as Record<string, unknown>;
    meta.page_kinds = ['scan', 'digital'];
    const pages = doc.current.passages as { anchor: { primary: { locator: string } } }[];
    pages[0]!.anchor.primary.locator = 'ocr:latin';
    stubServer([
      [docsCellPath('docs', paths.document, { id }), doc.current],
      [docsCellPath('docs', paths.documentOriginal, { id }), () => new Response(MINIMAL_PDF)],
      ...memory(),
    ]);
    render(DocumentViewer, { params: { id }, query: {} });
    expect(await screen.findByRole('button', { name: 'Recognize text' })).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Reprocess' }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(screen.getByRole('button', { name: 'Select table' }));
    expect((screen.getByRole('button', { name: 'Recognize selection' }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(screen.getByRole('button', { name: 'Select table' })).toBeTruthy();
  });

  it('cancels the scan queue and keeps the original usable without local OCR', async () => {
    comeIn();
    const id = noteId(801);
    const doc = correctableDocument(id, noteId(802), noteId(803));
    const meta = doc.current.document as Record<string, unknown>;
    meta.page_kinds = ['scan', 'marginal'];
    let stopped = false;
    let calls = 0;
    stubServer([
      [docsCellPath('docs', paths.document, { id }), doc.current],
      [docsCellPath('docs', paths.documentOriginal, { id }), () => new Response(MINIMAL_PDF)],
      [docsCellPath('docs', paths.documentOcr, { id }), async call => {
        calls++;
        if (calls === 1) {
          await new Promise<void>(resolve => call.signal?.addEventListener('abort', () => {
            stopped = true;
            resolve();
          }));
          return { page: 1, hash: meta.hash, text: 'Late result' };
        }
        return Response.json({ error: { code: 'BAD_REQUEST', message: 'Missing models' } }, { status: 400 });
      }],
      ...memory(),
    ]);
    render(DocumentViewer, { params: { id }, query: {} });
    await fireEvent.click(await screen.findByRole('button', { name: 'Recognize all scans (2)' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Cancel' }));
    expect(stopped).toBe(true);
    await fireEvent.click(await screen.findByRole('button', { name: 'Recognize text' }));
    expect(await screen.findByText(/You can continue without OCR/)).toBeTruthy();
    expect(screen.queryByLabelText('Recognized text')).toBeNull();
    expect(screen.getByText('The agreement was signed in 2016.')).toBeTruthy();
    expect(calls).toBe(2);
  });

  it('checks local availability and opens an editable table without saving the selection', async () => {
    vi.stubGlobal('ResizeObserver', class { observe = vi.fn(); unobserve = vi.fn(); disconnect = vi.fn(); });
    comeIn();
    const id = noteId(801);
    const doc = correctableDocument(id, noteId(802), noteId(803));
    const calls: unknown[] = [];
    stubServer([
      [docsCellPath('docs', paths.document, { id }), () => structuredClone(doc.current)],
      [docsCellPath('docs', paths.documentOriginal, { id }), () => new Response(MINIMAL_PDF)],
      [apiPath(paths.ocr), call => {
        calls.push(call.body);
        return { mode: 'latin', poppler: true, latin_detector: true, latin_recognizer: true, slanet: true };
      }],
      [docsCellPath('docs', paths.documentOcr, { id }), call => {
        calls.push({ method: call.method, body: call.body });
        return { page: 1, latin: true, grid_source: 'slanet', text: 'Opale 357',
          grid: [['Museum', 'Visits'], ['Opale', '357']] };
      }],
      ...memory(),
    ]);
    render(DocumentViewer, { params: { id }, query: {} });
    await fireEvent.click(await screen.findByRole('button', { name: 'Select table' }));
    await fireEvent.keyDown(await screen.findByRole('application'), { key: 'ArrowRight' });
    await fireEvent.click(screen.getByRole('button', { name: 'Recognize selection' }));
    const field = await screen.findByLabelText('Row 2, column 2');
    expect((field as HTMLInputElement).value).toBe('357');
    await fireEvent.input(field, { target: { value: '358' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Discard draft and adjust selection' }));
    expect(calls).toEqual([{ action: 'verify' }, { method: 'POST',
      body: expect.objectContaining({ table: 'slanet', page: 1, region: expect.any(Array) }) }]);
  });

  it.each(['fast', 'latin'])('keeps %s previews out of the index until the edited page is accepted', async engine => {
    const source = engine === 'latin' ? { latin: true } : {};
    comeIn();
    const id = noteId(801);
    const doc = correctableDocument(id, noteId(802), noteId(803));
    const meta = doc.current.document as Record<string, unknown>;
    meta.page_kinds = ['scan', 'digital'];
    const pages = doc.current.passages as { text: string; anchor: { primary: { locator: string; bbox: number[] | null } } }[];
    const methods: string[] = [];
    stubServer([
      [docsCellPath('docs', paths.document, { id }), () => structuredClone(doc.current)],
      [docsCellPath('docs', paths.documentOriginal, { id }), () => new Response(MINIMAL_PDF)],
      [docsCellPath('docs', paths.documentOcr, { id }), call => {
        methods.push(call.method);
        const page = { page: 1, hash: meta.hash };
        if (call.method === 'POST') {
          expect(call.body).toEqual(page);
          return { ...page, ...source, text: 'Invoice 42' };
        }
        expect(call.body).toEqual({ ...page, ...source, text: 'Invoice 43' });
        pages[0]!.text = 'Invoice 43';
        pages[0]!.anchor.primary.locator = 'ocr:' + engine;
        pages[0]!.anchor.primary.bbox = null; // Full-page OCR has no region.
        return meta;
      }],
      ...memory(),
    ]);
    render(DocumentViewer, { params: { id }, query: {} });
    await fireEvent.click(await screen.findByRole('button', { name: 'Recognize text' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Discard page' }));
    expect(methods).toEqual(['POST']);
    await fireEvent.click(await screen.findByRole('button', { name: 'Recognize text' }));
    await fireEvent.input(await screen.findByLabelText('Recognized text'), { target: { value: 'Invoice 43' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Confirm and save' }));
    expect(await screen.findByText('Invoice 43')).toBeTruthy();
    expect(methods).toEqual(['POST', 'POST', 'PUT']);
    expect(screen.queryByRole('button', { name: 'Recognize text' })).toBeNull();
    expect((screen.getByRole('button', { name: 'Reprocess' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('reprocesses the saved original, refreshes the preview and protects edits', async () => {
    comeIn();
    const id = noteId(801);
    const doc = correctableDocument(id, noteId(802), noteId(803));
    stubServer([
      [docsCellPath('docs', paths.document, { id }), () => structuredClone(doc.current)],
      [docsCellPath('docs', paths.documentOriginal, { id }), () => new Response(MINIMAL_PDF)],
      [docsCellPath('docs', paths.documentReprocess, { id }), () => {
        const first = (doc.current.passages as Record<string, unknown>[])[0]!;
        first.text = 'Updated extraction';
        first.corrected = true;
        return doc.current.document as Record<string, unknown>;
      }],
      ...memory(),
    ]);
    render(DocumentViewer, { params: { id }, query: {} });
    await fireEvent.click(await screen.findByRole('button', { name: 'Reprocess' }));
    expect(await screen.findByText('Updated extraction')).toBeTruthy();
    expect((await screen.findByRole('button', { name: 'Reprocess' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('edits an invoice cell and text in one page request and keeps the original on cancel', async () => {
    comeIn();
    const id = noteId(801);
    const doc = correctableDocument(id, noteId(802), noteId(803));
    const passages = doc.current.passages as { id: string; text: string; anchor: { primary: { page: number; locator: string } } }[];
    const first = passages[0]!;
    const second = passages[1]!;
    first.text = '| Description | Amount |\n| --- | --- |\n| Office | 100 |';
    first.anchor.primary.locator = 'table:0';
    second.anchor.primary.page = 1;
    let writes = 0;
    stubServer([
      [docsCellPath('docs', paths.document, { id }), doc.current],
      [docsCellPath('docs', paths.documentOriginal, { id }), () => new Response(MINIMAL_PDF)],
      [docsCellPath('docs', paths.documentPage, { id }), (call) => {
        writes++;
        const body = first.text.replace('100', '125');
        expect(call.method).toBe('PUT');
        expect(call.body).toEqual({ page: 1, edits: [
          { id: first.id, original: first.text, body },
          { id: second.id, original: second.text, body: 'Notes' },
        ] });
        return [{ ...first, text: body, corrected: true }, { ...second, text: 'Notes', corrected: true }];
      }],
      ...memory(),
    ]);
    render(DocumentViewer, { params: { id }, query: {} });
    const editPage = await screen.findByRole('button', { name: /Edit page/ });
    await fireEvent.click(editPage);
    await fireEvent.input(screen.getByLabelText('Row 2, column 2'), { target: { value: '999' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(screen.getByText('100')).toBeTruthy();
    expect(writes).toBe(0);
    await fireEvent.click(screen.getByRole('button', { name: /Edit page/ }));
    await fireEvent.input(screen.getByLabelText('Row 2, column 2'), { target: { value: '125' } });
    await fireEvent.input(screen.getByLabelText('Correct passage 2'), { target: { value: 'Notes' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save page' }));
    expect(await screen.findByText('125')).toBeTruthy();
    expect(writes).toBe(1);
  });

  it('separates PDF labels and values, keeping the value intact and the other passages accessible', async () => {
    comeIn();
    const id = noteId(801);
    const doc = correctableDocument(id, noteId(802), noteId(803));
    const passages = doc.current.passages as { text: string; anchor: { primary: { locator: string; bbox: number[] | null } } }[];
    passages[0]!.text = 'Reference: X: 123';
    passages[0]!.anchor.primary.locator = 'field:0';
    stubServer([
      [docsCellPath('docs', paths.document, { id }), doc.current],
      [docsCellPath('docs', paths.documentOriginal, { id }), () => new Response(MINIMAL_PDF)],
      ...memory(),
    ]);
    render(DocumentViewer, { params: { id }, query: {} });
    const toggle = await screen.findByRole('checkbox', { name: 'Show detected fields only (1)' });
    expect(screen.queryByRole('button', { name: 'Correct passage 1' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Passages' }));
    expect(screen.getByRole('button', { name: 'Correct passage 1' })).toBeTruthy();
    expect(screen.getByText('Reference')).toBeTruthy();
    expect(screen.getByText('X: 123').tagName).toBe('STRONG');
    await fireEvent.click(toggle);
    expect(screen.getAllByRole('listitem')).toHaveLength(1);
    await fireEvent.click(toggle);
    expect(screen.getAllByRole('listitem')).toHaveLength(2);
  });

  it('corrects a passage in place: the editor opens with the focus and the original lit, Esc cancels, saving marks it «Corrected by you»', async () => {
    comeIn();
    const docId = noteId(830);
    const p1Id = noteId(831);
    const p2Id = noteId(832);
    const doc = correctableDocument(docId, p1Id, p2Id);
    let puts = 0;

    stubServer([
      [
        docsCellPath('docs', paths.document, { id: docId }),
        () => structuredClone(doc.current),
      ],
      [
        docsCellPath('docs', paths.documentOriginal, { id: docId }),
        () =>
          new Response(MINIMAL_PDF, {
            status: 200,
            headers: { 'Content-Type': 'application/pdf', 'Content-Security-Policy': 'sandbox' },
          }),
      ],
      [
        docsCellPath('docs', paths.documentPassage, { id: docId, pid: p1Id }),
        (call) => {
          puts += 1;
          expect(call.method).toBe('PUT');
          expect(call.body).toEqual({ body: 'The agreement was signed in 2018.' });
          const passages = (doc.current.passages as Record<string, unknown>[]).map((p) =>
            p.id === p1Id
              ? { ...p, text: 'The agreement was signed in 2018.', corrected: true, has_history: true }
              : p,
          );
          doc.current = { ...doc.current, passages };
          return {
            unchanged: false,
            passage: passages[0],
            note: { id: p1Id, type: 'passage', title: null, body: 'The agreement was signed in 2018.', tags: [], source: 'file:x', confidence: 'external', status: 'active', supersedes: [], created_at: '2026-12-12T09:00:00Z', updated_at: '2026-12-12T09:00:00Z', x: [] },
          };
        },
      ],
      ...memory(),
    ]);
    await api.start();

    render(DocumentViewer, { params: { id: docId }, query: {} });

    // The passage is shown read-only, without the badge, and with its «Correct» way.
    expect(await screen.findByText('The agreement was signed in 2016.')).toBeTruthy();
    expect(screen.queryByText('Corrected by you')).toBeNull();
    const correct = screen.getByRole('button', { name: 'Correct passage 1' });
    expect(correct.getAttribute('title')).toBe('Correct');
    expect(screen.queryByRole('textbox')).toBeNull();

    // Opening the editor: the textarea holds the current text and takes the focus; the passage stays selected (the original is lit on the left).
    await fireEvent.click(correct);
    const editor = (await screen.findByRole('textbox', { name: 'Corrected text of the passage' })) as HTMLTextAreaElement;
    expect(editor.value).toBe('The agreement was signed in 2016.');
    await waitFor(() => expect(document.activeElement).toBe(editor));
    const item = document.querySelector<HTMLLIElement>(`li[data-passage="${p1Id}"]`)!;
    expect(item.classList.contains('selected')).toBe(true);
    expect(item.classList.contains('editing')).toBe(true);
    expect(document.querySelector<SVGRectElement>(`rect[data-passage="${p1Id}"]`)?.dataset.active).toBe('true');
    expect(screen.getByText('⌘/Ctrl+Enter saves, Esc cancels.')).toBeTruthy();
    expect(puts).toBe(0);

    // Escape cancels: nothing is sent, the way to correct is back and takes the focus.
    await fireEvent.keyDown(editor, { key: 'Escape' });
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(puts).toBe(0);
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Correct passage 1' })));
    expect(screen.getByText('The agreement was signed in 2016.')).toBeTruthy();

    // Reopen, edit, and save with Cmd+Enter: the PUT carries the new body, the passage shows the corrected text and the badge.
    await fireEvent.click(screen.getByRole('button', { name: 'Correct passage 1' }));
    const editor2 = (await screen.findByRole('textbox', { name: 'Corrected text of the passage' })) as HTMLTextAreaElement;
    await fireEvent.input(editor2, { target: { value: 'The agreement was signed in 2018.' } });
    await fireEvent.keyDown(editor2, { key: 'Enter', metaKey: true });
    await waitFor(() => expect(puts).toBe(1));
    expect(await screen.findByText('The agreement was signed in 2018.')).toBeTruthy();
    expect(screen.queryByText('The agreement was signed in 2016.')).toBeNull();
    expect(screen.getByText('Corrected by you')).toBeTruthy();
    // the editor is gone, and the focus is back on the way of the passage
    expect(screen.queryByRole('textbox')).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Correct passage 1' })));
    // and the way to the story is there, since the passage has a history now
    expect(screen.getByRole('button', { name: 'History' })).toBeTruthy();
  });

  it('a correction the server refuses is said beside the editor, which stays open', async () => {
    comeIn();
    const docId = noteId(835);
    const p1Id = noteId(836);
    const p2Id = noteId(837);
    const doc = correctableDocument(docId, p1Id, p2Id);

    stubServer([
      [docsCellPath('docs', paths.document, { id: docId }), () => structuredClone(doc.current)],
      [
        docsCellPath('docs', paths.documentPassage, { id: docId, pid: p1Id }),
        () =>
          new Response(
            JSON.stringify({ error: { code: 'BAD_REQUEST', message: 'the corrected text is too long: about 900 tokens, at most 800' } }),
            { status: 400, headers: { 'Content-Type': 'application/json' } },
          ),
      ],
      ...memory(),
    ]);
    await api.start();

    render(DocumentViewer, { params: { id: docId }, query: {} });
    await screen.findByText('The agreement was signed in 2016.');
    await fireEvent.click(screen.getByRole('button', { name: 'Correct passage 1' }));
    const editor = (await screen.findByRole('textbox', { name: 'Corrected text of the passage' })) as HTMLTextAreaElement;
    await fireEvent.input(editor, { target: { value: 'Far too long.' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save correction' }));

    // the server's words, in English, as an alert inside the passage being corrected; the editor stays, with its text
    const said = await screen.findByRole('alert');
    expect(said.textContent).toBe('the corrected text is too long: about 900 tokens, at most 800');
    expect(said.getAttribute('lang')).toBe('en');
    const kept = screen.getByRole('textbox', { name: 'Corrected text of the passage' }) as HTMLTextAreaElement;
    expect(kept.value).toBe('Far too long.');
    expect(kept).toBe(editor);
    // the passage is still the selected one: its original stays lit on the left
    expect(document.querySelector<HTMLLIElement>(`li[data-passage="${p1Id}"]`)?.classList.contains('editing')).toBe(true);
    expect(document.querySelector<SVGRectElement>(`rect[data-passage="${p1Id}"]`)?.dataset.active).toBe('true');
    expect(screen.queryByText('Corrected by you')).toBeNull();
  });

  it('«History» opens the versions of the passage and restores one through the story every note has', async () => {
    comeIn();
    const docId = noteId(840);
    const p1Id = noteId(841);
    const p2Id = noteId(842);
    const doc = correctableDocument(docId, p1Id, p2Id);
    // the passage was corrected once: its text is the 2018 one and version 1 holds the 2016 text
    doc.current = {
      ...doc.current,
      passages: (doc.current.passages as Record<string, unknown>[]).map((p) =>
        p.id === p1Id ? { ...p, text: 'The agreement was signed in 2018.', corrected: true, has_history: true } : p,
      ),
    };
    const noteOf = (body: string) => ({
      id: p1Id,
      type: 'passage',
      title: null,
      body: `${body}\n\n## Relations\n- part_of:: [[Orion Agreement]]\n`,
      tags: [],
      source: 'file:orion-agreement.pdf',
      confidence: 'external',
      status: 'active',
      supersedes: [],
      created_at: '2026-12-12T09:00:00Z',
      updated_at: '2026-12-12T09:00:00Z',
      x: [],
    });
    const story: Record<string, unknown> = {
      superseded_by: null,
      history: [{ version: 1, op_id: noteId(850), note: noteOf('The agreement was signed in 2016.') }],
      note: noteOf('The agreement was signed in 2018.'),
    };
    let restores = 0;

    stubServer([
      [docsCellPath('docs', paths.document, { id: docId }), () => structuredClone(doc.current)],
      [
        docsCellPath('docs', paths.note, { id: p1Id }),
        () =>
          restores === 0
            ? structuredClone(story)
            : {
                superseded_by: null,
                history: [
                  { version: 1, op_id: noteId(850), note: noteOf('The agreement was signed in 2016.') },
                  { version: 2, op_id: noteId(851), note: noteOf('The agreement was signed in 2018.') },
                ],
                note: noteOf('The agreement was signed in 2016.'),
              },
      ],
      [
        docsCellPath('docs', paths.restore, { id: p1Id }),
        (call) => {
          restores += 1;
          expect(call.method).toBe('POST');
          expect(call.body).toEqual({ version: 1 });
          // the restore brings the read text back: the passage is no longer corrected
          doc.current = {
            ...doc.current,
            passages: (doc.current.passages as Record<string, unknown>[]).map((p) =>
              p.id === p1Id ? { ...p, text: 'The agreement was signed in 2016.', corrected: false, has_history: true } : p,
            ),
          };
          return { ok: p1Id };
        },
      ],
      ...memory(),
    ]);
    await api.start();

    render(DocumentViewer, { params: { id: docId }, query: {} });
    expect(await screen.findByText('Corrected by you')).toBeTruthy();
    // no version is asked for until the story is opened
    expect(screen.queryByRole('button', { name: 'Restore this version' })).toBeNull();

    await fireEvent.click(screen.getByRole('button', { name: 'History' }));
    // the story of the passage: its version before, with the READ text (without the `## Relations` block)
    const way = await screen.findByRole('button', { name: 'Restore this version' });
    expect(screen.getByText('Version 1')).toBeTruthy();
    expect(screen.getByText('The agreement was signed in 2016.', { selector: '.version .text' })).toBeTruthy();
    expect(screen.queryByText(/## Relations/)).toBeNull();
    expect(screen.getByRole('button', { name: 'Hide history' }).getAttribute('aria-expanded')).toBe('true');

    // one click asks first; the confirmation sends the version to the restore path under the document's cell
    await fireEvent.click(way);
    expect(await screen.findByText('Bring back version 1?')).toBeTruthy();
    expect(restores).toBe(0);
    await fireEvent.click(screen.getByRole('button', { name: 'Restore' }));
    await waitFor(() => expect(restores).toBe(1));
    // the page is read again: the read text is back, the badge is gone, and the story says what came back
    expect(await screen.findByText('Version 1 is back.')).toBeTruthy();
    expect(screen.getAllByText('The agreement was signed in 2016.').length).toBeGreaterThan(0);
    expect(within(document.querySelector('li[data-passage="' + p1Id + '"] .passage-body') as HTMLElement).getByText('The agreement was signed in 2016.')).toBeTruthy();
    expect(screen.queryByText('Corrected by you')).toBeNull();
  });

  it('renames the document in place: Esc cancels and gives the focus back, saving shows the new title', async () => {
    comeIn();
    const docId = noteId(860);
    const p1Id = noteId(861);
    const p2Id = noteId(862);
    const doc = correctableDocument(docId, p1Id, p2Id);
    let patches = 0;

    stubServer([
      [
        docsCellPath('docs', paths.document, { id: docId }),
        (call) => {
          if (call.method !== 'PATCH') return structuredClone(doc.current);
          patches += 1;
          expect(call.body).toEqual({ title: 'Orion Agreement 2018' });
          const document = { ...(doc.current.document as Record<string, unknown>), title: 'Orion Agreement 2018' };
          doc.current = { ...doc.current, document };
          return { unchanged: false, document, note: { id: docId, type: 'document', title: 'Orion Agreement 2018', body: '', tags: [], source: 'file:x', confidence: 'external', status: 'active', supersedes: [], created_at: '2026-12-12T09:00:00Z', updated_at: '2026-12-12T09:00:00Z', x: [] } };
        },
      ],
      ...memory(),
    ]);
    await api.start();

    render(DocumentViewer, { params: { id: docId }, query: {} });
    expect(await screen.findByRole('heading', { level: 2, name: 'Orion Agreement' })).toBeTruthy();

    // the pencil beside the title opens the editor, which takes the focus with its text selected
    const pencil = screen.getByRole('button', { name: 'Rename document' });
    await fireEvent.click(pencil);
    const input = (await screen.findByRole('textbox', { name: 'Document title' })) as HTMLInputElement;
    expect(input.value).toBe('Orion Agreement');
    await waitFor(() => expect(document.activeElement).toBe(input));
    expect(patches).toBe(0);

    // Escape cancels: the pencil takes the focus back
    await fireEvent.keyDown(input, { key: 'Escape' });
    expect(screen.queryByRole('textbox', { name: 'Document title' })).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Rename document' })));
    expect(patches).toBe(0);

    // Reopen, change the title, save: the PATCH carries it, and the heading is the new title
    await fireEvent.click(screen.getByRole('button', { name: 'Rename document' }));
    const input2 = (await screen.findByRole('textbox', { name: 'Document title' })) as HTMLInputElement;
    await fireEvent.input(input2, { target: { value: 'Orion Agreement 2018' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save title' }));
    await waitFor(() => expect(patches).toBe(1));
    expect(await screen.findByRole('heading', { level: 2, name: 'Orion Agreement 2018' })).toBeTruthy();
    expect(screen.queryByRole('textbox', { name: 'Document title' })).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Rename document' })));
  });

  it('in Italian the ways of a correction and of a rename speak Italian', async () => {
    comeIn();
    const docId = noteId(870);
    const p1Id = noteId(871);
    const p2Id = noteId(872);
    const doc = correctableDocument(docId, p1Id, p2Id);
    stubServer([
      [docsCellPath('docs', paths.document, { id: docId }), () => structuredClone(doc.current)],
      ...memory(),
    ]);
    setLang('it');

    render(DocumentViewer, { params: { id: docId }, query: {} });
    expect(await screen.findByRole('heading', { level: 2, name: 'Orion Agreement' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Rinomina documento' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Correggi il passaggio 1' })).toBeTruthy();

    await fireEvent.click(screen.getByRole('button', { name: 'Correggi il passaggio 1' }));
    const editor = (await screen.findByRole('textbox', { name: 'Testo corretto del passaggio' })) as HTMLTextAreaElement;
    expect(screen.getByText('⌘/Ctrl+Invio salva, Esc annulla.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Salva correzione' })).toBeTruthy();
    await fireEvent.keyDown(editor, { key: 'Escape' });

    doc.current = {
      ...doc.current,
      passages: (doc.current.passages as Record<string, unknown>[]).map((p) =>
        p.id === p1Id ? { ...p, corrected: true, has_history: true } : p,
      ),
    };
    await fireEvent.click(screen.getByRole('button', { name: 'Rinomina documento' }));
    expect(await screen.findByRole('textbox', { name: 'Titolo del documento' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Salva titolo' })).toBeTruthy();
    setLang('en');
  });
});
