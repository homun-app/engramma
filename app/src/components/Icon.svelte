<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- A sign of the rail: one path, stroked, in the colour of its entry.
     Hidden from a reader — the entry is named, the sign only repeats it. -->

<script lang="ts">
  import { icons, type IconName } from '../icons';

  let { name }: { name: IconName } = $props();
</script>

<svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
  <path d={icons[name]} />
</svg>

<style>
  .icon {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.75;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
