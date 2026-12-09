// SPDX-License-Identifier: Apache-2.0

// Vite for the app: Svelte in Vite, the proxy of the API in development,
// and Vitest (it reads this same file). The build is default Vite: the
// files go into `dist/`, hashed, and the CSS in a file of its own — the
// CSP of `serve` allows no `<style>` and no `style=` in the page. The
// theme's `light-dark()` is downgraded by Lightning CSS, on Vite's
// default CSS target, for browsers older than its baseline — on purpose.

import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';
import type { ProxyOptions } from 'vite';

/** Where `engramma serve` listens: the API, in development, is there. */
const API = 'http://127.0.0.1:43110';

/**
 * A route of the API, proxied to the server. `changeOrigin` makes the
 * `Host` the server's own; `headers` puts the server's origin in place of
 * Vite's — a write is `403 Missing or foreign Origin` when it comes from
 * `http://localhost:5173`. A read carries the header too: the server asks
 * it of a write alone.
 */
const proxied: ProxyOptions = {
  target: API,
  changeOrigin: true,
  headers: { origin: API },
};

export default defineConfig({
  plugins: [svelte()],
  // Vitest loads `svelte` as Node does — the build for servers, where
  // `mount` does not exist; the `browser` condition gives the one a page
  // uses. For Vite itself (dev, build) it is already the rule.
  resolve: { conditions: ['browser'] },
  server: {
    proxy: { '/api': proxied, '/enter': proxied, '/mint': proxied },
  },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
    setupFiles: ['src/test/setup.ts'],
    // Vitest answers every stylesheet with an empty module — a test needs
    // no styles. The theme is the exception, and only to be READ:
    // `theme.test.ts` imports the file as text and computes its contrasts,
    // and the glob of `source.test.ts` reads every file under `src` as
    // text, the theme included: one module id for both, so the exception
    // holds for both — and a test asserts that the theme is not read empty.
    css: { include: [/theme\.css/] },
  },
});
