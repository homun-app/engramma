<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { t } from '../../i18n';
  import { navigate } from '../../router.svelte';
  import { disponi } from '../../lib/orbits';
  import type { Point } from '../../lib/scene';
  import Icon from '../Icon.svelte';

  let { label, kind, points, ranked = false }: {
    label: string; kind: string; points: Point[]; ranked?: boolean;
  } = $props();

  import { onMount } from 'svelte';
  let surface: HTMLElement;
  onMount(()=>{
    function size(){w=surface.clientWidth;h=surface.clientHeight;}
    size();
    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(size);
    observer.observe(surface);
    return ()=>observer.disconnect();
  });
  let w = $state(0), h = $state(0);
  let zoom = $state(1), dx = $state(0), dy = $state(0);
  let drag: { id: number; x: number; y: number } | null = null;
  let highlighted = $state<string | null>(null);
  function reset() { zoom = 1; dx = dy = 0; drag = null; }
  $effect(() => { void label; reset(); });
  function start(e: PointerEvent & {currentTarget: SVGSVGElement}) {
    if (e.button || (e.target as Element).closest('a')) return;
    drag = { id:e.pointerId, x:e.clientX-dx, y:e.clientY-dy };
    e.currentTarget.setPointerCapture(e.pointerId);
  }
  function pan(e: PointerEvent) {
    if (drag?.id !== e.pointerId) return;
    dx = e.clientX-drag.x; dy = e.clientY-drag.y;
  }
  const visible = $derived(points.slice(0, 8));
  const links = $derived(visible.flatMap((p,i) => (p.children ?? []).slice(0,6).map((child,j) => ({
    key:i+'-'+j, da:String(i), lettere:child.label.length, child
  }))));
  const d = $derived(disponi(w,h,visible.map((_,i)=>({key:String(i)})),links,true));
  const cx = $derived(w/2+dx), cy = $derived(h/2+dy);
  const x = (n:number) => cx+n*zoom;
  const y = (n:number) => cy+(n-d.cy)*zoom+d.cy;
  const hidden = $derived(points.length-d.carte.length);
</script>

