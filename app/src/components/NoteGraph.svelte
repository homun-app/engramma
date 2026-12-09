<!--
  SPDX-License-Identifier: Apache-2.0

  The map of the notes, the way Obsidian draws a vault: every note a point,
  every tag a larger point its notes hang from (`lib/notegraph.ts`). It is
  drawn on a canvas — a few hundred points move at every step of the
  physics, and a canvas paints them in one pass where an SVG would move as
  many elements — and d3-force keeps it alive: a point dragged pulls its
  neighbours, and the graph settles again.

  The canvas is no text for a reader: the box around it is the way in. It
  takes the focus, the arrows move from point to point — the largest
  first —, Enter opens the one reached, and a live line says where the
  focus is. The point reached is lit on the canvas, as under the pointer.

  The wheel alone scrolls the page, as everywhere: the map zooms with a
  pinch, or with ⌘ or Ctrl held — and says so, a moment, when the wheel
  is turned without. Less motion asked: the graph is laid in one go, and
  shown still.
-->
<script lang="ts">
  import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY, type Simulation, type SimulationNodeDatum } from 'd3-force';
  import { drag } from 'd3-drag';
  import { select } from 'd3-selection';
  import { zoom, zoomIdentity, type ZoomBehavior, type ZoomTransform } from 'd3-zoom';
  import { onDestroy } from 'svelte';
  import type { components } from '../api/schema';
  import { t, tCount } from '../i18n';
  import { stillness } from '../lib/motion';
  import { nameAlpha, noteGraph, pointAt, radiusOf, type GraphPoint } from '../lib/notegraph';

  type NoteOut = components['schemas']['NoteOut'];
  type Body = GraphPoint & SimulationNodeDatum;
  type Tie = { source: Body; target: Body; corrects?: boolean };

  interface Props {
    notes: readonly NoteOut[];
    /** A note opened: its page. */
    onOpenNote: (id: string) => void;
    /** A tag opened: its island, in the Search. */
    onOpenTag: (tag: string) => void;
  }

  let { notes, onOpenNote, onOpenTag }: Props = $props();

  const graph = $derived(noteGraph(notes));
  /** The order of the keyboard: the largest points first, then by name. */
  const order = $derived(
    [...graph.points].sort((a, b) => b.degree - a.degree || a.name.localeCompare(b.name)).map((point) => point.id),
  );
  const tagCount = $derived(graph.points.filter((point) => point.kind === 'tag').length);
  const help = $derived(
    t('graph.help', {
      notes: tCount(graph.points.length - tagCount, 'graph.notes'),
      tags: tCount(tagCount, 'graph.tags'),
    }),
  );

  let box = $state<HTMLDivElement>();
  let canvas = $state<HTMLCanvasElement>();
  /** Where the colours of the theme are resolved: never seen. */
  let probe = $state<HTMLSpanElement>();
  /** The point under the pointer, and the one the keyboard reached. */
  let hover = $state<Body | null>(null);
  let reached = $state<string | null>(null);
  /** The line the live region says. */
  let said = $state('');
  /** The hint of the wheel, shown a moment. */
  let hinted = $state(false);

  let bodies: Body[] = [];
  let ties: Tie[] = [];
  let simulation: Simulation<Body, undefined> | null = null;
  let view: ZoomTransform = zoomIdentity;
  let zoomer: ZoomBehavior<HTMLCanvasElement, unknown> | null = null;
  /** Whether the person moved the view: the graph is fitted once it settles, unless they did. */
  let moved = false;
  let width = 0;
  let height = 0;
  let frame = 0;
  let hintTimer: ReturnType<typeof setTimeout> | undefined;

  /** The colours of the page, read from the theme: light or dark, as the page is. */
  let ink: Record<string, string> = {};
  function readInk(): void {
    if (!canvas) return;
    // a token of the theme is a `light-dark()`, which a canvas does not read: the browser resolves it on a probe, to the colour of the scheme in use
    if (!probe) return;
    const swatch = probe;
    const read = (name: string): string => {
      swatch.style.color = `var(${name})`;
      return getComputedStyle(swatch).color || '#888';
    };
    ink = {
      ink: read('--ink'),
      muted: read('--muted'),
      wash: read('--wash'),
      thread: read('--thread'),
      link: read('--link'),
      blue: read('--blue'),
      ...Object.fromEntries([1, 2, 3, 4, 5, 6].map((n) => [`hue${n}`, read(`--hue-${n}`)])),
    };
  }
  const colourOf = (point: GraphPoint): string => (point.hue === 0 ? ink.muted! : ink[`hue${point.hue}`]!);

  /** Whose name and light a point has: itself lit, a neighbour of the one lit, another, or none lit. */
  function litOf(point: Body): 'self' | 'near' | 'other' | 'none' {
    const lit = hover ?? bodies.find((body) => body.id === reached) ?? null;
    if (lit === null) return 'none';
    if (lit === point) return 'self';
    return graph.near.get(lit.id)?.has(point.id) ? 'near' : 'other';
  }

  function draw(): void {
    frame = 0;
    const context = canvas?.getContext('2d');
    if (!context || width === 0) return;
    const ratio = window.devicePixelRatio || 1;
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.clearRect(0, 0, width, height);
    const lit = hover ?? bodies.find((body) => body.id === reached) ?? null;
    const k = view.k;

    context.save();
    context.translate(view.x, view.y);
    context.scale(k, k);
    // the threads: faint; those of the point lit in the colour of the links, the others almost gone
    for (const tie of ties) {
      const touched = lit !== null && (tie.source === lit || tie.target === lit);
      context.globalAlpha = touched ? 0.9 : lit ? 0.08 : 0.45;
      context.strokeStyle = touched ? ink.link! : ink.thread!;
      context.lineWidth = (touched ? 1.4 : 0.8) / k;
      context.setLineDash(tie.corrects ? [4 / k, 3 / k] : []);
      context.beginPath();
      context.moveTo(tie.source.x ?? 0, tie.source.y ?? 0);
      context.lineTo(tie.target.x ?? 0, tie.target.y ?? 0);
      context.stroke();
    }
    context.setLineDash([]);
    // the points: the lit one glows
    for (const body of bodies) {
      const state = litOf(body);
      const r = radiusOf(body);
      context.globalAlpha = state === 'other' ? 0.14 : 1;
      context.fillStyle = body.faded ? ink.wash! : colourOf(body);
      context.strokeStyle = body.faded ? ink.muted! : ink.wash!;
      if (state === 'self') {
        context.shadowColor = colourOf(body);
        context.shadowBlur = 16;
      }
      context.beginPath();
      context.arc(body.x ?? 0, body.y ?? 0, r, 0, Math.PI * 2);
      context.fill();
      context.shadowBlur = 0;
      context.lineWidth = (body.faded ? 1.2 : 1) / k;
      if (body.faded) context.setLineDash([2 / k, 2 / k]);
      context.stroke();
      context.setLineDash([]);
      if (body.id === reached) {
        // the focus of the keyboard: a ring in the accent
        context.globalAlpha = 1;
        context.strokeStyle = ink.blue!;
        context.lineWidth = 2 / k;
        context.beginPath();
        context.arc(body.x ?? 0, body.y ?? 0, r + 3.5 / k, 0, Math.PI * 2);
        context.stroke();
      }
    }
    context.restore();

    // the names: of the screen's size, whatever the zoom — they show as the graph comes near
    context.font = `500 11.5px ${getComputedStyle(canvas!).fontFamily}`;
    context.textAlign = 'center';
    context.textBaseline = 'top';
    context.lineJoin = 'round';
    for (const body of bodies) {
      const alpha = nameAlpha(body.kind, k, litOf(body));
      if (alpha <= 0.02) continue;
      const x = view.x + (body.x ?? 0) * k;
      const y = view.y + ((body.y ?? 0) + radiusOf(body)) * k + 4;
      if (x < -120 || x > width + 120 || y < -20 || y > height + 20) continue;
      const name = body.name.length > 30 ? `${body.name.slice(0, 29)}…` : body.name;
      context.globalAlpha = alpha;
      context.lineWidth = 3;
      context.strokeStyle = ink.wash!;
      context.strokeText(name, x, y);
      context.fillStyle = body.kind === 'tag' ? colourOf(body) : body.faded ? ink.muted! : ink.ink!;
      context.fillText(name, x, y);
    }
    context.globalAlpha = 1;
  }

  /** A drawing on the next frame: many changes, one painting. */
  function paint(): void {
    if (frame === 0) frame = requestAnimationFrame(draw);
  }

  /** The view that shows every point: the box of the graph, a margin around it, never larger than twice. */
  function fitted(): ZoomTransform {
    if (bodies.length === 0 || width === 0) return zoomIdentity.translate(width / 2, height / 2);
    let [x1, y1, x2, y2] = [Infinity, Infinity, -Infinity, -Infinity];
    for (const body of bodies) {
      const r = radiusOf(body);
      x1 = Math.min(x1, (body.x ?? 0) - r);
      x2 = Math.max(x2, (body.x ?? 0) + r);
      y1 = Math.min(y1, (body.y ?? 0) - r);
      y2 = Math.max(y2, (body.y ?? 0) + r + 18);
    }
    const k = Math.max(0.2, Math.min(2, Math.min((width - 80) / Math.max(1, x2 - x1), (height - 60) / Math.max(1, y2 - y1))));
    return zoomIdentity.translate(width / 2 - k * ((x1 + x2) / 2), height / 2 - k * ((y1 + y2) / 2)).scale(k);
  }

  function goTo(transform: ZoomTransform): void {
    if (canvas && zoomer) select(canvas).call(zoomer.transform, transform);
  }

  /** From the screen to the sky. */
  function sky(x: number, y: number): [number, number] {
    return [(x - view.x) / view.k, (y - view.y) / view.k];
  }

  function bodyAt(x: number, y: number): Body | null {
    const [sx, sy] = sky(x, y);
    return pointAt(bodies, sx, sy, view.k);
  }

  function open(body: Body): void {
    if (body.kind === 'tag') onOpenTag(body.tag!);
    else onOpenNote(body.id);
  }

  // a new graph: new bodies — those already drawn keep their place —, and the physics again
  $effect(() => {
    const now = graph;
    const kept = new Map(bodies.map((body) => [body.id, body]));
    bodies = now.points.map((point) => {
      const old = kept.get(point.id);
      // born near the middle: the graph opens as a flower does
      const seed = old ?? { x: (hashOf(point.id) % 60) - 30, y: (hashOf(`${point.id}·`) % 60) - 30 };
      return { ...point, x: seed.x, y: seed.y } as Body;
    });
    const byId = new Map(bodies.map((body) => [body.id, body]));
    ties = now.threads.map((thread) => ({ ...thread, source: byId.get(thread.source)!, target: byId.get(thread.target)! }));
    simulation?.stop();
    const crowd = bodies.length;
    simulation = forceSimulation<Body>(bodies)
      .velocityDecay(0.38)
      .force('charge', forceManyBody<Body>().strength(crowd > 150 ? -60 : -90).distanceMax(420))
      .force('link', forceLink<Body, Tie>(ties).distance(42).strength(0.5))
      .force('x', forceX<Body>(0).strength(0.06))
      .force('y', forceY<Body>(0).strength(0.06))
      .force('collide', forceCollide<Body>((body) => radiusOf(body) + 2))
      // until the person moves the view, it follows the graph as it opens: the whole of it, always in sight
      .on('tick', () => (moved ? paint() : goTo(fitted())));
    if (stillness()) {
      simulation.stop();
      simulation.tick(300);
      goTo(fitted());
      paint();
    }
    return () => simulation?.stop();
  });

  /** A small stable number for a name: where a point is born. */
  function hashOf(id: string): number {
    let hash = 2166136261;
    for (const unit of id) hash = Math.imul(hash ^ unit.codePointAt(0)!, 16777619);
    return Math.abs(hash);
  }

  // the size of the canvas follows its box; the colours follow the scheme
  $effect(() => {
    if (!box || !canvas || !probe) return;
    const surface = canvas;
    readInk();
    const resized = (): void => {
      width = box!.clientWidth;
      height = box!.clientHeight;
      const ratio = window.devicePixelRatio || 1;
      surface.width = Math.round(width * ratio);
      surface.height = Math.round(height * ratio);
      if (!moved) goTo(fitted());
      paint();
    };
    resized();
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(resized);
    observer?.observe(box);
    const scheme = window.matchMedia?.('(prefers-color-scheme: dark)');
    const recolour = (): void => {
      readInk();
      paint();
    };
    scheme?.addEventListener?.('change', recolour);
    return () => {
      observer?.disconnect();
      scheme?.removeEventListener?.('change', recolour);
    };
  });

  // the zoom, the pan, and the drag of a point
  $effect(() => {
    if (!canvas) return;
    const surface = select(canvas);
    const behaviour = zoom<HTMLCanvasElement, unknown>()
      .scaleExtent([0.2, 6])
      .filter((event: Event & { button?: number; ctrlKey?: boolean; metaKey?: boolean }) => {
        if (event.type === 'wheel') {
          const zooming = event.ctrlKey === true || event.metaKey === true;
          if (!zooming) hint();
          return zooming;
        }
        return !event.button && !(event.type === 'dblclick');
      })
      .on('zoom', (event: { transform: ZoomTransform; sourceEvent: Event | null }) => {
        view = event.transform;
        if (event.sourceEvent) moved = true;
        paint();
      });
    surface
      .call(
        drag<HTMLCanvasElement, unknown>()
          .subject((event: { x: number; y: number }) => {
            const body = bodyAt(event.x, event.y);
            return body ? { body, x: event.x, y: event.y } : null;
          })
          .on('start', (event: { subject: { body: Body } }) => {
            simulation?.alphaTarget(0.3).restart();
            event.subject.body.fx = event.subject.body.x ?? null;
            event.subject.body.fy = event.subject.body.y ?? null;
          })
          .on('drag', (event: { x: number; y: number; subject: { body: Body } }) => {
            const [x, y] = sky(event.x, event.y);
            event.subject.body.fx = x;
            event.subject.body.fy = y;
            if (stillness()) {
              event.subject.body.x = x;
              event.subject.body.y = y;
              paint();
            }
          })
          .on('end', (event: { subject: { body: Body } }) => {
            simulation?.alphaTarget(0);
            if (stillness()) simulation?.stop();
            event.subject.body.fx = null;
            event.subject.body.fy = null;
          }),
      )
      .call(behaviour)
      .on('dblclick.zoom', null);
    zoomer = behaviour;
    if (!moved) goTo(fitted());
    return () => {
      surface.on('.zoom', null).on('.drag', null);
      zoomer = null;
    };
  });

  function hint(): void {
    hinted = true;
    clearTimeout(hintTimer);
    hintTimer = setTimeout(() => (hinted = false), 1400);
  }

  function zoomBy(factor: number | null): void {
    if (!canvas || !zoomer) return;
    if (factor === null) {
      moved = false;
      goTo(fitted());
    } else {
      select(canvas).call(zoomer.scaleBy, factor);
    }
  }

  function pointed(event: PointerEvent): void {
    const body = bodyAt(event.offsetX, event.offsetY);
    if (body !== hover) {
      hover = body;
      paint();
    }
  }

  function clicked(event: MouseEvent): void {
    const body = bodyAt(event.offsetX, event.offsetY);
    if (body) open(body);
  }

  /** The point reached by the keyboard, said, and brought into view. */
  function reach(id: string): void {
    reached = id;
    const body = bodies.find((one) => one.id === id);
    if (!body) return;
    const threads = tCount(body.degree, 'graph.threads');
    said = t(body.kind === 'tag' ? 'graph.point.tag' : 'graph.point.note', { name: body.name, threads });
    const x = view.x + (body.x ?? 0) * view.k;
    const y = view.y + (body.y ?? 0) * view.k;
    if ((x < 40 || x > width - 40 || y < 40 || y > height - 40) && zoomer && canvas) {
      moved = true;
      select(canvas).call(zoomer.translateTo, body.x ?? 0, body.y ?? 0);
    }
    paint();
  }

  function keyed(event: KeyboardEvent): void {
    if (order.length === 0) return;
    const at = reached === null ? -1 : order.indexOf(reached);
    const step = (by: number): string => order[(Math.max(at, by > 0 ? -1 : 0) + by + order.length) % order.length]!;
    switch (event.key) {
      case 'ArrowRight':
      case 'ArrowDown':
        reach(step(1));
        break;
      case 'ArrowLeft':
      case 'ArrowUp':
        reach(step(-1));
        break;
      case 'Home':
        reach(order[0]!);
        break;
      case 'End':
        reach(order[order.length - 1]!);
        break;
      case 'Enter':
      case ' ': {
        const body = bodies.find((one) => one.id === reached);
        if (!body) return;
        open(body);
        break;
      }
      case 'Escape':
        if (reached === null) return;
        reached = null;
        said = '';
        paint();
        break;
      case '+':
      case '=':
        zoomBy(1.4);
        break;
      case '-':
        zoomBy(1 / 1.4);
        break;
      case '0':
        zoomBy(null);
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  onDestroy(() => {
    simulation?.stop();
    if (frame !== 0) cancelAnimationFrame(frame);
    clearTimeout(hintTimer);
  });
</script>

<div class="graph">
  <!-- the way in for a reader and the keyboard: the canvas is only paint. An application: its keys are its own, and a reader hands them to it -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="sky"
    role="application"
    aria-label="{t('graph.label')}. {help}"
    tabindex="0"
    bind:this={box}
    onkeydown={keyed}
    onblur={() => {
      reached = null;
      paint();
    }}
  >
    <canvas
      bind:this={canvas}
      class:over={hover !== null}
      aria-hidden="true"
      onpointermove={pointed}
      onpointerleave={() => {
        hover = null;
        paint();
      }}
      onclick={clicked}
    ></canvas>
    <p class="hint" class:on={hinted} aria-hidden="true">{t('graph.wheel')}</p>
    <span class="probe" hidden bind:this={probe}></span>
  </div>
  <p class="sr-only" aria-live="polite">{said}</p>
  <div class="zoom" role="group" aria-label={t('map.zoom.label')}>
    <button type="button" aria-label={t('map.zoom.in')} title={t('map.zoom.in')} onclick={() => zoomBy(1.4)}>+</button>
    <button type="button" aria-label={t('map.zoom.out')} title={t('map.zoom.out')} onclick={() => zoomBy(1 / 1.4)}>−</button>
    <button type="button" aria-label={t('map.zoom.reset')} title={t('map.zoom.reset')} onclick={() => zoomBy(null)}>⤢</button>
  </div>
</div>

<style>
  .graph {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 420px;
  }
  .sky {
    position: absolute;
    inset: 0;
    border-radius: var(--radius-lg);
    overflow: hidden;
  }
  .sky:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: -2px;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    cursor: grab;
    touch-action: none;
  }
  canvas:active {
    cursor: grabbing;
  }
  canvas.over {
    cursor: pointer;
  }
  /* the hint of the wheel: a moment in the middle of the sky, then gone */
  .hint {
    position: absolute;
    left: 50%;
    top: 50%;
    translate: -50% -50%;
    margin: 0;
    padding: 8px 14px;
    border-radius: var(--radius);
    background: var(--surface);
    border: 1px solid var(--line);
    color: var(--ink);
    font-size: 12.5px;
    opacity: 0;
    transition: opacity 0.2s;
    pointer-events: none;
  }
  .hint.on {
    opacity: 1;
  }
  @media (prefers-reduced-motion: reduce) {
    .hint {
      transition: none;
    }
  }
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
