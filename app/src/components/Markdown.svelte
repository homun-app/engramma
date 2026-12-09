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
      Styled here, and scoped: the class the page gives lands on the
      root. The elements a block becomes are written with `:global`
      under the root — a heading has the level the source gives it, and
      the stylesheet of a component is not to depend on which. -->

<script lang="ts">
  import { openable, readMarkdown, type Block, type Inline, type Link } from '../lib/markdown';

  interface Props {
    /** The Markdown to draw — read again each time it changes. */
    source: string;
    /** The class the page gives the root. */
    class?: string;
  }

  let { source, class: klass = '' }: Props = $props();

  /** The tokens of the source: the reader is pure, so they are read when the source changes — and only then. */
  const blocks = $derived(readMarkdown(source));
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

{#snippet draw(block: Block, key: string)}
  {#if block.kind === 'heading'}
    <svelte:element this={`h${block.level}`}>{@render inline(block.inline)}</svelte:element>
  {:else if block.kind === 'paragraph'}
    <p>{@render inline(block.inline)}</p>
  {:else if block.kind === 'list'}
    <svelte:element this={block.ordered ? 'ol' : 'ul'}>
      {#each block.items as item, at (at)}
        <li>
          {#each item as inner, depth (depth)}{@render draw(inner, `${key}.${at}.${depth}`)}{/each}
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

<div class="markdown {klass}">{#each blocks as block, at (at)}{@render draw(block, `${at}`)}{/each}</div>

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
  .markdown :global(h1),
  .markdown :global(h2),
  .markdown :global(h3),
  .markdown :global(h4),
  .markdown :global(h5),
  .markdown :global(h6) {
    margin: 18px 0 6px;
    font-size: 14px;
    font-weight: 650;
    line-height: 1.3;
  }
  .markdown :global(h1) {
    font-size: 18px;
  }
  .markdown :global(h2) {
    font-size: 16px;
  }
  .markdown :global(h3) {
    font-size: 14.5px;
  }
  /* a heading that opens the text opens it flush */
  .markdown > :global(h1:first-child),
  .markdown > :global(h2:first-child),
  .markdown > :global(h3:first-child) {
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
