<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The map of the memory: Svelte's SVG, accessible. The map is ONE stop
      of the keyboard: the node that holds the stop is the centre (or the
      first node), the arrow keys move it to the nearest node on that side,
      Home and End to the first and the last, and Enter and Space open or
      focus as a click does — the list beside the map stays the keyboard's
      way to the notes. The group tells a reader what it counts — the
      nodes to open, among all those drawn — and the keys.
      A node that can be operated is a button a reader hears by its whole
      name; the centre of a focus on an entity is no button — it would push
      the very focus it is the centre of — and «+N» leads nowhere. The
      visible name may be cut to its first graphemes, shorter two steps
      out; the whole name is never lost.
      The positions come from `layout` — the forces of `d3-force`, an
      integrator of ours run to its end at once, nothing left running — and
      are found again when the graph changes.
      In the mode `islands` it draws the islands it is given, capped; in
      the mode `focus`, the graph the page built. Colours come from the
      theme through classes; a position is an attribute, never a style: the
      CSP of `serve` allows none. What no longer holds is faded by colour,
      never by light: a text under an opacity loses the contrast it was
      given. The name of anything is hostile: it enters as text, and no
      element is born from it. -->

<script lang="ts">
  import { t, tCount } from '../i18n';
  import { islandsGraph, type Graph, type GraphNode, type IslandsOut, type NodeKind } from '../lib/graph';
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

  /** How many graphemes of a name the eye is given at the first step, by what the node is. */
  const SHOWN: Record<NodeKind, number> = { island: 32, center: 24, note: 24, entity: 20, more: 8 };
  /** Two steps out and further: the first step is the nearest, and the largest. */
  const SHOWN_FAR = 12;

  /** What is drawn: the islands as a graph, or the graph the page built. */
  const shape = $derived(
    mode === 'islands' ? islandsGraph(islands) : (graph ?? { nodes: [], links: [] }),
  );
  const laid = $derived(layout(shape));
  /** The nodes a reader can operate: every one but the centre of an entity, and «+N». */
  const operable = $derived(laid.nodes.filter(({ node }) => operableNode(node)));
  /** The node the arrows last moved to; the stop is its id while it is drawn. */
  let stop = $state<string | undefined>(undefined);
  /** The one stop of the keyboard in the map: the centre when it is a note, else the first — the last the arrows chose, while it is drawn. */
  const tabstop = $derived(
    (operable.find(({ node }) => node.id === stop) ?? operable.find(({ node }) => node.depth === 0) ?? operable[0])
      ?.node,
  );
  /** What the group tells a reader: the nodes to open, among all those drawn — the centre of an entity and «+N» are drawn and lead nowhere. */
  const label = $derived(`${t('map.label')}. ${tCount(operable.length, 'map.hint', { total: laid.nodes.length })}`);

  /** The map itself, bound once it is in the document: the keyboard asks it for a node. */
  let svg: SVGSVGElement | undefined = $state();

  /**
   * A name is cut by graphemes: one is never cut inside — where
   * `Intl.Segmenter` is there. A browser before it (Firefox before 125)
   * has none: the name is cut by code points there, and a grapheme may be
   * cut inside — the lesser evil, the map must not die of a segmenter.
   */
  const segmenter =
    typeof Intl.Segmenter === 'function' ? new Intl.Segmenter(undefined, { granularity: 'grapheme' }) : null;

  function operableNode(node: GraphNode): boolean {
    return node.kind !== 'more' && !(node.depth === 0 && node.kind !== 'note');
  }

  /**
   * The name as the eye reads it: its first graphemes and «…» when it is
   * long — shorter two steps out, where the nodes crowd.
   */
  function shown(node: GraphNode): string {
    const parts = segmenter
      ? [...segmenter.segment(node.label)].map((part) => part.segment)
      : Array.from(node.label);
    const most = (node.depth ?? 0) >= 2 ? Math.min(SHOWN[node.kind], SHOWN_FAR) : SHOWN[node.kind];
    return parts.length <= most ? node.label : `${parts.slice(0, most - 1).join('')}…`;
  }

  /** The name a reader hears: the whole name — and for «+N», what it counts and how many. */
  function named(node: GraphNode): string {
    if (node.kind !== 'more') return node.label;
    return tCount(node.count ?? 0, node.what === 'tags' ? 'map.tags' : 'map.more');
  }

  /** Where the name sits: inside what is big enough to hold it — the centre of an entity, an island, «+N» —, else away from the middle. */
  function nameY(spot: PlacedNode): number {
    const inside =
      spot.node.kind === 'island' ||
      spot.node.kind === 'more' ||
      (spot.node.depth === 0 && spot.node.kind !== 'note');
    if (inside) return 4;
    return spot.y >= HEIGHT / 2 ? spot.r + 13 : -(spot.r + 5);
  }

  /** Open a note; focus anything else. */
  function open(node: GraphNode): void {
    if (node.kind === 'note') onOpen(node.id);
    else onFocus(node.id);
  }

  /** The group of a node in the document, found by what it is — its name may be anything. */
  function groupOf(id: string): SVGGElement | null {
    return [...(svg?.querySelectorAll<SVGGElement>('g.node') ?? [])].find((group) => group.dataset.node === id) ?? null;
  }

  /** Move the stop to a node, and the focus with it. */
  function moveTo(node: GraphNode | undefined): void {
    if (!node) return;
    stop = node.id;
    groupOf(node.id)?.focus();
  }

  /** The nearest node to operate in a direction: the smallest distance among the ones on that side. */
  function towards(from: PlacedNode, dx: -1 | 0 | 1, dy: -1 | 0 | 1): GraphNode | undefined {
    let best: PlacedNode | undefined;
    let nearest = Infinity;
    for (const other of operable) {
      if (other === from) continue;
      const ox = other.x - from.x;
      const oy = other.y - from.y;
      const onThatSide = (dx === 0 || Math.sign(ox) === dx) && (dy === 0 || Math.sign(oy) === dy);
      if (!onThatSide) continue;
      const distance = Math.hypot(ox, oy);
      if (distance < nearest) {
        nearest = distance;
        best = other;
      }
    }
    return best?.node;
  }

  const ARROWS: Record<string, [-1 | 0 | 1, -1 | 0 | 1]> = {
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
    ArrowUp: [0, -1],
    ArrowDown: [0, 1],
  };

  /** The keyboard on the map: the arrows, Home and End, Enter and Space. */
  function keyed(event: KeyboardEvent & { currentTarget: SVGGElement }): void {
    // the handler is on the group: the group is where the key was pressed, whoever the target
    const pressed = event.currentTarget.dataset.node;
    const here = laid.nodes.find(({ node }) => node.id === pressed);
    if (!here) return;
    const arrow = ARROWS[event.key];
    if (arrow) {
      event.preventDefault();
      moveTo(towards(here, ...arrow));
    } else if (event.key === 'Home' || event.key === 'End') {
      event.preventDefault();
      moveTo(operable[event.key === 'Home' ? 0 : operable.length - 1]?.node);
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      open(here.node);
    }
  }