<section class="orbit" aria-label={t('six.graph')} bind:this={surface}>
  {#if w && h}
    <svg role="group" aria-label={t('six.graph')} width="100%" height="100%"
      onpointerdown={start} onpointermove={pan} onlostpointercapture={()=>drag=null}>
      {#each d.anelli as ring,i (i)}
        <ellipse cx={cx} cy={cy+d.cy} rx={ring.rx*zoom} ry={ring.ry*zoom} />
      {/each}
      {#each d.carte as p (p.key)}
        <line x1={cx} y1={cy+d.cy} x2={x(p.x)} y2={y(p.y)} class:strong={highlighted === p.key || (ranked && p.key === '0')} />
      {/each}
      {#each d.lune as moon (moon.key)}
        {@const parent = d.carte[Number(moon.da)]!}
        <line class="dashed" x1={x(parent.x)} y1={y(parent.y)} x2={x(moon.x)} y2={y(moon.y)} />
      {/each}
      <foreignObject x={cx-d.centroW/2} y={cy+d.cy-d.centroH/2} width={d.centroW} height={d.centroH}>
        <div class="core" class:ranked title={label}><small>{kind}</small><strong dir="auto">{label}</strong></div>
      </foreignObject>
      {#each d.carte as p,i (p.key)}
        {@const node = visible[i]!}
        <foreignObject x={x(p.x)-d.cardW/2} y={y(p.y)-d.cardH/2} width={d.cardW} height={d.cardH}>
          <a class="node" class:first={ranked && !i} href={node.href} onclick={navigate}
             onpointerenter={()=>highlighted=p.key} onpointerleave={()=>highlighted=null}
             onfocus={()=>highlighted=p.key} onblur={()=>highlighted=null}
             title={[node.label,node.reason,...(node.children ?? []).map(c=>c.label)].filter(Boolean).join(' · ')}>
            <span class="glyph">{#if ranked}{i+1}{:else}<Icon name={node.icon} size="sm"/>{/if}</span>
            <span class="words"><small>{node.kind}{#if d.nascoste[p.key]} · +{d.nascoste[p.key]}{/if}</small>
              <strong dir="auto">{node.label}</strong>
              {#if node.reason && d.cardH > 70}<small>{node.reason}</small>{/if}
            </span>
          </a>
        </foreignObject>
      {/each}
      {#each d.lune as moon (moon.key)}
        {@const child = links.find(l=>l.key===moon.key)!.child}
        <foreignObject x={x(moon.x)-moon.w/2} y={y(moon.y)-d.lunaH/2} width={moon.w} height={d.lunaH}>
          <a class="satellite" href={child.href} onclick={navigate} title={child.label}><Icon name={child.icon} size="sm"/><span dir="auto">{child.label}</span></a>
        </foreignObject>
      {/each}
    </svg>
  {/if}
  <div class="legend" aria-hidden="true">
    <span>{t('six.current')}</span><span>{t('six.near')}</span>{#if !ranked}<span>{t('six.far')}</span>{/if}
  </div>
  <div class="tools">
    {#if hidden>0}<span>{t('six.more',{n:hidden})}</span>{/if}
    <button aria-label={t('six.in')} onclick={()=>zoom=Math.min(3,zoom*1.25)} disabled={zoom>=3}>+</button>
    <button aria-label={t('six.out')} onclick={()=>zoom=Math.max(1,zoom/1.25)} disabled={zoom<=1}>−</button>
    <button aria-label={t('six.reset')} onclick={reset}>◎</button>
  </div>
</section>
<style>
  .orbit{position:relative;min-width:0;height:100%;min-height:320px;overflow:hidden;background:radial-gradient(var(--line) .9px, transparent 1px) 0 0/24px 24px, var(--wash)}
  svg{position:absolute;inset:0;touch-action:none;cursor:grab}
  svg:active{cursor:grabbing}
  ellipse{fill:none;stroke:var(--thread);opacity:.45;stroke-dasharray:1 7}
  line{stroke:var(--thread);stroke-width:1.6}
  .strong{stroke-width:3;stroke:var(--blue)}
  .dashed{stroke-dasharray:4 4;stroke-width:1}
  foreignObject{overflow:visible}
  .node,.core,.satellite{box-sizing:border-box;display:flex;align-items:center;height:100%;gap:9px;background:var(--surface);color:var(--ink);border:1px solid var(--line);border-radius:14px;padding:4px 10px;text-decoration:none;box-shadow:0 3px 12px #20356b14;font-size:13px;line-height:1.25}
  .glyph{background:var(--accent-soft);color:var(--link);display:grid;place-items:center;min-width:27px;height:27px;border-radius:9px;font-weight:650}
  foreignObject:nth-of-type(3n) .glyph{color:light-dark(#6746b3,#bfb0ff);background:light-dark(#ede8ff,#352c50)}
  foreignObject:nth-of-type(4n) .glyph{color:light-dark(#147870,#91e8df);background:light-dark(#dff8f5,#123c39)}
  .first,.node:hover,.satellite:hover{border-color:var(--blue);box-shadow:0 0 0 2px var(--accent-soft)}
  .words,.satellite span,small{min-width:0}
  strong{display:-webkit-box;line-clamp:2;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;overflow-wrap:anywhere;letter-spacing:-.25px;font-weight:620}
  small,.satellite span{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;font-size:11.5px}
  small{color:var(--muted)}
  .core{flex-direction:column;justify-content:center;text-align:center;background:var(--blue);border:none;color:white;gap:4px;font-size:16px;box-shadow:0 0 0 7px #3a5bd91c,0 6px 20px #25438224}
  .core small{color:white;font-size:10px;text-transform:uppercase;letter-spacing:1px;max-width:100%}
  .satellite{border-radius:20px;gap:4px;padding:0 7px;background:var(--panel);box-shadow:none}
  .tools{position:absolute;bottom:10px;right:12px;display:flex;align-items:center;gap:3px;font-size:12px}
  .tools button,.tools span{background:var(--surface);border:1px solid var(--line);color:var(--ink);padding:4px 9px;border-radius:8px;font-size:15px;cursor:pointer}
  .tools span{font-size:12px}
  @media(max-width:1023px),(max-height:650px){strong{line-clamp:1;-webkit-line-clamp:1}}

  .legend{position:absolute;bottom:14px;left:12px;background:var(--surface);color:var(--muted);padding:6px 10px;display:flex;gap:10px;font-size:11px;border-radius:20px}
  .legend span:before{content:'';display:inline-block;width:12px;height:7px;border-radius:4px;background:var(--line);margin-right:5px}
  .legend span:first-child:before,.node.first .glyph{background:var(--blue);color:white}
  .legend span:nth-child(2):before{background:var(--surface);border:1px solid var(--thread)}
  .core.ranked{color:var(--ink);background:var(--surface);border:2px solid var(--blue)}
  .core.ranked small{color:var(--link)}
  @media(max-width:1060px),(max-height:660px){.legend{display:none}}

</style>
