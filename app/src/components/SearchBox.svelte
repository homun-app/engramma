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
  <button type="submit" class="button-quiet">{t('search.go')} <kbd aria-hidden="true">↵</kbd></button>
</form>

<style>
  /* the question: one wide line, a lens at its start, the way to ask at its end */
  .ask {
    display: flex;
    gap: 8px;
  }
  .ask input {
    flex: 1;
    min-width: 0;
    box-sizing: border-box;
    height: 40px;
    padding: 0 14px 0 38px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--line);
    background: var(--surface)
      url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='16' height='16' viewBox='0 0 16 16' fill='none' stroke='%238a8e98' stroke-width='1.5'%3E%3Ccircle cx='7' cy='7' r='4.5'/%3E%3Cpath d='m10.5 10.5 3 3'/%3E%3C/svg%3E")
      no-repeat 13px center;
    color: var(--ink);
    font: inherit;
    font-size: 14.5px;
  }
  .ask input::placeholder {
    color: var(--muted);
  }
  .ask input:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 1px;
  }
  .ask button {
    height: 40px;
  }
</style>
