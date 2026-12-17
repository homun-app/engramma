<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { t } from '../i18n';
  import { rectangle, move, type Point, type Region } from '../lib/region';

  let { region = $bindable(), frozen, cancel }: {
    region: Region | null; frozen: boolean; cancel: () => void;
  } = $props();
  let width = $state(1), height = $state(1);
  let drag: { id: number; original: Region | null; start: Point; moving: boolean } | null = null;
  const corners = $derived.by((): Point[] => {
    if (!region) return [];
    const [x,y,r,b] = region;
    return [[x,y],[r,y],[r,b],[x,b]];
  });

  // SVG screen CTM includes layout, scroll, and the non-uniform viewBox scale.
  function point(e: PointerEvent, svg: SVGSVGElement): Point {
    const p = new DOMPoint(e.clientX,e.clientY).matrixTransform(svg.getScreenCTM()!.inverse());
    return [p.x,p.y];
  }
  function begin(e: PointerEvent & {currentTarget: SVGSVGElement}) {
    if (frozen || drag || !e.isPrimary || e.button !== 0) return;
    const target = e.target as SVGElement;
    const i = target.dataset.corner;
    const start = i === undefined ? point(e,e.currentTarget) : corners[(Number(i)+2)%4]!;
    drag = {id:e.pointerId, original:region, start, moving:target.classList.contains('area')};
    e.currentTarget.setPointerCapture(e.pointerId);
    e.currentTarget.focus({preventScroll:true});
  }
  function update(e: PointerEvent & {currentTarget: SVGSVGElement}) {
    if (!drag || drag.id !== e.pointerId || frozen) return;
    const p = point(e,e.currentTarget);
    const {start, moving, original} = drag;
    const next = moving && original ? move(original,p[0]-start[0],p[1]-start[1]) : rectangle(start,p);
    region = next[2]-next[0] >= .005 && next[3]-next[1] >= .005 ? next : null;
  }
  function abort(e: PointerEvent) {
    if (drag?.id !== e.pointerId) return;
    if (!frozen) region = drag.original;
    drag = null;
  }
  function key(e: KeyboardEvent) {
    if (frozen || drag) return;
    if (e.key === 'Escape') return cancel();
    const dx = e.key === 'ArrowRight' ? .005 : e.key === 'ArrowLeft' ? -.005 : 0;
    const dy = e.key === 'ArrowDown' ? .005 : e.key === 'ArrowUp' ? -.005 : 0;
    if (!dx && !dy) return;
    e.preventDefault();
    const box: Region = region ?? [.1,.1,.9,.9];
    const [x,y,r,b] = box;
    region = e.shiftKey ? rectangle([x,y],[Math.max(x+.005,r+dx),Math.max(y+.005,b+dy)]) : move(box,dx,dy);
  }
</script>

<!-- This custom two-dimensional control supports keyboard movement and resizing. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<svg class="selection" class:frozen viewBox="0 0 1 1" preserveAspectRatio="none"
  bind:clientWidth={width} bind:clientHeight={height}
  role="application" aria-label={t('documents.ocr.guide')} tabindex={frozen ? -1 : 0}
  onkeydown={key} onpointerdown={begin} onpointermove={update}
  onpointerup={(e) => { if (drag?.id === e.pointerId) { update(e); drag = null; } }}
  onpointercancel={abort} onlostpointercapture={abort}>
  {#if region}
    <rect class="area" x={region[0]} y={region[1]} width={region[2]-region[0]} height={region[3]-region[1]}/>
    {#if !frozen}
      {#each corners as corner, i (i)}
        <ellipse data-corner={i} cx={corner[0]} cy={corner[1]} rx={7/Math.max(1,width)} ry={7/Math.max(1,height)}/>
      {/each}
    {/if}
  {/if}
</svg>

<style>
  .selection { position:absolute; inset:0; width:100%; height:100%; cursor:crosshair; touch-action:none; user-select:none; }
  .frozen { pointer-events:none; }
  .area, ellipse { stroke:var(--blue); stroke-width:2px; vector-effect:non-scaling-stroke; }
  .area { fill:color-mix(in srgb, var(--blue) 10%, transparent); cursor:move; }
  ellipse { fill:white; cursor:nwse-resize; }
  ellipse[data-corner='1'], ellipse[data-corner='3'] { cursor:nesw-resize; }
</style>
