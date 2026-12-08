<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The orange dot: something waits here. It prints nothing, and it is
      hidden from a reader — the entry it sits on says what waits, in its
      own name («Queue, 3 proposals wait»). A dot with a name of its own
      would say it twice, or not at all: a name given by the author wins
      over what the entry contains, and the reader never reached it.
      A thin ring of the rail's own colour keeps it apart from the entry it
      sits on: on the active one, the blue of the brand, the orange alone
      is 1.90:1 in light and 1.38:1 in dark (WCAG 2.x, relative luminance),
      under the 3:1 a mark asks; on the rail's colour it is 5.96:1 and
      6.43:1. On an entry that is not active the ring is the colour of what
      is behind it, and is not seen. -->

<script lang="ts">
  // Nothing to say and nothing to take. A script with nothing in it, all
  // the same: without one svelte-check gives the component no declaration,
  // and the frame's import of it would be any.
</script>

<span class="badge" aria-hidden="true"></span>

<style>
  .badge {
    position: absolute;
    top: 3px;
    right: 3px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--waiting);
    box-shadow: 0 0 0 2px var(--side-bg);
  }
</style>
