<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- Markdown as Svelte nodes: the tokens of the reader (`lib/markdown.ts`)
      drawn as the elements they are — a heading by its level, a list, a
      rule, a fence in a `<pre>`, and the marks of a paragraph inside a
      `<strong>`, an `<em>`, a `<code>`. Every token enters the page as
      TEXT — a node of Svelte is a text node —, so what the source holds,
      a tag, an attribute, a script, is shown and never born: the reader
      gives no token an element, and nothing here hands it one.
      A link is an `<a>` only when `openable` says its address is `https:`
      — closed to the rest of the page (`rel="noopener noreferrer"`) —,
      and its address always stands beside it, in code: the person sees
      where it goes before going. The ring of the focus is the app's own.
      The source is read once per source: the reader is pure.
      THE LEVELS. Alone, a document is a page's: its `#` is an `h1`. Drawn
      under a heading of a page — the changelog under the title of its
      part —, it takes its levels BELOW that heading (`level`): a page has
      one `h1`, its own, and the outline of the document nests in the
      page's. The ELEMENT moves; the LOOK does not: the stylesheet is
      keyed by the level of the SOURCE (`data-level` on the heading), so a
      `#` has the size of a `#` wherever it is drawn, and never past the
      sixth.
      Styled here, and scoped: the class the page gives lands on the
      root. The elements a block becomes are written with `:global`
      under the root — a heading has whatever level the page gave it,
      and no rule of the stylesheet names the element: `data-level`. -->

<script lang="ts">
  import { openable, readMarkdown, type Block, type Inline, type Link } from '../lib/markdown';

  interface Props {
    /** The Markdown to draw — read again each time it changes. */
    source: string;
    /** The class the page gives the root. */
    class?: string;
    /** The heading level a `#` of the source takes — 1 by default, as a document of its own: drawn under a heading of the page, the level below that heading. */
    level?: number;
  }

  let { source, class: klass = '', level = 1 }: Props = $props();

  /** The tokens of the source: the reader is pure, so they are read when the source changes — and only then. */
  const blocks = $derived(readMarkdown(source));

  /** The element a heading of the source becomes: its level under the level the page gives — a first level at least, and never a seventh. */
  const element = (of: number): string => `h${Math.min(6, Math.max(1, level + of - 1))}`;
</script>

{#snippet inline(tokens: Inline[])}
  {#each tokens as token, at (at)}
    {#if token.kind === 'text'}{token.text}
    {:else if token.kind === 'code'}<code>{token.text}</code>
    {:else if token.kind === 'strong'}<strong>{@render inline(token.inline)}</strong>
    {:else if token.kind === 'em'}<em>{@render inline(token.inline)}</em>
    {:else}{@render link(token)}{/if}
  {/each}
{/snippet}

{#snippet link(of: Link)}
  {@const address = openable(of.href)}
  {#if address !== null}<a href={address} rel="noopener noreferrer">{of.text}</a>{:else}<span>{of.text}</span>{/if}
  <code class="where">{of.href}</code>
{/snippet}

{#snippet draw(block: Block)}
  {#if block.kind === 'heading'}
    <!-- the element takes the level of the page; `data-level` keeps the level of the source, for the look -->
    <svelte:element this={element(block.level)} data-level={block.level}>{@render inline(block.inline)}</svelte:element>
  {:else if block.kind === 'paragraph'}
    <p>{@render inline(block.inline)}</p>
  {:else if block.kind === 'list'}
    <svelte:element this={block.ordered ? 'ol' : 'ul'}>
      {#each block.items as item, at (at)}
        <li>
          {#each item as inner, depth (depth)}{@render draw(inner)}{/each}
        </li>
      {/each}
    </svelte:element>
  {:else if block.kind === 'code'}
    {#if block.info}<p class="info">{block.info}</p>{/if}
    <pre><code>{block.text}</code></pre>
  {:else}
    <hr />
  {/if}
{/snippet}

<div class="markdown {klass}">{#each blocks as block, at (at)}{@render draw(block)}{/each}</div>

<style>
  .markdown {
    min-width: 0;
    font-size: 13.5px;
    overflow-wrap: anywhere;
  }
  /* a block after another has room; the first adds none */
  .markdown > :global(* + *) {
    margin-top: 8px;
  }
  /* the headings by the level of the SOURCE (`data-level`), never by the element: the element follows the page */
  .markdown :global([data-level]) {
    margin: 18px 0 6px;
    font-size: 14px;
    font-weight: 650;
    line-height: 1.3;
  }
  .markdown :global([data-level='1']) {
    font-size: 18px;
  }
  .markdown :global([data-level='2']) {
    font-size: 16px;
  }
  .markdown :global([data-level='3']) {
    font-size: 14.5px;
  }
  /* a heading that opens the text opens it flush */
  .markdown > :global([data-level='1']:first-child),
  .markdown > :global([data-level='2']:first-child),
  .markdown > :global([data-level='3']:first-child) {
    margin-top: 0;
  }
  .markdown :global(p),
  .markdown :global(ul),
  .markdown :global(ol) {
    margin: 0;
  }
  .markdown :global(ul),
  .markdown :global(ol) {
    padding-left: 22px;
  }
  .markdown :global(li) {
    margin: 2px 0;
  }
  /* in an item, the paragraphs are the item's: room between its blocks, none around them */
  .markdown :global(li > p) {
    margin: 0;
  }
  .markdown :global(li > * + *) {
    margin-top: 6px;
  }
  .markdown :global(pre) {
    margin: 0;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
    overflow-x: auto;
    font-size: 12.5px;
    line-height: 1.5;
  }
  .markdown :global(code) {
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  /* the word that names the language of a block: over its block, close to it */
  .info {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
  .info + :global(pre) {
    margin-top: 2px;
  }
  /* a link in text is `--link`: the blue of the brand is a fill — and the ring of the focus is the app's */
  .markdown :global(a) {
    color: var(--link);
  }
  .markdown :global(a:focus-visible) {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
    border-radius: 3px;
  }
  /* the address of a link, beside it */
  .where {
    color: var(--muted);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .markdown :global(hr) {
    margin: 14px 0;
    border: 0;
    border-top: 1px solid var(--line);
  }
</style>
