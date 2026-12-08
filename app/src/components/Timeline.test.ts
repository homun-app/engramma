// SPDX-License-Identifier: Apache-2.0

// The line of time under the map: a range over the days, labelled, with
// the chosen day in words — in the language in use — and the way back to
// today. `null` is the present.

import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../i18n';
import Timeline from './Timeline.svelte';

/** Ten days, from New Year's Day to the eleventh of January. */
const FROM = new Date('2025-01-01T00:00:00Z');
const TO = new Date('2025-01-11T00:00:00Z');
const LABEL = 'See the memory as it was';

function range(): HTMLInputElement {
  return screen.getByRole('slider', { name: LABEL }) as HTMLInputElement;
}

describe('the timeline', () => {
  afterEach(() => setLang('en'));

  it('is a labelled range over the days: today is the present, at the right end', () => {
    const onChange = vi.fn();
    render(Timeline, { at: null, onChange, from: FROM, to: TO });

    expect(range().getAttribute('min')).toBe('0');
    expect(range().getAttribute('max')).toBe('10');
    expect(range().getAttribute('step')).toBe('1');
    // the present is the last day: `null` is the present
    expect(range().value).toBe('10');
    expect(screen.getByText('Today')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Back to today' })).toBeNull();
    expect(onChange).not.toHaveBeenCalled();
  });

  it('a day asked for is handed over as that day, in UTC', async () => {
    const onChange = vi.fn();
    render(Timeline, { at: null, onChange, from: FROM, to: TO });

    await fireEvent.input(range(), { target: { value: '3' } });
    expect(onChange).toHaveBeenCalledExactlyOnceWith(new Date('2025-01-04T00:00:00Z'));

    // the last day is today again: the present
    await fireEvent.input(range(), { target: { value: '10' } });
    expect(onChange).toHaveBeenLastCalledWith(null);
  });

  it('at a day, the range is on it and the day is said in words, with the way back to today', async () => {
    const onChange = vi.fn();
    const view = render(Timeline, { at: new Date('2025-01-04T00:00:00Z'), onChange, from: FROM, to: TO });

    expect(range().value).toBe('3');
    expect(screen.getByText('January 4, 2025')).toBeTruthy();
    expect(screen.queryByText('Today')).toBeNull();

    // the words follow the language
    setLang('it');
    flushSync();
    expect(screen.getByText('4 gennaio 2025')).toBeTruthy();
    expect(screen.queryByText('January 4, 2025')).toBeNull();

    await fireEvent.click(screen.getByRole('button', { name: 'Torna a oggi' }));
    expect(onChange).toHaveBeenCalledExactlyOnceWith(null);
    view.unmount();

    // a day out of the domain is held at the nearest end
    setLang('en');
    render(Timeline, { at: new Date('2024-06-01T00:00:00Z'), onChange, from: FROM, to: TO });
    expect(range().value).toBe('0');
  });

  it('without a domain, the year back to today', () => {
    render(Timeline, { at: null, onChange: vi.fn() });

    const days = Number(range().getAttribute('max'));
    expect(days).toBeGreaterThanOrEqual(360);
    expect(days).toBeLessThanOrEqual(370);
    expect(range().value).toBe(String(days));
  });
});
