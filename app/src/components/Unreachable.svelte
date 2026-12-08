<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The server does not answer, and nothing of the memory can be read
      until it does. Unlike a session that expired, the way back may be a
      click: the server may be only slow, and the session is still the
      person's. So the frame shows this page instead of everything: what
      happened, what went wrong (the error's own message, as text), and
      the way to try again — a load, after which the person is back on
      the route they were, for the router did not move.
      The words depend on what happened. A silence — the network failed,
      or the answer did not come in time, `status` is 0 — is the server
      gone: the command that opens it again is named. A server that
      answered and failed (a 500) is up: nobody is sent to restart it.
      The frame that was there is gone, and with it whatever had the
      focus: the heading takes it, so a reader lands on what replaced it.
      No style is written from here: a class, or a variable of the theme;
      the button is the app's own, `.button`. -->

<script lang="ts">
  import { t } from '../i18n';
  import { session } from '../session.svelte';

  /** The heading: bound once the page is in the document. */
  let heading: HTMLHeadingElement | undefined = $state();

  /** The server answered, and failed: it is up — its silence is another thing. */
  const failed = $derived(session.error !== null && session.error.status !== 0);

  $effect(() => {
    heading?.focus();
  });
</script>

<main class="unreachable">
  <h1 bind:this={heading} tabindex="-1">{t('unreachable.title')}</h1>
  {#if failed}
    <p>{t('unreachable.answered')}</p>
  {:else}
    <p>{t('unreachable.body')}</p>
  {/if}
  <!-- the words of the client or of the server: English, whatever the language of the page -->
  {#if session.error}
    <p class="why" lang="en">{session.error.message}</p>
  {/if}
  <button type="button" class="button" onclick={() => session.load()}>{t('unreachable.again')}</button>
  {#if !failed}
    <p class="way">{t('unreachable.command')}</p>
    <p><code>engramma app</code></p>
  {/if}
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
  /* the button stands off the words above it: the layout of this page, not of the button */
  .button {
    margin-top: 8px;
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
