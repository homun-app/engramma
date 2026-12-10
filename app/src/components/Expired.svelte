<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The session has ended — the server was restarted, or it is another
     one — and nothing of the memory is reachable until the person comes
     in again. The way in is a command, `engramma app`: it prints a fresh
     address and opens it. The frame shows this page instead of
     everything: no rail to click, no address to try.
     The frame that was there is gone, and with it whatever had the
     focus: the heading takes it, so a reader lands on what replaced it. -->

<script lang="ts">
  import { t } from '../i18n';

  /** The heading: bound once the page is in the document. */
  let heading: HTMLHeadingElement | undefined = $state();

  $effect(() => {
    heading?.focus();
  });
</script>

<main class="expired">
  <h1 bind:this={heading} tabindex="-1">{t('expired.title')}</h1>
  <p>{t('expired.body')}</p>
  <p><code>engramma app</code></p>
</main>

<style>
  .expired {
    min-height: 100vh;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: center;
    gap: 8px;
    padding: 24px;
    text-align: center;
    background: var(--bg);
    color: var(--ink);
  }
  p {
    margin: 0;
    max-width: 46ch;
    color: var(--muted);
  }
  code {
    padding: 8px 14px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
    color: var(--ink);
    font-size: 15px;
  }
</style>
