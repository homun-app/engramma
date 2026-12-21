<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { t } from '../i18n';
  let {name,directory}: {name:string;directory?:string} = $props();
</script>
<span class="origin" title={directory} class:linked={!!directory}>
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
    <path d={directory?'M10 13a5 5 0 0 0 7 0l4-4a5 5 0 0 0-7-7l-2 2M14 11a5 5 0 0 0-7 0l-4 4a5 5 0 0 0 7 7l2-2':'M15 12l5-5a4 4 0 0 0-6-5l-3 3M9 12l-5 5a4 4 0 0 0 6 5l3-3M3 3l18 18'}/>
  </svg>
  <span><bdi>{name}</bdi> · {t(directory?'folders.connected':'folders.detached')}</span>
</span>
<style>
  .origin{display:flex;align-items:center;gap:6px;line-height:1.75;color:var(--muted);overflow-wrap:anywhere}
  span.linked {color:var(--ink)}
  svg{flex:none}
  .linked svg{color:var(--link)}
</style>
