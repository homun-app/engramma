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
  import { motion, stillness, type Motion, type Spots } from '../lib/motion';
  import { drag } from 'd3-drag';
  import { select } from 'd3-selection';
  import { zoom, zoomIdentity, type ZoomBehavior } from 'd3-zoom';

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
  /** The half side of the mark of an island by type: small, the size of a star — its room stays the layout's. */
  const MARK = 6;
  /** The radius of a point of light: from 3.5 to 7 by how much it holds, the centre of a focus a little more. */
  function point(spot: PlacedNode): number {
    const grown = 3.5 + (spot.r - 9) * 0.14;
    return Math.min(spot.node.kind === 'center' ? 9 : 7, Math.max(3.5, grown));
  }

  /** Where the nodes are while the map moves — a drag, the opening —; nothing at rest, when every node is where the layout put it. */
  let spots = $state<Spots | null>(null);
  /** The view the person zoomed and panned to: d3's transform, as the attribute writes it. */
  let world = $state('');
  /** The node under the pointer or in the focus: it and its neighbours are lit, the threads between them in the accent. */
  let lit = $state<string | null>(null);
  /** The group the nodes are drawn in: the drag reads the pointer in its coordinates, the zoom included. */
  let worldGroup: SVGGElement | undefined = $state();
  let moving: Motion | null = null;
  let zoomer: ZoomBehavior<SVGSVGElement, unknown> | null = null;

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

  /** Where a node is drawn: where the motion has it, or its place in the layout. */
  function at(spot: PlacedNode): { x: number; y: number } {
    return spots?.get(spot.node.id) ?? spot;
  }

  /** A thread drawn while the map moves: whole, from one node to the other, wherever they are. */
  function liveLine(link: { from: string; to: string }): { x1: number; y1: number; x2: number; y2: number } | null {
    const a = spots?.get(link.from);
    const b = spots?.get(link.to);
    return a && b ? { x1: a.x, y1: a.y, x2: b.x, y2: b.y } : null;
  }

  /** The node lit and its neighbours: nothing when no node is. */
  const near = $derived.by(() => {
    if (lit === null) return null;
    // a set born and read inside the derivation: nothing watches it change
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const found = new Set([lit]);
    for (const { from, to } of laid.links) {
      if (from === lit) found.add(to);
      if (to === lit) found.add(from);
    }
    return found;
  });

  /** The light of a tag, one of six, chosen by its name: the same tag the same colour on every page. */
  function hue(node: GraphNode): number {
    const island = node.kind === 'island' ? islandOf(node.id) : null;
    const key = island?.kind === 'tag' ? island.key : node.label;
    let hash = 2166136261;
    for (const unit of key.toLowerCase()) hash = Math.imul(hash ^ unit.codePointAt(0)!, 16777619);
    return (Math.abs(hash) % 6) + 1;
  }

  /** The motion of the graph drawn: a new one for every graph, the map opening — unless the person asked for less motion. */
  $effect(() => {
    const placed = laid;
    const live = motion(
      placed.nodes.map(({ node, x, y }) => ({ id: node.id, x, y })),
      placed.links,
      (next) => (spots = next),
      () => (spots = null),
    );
    moving = live;
    if (!stillness()) live.bloom();
    return () => {
      live.stop();
      moving = null;
      spots = null;
    };
  });

  /**
   * The sky as it opens: the points and their names fill it. The layout's
   * box keeps room for shapes as large as an island's — the points are
   * smaller, and a graph of a few nodes would float in the middle of the
   * wash. Never smaller than the layout, at most twice as large.
   */
  const fitted = $derived.by(() => {
    const view = laid.view;
    if (laid.nodes.length < 2) return zoomIdentity;
    let [x1, y1, x2, y2] = [Infinity, Infinity, -Infinity, -Infinity];
    for (const spot of laid.nodes) {
      const reach = spot.square ? MARK : point(spot);
      x1 = Math.min(x1, spot.x - reach, spot.label.x1);
      y1 = Math.min(y1, spot.y - reach, spot.label.y1);
      x2 = Math.max(x2, spot.x + reach, spot.label.x2);
      y2 = Math.max(y2, spot.y + reach, spot.label.y2);
    }
    const margin = 24;
    const k = Math.min(2, Math.max(1, Math.min(view.width / (x2 - x1 + 2 * margin), view.height / (y2 - y1 + 2 * margin))));
    const cx = view.x + view.width / 2;
    const cy = view.y + view.height / 2;
    return zoomIdentity.translate(cx - k * ((x1 + x2) / 2), cy - k * ((y1 + y2) / 2)).scale(k);
  });

  /** The zoom and the pan: a pinch, the wheel with ⌘ or Ctrl, a drag of the sky — never of a node, which the pointer drags itself. A new graph is seen whole again. */
  $effect(() => {
    const view = laid.view;
    if (!svg) return;
    const sky = select(svg);
    const behaviour = zoom<SVGSVGElement, unknown>()
      .extent([
        [view.x, view.y],
        [view.x + view.width, view.y + view.height],
      ])
      .scaleExtent([0.5, 4])
      .filter((event: Event & { button?: number; ctrlKey?: boolean; metaKey?: boolean }) => {
        // the wheel alone scrolls the page, as it does everywhere: the map zooms with a pinch (the browser sends it
        // as a wheel with Control) or with Command or Control held — the way the maps of the web do it
        if (event.type === 'wheel') return event.ctrlKey === true || event.metaKey === true;
        const onNode = event.target instanceof Element && event.target.closest('g.node') !== null;
        return !onNode && !event.button && !event.ctrlKey;
      })
      .on('zoom', (event: { transform: { toString(): string } }) => (world = event.transform.toString()));
    sky.call(behaviour).on('dblclick.zoom', null);
    behaviour.transform(sky, fitted);
    zoomer = behaviour;
    return () => {
      sky.on('.zoom', null);
      zoomer = null;
    };
  });

  /** The drag of a node: held where the pointer is, its neighbours following, home again when it is let go. A drag is no click: d3 keeps the click that ends it from opening the node. */
  $effect(() => {
    void laid;
    if (!svg || !worldGroup) return;
    const group = worldGroup;
    const nodes = select(svg).selectAll<SVGGElement, unknown>('g.node');
    nodes.call(
      drag<SVGGElement, unknown>()
        .container(() => group)
        .subject(function () {
          const spot = laid.nodes.find(({ node }) => node.id === this.dataset.node);
          return spot ? at(spot) : { x: 0, y: 0 };
        })
        .on('start', function (event: { x: number; y: number }) {
          moving?.grab(this.dataset.node!, event.x, event.y);
        })
        .on('drag', function (event: { x: number; y: number }) {
          moving?.drag(this.dataset.node!, event.x, event.y);
        })
        .on('end', function () {
          moving?.release(this.dataset.node!);
        }),
    );
    return () => {
      nodes.on('.drag', null);
    };
  });

  /** The buttons of the zoom: the keyboard's way to what the wheel does. */
  function zoomBy(factor: number | null): void {
    if (!svg || !zoomer) return;
    const sky = select(svg);
    if (factor === null) zoomer.transform(sky, fitted);
    else zoomer.scaleBy(sky, factor);
  }
