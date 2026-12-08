// SPDX-License-Identifier: Apache-2.0

// The router is ours, a few lines on the History API: an address becomes
// the section whose route it matches and its parameters, and going back
// is followed.

import { describe, expect, it, vi } from 'vitest';
import { resolve, router } from './router.svelte';

describe('the router', () => {
  it('resolves an address to its section and its parameters', () => {
    expect(resolve('/')).toMatchObject({ section: { id: 'home' }, params: {} });
    expect(resolve('/notes/01M96HRA5HXVPK04EKHPX9ZKP4')).toMatchObject({
      section: { id: 'note' },
      params: { id: '01M96HRA5HXVPK04EKHPX9ZKP4' },
    });
    // an address no route matches is no page
    expect(resolve('/nowhere')).toBeNull();
    expect(resolve('/notes/01M96HRA5HXVPK04EKHPX9ZKP4/elsewhere')).toBeNull();
    // a slash too many is no other page
    expect(resolve('/notes/')).toMatchObject({ section: { id: 'notes' }, params: {} });
  });

  it('go writes the history, and going back is followed', async () => {
    expect(router.current?.section.id).toBe('home');

    router.go('/queue');
    expect(window.location.pathname).toBe('/queue');
    expect(router.current?.section.id).toBe('queue');
    expect(window.history.length).toBe(2);

    router.go('/notes/01M96HRA5HXVPK04EKHPX9ZKP4');
    expect(router.current?.params).toEqual({ id: '01M96HRA5HXVPK04EKHPX9ZKP4' });

    window.history.back();
    await vi.waitFor(() => {
      expect(router.current?.section.id).toBe('queue');
      expect(window.location.pathname).toBe('/queue');
    });
  });
});
