// SPDX-License-Identifier: Apache-2.0

// Vite for the app: Svelte in Vite, the proxy of the API in development,
// and Vitest (it reads this same file). The build is Vite's, with one
// thing said: the target of the CSS, the baseline of `light-dark()` —
// the theme (below). The files go into `dist/`, hashed, and the CSS in a
// file of its own — the CSP of `serve` allows no `<style>` and no
// `style=` in the page.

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
  build: {
    // The theme is `light-dark()`, and its baseline is the one the
    // colours ask of a browser: Chrome 123, Edge 123, Firefox 120,
    // Safari 17.5. Below it Vite's minifier of CSS (Lightning CSS)
    // rewrites the function into a polyfill of its own — two
    // `--lightningcss-*` variables and a media query — for browsers
    // that do not know it. The JavaScript keeps Vite's default target.
    cssTarget: ['chrome123', 'edge123', 'firefox120', 'safari17.5'],
  },
  server: {
    proxy: { '/api': proxied, '/enter': proxied, '/mint': proxied },
  },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
    setupFiles: ['src/test/setup.ts'],
  },
});
