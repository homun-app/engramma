// SPDX-License-Identifier: Apache-2.0

// The config the Svelte tooling reads — Vite's plugin, svelte-check and
// ESLint: the preprocessor that lets TypeScript sit in the markup too.

import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

/** @type {import('@sveltejs/vite-plugin-svelte').SvelteConfig} */
const config = {
  preprocess: vitePreprocess(),
};

export default config;
