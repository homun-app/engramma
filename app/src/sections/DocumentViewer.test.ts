// SPDX-License-Identifier: Apache-2.0

// The Document Viewer: opens a synthetic minimal PDF fixture at `?page=&passage=`,
// highlights the selected passage's normalised bounding box, syncs clicks
// bidirectionally between passages and PDF boxes, offers a download link for
// non-PDF formats, and previews + executes "Forget this document".

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { api } from '../api/client';
import { docsCellPath } from '../api/cell';
import { paths } from '../api/paths';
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
    pdfRenderCalls.length = 0;
    pdfRenderWidths.length = 0;
    pdfWorkerSources.length = 0;
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    router.go('/');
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
              },
              {
                id: noteId(822),
                order: 1,
                section: 'Details',
                anchor: { primary: { page: null, bbox: null, locator: null, order: 1 }, extra: [] },
                text: 'Second Word passage.',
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
});
