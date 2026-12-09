// SPDX-License-Identifier: Apache-2.0

// Markdown as Svelte nodes (`Markdown.svelte`): the tokens of the reader
// (`lib/markdown.ts`) as the elements they are — a heading by its level, a
// list, a rule, a fence —, a link an `<a>` only when its address is
// `https:`, its address always beside it, and the text of the network as
// text: no script, no image, no style is ever born from it.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CHANGELOG } from '../lib/fixtures';
import Markdown from './Markdown.svelte';

describe('Markdown, as nodes', () => {
  afterEach(cleanup);

  it('renders the constructs of the changelog with their structure', () => {
    const { container } = render(Markdown, { source: CHANGELOG });

    // headings by their level, in the order of the source
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Changelog');
    expect(screen.getAllByRole('heading', { level: 2 }).map((heading) => heading.textContent)).toEqual([
      '[Unreleased]',
      '[0.7.0-beta.5] - 2026-12-06',
    ]);
    expect(screen.getAllByRole('heading', { level: 3 }).map((heading) => heading.textContent)).toEqual([
      'Added',
      'Fixed',
    ]);
    expect(screen.queryByRole('heading', { level: 4 })).toBeNull();

    // paragraphs, strong and emphasis, code
    expect(screen.getByText('All notable changes to this project will be documented in this file.').tagName).toBe('P');
    expect([...container.querySelectorAll('strong')].map((strong) => strong.textContent)).toEqual([
      'engramma serve and engramma app: the local JSON API for the app.',
      'A step of the graph says where it starts.',
      'one command, and the assistants can propose',
      'engramma connect reaches the assistants of Claudio and Gaia.',
      'Z Code',
    ]);
    expect(container.querySelector('em')?.textContent).toBe('What Engramma sends over the network');
    expect([...container.querySelectorAll('p code')].map((code) => code.textContent)).toEqual([
      // the address of a link stands beside it, in code
      'https://keepachangelog.com/en/1.1.0/',
      'engramma serve',
      'engramma app',
      'serve',
      '--cell',
      'engramma neighbors --json',
      'from',
      'revert --by mcp:<actor>',
      'engramma connect',
      '~/.codex',
      'codex',
      '~/.zcode/cli/config.json',
      'mcp.servers',
      'reviewer `local` is not configured',
    ]);

    // the lists, in the order of the page: two of the changelog's sections, one with a list inside its first item, and the last — an item with several blocks
    const lists = screen.getAllByRole('list');
    expect(lists).toHaveLength(5);
    expect(lists.every((list) => list.tagName === 'UL')).toBe(true);
    expect(within(lists[0]!).getAllByRole('listitem')).toHaveLength(2);
    expect(within(lists[1]!).getAllByRole('listitem')).toHaveLength(1);
    // the third holds two items; the list inside its first is the fourth
    expect(lists[2]!.children).toHaveLength(2);
    expect(within(lists[2]!).getAllByRole('list')).toHaveLength(1);
    expect(within(lists[2]!).getByRole('list')).toBe(lists[3]);
    expect(within(lists[3]!).getAllByRole('listitem')).toHaveLength(2);
    expect(within(lists[4]!).getAllByRole('listitem')).toHaveLength(1);
    // an item with several blocks: its paragraphs are three, in the one item
    expect(within(lists[4]!).getAllByRole('paragraph')).toHaveLength(3);

    // the rule, and the fence with the word that names its language
    expect(container.querySelectorAll('hr')).toHaveLength(1);
    expect(container.querySelector('pre code')?.textContent).toBe(
      '$ engramma connect --status\n✓ Cursor   mcp:cursor · ~/.cursor/mcp.json',
    );
    expect(screen.getByText('console').textContent).toBe('console');

    // a table is text
    expect(screen.getByText('| | 0.6.20 | 0.6.21 | |---|---:|---:| | new notes | +15% | +12% |').tagName).toBe('P');
  });

  it('a link is a link only over https — closed to the rest of the page —, and its address is always beside it', () => {
    render(Markdown, {
      source: '[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [the other](http://example.com/x)',
    });

    const link = screen.getByRole('link', { name: 'Keep a Changelog' });
    expect(link.getAttribute('href')).toBe('https://keepachangelog.com/en/1.1.0/');
    expect(link.getAttribute('rel')).toBe('noopener noreferrer');
    expect(link.getAttribute('target')).toBeNull();
    expect(screen.getByText('https://keepachangelog.com/en/1.1.0/').tagName).toBe('CODE');
    // over http: the text, and the address — and no link
    expect(screen.queryByRole('link', { name: 'the other' })).toBeNull();
    expect(screen.getByText('the other').tagName).toBe('SPAN');
    expect(screen.getByText('http://example.com/x').tagName).toBe('CODE');
    expect(screen.getAllByRole('link')).toEqual([link]);
  });

  it('renders no script, no img, no style from hostile input — and no element the text names', () => {
    const source = [
      '<script>window.alert(1)</script>',
      '',
      '# <b onclick="alert(1)">a title</b>',
      '',
      '![<img src=x onerror=alert(1)>](x.png)',
      '',
      '<style>body { display: none }</style>',
      '',
      '<iframe src="https://example.com"></iframe>',
      '',
      '<a href="javascript:alert(1)">x</a>',
      '',
      '[x](javascript:alert(1)) and [y](http://example.com) and [z](/relative) and [w](HTTPS://example.com)',
    ].join('\n');
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => '');
    const { container } = render(Markdown, { source });

    expect(container.querySelector('script, img, style, iframe, b, a[href^="javascript"]')).toBeNull();
    expect(alert).not.toHaveBeenCalled();
    // the heading is a heading: what it holds is text
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('<b onclick="alert(1)">a title</b>');
    expect(container.querySelector('h1 b')).toBeNull();
    // only the address over https is a link — a scheme does not care for its case
    expect(screen.getAllByRole('link').map((link) => link.getAttribute('href'))).toEqual(['HTTPS://example.com']);
    // the others are text, with their address beside
    expect(screen.getByText('javascript:alert(1)').tagName).toBe('CODE');
    expect(screen.getByText('http://example.com').tagName).toBe('CODE');
    expect(screen.getByText('/relative').tagName).toBe('CODE');
    // the alt of an image is shown as text — never an image
    expect(screen.getByText('<img src=x onerror=alert(1)>').tagName).toBe('P');
    expect(container.querySelector('[onerror], [onclick], [src]')).toBeNull();

    alert.mockRestore();
  });

  it('takes the class it is given, and reads a source that changes again', async () => {
    const view = render(Markdown, { source: 'a paragraph', class: 'notes' });

    const root = view.container.firstElementChild as HTMLElement;
    expect(root.classList.contains('notes')).toBe(true);
    expect(root.classList.contains('markdown')).toBe(true);
    expect(root.textContent).toBe('a paragraph');

    await view.rerender({ source: '## a heading' });

    expect(screen.getByRole('heading', { level: 2 }).textContent).toBe('a heading');
    expect(screen.queryByText('a paragraph')).toBeNull();
    expect((view.container.firstElementChild as HTMLElement).classList.contains('notes')).toBe(true);
  });

  it('an empty source draws the root and nothing in it', () => {
    const { container } = render(Markdown, { source: '' });

    expect(container.firstElementChild).toBeTruthy();
    expect(container.firstElementChild?.children).toHaveLength(0);
    expect(container.textContent).toBe('');
  });
});
