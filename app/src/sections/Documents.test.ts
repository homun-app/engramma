// SPDX-License-Identifier: Apache-2.0

// The Documents section: lists documents (title, kind, pages, passages, date,
// missing-original icon), accepts drag-and-drop file uploads one at a time with
// live status including OCR-pending pages, and accepts URL snapshots.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { api } from '../api/client';
import { docsCellPath } from '../api/cell';
import { paths } from '../api/paths';
import { noteId } from '../lib/fixtures';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { CAPABILITIES, comeIn, memory, stubServer } from '../test/server';
import Documents from './Documents.svelte';

describe('the Documents section', () => {
  afterEach(() => {
    cleanup();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    router.go('/');
  });

  it('opens divergent origins and links each retained version to the corresponding document', async () => {
    comeIn();
    const [a,b]=[noteId(901),noteId(902)];
    const version=(item:string, document:string, latest:boolean)=>({
      item, document, latest, folder:item, source:item, created:'2026-12-18 17:00:00', label:'Larice.pdf',
    });
    stubServer([
      [docsCellPath('docs',paths.documents), {
        cell:'docs', documents:[],
        folders:['buyer','office'].map(source=>({source,directory:'/'+source,actor:'user@app',generation:source,all_formats:false,project_ids:[]})),
        versions:[version('buyer',b,true),version('office',a,true),version('buyer',a,false)],
      }],
      ...memory(),
    ]);
    render(Documents);
    const warning=await screen.findByText(/Versions differ/);
    expect(warning.closest('details')?.open).toBe(true);
    for(const [index,id] of [a,b].entries()){
      const links=screen.getAllByRole('link',{name:new RegExp('Open document · v'+(index+1))});
      expect(links.every(link=>link.getAttribute('href')==='/documents/'+id)).toBe(true);
    }
    expect(screen.getByRole('link',{name:'Manage read permissions'}).getAttribute('href')).toBe('/grants');
  });

  it('lists documents with metadata and marks documents whose original is not on this device', async () => {
    comeIn();
    const doc1 = noteId(901);
    const doc2 = noteId(902);
    stubServer([
      [
        docsCellPath('docs', paths.documents),
        {
          cell: 'docs',
          documents: [
            {
              id: doc1,
              title: 'Orion Contract.pdf',
              source: 'file:orion-contract.pdf',
              mime: 'application/pdf',
              kind: 'pdf',
              hash: 'a'.repeat(64),
              size: 42_000,
              pages: 6,
              passages: 14,
              created_at: '2026-12-10T10:00:00Z',
              reader: 'pdf-text@1',
              added_from: 'file',
              pages_without_text: [5, 6],
              page_kinds: ['digital', 'digital', 'digital', 'marginal', 'scan', 'blank'],
              original_present: true,
            },
            {
              id: doc2,
              title: 'Gaia Notes.docx',
              source: 'file:gaia-notes.docx',
              mime: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
              kind: 'docx',
              hash: 'b'.repeat(64),
              size: 12_000,
              pages: null,
              passages: 4,
              created_at: '2026-12-11T10:00:00Z',
              reader: 'docx@1',
              added_from: 'file',
              pages_without_text: [],
              original_present: false,
            },
          ],
        },
      ],
      ...memory(),
    ]);

    render(Documents);

    const pdfLink = await screen.findByRole('link', { name: 'Orion Contract.pdf' });
    expect(pdfLink.getAttribute('href')).toBe(`/documents/${doc1}`);
    expect(pdfLink.getAttribute('title')).toBe('Orion Contract.pdf');
    const pdfChip = screen.getByText('PDF');
    expect(pdfChip.classList.contains('doc-kind')).toBe(true);
    expect(screen.getByText('2 possible scans in the original')).toBeTruthy();

    const docxLink = screen.getByRole('link', { name: 'Gaia Notes.docx' });
    expect(docxLink.getAttribute('href')).toBe(`/documents/${doc2}`);
    expect(screen.getByRole('img', { name: 'Original not on this device' })).toBeTruthy();
  });

  it('uses full_title in the list title attribute when a document title was shortened', async () => {
    comeIn();
    const docId = noteId(905);
    const shortTitle = 'REGOLAMENTO (UE) 2016/679 DEL PARLAMENTO EUROPEO E DEL CONSIGLIO del 27 aprile 2016…';
    const fullTitle =
      'REGOLAMENTO (UE) 2016/679 DEL PARLAMENTO EUROPEO E DEL CONSIGLIO del 27 aprile 2016 relativo alla protezione delle persone fisiche (regolamento generale sulla protezione dei dati)';
    stubServer([
      [
        docsCellPath('docs', paths.documents),
        {
          cell: 'docs',
          documents: [
            {
              id: docId,
              title: shortTitle,
              full_title: fullTitle,
              source: 'file:gdpr.pdf',
              mime: 'application/pdf',
              kind: 'pdf',
              hash: 'e'.repeat(64),
              size: 120_000,
              pages: 88,
              passages: 310,
              created_at: '2026-12-13T10:00:00Z',
              reader: 'pdf-text@1',
              added_from: 'file',
              pages_without_text: [],
              original_present: true,
            },
          ],
        },
      ],
      ...memory(),
    ]);

    render(Documents);
    const link = await screen.findByRole('link', { name: shortTitle });
    expect(link.getAttribute('title')).toBe(fullTitle);
  });

  it('uploads dropped files sequentially with visible status and ingests pasted URLs', async () => {
    comeIn({ ...CAPABILITIES, documents_cells: [] });
    const receivedFiles: string[] = [];
    const receivedUrls: string[] = [];
    let currentDocs: unknown[] = [];

    stubServer([
      [
        docsCellPath('docs', paths.documents),
        (call) => {
          if (call.method === 'GET') {
            return { cell: 'docs', documents: currentDocs };
          }
          const ct = call.headers.get('content-type') ?? '';
          if (ct.startsWith('application/octet-stream')) {
            const name = call.headers.get('x-engramma-filename') ?? 'unknown';
            receivedFiles.push(name);
            const id = noteId(950 + receivedFiles.length);
            const added = {
              cell: 'docs',
              created_cell: currentDocs.length === 0,
              id,
              title: name,
              source: `file:${name}`,
              mime: 'application/pdf',
              kind: 'pdf',
              hash: 'c'.repeat(64),
              size: 1024,
              pages: 4,
              passages: 7,
              pages_without_text: [4],
              page_kinds: ['digital', 'digital', 'digital', 'scan'],
              reader: 'pdf-text@1',
              added_from: 'file',
              duplicate: false,
            };
            currentDocs = [
              { ...added, created_at: '2026-12-13T12:00:00Z', original_present: true },
              ...currentDocs,
            ];
            return added;
          }
          const url = (call.body as { url: string }).url;
          receivedUrls.push(url);
          const id = noteId(960);
          const added = {
            cell: 'docs',
            created_cell: false,
            id,
            title: 'Orion Web Guide',
            source: url,
            mime: 'text/html',
            kind: 'html',
            hash: 'd'.repeat(64),
            size: 2048,
            pages: null,
            passages: 3,
            pages_without_text: [],
            reader: 'html-reader@1',
            added_from: 'url',
            duplicate: false,
          };
          currentDocs = [
            { ...added, created_at: '2026-12-13T12:05:00Z', original_present: true },
            ...currentDocs,
          ];
          return added;
        },
      ],
      ...memory(),
    ]);
    await api.start();

    render(Documents);
    expect(await screen.findByText('No documents yet')).toBeTruthy();

    // Drop a file onto the Documents section.
    const section = screen.getByRole('region', { name: 'Add documents' });
    const pdfFile = new File(['%PDF-1.4\n'], 'report.pdf', { type: 'application/pdf' });
    await fireEvent.drop(section, {
      dataTransfer: { files: [pdfFile] },
    });

    await waitFor(() => expect(receivedFiles).toEqual(['report.pdf']));
    expect(
      await screen.findByText(/4 pages · 7 passages · 1 possible scan for OCR/),
    ).toBeTruthy();

    // Paste a URL and submit.
    const urlInput = screen.getByLabelText('Web page URL');
    await fireEvent.input(urlInput, { target: { value: 'https://example.invalid/orion' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Add URL' }));

    await waitFor(() => expect(receivedUrls).toEqual(['https://example.invalid/orion']));
    expect(await screen.findByRole('link', { name: 'Orion Web Guide' })).toBeTruthy();
  });
});
