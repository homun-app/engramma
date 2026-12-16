// SPDX-License-Identifier: Apache-2.0
import type { components } from '../api/schema';
import { gridText } from './invoice';

type Draft = components['schemas']['OcrPage'];
export type Reading = 'text' | 'columns' | 'grid' | 'aligned';

export function initialReading(draft: Draft): Reading {
  return draft.grid && draft.grid_source !== 'sparse' && draft.column_text == null ? 'grid' : 'text';
}

export function reviewedPage(draft: Draft, reading: Reading, headers: number) {
  const { page, region, browser, latin, hash } = draft;
  const grid = reading === 'aligned' ? draft.aligned_grid : draft.grid;
  const text = reading === 'columns' ? draft.column_text ?? ''
    : reading === 'grid' || reading === 'aligned' ? (grid ? gridText(grid, headers) : '')
    : draft.text;
  return { page, region, browser, latin, hash, text };
}

type Reader = Pick<components['schemas']['OcrStatus'],
  'mode' | 'poppler' | 'latin_detector' | 'latin_recognizer' | 'slanet'>;

// Respect the configured reader. Undefined requests text only.
export function selectionStructure(status: Reader): components['schemas']['Structure'] | undefined {
  if (status.mode !== 'latin' || !status.poppler || !status.latin_detector || !status.latin_recognizer) return;
  return status.slanet ? 'slanet' : 'lines';
}
