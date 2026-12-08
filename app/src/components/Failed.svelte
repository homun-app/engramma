<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- A read the server failed: the one alert of every page. The words of
      the page say what could not be read, the server's say why — English,
      on their own side, whatever the language of the page — and «Try
      again» asks the page to read once more: the same reads, at the same
      addresses. The alert is heard as it arrives (`role="alert"`), and the
      button is inside it, so the focus that reached it stays on an element
      that is there while the answer is on its way. What follows the answer
      is the page's: the alert going, the focus moving (`holdsTheFocus`).
      The refusal of a WRITE is not this: its form stays, and its way is
      pressed again (`decisions/Bulk.svelte`).
      Styled by the global `.failed` of `src/theme.css`: the CSP of `serve`
      allows no style written from a page, and the block is every page's. -->

<script lang="ts" module>
  /**
   * Whether the alert of a failed read holds the focus — on its «Try
   * again». A page asks as an answer lands, BEFORE the alert goes with it:
   * a focus left on a button that leaves falls to the body, so the page
   * moves it first — to its heading, as a rule.
   */
  export function holdsTheFocus(): boolean {
    return document.activeElement?.closest('.again') != null;
  }
</script>

<script lang="ts">
  import { t } from '../i18n';

  interface Props {
    /** What could not be read, in the words of the page. */
    title: string;
    /** Why, in the words of the server. */
    message: string;
    /** «Try again» was pressed: the page reads again. */
    again: () => void;
  }

  let { title, message, again }: Props = $props();
</script>

<p class="failed again" role="alert">
  {title} <span lang="en">{message}</span>
  <button type="button" class="button-quiet" onclick={again}>{t('again')}</button>
</p>
