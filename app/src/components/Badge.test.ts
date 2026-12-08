// SPDX-License-Identifier: Apache-2.0

// The orange dot: a reader hears why it is there, and nothing is printed
// twice — the dot has a name, and no text.

import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import Badge from './Badge.svelte';

describe('Badge', () => {
  it('is an image whose name says what waits', () => {
    const { container } = render(Badge, { label: '3 proposals wait' });

    const dot = screen.getByRole('img', { name: '3 proposals wait' });
    expect(dot.textContent).toBe('');
    expect(container.contains(dot)).toBe(true);
  });
});
