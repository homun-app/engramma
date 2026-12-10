// SPDX-License-Identifier: Apache-2.0

// Four tripwires, each reading the sources as Vite hands them to a test.
// The one cell the server serves is read where the server says it — the
// `cell` of the capabilities — and never written by hand: a test reads
// every file under `src` and finds the address written by hand in none.
// This file is the one that may hold it: it is the only place the string
// is spelled, and it is not read. The blocks every page shares are
// written once, in `theme.css`: a test reads the `<style>` of every
// component and finds none of them there — a page uses the class, and
// never copies the rule. And the text of the network is hostile: no file
// under `src` hands any of it to Svelte as markup. And the layout
// promises the same positions in every engine: its arithmetic is the
// kind every engine gives equal, and no file of it calls what does not
// — the trigonometry, the powers, `hypot` (`lib/layout/settle.ts`).

import { expect, it } from 'vitest';

/** The address of the cell, spelled by hand — here, and nowhere else. */
const WRITTEN_BY_HAND = 'cells/default';

/** Every file under `src`, with the test itself: Vite reads them for us. */
const files = import.meta.glob('./**/*', {
  eager: true,
  query: '?raw',
  import: 'default',
}) as Record<string, string>;

it('the_app_never_writes_the_cell_by_hand', () => {
  const read = Object.keys(files).filter((path) => path !== './source.test.ts');
  expect(read.length).toBeGreaterThan(10);
  // the theme among them is READ, not answered as an empty module by accident of the CSS plugin (`vite.config.ts`)
  expect(files['./theme.css']!.length).toBeGreaterThan(1000);

  for (const path of read) {
    expect(files[path], path).not.toContain(WRITTEN_BY_HAND);
  }
});

/** The blocks every page shares, written once in `theme.css`: no `<style>` of a component names them. */
const SHARED = ['.failed', '.empty', '.field', '.acts', '.filters', '.chip', '.tabs'];

/** Every component, as text. */
const components = import.meta.glob('./**/*.svelte', {
  eager: true,
  query: '?raw',
  import: 'default',
}) as Record<string, string>;

/**
 * The selectors of every rule of a stylesheet, its comments left out —
 * a comment may name a block, as the one that says where it went does.
 */
function selectors(css: string): string[] {
  return css.replace(/\/\*[\s\S]*?\*\//g, '').match(/[^{}]+(?=\{)/g) ?? [];
}

/** Whether a selector names one of the shared blocks: the class itself, never a longer name that begins like it. */
function names(selector: string): boolean {
  return SHARED.some((block) => new RegExp(`${block.replace('.', '\\.')}(?![\\w-])`).test(selector));
}

it('no_component_copies_the_shared_blocks', () => {
  // the reading itself: a rule is found and a comment is not; a class is the class, not the start of a longer one
  expect(selectors('/* .failed, as the pages had it */\n  .a:hover::after,\n  .b { }')).toEqual(['\n  .a:hover::after,\n  .b ']);
  expect(names('.failed span')).toBe(true);
  expect(names('.chips li')).toBe(false);
  expect(names('.emptied')).toBe(false);

  const read = Object.entries(components).filter(([, source]) => source.includes('<style'));
  expect(read.length).toBeGreaterThan(10);

  for (const [path, source] of read) {
    for (const css of source.match(/<style[^>]*>([\s\S]*?)<\/style>/g) ?? []) {
      for (const selector of selectors(css)) {
        expect(names(selector), `${path}: ${selector.trim()}`).toBe(false);
      }
    }
  }
});

/** The tag that hands markup to Svelte — spelled in two pieces, so this file, which reads every file, does not carry it. */
const MARKUP = '{' + '@html';

it('no file hands markup to Svelte: the text of the network enters the page as text', () => {
  const offenders = Object.entries(files).filter(([, source]) => source.includes(MARKUP)).map(([path]) => path);
  expect(offenders).toEqual([]);
});

/**
 * What no engine promises equal to another: the trigonometry, the powers
 * (the operator too), the logarithms, `hypot`. `+ − × ÷`, `Math.sqrt`,
 * `Math.abs`, the min and the max and the rounding — every engine gives
 * those equal, and the layout is written with them alone, so a test and
 * the page lay one graph out the same (measured 2026-12-09: Node 24 and
 * Chrome 159 answer `cos`, `sin`, `atan2`, `exp` and `log` with different
 * bits, and gave two maps of the same islands).
 */
const NOT_PROMISED = /Math\.(?:cos|sin|tan|acos|asin|atan|atan2|exp|log|pow|hypot|cbrt|random)\(|\*\*/g;

/** A source without its comments — a comment may name what the code gave up. */
function code(source: string): string {
  return source.replace(/\/\*[\s\S]*?\*\//g, '').replace(/\/\/.*$/gm, '');
}

it('the_arithmetic_of_the_layout_is_the_kind_every_engine_gives_equal', () => {
  // the reading itself: a comment is left out, and a call is found
  const sample = '// Math.cos(x)\n/* Math.sin(x) */\nconst a = Math.sqrt(2); // a ** b\n';
  expect(code(sample)).toBe('\n\nconst a = Math.sqrt(2); \n');
  expect(code(sample).match(NOT_PROMISED)).toBeNull();
  expect(code('const t = Math.cos(angle) ** 2;').match(NOT_PROMISED)!.slice(0, 2)).toEqual(['Math.cos(', '**']);

  // the layout, and the builders of the graph it is handed — its tests are not held: a test of geometry may call what it likes
  const laid = Object.entries(files).filter(([path]) => (!path.endsWith('.test.ts') && /^\.\/lib\/layout\/[^/]+\.ts$/.test(path)) || path === './lib/graph.ts');
  expect(laid.map(([path]) => path)).toEqual(expect.arrayContaining(['./lib/layout/index.ts', './lib/layout/settle.ts', './lib/layout/names.ts', './lib/graph.ts']));
  for (const [path, source] of laid) {
    expect(code(source).match(NOT_PROMISED), path).toBeNull();
  }
});
