// SPDX-License-Identifier: Apache-2.0

// The reader of Markdown: a string in, tokens out — never markup. What a
// tag, an image, a table or a reference-style link leaves is text; a link
// keeps its address, and opens only an `https:` one; an unclosed mark is a
// character; and the constructs the changelog of the repository uses —
// headings, paragraphs, a list within a list, an item with several blocks,
// inline code, strong, emphasis, a link, a rule, a fence — come out as
// what they are. The reader is pure, deterministic and bounded: a text the
// size of the changelog, hostile or not, is read in a few milliseconds.

import { describe, expect, it } from 'vitest';
import { CHANGELOG } from './fixtures';
import { LINK_AT_MOST, NESTED_AT_MOST, openable, readMarkdown, type Block, type Inline } from './markdown';

/** Inline tokens as a line one can read: text as it is, the others between marks. */
function said(tokens: Inline[]): string {
  return tokens
    .map((token) => {
      switch (token.kind) {
        case 'text':
          return token.text;
        case 'code':
          return `⟦code:${token.text}⟧`;
        case 'strong':
          return `⟦strong:${said(token.inline)}⟧`;
        case 'em':
          return `⟦em:${said(token.inline)}⟧`;
        case 'link':
          return `⟦link:${token.text}→${token.href}⟧`;
      }
    })
    .join('');
}

/** The paragraphs and the headings of blocks, a line each. */
function prose(blocks: Block[]): string[] {
  return blocks.flatMap((block) =>
    block.kind === 'paragraph' || block.kind === 'heading' ? [said(block.inline)] : [],
  );
}

/** The kinds of the blocks, in their order. */
const kinds = (blocks: Block[]): string[] => blocks.map((block) => block.kind);

