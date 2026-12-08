// SPDX-License-Identifier: Apache-2.0

// The orange dot: it prints nothing, and it is hidden from a reader — the
// entry it sits on says what waits, in its own name («Queue, 3 proposals
// wait»). A dot with a name of its own would say it twice, or not at all.

import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import Badge from './Badge.svelte';

describe('Badge', () => {
  it('prints nothing, and is hidden from a reader', () => {
    const { container } = render(Badge);

    expect(container.textContent).toBe('');
    expect(container.firstElementChild?.getAttribute('aria-hidden')).toBe('true');
    expect(screen.queryByRole('img')).toBeNull();
  });
});
