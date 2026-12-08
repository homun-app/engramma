<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- A read the server failed: the one alert of every page. The words of
      the page say what could not be read, the server's say why — English,
      on their own side, whatever the language of the page — and «Try
      again» asks the page to read once more: the same reads, at the same
      addresses. The alert is heard as it arrives (`role="alert"`), and the
      button is inside it, so the focus that reached it stays on an element
      that is there while the answer is on its way.
      The alert says itself when it goes with the focus it held (`onGone`):
      a focus left on a button that leaves falls to the body, so the page
      moves it — to its heading, as a rule. Every departure is told, the
      answer's and a change of the address's alike. It knows because it
      REMEMBERS the focus coming and going (`focusin`, `focusout`): when
      its moment comes — `onDestroy`, once the answer landed or the
      address changed — its nodes have left the document already (Svelte
      removes them before it runs a teardown), and the document would say
      the focus is nobody's. No engine says `focusout` for an element that
      leaves: what the alert remembers is the truth of its last moment.
      The refusal of a WRITE is not this: its form stays, and its way is
      pressed again (`decisions/Bulk.svelte`).
      Styled by the global `.failed` of `src/theme.css`: the CSP of `serve`
      allows no style written from a page, and the block is every page's. -->

<script lang="ts" module>
  /**
   * Whether an alert of a failed read holds the focus — on its «Try
   * again» —, asked of the document. No page asks it any more: the alert
   * says itself when it goes with the focus it held (`onGone`). It stays
   * for its test alone (`Failed.test.ts`), the one that still asks.
   */
  export function holdsTheFocus(): boolean {
    return document.activeElement?.closest('.again') != null;
  }
</script>

<script lang="ts">
  import { onDestroy } from 'svelte';
  import { t } from '../i18n';

  interface Props {
    /** What could not be read, in the words of the page. */
    title: string;
    /** Why, in the words of the server. */
    message: string;
    /** «Try again» was pressed: the page reads again. */
    again: () => void;
    /** The alert held the focus and went: the page moves it — to its heading, as a rule. */
    onGone: () => void;
  }

  let { title, message, again, onGone }: Props = $props();

  /** Whether the focus is inside the alert — on «Try again», the one way in. Known from its own events, for the moment it goes: the file's head says why it is not asked of the document then. */
  let held = false;

  // the alert is gone with its nodes by now; what it remembers of the focus is what it has to say
  onDestroy(() => {
    if (held) onGone();
  });
</script>

<p
  class="failed again"
  role="alert"
  onfocusin={() => (held = true)}
  onfocusout={() => (held = false)}
>
  {title} <span lang="en">{message}</span>
  <button type="button" class="button-quiet" onclick={again}>{t('again')}</button>
</p>
