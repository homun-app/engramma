<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The box of the search: one, for the Home and the Search — it was two
      copies, a border apart. A reader hears what it is; Enter hands the
      question on, trimmed — empty when nothing is left — and every change
      of the text is told to the page, which decides what a pause means.
      The page may name the box after its section; otherwise it names
      itself, so two are never the same. Styled by classes alone: the CSP of
      `serve` allows no style written from a page. -->

<script lang="ts" module>
  /** How many boxes were made, and the name of the next: each names itself by its number, when the page does not name it. */
  let made = 0;
  function nextId(): string {
    return `search-box-${++made}`;
  }
</script>

<script lang="ts">
  import { t } from '../i18n';

  interface Props {
    /** The id of the box, for a page that names it; its own when nobody does. */
    id?: string;
    /** What the box holds: the question of the address. */
    value?: string;
    /** The text changed: the page decides what a pause means. */
    onType?: (text: string) => void;
    /** Enter: the question, trimmed — empty when nothing is left. */
    onAsk: (question: string) => void;
  }

  let { id = nextId(), value = '', onType, onAsk }: Props = $props();

  /** Enter: the question as it is asked — trimmed, and empty when nothing is left. */
  function ask(event: SubmitEvent & { currentTarget: HTMLFormElement }): void {
    event.preventDefault();
    const box = event.currentTarget.elements.namedItem('q');
    onAsk(box instanceof HTMLInputElement ? box.value.trim() : '');
  }
</script>

<form class="ask" role="search" onsubmit={ask}>
  <label class="sr-only" for={id}>{t('search.label')}</label>
  <input
    {id}
    name="q"
    type="search"
    {value}
    placeholder={t('search.placeholder')}
    autocomplete="off"
    oninput={(event) => onType?.(event.currentTarget.value)}
  />
  <button type="submit" class="button">{t('search.go')}</button>
</form>

<style>
  .ask {
    display: flex;
    gap: 8px;
  }
  .ask input {
    flex: 1;
    min-width: 0;
    box-sizing: border-box;
    padding: 9px 14px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--ink);
    font: inherit;
  }
  .ask input::placeholder {
    color: var(--muted);
  }
  .ask input:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 1px;
  }
</style>