describe('the reader of Markdown', () => {
  it('markdown_never_makes_html', () => {
    const [script, link, heading] = readMarkdown(
      ['<script>x</script>', '', '[a](javascript:alert(1))', '', '# a <b>title</b>'].join('\n'),
    );

    // a tag is a character like any other: a token of text, never an element
    expect(script).toEqual({ kind: 'paragraph', inline: [{ kind: 'text', text: '<script>x</script>' }] });
    expect(heading).toEqual({ kind: 'heading', level: 1, inline: [{ kind: 'text', text: 'a <b>title</b>' }] });
    // a link keeps its address — and shows it, as text: a token of the reader, with its address beside
    expect(link).toEqual({ kind: 'paragraph', inline: [{ kind: 'link', text: 'a', href: 'javascript:alert(1)' }] });
    // …and it is not clickable: only `https:` opens
    expect(openable('javascript:alert(1)')).toBeNull();
    expect(openable('http://example.com')).toBeNull();
    expect(openable('/a/path/of/the/app')).toBeNull();
    expect(openable('//example.com')).toBeNull();
    expect(openable('data:text/html,x')).toBeNull();
    expect(openable('')).toBeNull();
    expect(openable(' javascript:alert(1)')).toBeNull();
    expect(openable('java\tscript:alert(1)')).toBeNull();
    expect(openable('https://example.com/a?b=c#d')).toBe('https://example.com/a?b=c#d');
    // a scheme does not care for its case
    expect(openable('HTTPS://example.com')).toBe('HTTPS://example.com');
  });

  it('the constructs of the changelog, as what they are', () => {
    const blocks = readMarkdown(CHANGELOG);

    // the prose at the top, in its order: a line for each paragraph and heading, the marks telling the tokens apart
    expect(prose(blocks)).toEqual([
      'Changelog',
      'All notable changes to this project will be documented in this file.',
      'The format is based on ⟦link:Keep a Changelog→https://keepachangelog.com/en/1.1.0/⟧.',
      '[Unreleased]',
      'Added',
      'Fixed',
      '[0.7.0-beta.5] - 2026-12-06',
      'For the beta developers — ⟦strong:one command, and the assistants can propose⟧.',
    ]);

    // the structure: what each block is
    expect(kinds(blocks)).toEqual([
      'heading',
      'paragraph',
      'paragraph',
      'heading',
      'heading',
      'list',
      'heading',
      'list',
      'heading',
      'paragraph',
      'list',
      'rule',
      'code',
      'list',
    ]);
    const headings = blocks.filter((block) => block.kind === 'heading');
    expect(headings.map((block) => block.level)).toEqual([1, 2, 3, 3, 2]);
    const first = blocks[5] as Extract<Block, { kind: 'list' }>;
    const second = blocks[7] as Extract<Block, { kind: 'list' }>;
    const third = blocks[10] as Extract<Block, { kind: 'list' }>;
    const fence = blocks[12] as Extract<Block, { kind: 'code' }>;
    const last = blocks[13] as Extract<Block, { kind: 'list' }>;

    // a list: each item holds blocks — one paragraph here. A strong may run over the end of a line, and hold code
    expect(first.ordered).toBe(false);
    expect(first.items.map((item) => kinds(item))).toEqual([['paragraph'], ['paragraph']]);
    expect(first.items.map((item) => prose(item))).toEqual([
      [
        '⟦strong:⟦code:engramma serve⟧ and ⟦code:engramma app⟧: the local JSON API for the app.⟧ ⟦code:serve⟧ listens on the loopback only, and Gaia opens the one cell ⟦code:--cell⟧ names.',
      ],
      ['⟦strong:A step of the graph says where it starts.⟧ ⟦code:engramma neighbors --json⟧ carries ⟦code:from⟧ on every step.'],
    ]);
    expect(second.items.map((item) => prose(item))).toEqual([
      ['⟦code:revert --by mcp:<actor>⟧ was silently accepted and undid nothing: decisions are signed by WHO DECIDES.'],
    ]);

    // a list within a list: the first item of the third list holds a paragraph and another list
    expect(third.items.map((item) => kinds(item))).toEqual([['paragraph', 'list'], ['paragraph']]);
    expect(prose(third.items[0]!)).toEqual([
      '⟦strong:⟦code:engramma connect⟧ reaches the assistants of Claudio and Gaia.⟧',
    ]);
    const within = third.items[0]![1] as Extract<Block, { kind: 'list' }>;
    expect(within.ordered).toBe(false);
    expect(within.items.map((item) => prose(item))).toEqual([
      ['Codex is found by its folder ⟦code:~/.codex⟧ too, not only by the ⟦code:codex⟧ CLI.'],
      ['⟦strong:Z Code⟧: ⟦code:~/.zcode/cli/config.json⟧, under ⟦code:mcp.servers⟧.'],
    ]);
    // a code span may hold a backtick, and may run over a line: the line's end is a space inside it
    expect(prose(third.items[1]!)).toEqual([
      'An automatic review that cannot run says why: ⟦code:reviewer `local` is not configured⟧, a timeout — see ⟦em:What Engramma sends over the network⟧.',
    ]);

    // the rule, and the fence with the word that names its language
    expect(blocks[11]).toEqual({ kind: 'rule' });
    expect(fence).toEqual({
      kind: 'code',
      info: 'console',
      text: '$ engramma connect --status\n✓ Cursor   mcp:cursor · ~/.cursor/mcp.json',
    });

    // an item with several blocks: a paragraph, the table — which is text —, and a paragraph
    expect(last.items.map((item) => kinds(item))).toEqual([['paragraph', 'paragraph', 'paragraph']]);
    expect(last.items.map((item) => prose(item))).toEqual([
      [
        'On the bench of Gaia, the time per note against 0.6.20:',
        '| | 0.6.20 | 0.6.21 | |---|---:|---:| | new notes | +15% | +12% |',
        'The load of the machine moves these figures by a few points.',
      ],
    ]);
  });

  it('a table, an image, a reference-style link and raw HTML are text — the alt of an image is shown, and nothing is fetched', () => {
    const blocks = readMarkdown(
      [
        '| a | b |',
        '|---|---|',
        '| 1 | 2 |',
        '',
        '![a picture of Gaia](https://example.com/gaia.png)',
        '',
        '![<img src=x onerror=alert(1)>](x.png)',
        '',
        'see [the reference][ref] and [ref]: /nope',
        '',
        '<div onclick="alert(1)">Claudio</div>',
        '',
        '<!-- a comment -->',
      ].join('\n'),
    );

    expect(prose(blocks)).toEqual([
      '| a | b | |---|---| | 1 | 2 |',
      'a picture of Gaia',
      '<img src=x onerror=alert(1)>',
      'see [the reference][ref] and [ref]: /nope',
      '<div onclick="alert(1)">Claudio</div>',
      '<!-- a comment -->',
    ]);
    // every token of every line is text
    for (const block of blocks) {
      if (block.kind !== 'paragraph') throw new Error(`a table became a ${block.kind}`);
      expect(block.inline.map((token) => token.kind)).toEqual(['text']);
    }
  });

  it('a link is read whole: its address may hold brackets, spaces around it are nothing, and a broken one is text', () => {
    expect(lines('[a](https://example.com/x_(y))')).toEqual(['⟦link:a→https://example.com/x_(y)⟧']);
    expect(lines('[b](  https://example.com/  )')).toEqual(['⟦link:b→https://example.com/⟧']);
    expect(lines('[c](https://example.com')).toEqual(['[c](https://example.com']);
    // no address is an empty address: nothing to open
    expect(lines('[d]()')).toEqual(['⟦link:d→⟧']);
    expect(openable('')).toBeNull();
    // a title after the address is left out: the address is the link's
    expect(lines('[e](https://example.com/ "a title")')).toEqual(['⟦link:e→https://example.com/⟧']);
    // the text of a link may run over a line, like any paragraph: the line's end is a space in it
    expect(lines('[Keep a\nChangelog](https://keepachangelog.com)')).toEqual([
      '⟦link:Keep a Changelog→https://keepachangelog.com⟧',
    ]);
  });

  it('nothing is guessed: a mark nobody closes is a character, and a star between spaces is a star', () => {
    expect(lines('*a and **b and `c')).toEqual(['*a and **b and `c']);
    expect(lines('2 * 3 * 4 and a ** b')).toEqual(['2 * 3 * 4 and a ** b']);
    expect(lines('**a*')).toEqual(['**a*']);
    expect(lines('snake_case_and_kebab-case stay')).toEqual(['snake_case_and_kebab-case stay']);
    // an emphasis inside a word is read: the star opens and closes
    expect(lines('a*b*c')).toEqual(['a⟦em:b⟧c']);
    // both, nested: strong around emphasis
    expect(lines('**bold and *italic* here**')).toEqual(['⟦strong:bold and ⟦em:italic⟧ here⟧']);
  });

  it('a fence keeps its text as it is — tags and stars included — and one nobody closes runs to the end', () => {
    const [closed, open] = readMarkdown(
      ['```html', '<b>*not read*</b>', '```', '', '~~~', 'still <i>text</i>', '```', 'never closed'].join('\n'),
    );

    expect(closed).toEqual({ kind: 'code', info: 'html', text: '<b>*not read*</b>' });
    expect(open).toEqual({ kind: 'code', text: 'still <i>text</i>\n```\nnever closed' });
  });

  it('an inline code span is a token of code, whatever it holds', () => {
    expect(lines('a `<b>x</b>` and ``a `tick` `` inside')).toEqual([
      'a ⟦code:<b>x</b>⟧ and ⟦code:a `tick` ⟧ inside',
    ]);
  });

  it('a link and a code span are read within the reach of a link — `LINK_AT_MOST` characters of where they open; past it, they are characters', () => {
    // a code span as long as the reach, to the character: read
    const inside = 'a'.repeat(LINK_AT_MOST - 3);
    expect(lines(`\`${inside}x\``)).toEqual([`⟦code:${inside}x⟧`]);
    // one character more: its closing run falls past the reach — no span, and the backticks are characters
    expect(lines(`\`${inside}xy\``)).toEqual([`\`${inside}xy\``]);
    // a run of another length closes nothing: the span is read only by a run of exactly as many
    expect(lines(`\`${inside}x\`\``)).toEqual([`\`${inside}x\`\``]);

    // a link as long as the reach: read — one character more, and its address falls past it
    const address = 'b'.repeat(LINK_AT_MOST - 5);
    expect(lines(`[a](${address})`)).toEqual([`⟦link:a→${address}⟧`]);
    expect(lines(`[a](${address}b)`)).toEqual([`[a](${address}b)`]);
  });

  it('a backslash before a mark of punctuation is a character: the mark is not read', () => {
    // no strong, no emphasis, no code — the marks are text
    expect(lines('\\*not strong\\* and \\*\\*nor this\\*\\*')).toEqual(['*not strong* and **nor this**']);
    expect(lines('`a span` and \\`no span\\`')).toEqual(['⟦code:a span⟧ and `no span`']);
    // no link: an escaped bracket opens nothing — and inside a link, an escaped bracket closes nothing
    expect(lines('\\[not a link\\](https://example.com) and [a link](https://example.com)')).toEqual([
      '[not a link](https://example.com) and ⟦link:a link→https://example.com⟧',
    ]);
    expect(lines('[a \\] b](x)')).toEqual(['⟦link:a \\] b→x⟧']);
    // a backslash before a backslash is a backslash: the mark after it is read as any other
    expect(lines('\\\\*em*')).toEqual(['\\⟦em:em⟧']);
    // and before what is no mark of punctuation it is a backslash: a path, a brace, a letter
    expect(lines('C:\\Users\\x and \\n and {x} and \\a')).toEqual(['C:\\Users\\x and \\n and {x} and \\a']);
  });

  it('lists: ordered ones are read as such, a lazy line continues the item, and a lone marker is an empty item', () => {
    const [ordered, lazy, loose, empty] = readMarkdown(
      [
        '1. one',
        '2) two',
        '',
        '- first',
        'goes on here',
        '- second',
        '',
        '* one',
        '',
        '  after a blank line, still the first',
        '',
        '* two',
        '',
        '- ',
      ].join('\n'),
    );

    if (ordered?.kind !== 'list' || lazy?.kind !== 'list' || loose?.kind !== 'list' || empty?.kind !== 'list') {
      throw new Error('the lists are not lists');
    }
    expect(ordered.ordered).toBe(true);
    expect(ordered.items.map((item) => prose(item))).toEqual([['one'], ['two']]);
    // the line that follows without its indentation is the item's paragraph still
    expect(lazy.items.map((item) => prose(item))).toEqual([['first goes on here'], ['second']]);
    // an item with several paragraphs: the blank line parts them, the indentation keeps the second inside
    expect(loose.items.map((item) => kinds(item))).toEqual([['paragraph', 'paragraph'], ['paragraph']]);
    // a marker alone: an item with nothing in it — and no crash
    expect(empty.ordered).toBe(false);
    expect(empty.items).toEqual([[]]);

    // a heading, a rule or a fence is no continuation of an item: they end its paragraph, and the list with it
    const cut = readMarkdown(['- a', '# b', '- c', '---', '```', '- d'].join('\n'));
    expect(kinds(cut)).toEqual(['list', 'heading', 'list', 'rule', 'code']);
    expect((cut[0] as Extract<Block, { kind: 'list' }>).items.map((item) => prose(item))).toEqual([['a']]);
    expect((cut[2] as Extract<Block, { kind: 'list' }>).items.map((item) => prose(item))).toEqual([['c']]);
  });

  it('a line of dashes under a paragraph is a rule: this reader knows no underlined title', () => {
    const blocks = readMarkdown(['Title', '---', '', '***', '', '- - -'].join('\n'));

    expect(kinds(blocks)).toEqual(['paragraph', 'rule', 'rule', 'rule']);
  });

  it('the ends of lines are one way — LF, CRLF, a lone CR — and a tab is four columns', () => {
    expect(lines('a\r\nb\rc\nd')).toEqual(['a b c d']);

    // a tab after a marker takes it to the next column of four: the item's content is indented past it
    const [tabbed, rule] = readMarkdown(['-\titem', '', '*\t*\t*', '', '    code or not, a paragraph'].join('\n'));
    expect(tabbed?.kind).toBe('list');
    expect((tabbed as Extract<Block, { kind: 'list' }>).items.map((item) => prose(item))).toEqual([['item']]);
    // three stars, with tabs between them: a rule all the same — tabs are columns, like spaces
    expect(rule).toEqual({ kind: 'rule' });
  });

  it('the same source gives the same tokens', () => {
    expect(readMarkdown(CHANGELOG)).toEqual(readMarkdown(CHANGELOG));
    expect(readMarkdown('')).toEqual([]);
    expect(readMarkdown('\n\n')).toEqual([]);
    expect(readMarkdown('   ')).toEqual([]);
  });

  it('the reading is bounded: a text the size of the changelog, built to defeat it, is read in a few milliseconds', () => {
    // runs of backticks, every length once: no run closes the one before it — without the reach of a link, each would be followed to the end of the text.
    // After a word: a line that starts with backticks opens a fence, and its text would be nobody's to read
    const unclosed = `x${Array.from({ length: 400 }, (_, at) => `${'`'.repeat(400 - at)}x`).join('')}`;
    // and spans whose closing run stands past the reach of a link: none is a span, and their backticks are characters
    const far = `x ${Array.from({ length: 40 }, (_, at) => {
      const run = '`'.repeat(2 + (at % 7));
      return `${run}${'y'.repeat(LINK_AT_MOST)}${run}`;
    }).join(' ')}`;
    const hostile = [
      // brackets, bangs, stars and backticks nobody closes — as many as a changelog is long
      '[`![*a**'.repeat(2_000),
      '',
      // a list nested past any reading: two more spaces a line, for six hundred lines
      ...Array.from({ length: 600 }, (_, at) => `${' '.repeat((at % 100) * 2)}- x`),
      '',
      // runs of backticks: before the fence, which would keep them as its own text
      unclosed,
      '',
      far,
      '',
      // a strong nobody closes, a fence nobody closes, tags
      `**${'y '.repeat(4_000)}`,
      '```',
      '<script>alert(1)</script>'.repeat(500),
      '['.repeat(20_000),
      ']('.repeat(20_000),
    ].join('\n');

    // the caps of the reader hold: the depth of the nesting is one number — the cap's —, whoever wrote the text
    const blocks = readMarkdown(hostile);
    let deepest = 0;
    const walk = (items: Block[][], depth: number): void => {
      deepest = Math.max(deepest, depth);
      for (const item of items) {
        for (const block of item) {
          if (block.kind === 'list') walk(block.items, depth + 1);
        }
      }
    };
    for (const block of blocks) {
      if (block.kind === 'list') walk(block.items, 1);
    }
    expect(deepest).toBe(NESTED_AT_MOST);

    // and the reach holds: no span is read past it — among runs that close nothing every backtick is a character,
    // and a run followed by one as long, past the reach, closes nothing
    expect(prose(blocks)).toContain(unclosed);
    expect(prose(blocks)).toContain(far);

    // and it is fast: the changelog is read in under a millisecond, a text built to defeat it in a few — the ceilings are far above, for a loaded machine
    const started = performance.now();
    readMarkdown(hostile);
    const took = performance.now() - started;
    expect(took).toBeLessThan(500);
    // ten changelogs at once — the size grows, and the time with it
    const again = performance.now();
    readMarkdown(CHANGELOG.repeat(10));
    expect(performance.now() - again).toBeLessThan(100);
  });
});

/** The paragraphs and headings of a source, a line each. */
function lines(source: string): string[] {
  return prose(readMarkdown(source));
}
