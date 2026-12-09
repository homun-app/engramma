<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- A read the server failed: the one alert of every page. The words of
      the page say what could not be read, the server's say why — English,
      on their own side, whatever the language of the page — and «Try
      again» asks the page to read once more: the same reads, at the same
      addresses. The alert is heard as it arrives (`role="alert"`), and the
      button is inside it, so the focus that reached it stays on an element
      that is there while the answer is on its way.
      The alert owns its presence — `message` is null: there is no alert —
      and says the page BEFORE it goes with the focus inside it (`onGone`):
      a focus left on a button that leaves falls to the body, so the page
      moves it — to its heading, as a rule. Both departures are told
      alike: the answer's, and a change of the address's. It asks the
      document in `$effect.pre`, which Svelte runs before the block below
      takes the nodes away: the focus leaves for the heading FIRST, then
      the alert goes. Nothing is kept of `focusin` and `focusout`. The
      order is Svelte's, the same on every engine; a memory of events was
      not — in Chromium, a page that holds the focus says `blur` and
      `focusout` on the focused element before taking its node away, and
      wiped it before any teardown read it.
      Two limits are the page's. An alert stands directly in the page,
      never inside an `{#if}` of the page's that can change while it is
      shown: taken with a branch of the page's, it is gone before its
      effect runs, and says nothing (the alert of the Search's list stands
      in one: the Search says why). And a page that goes is not told: its
      heading goes with it.
      The refusal of a WRITE is not this: its form stays, and its way is
      pressed again (`decisions/Bulk.svelte`).
      Styled by the global `.failed` of `src/theme.css`: the CSP of `serve`
      allows no style written from a page, and the block is every page's. -->

<script lang="ts">
  import { untrack } from 'svelte';
  import { t } from '../i18n';

  interface Props {
    /** What could not be read, in the words of the page. */
    title: string;
    /** Why, in the words of the server — or null: there is no alert. */
    message: string | null;
    /** «Try again» was pressed: the page reads again. */
    again: () => void;
    /** The alert is going with the focus inside it: the page moves it — to its heading, as a rule. Said while the alert is still in the document. */
    onGone: () => void;
  }

  let { title, message, again, onGone }: Props = $props();

  /** The alert's own element, while it is in the document. */
  let root = $state<HTMLParagraphElement>();

  // before the DOM updates: the alert is about to leave with the focus inside it.
  // Untracked: what the page reads to move the focus is no dependency of the alert's
  $effect.pre(() => {
    if (message === null && root?.contains(document.activeElement)) untrack(() => onGone());
  });
</script>

{#if message !== null}
  <p class="failed again" role="alert" bind:this={root}>
    {title} <span lang="en">{message}</span>
    <button type="button" class="button-quiet" onclick={again}>{t('again')}</button>
  </p>
{/if}
