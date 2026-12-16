// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { initialReading, reviewedPage, selectionStructure } from './ocrReview';

const draft = {
  page: 4, hash: 'test', region: [0.05, 0.15, 0.86, 0.68], latin: true,
  text: 'initial', column_text: 'left\n\nright', open_border: true,
  grid_source: 'aligned' as const, grid: [['A', 'B'], ['C', 'D']],
};

test('a column alternative or sparse proposal starts in plain text', () => {
  expect(initialReading(draft)).toBe('text');
  expect(initialReading({ ...draft, column_text: null })).toBe('grid');
  expect(initialReading({ ...draft, column_text: null, grid_source: 'sparse' })).toBe('text');
});

test('only the selected draft is sent with the original citation', () => {
  const { page, hash, region, latin } = draft;
  const edited = { ...draft, column_text: 'edited', text: 'plain' };
  expect(reviewedPage(edited, 'columns', 1)).toEqual({ page, hash, region, latin, text: 'edited' });
  expect(reviewedPage(edited, 'text', 1).text).toBe('plain');
  expect(reviewedPage(edited, 'grid', 1).text).not.toMatch(/plain|edited/);
  expect(reviewedPage({ ...edited, column_text: '' }, 'columns', 1).text).toBe('');
});

test('aligned pairs have independent headers and never send the other drafts', () => {
  const conflict = { ...draft, grid_source: 'slanet' as const,
    aligned_grid: [['Date', 'Status'], ['April', 'Open']] };
  expect(initialReading(conflict)).toBe('text');
  const result = reviewedPage(conflict, 'aligned', 0);
  expect(result.text).toContain('April');
  expect(result.text.split('\n')[0]).toContain('---');
  expect(result).not.toHaveProperty('aligned_grid');
  expect(reviewedPage(conflict, 'grid', 1).text).not.toContain('April');
});

test('automatic selection only uses verified components of the active reader', () => {
  const latin = { mode: 'latin', poppler: true, latin_detector: true, latin_recognizer: true, slanet: true };
  expect(selectionStructure(latin)).toBe('slanet');
  expect(selectionStructure({ ...latin, slanet: false })).toBe('lines');
  for (const mode of ['browser', 'native', 'off', 'invalid']) {
    expect(selectionStructure({ ...latin, mode })).toBeUndefined();
  }
  for (const key of ['poppler', 'latin_detector', 'latin_recognizer']) {
    expect(selectionStructure({ ...latin, [key]: false })).toBeUndefined();
  }
});
