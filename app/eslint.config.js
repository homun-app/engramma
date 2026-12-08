// SPDX-License-Identifier: Apache-2.0

// ESLint, flat config: the recommended rules of ESLint and of TypeScript,
// then the ones of Svelte — and, on top, the rules that keep the text of a
// note what it is: text. `src/api/schema.d.ts` is written by
// `openapi-typescript`, not by us, and `dist/` is a build: neither is read.

import js from '@eslint/js';
import { defineConfig } from 'eslint/config';
import svelte from 'eslint-plugin-svelte';
import globals from 'globals';
import ts from 'typescript-eslint';

import svelteConfig from './svelte.config.js';

const HOSTILE =
  'The text of a note is hostile: it enters the page as text, never as markup.';

export default defineConfig(
  { ignores: ['dist/', 'src/api/schema.d.ts'] },
  js.configs.recommended,
  ts.configs.recommended,
  svelte.configs.recommended,
  {
    languageOptions: { globals: { ...globals.browser } },
  },
  {
    files: ['**/*.svelte', '**/*.svelte.ts'],
    languageOptions: {
      parserOptions: { parser: ts.parser, svelteConfig },
    },
  },
  {
    // the configs and the script run in Node, not in a page
    files: ['**/*.config.js', 'vite.config.ts', 'scripts/**/*.mjs'],
    languageOptions: { globals: { ...globals.node } },
  },
  {
    rules: {
      // already an error in the Svelte recommended set: said again,
      // because this one is the app's own promise
      'svelte/no-at-html-tags': 'error',
      'no-restricted-properties': [
        'error',
        { property: 'innerHTML', message: HOSTILE },
        { property: 'outerHTML', message: HOSTILE },
        { property: 'insertAdjacentHTML', message: HOSTILE },
      ],
    },
  },
);
