<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The server does not answer — it is not there, or not in time — and
      nothing of the memory can be read until it does. Unlike a session
      that expired, the way back may be a click: the server may be only
      slow, and the session is still the person's. So the frame shows
      this page instead of everything: what happened, what went wrong
      (the error's own message, as text), the way to try again — a load,
      after which the person is back on the route they were, for the
      router did not move — and, for a server that is really gone, the
      command that opens it again.
      The frame that was there is gone, and with it whatever had the
      focus: the heading takes it, so a reader lands on what replaced it.
      No style is written from here: a class, or a variable of the theme. -->

<script lang="ts">
  import { t } from '../i18n';
  import { session } from '../session.svelte';

  /** The heading: bound once the page is in the document. */
  let heading: HTMLHeadingElement | undefined = $state();

  $effect(() => {
    heading?.focus();
  });
</script>

<main class="unreachable">
  <h1 bind:this={heading} tabindex="-1">{t('unreachable.title')}</h1>
  <p>{t('unreachable.body')}</p>
  <!-- the words of the client or of the server: English, whatever the language of the page -->
  {#if session.error}
    <p class="why" lang="en">{session.error.message}</p>
  {/if}
  <button type="button" onclick={() => session.load()}>{t('unreachable.again')}</button>
  <p class="way">{t('unreachable.command')}</p>
  <p><code>engramma app</code></p>
</main>

<style>
  .unreachable {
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
  /* a message is not ours to shorten: it wraps, wherever it has to */
  .why {
    overflow-wrap: anywhere;
  }
  /* the way to try again: ink on the page — the pair the label of the
     rail uses, 17:1 in light and 15:1 in dark (the brand's white on its
     blue is 4.2:1 in dark: not enough for a word) */
  button {
    margin-top: 8px;
    padding: 8px 18px;
    border: 0;
    border-radius: 10px;
    background: var(--ink);
    color: var(--bg);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  button:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
  }
  .way {
    margin-top: 16px;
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
