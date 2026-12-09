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
       integrator of ours run to its end at once, nothing left running —
       and are found again when the graph changes, and when the language
       does: an island by TYPE says the name of its type in the language in
       use. The view is the layout's too: the smallest box of the page's
       ratio around what is drawn and a margin — the drawing fills its
       frame, whatever the graph.
       In the mode `islands` it draws the islands it is given, capped; in
       the mode `focus`, the graph the page built. An island by type is a
       rounded square, by tag a circle — told apart by shape, never by
       colour alone — and each type has its colour from the theme, by a
       class: `data-type` carries the key of a type the app knows, and
       nothing else.
       Every name is OUTSIDE its shape, never inside it: a name of thirty
       graphemes cannot fit a circle of twenty-six units, and the layout
       keeps the room the name takes — no name sits on a circle, or on
       another, while the box has room; past its cap, what could not be
       parted stays (`lib/layout`). The name is under its shape, or the
       layout moved it from a thread that crossed it — above the shape, or
       beside it (`nameX`, `nameY`). And no thread is drawn through a
       name: one that crosses a label which could not move is cut around
       it, and the page draws the parts it is given (`parts`). Nor through
       the count a bridge carries: the threads of the other bridges are cut
       at its box, and its own is not — the count sits on it. The halo of
       the wash stays under every word, for a thread that only comes
       close.
       Colours come from the theme through classes; a position is
       an attribute, never a style: the CSP of `serve` allows none. What no
       longer holds is faded by colour, never by light: a text under an
       opacity loses the contrast it was given. The name of anything is
       hostile: it enters as text, and no element is born from it. -->