</script>

<div class="mapbox">
<svg
  class="map"
  class:islands={mode === 'islands'}
  class:lighting={near !== null}
  viewBox="{laid.view.x} {laid.view.y} {laid.view.width} {laid.view.height}"
  role="group"
  aria-label={label}
  bind:this={svg}
>
  <defs>
    <!-- the light around a node: a star of the sky, never a word — the halo is drawn under the shape, and no text is under an opacity -->
    {#each [0, 1, 2, 3, 4, 5, 6] as tint (tint)}
      <!-- one light per colour: a gradient takes its colour where it is defined, never from the node that uses it -->
      <radialGradient id="{glow}-{tint}" class="tint-{tint}">
        <stop class="glow-in" offset="0" />
        <stop class="glow-out" offset="1" />
      </radialGradient>
    {/each}
  </defs>
  <!-- the sky the zoom and the pan move: everything drawn is in it -->
  <g class="world" transform={world} bind:this={worldGroup}>
    {#each laid.links as link, at (`${link.from}|${link.to}|${at}`)}
      {@const touched = near !== null && (near.has(link.from) && near.has(link.to)) && (link.from === lit || link.to === lit)}
      {@const live = liveLine(link)}
      {#if live}
        <!-- while the map moves: the thread whole, from where one node is to where the other is -->
        <line class="thread" class:faded={link.faded} class:touched {...live} aria-hidden="true" />
      {:else}
        <!-- at rest, the thread as the layout gives it: whole, or in parts around a name that could not move and the count of another bridge -->
        {#each parts(link, link.gaps) as part, n (n)}
          <line
            class="thread"
            class:faded={link.faded}
            class:touched
            x1={part.x1}
            y1={part.y1}
            x2={part.x2}
            y2={part.y2}
            aria-hidden="true"
          />
        {/each}
        {#if link.label}
          <!-- what the link carries, where the layout found no node under it -->
          <text class="shared" class:touched x={link.label.x} y={link.label.y} aria-hidden="true">{link.label.text}</text>
        {/if}
      {/if}
    {/each}
    {#each laid.nodes as spot (spot.node.id)}
      {@const node = spot.node}
      {@const here = at(spot)}
      {#snippet drawn()}
        <title>{named(node)}</title>
        {#if node.kind !== 'more' && !node.faded}
          <!-- an ellipse, never a circle: the circle is the shape of a tag, and a reader of the shape counts circles -->
          <ellipse
            class="halo"
            rx={(spot.square ? MARK : point(spot)) * 4}
            ry={(spot.square ? MARK : point(spot)) * 4}
            fill="url(#{glow}-{spot.square ? 0 : hue(node)})"
            aria-hidden="true"
          />
        {/if}
        {#if spot.square}
          <!-- an island by type: the square of the area of its circle, its corners cut — a frame of its colour, dashed -->
          <!-- the room: what the pointer takes, and the ring of the focus — no ink; the mark inside is small, as the stars are -->
          <rect x={-spot.half} y={-spot.half} width={spot.half * 2} height={spot.half * 2} rx={spot.half * CORNER} />
          <rect class="mark" x={-MARK} y={-MARK} width={MARK * 2} height={MARK * 2} rx="2" aria-hidden="true" />
        {:else}
          <!-- the room of the node: what the pointer takes, the ring of the hover and of the focus -->
          <circle r={spot.r} />
          {#if node.kind !== 'more'}
            <!-- the point of light: small, as a star is — the room around it is its glow -->
            <ellipse class="core" rx={point(spot)} ry={point(spot)} aria-hidden="true" />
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
          class:dim={near !== null && !near.has(node.id)}
          data-type={typed(node)}
          data-hue={hue(node)}
          role="button"
          tabindex={node.id === tabstop?.id ? 0 : -1}
          data-node={node.id}
          aria-label={named(node)}
          transform="translate({here.x} {here.y})"
          onclick={() => open(node)}
          onkeydown={keyed}
          onpointerenter={() => (lit = node.id)}
          onpointerleave={() => (lit = null)}
          onfocus={() => (lit = node.id)}
          onblur={() => (lit = null)}
        >
          {@render drawn()}
        </g>
      {:else}
        <!-- the centre of a focus on an entity, or «+N»: named for a reader, and no button -->
        <g
          class="node {node.kind}"
          class:faded={node.faded}
          class:dim={near !== null && !near.has(node.id)}
          data-type={typed(node)}
          data-hue={hue(node)}
          role="img"
          aria-label={named(node)}
          data-node={node.id}
          transform="translate({here.x} {here.y})"
        >
          {@render drawn()}
        </g>
      {/if}
    {/each}
  </g>
</svg>
  <!-- the zoom for the keyboard: what the wheel and a pinch do -->
  <div class="zoom" role="group" aria-label={t('map.zoom.label')}>
    <button type="button" aria-label={t('map.zoom.in')} title={t('map.zoom.in')} onclick={() => zoomBy(1.4)}>+</button>
    <button type="button" aria-label={t('map.zoom.out')} title={t('map.zoom.out')} onclick={() => zoomBy(1 / 1.4)}>−</button>
    <button type="button" aria-label={t('map.zoom.reset')} title={t('map.zoom.reset')} onclick={() => zoomBy(null)}>⤢</button>
  </div>
</div>

<style>
  .mapbox {
    position: relative;
  }
  .map {
    display: block;
    width: 100%;
    height: auto;
    font-size: 12px;
    user-select: none;
    touch-action: none;
    cursor: grab;
  }
  .map:active {
    cursor: grabbing;
  }

  /* the thread between two nodes: thin, solid while it holds, dashed when it no longer does; in the accent when it touches the node lit */
  .thread {
    stroke: var(--thread);
    stroke-width: 1;
  }
  .thread.faded {
    stroke-dasharray: 4 4;
  }
  .thread.touched {
    stroke: var(--link);
    stroke-width: 1.5;
  }
  /* what a thread carries is said when its node is lit: at rest the sky has no figures on its threads */
  .shared {
    display: none;
    fill: var(--muted);
    font-size: 11px;
    text-anchor: middle;
  }
  .shared.touched {
    display: inline;
  }

  .node {
    cursor: pointer;
    outline: none;
  }
  /* the glow: the light of a star, fading to nothing — under the shape, and
     no part of what a reader or the eye must read */
  .glow-in {
    stop-color: var(--star);
    stop-opacity: 0.32;
  }
  .glow-out {
    stop-color: var(--star);
    stop-opacity: 0;
  }
  .tint-0 stop {
    stop-color: var(--muted);
  }
  .tint-1 stop {
    stop-color: var(--hue-1);
  }
  .tint-2 stop {
    stop-color: var(--hue-2);
  }
  .tint-3 stop {
    stop-color: var(--hue-3);
  }
  .tint-4 stop {
    stop-color: var(--hue-4);
  }
  .tint-5 stop {
    stop-color: var(--hue-5);
  }
  .tint-6 stop {
    stop-color: var(--hue-6);
  }
  .node .halo {
    stroke: none;
    pointer-events: none;
  }
  /* the room of a node: no ink — it takes the pointer, and shows a ring on hover and in the focus */
  .node circle {
    fill: transparent;
    stroke: transparent;
    stroke-width: 1.5;
    pointer-events: all;
  }
  /* the point of light: a tag's own colour, an entity's too; the light of the sky for the rest */
  .node .core {
    fill: var(--star);
    pointer-events: none;
  }
  .node[data-hue='1'] .core {
    fill: var(--hue-1);
  }
  .node[data-hue='2'] .core {
    fill: var(--hue-2);
  }
  .node[data-hue='3'] .core {
    fill: var(--hue-3);
  }
  .node[data-hue='4'] .core {
    fill: var(--hue-4);
  }
  .node[data-hue='5'] .core {
    fill: var(--hue-5);
  }
  .node[data-hue='6'] .core {
    fill: var(--hue-6);
  }
  /* a note is a point of the link's colour; the centre of a focus the accent, ringed */
  .node.note .core {
    fill: var(--link);
  }
  .node.center .core {
    fill: var(--blue);
  }
  .node.center circle {
    stroke: var(--line);
  }

  /* every word of the map is written over a halo of the wash: a thread
     that crosses a name is interrupted around its letters */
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
    font-weight: 500;
  }
  .count {
    fill: var(--muted);
    font-size: 11px;
    text-anchor: middle;
  }
  .node.center .name,
  .node.island .name {
    font-weight: 600;
  }

  /* an island by type: a small square of its colour, dashed, hollow — told from the tags by its shape; its room has no ink */
  .node.island rect {
    fill: transparent;
    stroke: transparent;
    stroke-width: 1.5;
    pointer-events: all;
  }
  .node.island rect.mark {
    fill: var(--wash);
    stroke: var(--muted);
    stroke-width: 1.4;
    stroke-dasharray: 2.5 2;
    pointer-events: none;
  }
  .node.island[data-type='fact'] rect.mark {
    stroke: var(--type-fact-stroke);
  }
  .node.island[data-type='person'] rect.mark {
    stroke: var(--type-person-stroke);
  }
  .node.island[data-type='place'] rect.mark {
    stroke: var(--type-place-stroke);
  }
  .node.island[data-type='project'] rect.mark {
    stroke: var(--type-project-stroke);
  }
  .node.island[data-type='event'] rect.mark {
    stroke: var(--type-event-stroke);
  }
  .node.island[data-type='preference'] rect.mark {
    stroke: var(--type-preference-stroke);
  }
  .node.island[data-type='note'] rect.mark {
    stroke: var(--type-note-stroke);
  }
  .node[role='img'] {
    cursor: default;
  }
  .node.more circle {
    fill: transparent;
    stroke: var(--muted);
    stroke-dasharray: 3 2;
  }
  .node.more .name {
    fill: var(--muted);
  }

  /* what no longer holds: hollow, dashed, its name in the muted ink — never under an opacity, which undoes the contrast */
  .node.faded circle,
  .node.faded rect.mark {
    fill: var(--wash);
    stroke: var(--muted);
    stroke-dasharray: 4 3;
  }
  .node.faded .name {
    fill: var(--muted);
  }

  /* a node lit, and what is not its neighbour: the names that are not the lit one's go quiet — by colour, never by light */
  .lighting .node.dim .name {
    fill: var(--muted);
  }
  .lighting .node.dim .halo {
    display: none;
  }

  /* under the pointer, and in the focus: a ring around the room of the node */
  .node[role='button']:hover circle,
  .node[role='button']:hover rect.mark {
    stroke: var(--link);
    stroke-dasharray: none;
  }
  .node:focus-visible circle,
  .node:focus-visible rect {
    stroke: var(--blue);
    stroke-width: 2.5;
    stroke-dasharray: none;
  }

  /* the zoom for the keyboard: three quiet buttons in a corner of the sky */
  .zoom {
    position: absolute;
    right: 10px;
    top: 10px;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
  }
  .zoom button {
    width: 28px;
    height: 26px;
    border: 0;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 14px;
    cursor: pointer;
  }
  .zoom button + button {
    border-top: 1px solid var(--line);
  }
  .zoom button:hover {
    background: var(--hover);
    color: var(--ink);
  }
  .zoom button:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: -2px;
  }
</style>
