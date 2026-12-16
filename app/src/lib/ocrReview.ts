// SPDX-License-Identifier: Apache-2.0
import type { components } from '../api/schema';
import { gridText } from './invoice';

type Draft = components['schemas']['OcrPage'];
export type Reading = 'text' | 'columns' | 'grid';

export function initialReading(draft: Draft): Reading {
  return draft.grid && draft.grid_source !== 'sparse' && draft.column_text == null ? 'grid' : 'text';
}

export function reviewedPage(draft: Draft, reading: Reading, headers: number) {
  const { page, region, browser, latin, hash } = draft;
  const text = reading === 'columns' ? draft.column_text ?? ''
    : reading === 'grid' ? (draft.grid ? gridText(draft.grid, headers) : '')
    : draft.text;
  return { page, region, browser, latin, hash, text };
}
