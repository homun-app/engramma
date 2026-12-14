// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from 'vitest';
import { BIG, noteId } from './fixtures';
import {
  CHIP_TITLE_MAX_CHARS,
  anchorLocation,
  boxesForPage,
  citeChip,
  citeChipLabel,
  formatBytes,
  groupPassageHits,
  shortenChipTitle,
  stripRelations,
  type HitOut,
  type PassageOut,
} from './documents';

describe('documents helpers', () => {
  it('formats byte sizes cleanly', () => {
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(1536)).toBe('1.5 KB');
    expect(formatBytes(3 * 1024 * 1024)).toBe('3.0 MB');
  });

  it('strips trailing ## Relations from passages without touching earlier headings', () => {
    const raw = 'First paragraph.\n\n## Relations\n- part_of:: [[Orion Guide]]\n';
    expect(stripRelations(raw)).toBe('First paragraph.');
    const kept = '## Relations\nInside body.\n\n## Next\nStill here.';
    expect(stripRelations(kept)).toBe(kept);
  });

  it('formats anchor locations and citation chips across PDF, PPTX, XLSX and DOCX', () => {
    expect(
      anchorLocation({
        primary: { page: 4, bbox: [0.1, 0.2, 0.9, 0.4], locator: null, order: 0 },
        extra: [],
      }),
    ).toBe('p. 4');
    expect(
      anchorLocation({
        primary: { page: 4, bbox: null, locator: null, order: 0 },
        extra: [{ page: 5, bbox: null, locator: null, order: 1 }],
      }),
    ).toBe('pp. 4–5');
    expect(
      anchorLocation({
        primary: { page: null, bbox: null, locator: 'Sheet1!A1:C10', order: 0 },
        extra: [],
      }),
    ).toBe('Sheet1!A1:C10');

    const pdfHit: HitOut = {
      kind: 'passage',
      cell: 'docs',
      score: 0.9,
      note: BIG.search.hits[0]!.note,
      cite: {
        document: 'Orion Contract.pdf',
        document_id: noteId(700),
        page: 4,
        locator: null,
        bbox: null,
        section: 'Cancellation',
      },
      citation: 'Orion Contract.pdf, p. 4 — Cancellation',
    };
    expect(citeChipLabel(pdfHit)).toBe('Orion Contract.pdf · p. 4 · Cancellation');

    const pdfNoSection: HitOut = {
      ...pdfHit,
      cite: { ...pdfHit.cite!, section: null },
      citation: 'Orion Contract.pdf, p. 4',
    };
    expect(citeChipLabel(pdfNoSection)).toBe('Orion Contract.pdf · p. 4');

    const longDocTitle =
      'REGOLAMENTO (UE) 2016/679 DEL PARLAMENTO EUROPEO E DEL CONSIGLIO del 27 aprile 2016 relativo alla protezione delle…';
    const longSection =
      'Capo III — Diritti dell’interessato — Sezione 2 — Informazione e accesso ai dati personali';
    const longHit: HitOut = {
      ...pdfHit,
      cite: {
        document: longDocTitle,
        document_id: noteId(702),
        page: 38,
        locator: null,
        bbox: null,
        section: longSection,
      },
      citation: `${longDocTitle}, p. 38 — ${longSection}`,
    };
    const chip = citeChip(longHit);
    expect(Array.from(chip.title).length).toBeLessThanOrEqual(CHIP_TITLE_MAX_CHARS);
    expect(chip.title.endsWith('…')).toBe(true);
    expect(chip.location).toBe('p. 38');
    expect(chip.section).toBe(longSection);
    expect(chip.label).toBe(`${chip.title} · p. 38 · ${longSection}`);
    expect(chip.full).toBe(longHit.citation);
    expect(shortenChipTitle('Exactly thirty-two characters ok')).toBe('Exactly thirty-two characters ok');

    const xlsxHit: HitOut = {
      ...pdfHit,
      cite: {
        document: 'Budget.xlsx',
        document_id: noteId(701),
        page: null,
        locator: 'Sheet1!A1:C10',
        bbox: null,
        section: 'Sheet1',
      },
    };
    expect(citeChipLabel(xlsxHit)).toBe('Budget.xlsx · Sheet1!A1:C10');
  });

  it('groups passage hits by document and extracts page bounding boxes', () => {
    const docA = noteId(800);
    const docB = noteId(801);
    const makeHit = (id: number, docId: string, docTitle: string, score: number): HitOut => ({
      kind: 'passage',
      cell: 'docs',
      score,
      note: { ...BIG.search.hits[0]!.note, id: noteId(id), type: 'passage' },
      cite: {
        document: docTitle,
        document_id: docId,
        page: 1,
        locator: null,
        bbox: null,
        section: null,
      },
      citation: `${docTitle}, p. 1`,
    });

    const groups = groupPassageHits([
      BIG.search.hits[0]!,
      makeHit(1, docA, 'Alpha.pdf', 0.9),
      makeHit(2, docB, 'Beta.pdf', 0.8),
      makeHit(3, docA, 'Alpha.pdf', 0.7),
    ]);
    expect(groups).toHaveLength(2);
    expect(groups[0]!.documentTitle).toBe('Alpha.pdf');
    expect(groups[0]!.hits).toHaveLength(2);
    expect(groups[1]!.documentTitle).toBe('Beta.pdf');

    const passages: PassageOut[] = [
      {
        id: noteId(10),
        order: 0,
        section: 'Intro',
        text: 'Hello',
        corrected: false,
        has_history: false,
        anchor: {
          primary: { page: 1, bbox: [0.1, 0.2, 0.8, 0.35], locator: null, order: 0 },
          extra: [{ page: 2, bbox: [0.1, 0.05, 0.8, 0.15], locator: null, order: 1 }],
        },
      },
    ];
    const p1 = boxesForPage(passages, 1);
    expect(p1).toHaveLength(1);
    expect(p1[0]!.x).toBeCloseTo(0.1);
    expect(p1[0]!.width).toBeCloseTo(0.7);
    const p2 = boxesForPage(passages, 2);
    expect(p2).toHaveLength(1);
    expect(p2[0]!.y).toBeCloseTo(0.05);
  });
});
