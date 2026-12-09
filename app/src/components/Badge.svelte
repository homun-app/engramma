<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The dot: something waits here. It prints nothing, and it is hidden
      from a reader — the entry it sits on says what waits, in its own
      name («Updates, a version is out»). A dot with a name of its own
      would say it twice, or not at all. It stands at the end of the
      entry, after the name, in the colour of what waits. -->

<script lang="ts">
  // Nothing to say and nothing to take. A script with nothing in it, all
  // the same: without one svelte-check gives the component no declaration,
  // and the frame's import of it would be any.
</script>

<span class="badge" aria-hidden="true"></span>

<style>
  .badge {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--waiting);
  }
</style>