<script lang="ts">
  import { t, tCount, typeGroup, TYPES } from '../i18n';
  import { islandOf, islandsGraph, type Graph, type GraphNode, type IslandsOut } from '../lib/graph';
  import { CORNER, layout, parts, type PlacedNode } from '../lib/layout';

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

  /** The id of the glow of this map: two maps on a page never share one. */
  const uid = $props.id();
  const glow = `glow-${uid}`;

  /**
   * The graph as the page words it: an island by type is named by its
   * type in the language in use — `typeGroup`, a group's name whatever
   * it holds (the rule is `i18n`'s) —, and an island carries its count
   * as the line under its name. Nothing else changes: the layout
   * measures these very strings, so the room a name takes is the room
   * it has.
   */
  const shape = $derived.by<Graph>(() => {
    const built = mode === 'islands' ? islandsGraph(islands) : (graph ?? { nodes: [], links: [] });
    return {
      nodes: built.nodes.map((node) => {
        const island = node.kind === 'island' ? islandOf(node.id) : null;
        const count = node.count === undefined ? {} : { caption: tCount(node.count, 'map.count') };
        return island?.kind === 'type'
          ? { ...node, label: typeGroup(island.key), ...count }
          : { ...node, ...count };
      }),
      links: built.links,
    };
  });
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

  function operableNode(node: GraphNode): boolean {
    return node.kind !== 'more' && !(node.depth === 0 && node.kind !== 'note');
  }

  /** The key of a type the app knows: the one `data-type` may carry, the one the theme has a colour for. A type the app does not know is drawn as the first island, and named as it came. */
  function typed(node: GraphNode): string | undefined {
    const island = node.kind === 'island' ? islandOf(node.id) : null;
    return island?.kind === 'type' && (TYPES as readonly string[]).includes(island.key) ? island.key : undefined;
  }

  /** The name a reader hears: the whole name — and for «+N», what it counts and how many. */
  function named(node: GraphNode): string {
    if (node.kind !== 'more') return node.label;
    return tCount(node.count ?? 0, node.what === 'tags' ? 'map.tags' : 'map.more');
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
  viewBox="{laid.view.x} {laid.view.y} {laid.view.width} {laid.view.height}"
  role="group"
  aria-label={label}
  bind:this={svg}
>
  <defs>
    <!-- the light around a node: a star of the sky, never a word — the halo is drawn under the shape, and no text is under an opacity -->
    <radialGradient id={glow}>
      <stop class="glow-in" offset="0" />
      <stop class="glow-out" offset="1" />
    </radialGradient>
  </defs>
  {#each laid.links as link, at (`${link.from}|${link.to}|${at}`)}
    <!-- the thread as the layout gives it: whole, or in parts around a name that could not move and the count of another bridge -->
    {#each parts(link, link.gaps) as part, n (n)}
      <line
        class="thread"
        class:faded={link.faded}
        x1={part.x1}
        y1={part.y1}
        x2={part.x2}
        y2={part.y2}
        aria-hidden="true"
      />
    {/each}
    {#if link.label}
      <!-- what the link carries, where the layout found no node under it -->
      <text class="shared" x={link.label.x} y={link.label.y} aria-hidden="true">{link.label.text}</text>
    {/if}
  {/each}
  {#each laid.nodes as spot (spot.node.id)}
    {@const node = spot.node}
    {#snippet drawn()}
      <title>{named(node)}</title>
      {#if node.kind !== 'more' && !node.faded}
        <!-- an ellipse, never a circle: the circle is the shape of a tag, and a reader of the shape counts circles -->
        <ellipse
          class="halo"
          rx={(spot.square ? spot.half : spot.r) * 2.4}
          ry={(spot.square ? spot.half : spot.r) * 2.4}
          fill="url(#{glow})"
          aria-hidden="true"
        />
      {/if}
      {#if spot.square}
        <!-- an island by type: the square of the area of its circle, its corners cut -->
        <rect x={-spot.half} y={-spot.half} width={spot.half * 2} height={spot.half * 2} rx={spot.half * CORNER} />
      {:else}
        <circle r={spot.r} />
        {#if node.kind === 'island' && !node.faded}
          <!-- the star at the heart of a tag: a point of light in its disc -->
          <ellipse class="core" rx={Math.max(3, spot.r * 0.3)} ry={Math.max(3, spot.r * 0.3)} aria-hidden="true" />
        {/if}
      {/if}
      <!-- the name outside its shape — under it, or moved from a thread: above it, beside it —; the count of an island under the name -->
      <text class="name" x={spot.nameX} y={spot.nameY}>{spot.name}</text>
      {#if spot.caption !== undefined}
        <text class="count" x={spot.nameX} y={spot.countY}>{spot.caption}</text>
      {/if}
    {/snippet}
    {#if operableNode(node)}
      <g
        class="node {node.kind}"
        class:faded={node.faded}
        data-type={typed(node)}
        role="button"
        tabindex={node.id === tabstop?.id ? 0 : -1}
        data-node={node.id}
        aria-label={named(node)}
        transform="translate({spot.x} {spot.y})"
        onclick={() => open(node)}
        onkeydown={keyed}
      >
        {@render drawn()}
      </g>
    {:else}
      <!-- the centre of a focus on an entity, or «+N»: named for a reader, and no button -->
      <g
        class="node {node.kind}"
        class:faded={node.faded}
        data-type={typed(node)}
        role="img"
        aria-label={named(node)}
        data-node={node.id}
        transform="translate({spot.x} {spot.y})"
      >
        {@render drawn()}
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
    stroke-width: 1;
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
  /* the glow: the light of a star, fading to nothing — under the shape, and
     no part of what a reader or the eye must read */
  .glow-in {
    stop-color: var(--star);
    stop-opacity: 0.16;
  }
  .glow-out {
    stop-color: var(--star);
    stop-opacity: 0;
  }
  .node .halo {
    stroke: none;
    pointer-events: none;
  }
  .node circle,
  .node rect {
    fill: var(--surface);
    stroke: var(--blue);
    stroke-width: 1.5;
  }
  /* every word of the map is written over a halo of the wash: a thread
     that crosses a name is interrupted around its letters — the eye saw
     «lavoro» and «Milano» cut through — and a bridge's count stands out
     of its own thread */
  .name,
  .count,
  .shared {
    paint-order: stroke fill;
    stroke: var(--wash);
    stroke-width: 2.5px;
    stroke-linejoin: round;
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

  /* the centre carries the ink, as the primary button does: its name is under it, in the ink of the page */
  .node.center circle {
    fill: var(--blue);
    stroke: var(--star);
  }
  .node.center .name {
    font-weight: 600;
  }
  /* an island by tag: a star in its disc — a tag is a name the person
     gave, of no type. The disc is the tint of the sky, its rim the
     thread's colour (seen on the wash), and the star at its heart the
     light of the theme */
  .node.island circle,
  .node.island rect {
    fill: var(--island);
    stroke: var(--thread);
    stroke-width: 1;
  }
  .node .core {
    fill: var(--star);
    pointer-events: none;
  }
  .node.island .name {
    font-weight: 600;
  }
  /* an island by type: its colour, a fill and a stroke, from the theme — told from the tags by its shape too */
  .node.island[data-type='fact'] rect {
    fill: var(--type-fact);
    stroke: var(--type-fact-stroke);
  }
  .node.island[data-type='person'] rect {
    fill: var(--type-person);
    stroke: var(--type-person-stroke);
  }
  .node.island[data-type='place'] rect {
    fill: var(--type-place);
    stroke: var(--type-place-stroke);
  }
  .node.island[data-type='project'] rect {
    fill: var(--type-project);
    stroke: var(--type-project-stroke);
  }
  .node.island[data-type='event'] rect {
    fill: var(--type-event);
    stroke: var(--type-event-stroke);
  }
  .node.island[data-type='preference'] rect {
    fill: var(--type-preference);
    stroke: var(--type-preference-stroke);
  }
  .node.island[data-type='note'] rect {
    fill: var(--type-note);
    stroke: var(--type-note-stroke);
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
  .node.faded circle,
  .node.faded rect {
    fill: var(--wash);
    stroke-dasharray: 4 3;
  }
  .node.faded .name {
    fill: var(--muted);
  }

  /* under the pointer, and in the focus: the ink, that no colour of a type is — 16.2:1 on the wash in light, 13.9:1 in dark */
  .node[role='button']:hover circle,
  .node[role='button']:hover rect {
    stroke: var(--link);
    stroke-width: 3;
  }
  .node:focus-visible circle,
  .node:focus-visible rect {
    stroke: var(--blue);
    stroke-width: 3.5;
  }
</style>
