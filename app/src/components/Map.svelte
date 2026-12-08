<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The map of the memory: Svelte's SVG, accessible. A node is a group
      that is a button — a reader reaches it with the keyboard and hears
      its whole name; the pointer, Enter and Space open a note or focus
      what else was asked for. The visible name may be cut to its first
      characters; the whole name is never lost. The positions come from
      `layout` — `d3-force` run to its end, nothing left running — and are
      found again when the graph changes.
      In the mode `islands` it draws the islands it is given, capped; in
      the mode `focus`, the graph the page built. Colours come from the
      theme through classes; a position is an attribute, never a style: the
      CSP of `serve` allows none. The name of anything is hostile: it
      enters as text, and no element is born from it. -->

<script lang="ts">
  import { t, tCount } from '../i18n';
  import { islandsGraph, type Graph, type IslandsOut, type NodeKind } from '../lib/graph';
  import { HEIGHT, layout, WIDTH, type PlacedNode } from '../lib/layout';

  interface Props {
    /** What is drawn: the islands, or the graph the page built. */
    mode: 'islands' | 'focus';
    islands?: IslandsOut | null;
    graph?: Graph | null;
    /** A note was asked for, by its id. */
    onOpen: (id: string) => void;
    /** Anything else was asked for, by its name. */
    onFocus: (entity: string) => void;
  }

  let { mode, islands = null, graph = null, onOpen, onFocus }: Props = $props();

  /** How many characters of a name the eye is given, by what the node is. */
  const SHOWN: Record<NodeKind, number> = { island: 32, center: 24, note: 24, entity: 20, more: 8 };

  /** What is drawn: the islands as a graph, or the graph the page built. */
  const shape = $derived(
    mode === 'islands' ? islandsGraph(islands) : (graph ?? { nodes: [], links: [] }),
  );
  const laid = $derived(layout(shape));
  /** A focus is drawn in rings: a name goes away from the middle, not over it. */
  const rings = $derived(laid.nodes.some(({ node }) => node.depth === 0));

  /**
   * The name as the eye reads it: its first characters and «…» when it is
   * long — counted by characters, so one is never cut inside.
   */
  function shown(node: PlacedNode['node']): string {
    const letters = Array.from(node.label);
    const most = SHOWN[node.kind];
    return letters.length <= most ? node.label : `${letters.slice(0, most - 1).join('')}…`;
  }

  /** The name a reader hears: the whole name — and for «+N», what it says. */
  function named(node: PlacedNode['node']): string {
    return node.kind === 'more' ? t('map.more', { n: node.count ?? 0 }) : node.label;
  }

  /** Where the name sits: inside what is big enough to hold it, else away from the middle. */
  function nameY(spot: PlacedNode): number {
    switch (spot.node.kind) {
      case 'island':
      case 'center':
      case 'more':
        return 4;
      default:
        return !rings || spot.y >= HEIGHT / 2 ? spot.r + 13 : -(spot.r + 5);
    }
  }

  /** Open a note; focus anything else. */
  function open(node: PlacedNode['node']): void {
    if (node.kind === 'note') onOpen(node.id);
    else onFocus(node.id);
  }

  /** Enter and Space are the pointer, to the keyboard. */
  function press(event: KeyboardEvent, node: PlacedNode['node']): void {
    if (event.key !== 'Enter' && event.key !== ' ') return;
    event.preventDefault();
    open(node);
  }
</script>

<svg
  class="map"
  class:islands={mode === 'islands'}
  viewBox="0 0 {WIDTH} {HEIGHT}"
  role="group"
  aria-label={t('map.label')}
>
  {#each laid.links as link, at (`${link.from}|${link.to}|${at}`)}
    <line
      class="thread"
      class:faded={link.faded}
      x1={link.x1}
      y1={link.y1}
      x2={link.x2}
      y2={link.y2}
      aria-hidden="true"
    />
    {#if link.label}
      <text
        class="shared"
        x={(link.x1 + link.x2) / 2}
        y={(link.y1 + link.y2) / 2 - 5}
        aria-hidden="true">{link.label}</text
      >
    {/if}
  {/each}
  {#each laid.nodes as spot (spot.node.id)}
    {@const node = spot.node}
    {#if node.kind === 'more'}
      <!-- «+N» says what it is and leads nowhere: no button -->
      <g class="node more" role="img" aria-label={named(node)} transform="translate({spot.x} {spot.y})">
        <title>{named(node)}</title>
        <circle r={spot.r} />
        <text class="name" y={nameY(spot)}>{node.label}</text>
      </g>
    {:else}
      <g
        class="node {node.kind}"
        class:faded={node.faded}
        role="button"
        tabindex="0"
        aria-label={named(node)}
        transform="translate({spot.x} {spot.y})"
        onclick={() => open(node)}
        onkeydown={(event) => press(event, node)}
      >
        <title>{node.label}</title>
        <circle r={spot.r} />
        <text class="name" y={nameY(spot)}>{shown(node)}</text>
        {#if node.kind === 'island' && node.count !== undefined}
          <text class="count" y={spot.r + 13}>{tCount(node.count, 'map.count')}</text>
        {/if}
      </g>
    {/if}
  {/each}
</svg>

<style>
  .map {
    display: block;
    width: 100%;
    height: auto;
    font-size: 12px;
    user-select: none;
  }

  /* the thread between two nodes: solid while it holds, dashed when it no longer does */
  .thread {
    stroke: var(--thread);
    stroke-width: 1.4;
  }
  .thread.faded {
    stroke-dasharray: 4 4;
  }
  .shared {
    fill: var(--muted);
    font-size: 11px;
    text-anchor: middle;
  }

  .node {
    cursor: pointer;
    outline: none;
  }
  .node circle {
    fill: var(--surface);
    stroke: var(--blue);
    stroke-width: 1.5;
  }
  .name {
    fill: var(--ink);
    text-anchor: middle;
  }
  .count {
    fill: var(--muted);
    font-size: 11px;
    text-anchor: middle;
  }

  /* the centre carries the ink, as the primary button does: a word on the brand's blue is not 4.5:1 in dark */
  .node.center circle {
    fill: var(--ink);
    stroke: var(--ink);
  }
  .node.center .name {
    fill: var(--bg);
    font-weight: 600;
  }
  .node.island circle {
    fill: var(--island);
    stroke: var(--thread);
    stroke-width: 2;
  }
  .node.island .name {
    font-weight: 600;
  }
  .node.note circle {
    fill: var(--island);
    stroke: var(--link);
  }
  .node.more {
    cursor: default;
  }
  .node.more circle {
    fill: var(--surface);
    stroke: var(--muted);
    stroke-dasharray: 3 2;
  }
  .node.more .name {
    fill: var(--muted);
  }

  /* what no longer holds: there to be seen, and read in the list beside */
  .node.faded {
    opacity: 0.5;
  }

  .node:hover circle {
    stroke: var(--blue);
    stroke-width: 2.5;
  }
  .node:focus-visible circle {
    stroke: var(--blue);
    stroke-width: 3;
  }
</style>
