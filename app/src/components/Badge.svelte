<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The orange dot: something waits here. It says so to a reader by its
     name, and prints nothing — the entry it sits on is named already. -->

<script lang="ts">
  let { label }: { label: string } = $props();
</script>

<span class="badge" role="img" aria-label={label}></span>

<style>
  .badge {
    position: absolute;
    top: 3px;
    right: 3px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--waiting);
  }
</style>
