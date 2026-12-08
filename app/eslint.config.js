// SPDX-License-Identifier: Apache-2.0

// ESLint, flat config: the recommended rules of ESLint and of TypeScript,
// then the ones of Svelte — and, on top, the rules that keep the text of a
// note what it is (text), that keep `eval` out (the CSP of `serve` blocks
// it silently, like a `style=`), that keep an address of the API out of
// everything but the paths (`paths.ts`) and the one fake server, and three
// type-aware rules on promises: svelte-check cannot see an `await`
// somebody forgot. `src/api/schema.d.ts` is written by `openapi-typescript`,
// not by us, and `dist/` is a build: neither is read.

import js from '@eslint/js';
import { defineConfig } from 'eslint/config';
import svelte from 'eslint-plugin-svelte';
import globals from 'globals';
import ts from 'typescript-eslint';

import svelteConfig from './svelte.config.js';

const HOSTILE =
  'The text of a note is hostile: it enters the page as text, never as markup.';

const PATH_BY_HAND =
  'The paths of the API are the document’s: a page asks through `paths`, `cellPath`, `apiPath` and `withQuery` (src/api/paths.ts).';

/**
 * The type-aware rules that pay, before the writes of the Queue arrive: a
 * promise nobody awaits, an `await` on nothing, a promise handed where
 * nothing was asked back (a handler in a template may be async).
 */
const promises = {
  '@typescript-eslint/no-floating-promises': 'error',
  '@typescript-eslint/await-thenable': 'error',
  '@typescript-eslint/no-misused-promises': [
    'error',
    { checksVoidReturn: { attributes: false } },
  ],
};

export default defineConfig(
  { ignores: ['dist/', 'src/api/schema.d.ts'] },
  js.configs.recommended,
  ts.configs.recommended,
  svelte.configs.recommended,
  {
    languageOptions: { globals: { ...globals.browser } },
    rules: {
      // what the CSP blocks silently at runtime, like a `style=`
      'no-eval': 'error',
      'no-implied-eval': 'error',
    },
  },
  {
    // TypeScript outside a component. A `.svelte.ts` lands here too, and
    // then in the block below, which says how its runes are read.
    files: ['**/*.ts'],
    languageOptions: {
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
    rules: promises,
  },
  {
    files: ['**/*.svelte', '**/*.svelte.ts'],
    languageOptions: {
      parserOptions: {
        parser: ts.parser,
        svelteConfig,
        projectService: true,
        extraFileExtensions: ['.svelte'],
      },
    },
    rules: {
      // TypeScript knows the names: in a `.svelte` written in TypeScript
      // `no-undef` would take a type used in the markup for a missing one
      'no-undef': 'off',
      ...promises,
    },
  },
  {
    // the configs and the script run in Node, not in a page
    files: ['**/*.config.js', 'vite.config.ts', 'scripts/**/*.mjs'],
    languageOptions: { globals: { ...globals.node } },
  },
  {
    // An address of the API written by hand. The client (`src/api/**`) and
    // the one fake server (`src/test/server.ts`) name them — the server
    // only to answer them; everywhere else, a page and its tests included,
    // a literal that starts with the API's root does not lint. In the
    // markup of a component an attribute's value is neither a `Literal`
    // nor a `TemplateElement` but the parser's own `SvelteLiteral`: the
    // three are named, so `<a href="/api/v1/…">` is caught as well. The
    // paths typed by hand still compile (paths.ts says why), so this is
    // the gate.
    files: ['**/*.js', '**/*.ts', '**/*.svelte'],
    ignores: ['src/api/**', 'src/test/server.ts'],
    rules: {
      'no-restricted-syntax': [
        'error',
        { selector: 'Literal[value=/^\\/api\\/v1\\//]', message: PATH_BY_HAND },
        { selector: 'TemplateElement[value.raw=/^\\/api\\/v1\\//]', message: PATH_BY_HAND },
        { selector: 'SvelteLiteral[value=/^\\/api\\/v1\\//]', message: PATH_BY_HAND },
      ],
    },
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