</script>

<svg
  class="map"
  class:islands={mode === 'islands'}
  viewBox="0 0 {WIDTH} {HEIGHT}"
  role="group"
  aria-label={label}
  bind:this={svg}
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
    {#if operableNode(node)}
      <g
        class="node {node.kind}"
        class:faded={node.faded}
        role="button"
        tabindex={node.id === tabstop?.id ? 0 : -1}
        data-node={node.id}
        aria-label={named(node)}
        transform="translate({spot.x} {spot.y})"
        onclick={() => open(node)}
        onkeydown={keyed}
      >
        <title>{node.label}</title>
        <circle r={spot.r} />
        <text class="name" y={nameY(spot)}>{shown(node)}</text>
        {#if node.kind === 'island' && node.count !== undefined}
          <text class="count" y={spot.r + 13}>{tCount(node.count, 'map.count')}</text>
        {/if}
      </g>
    {:else}
      <!-- the centre of a focus on an entity, or «+N»: named for a reader, and no button -->
      <g class="node {node.kind}" class:faded={node.faded} role="img" aria-label={named(node)} data-node={node.id} transform="translate({spot.x} {spot.y})">
        <title>{named(node)}</title>
        <circle r={spot.r} />
        <text class="name" y={nameY(spot)}>{node.kind === 'more' ? node.label : shown(node)}</text>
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
  .node[role='img'] {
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

  /* what no longer holds: hollow, dashed, its name in the muted ink — 4.58:1 on the wash in
     light and 7.47:1 in dark — never under an opacity, which undoes the contrast */
  .node.faded circle {
    fill: var(--wash);
    stroke-dasharray: 4 3;
  }
  .node.faded .name {
    fill: var(--muted);
  }

  .node[role='button']:hover circle {
    stroke: var(--blue);
    stroke-width: 2.5;
  }
  .node:focus-visible circle {
    stroke: var(--blue);
    stroke-width: 3;
  }
</style>
