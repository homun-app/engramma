<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The line of time under the map: a range over the days — a year back
      to today when nothing is said — labelled, with the chosen day in
      words, in the language in use, and the way back to today. `null` is
      the present. The page above decides what a day means: it asks again.
      The days are UTC days, as the server's are. Styled by classes alone:
      the CSP of `serve` allows no style written from a page. -->

<script lang="ts">
  import { t, dayInWords } from '../i18n';

  interface Props {
    /** Where in time the memory is looked at: `null` is the present. */
    at: Date | null;
    onChange: (at: Date | null) => void;
    /** The first day of the line. A year back when absent. */
    from?: Date;
    /** The last day of the line. Today when absent. */
    to?: Date;
  }

  const DAY = 86_400_000;

  /** Today, as a UTC day: the server counts its days in UTC. */
  function today(): Date {
    const now = new Date();
    return new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate()));
  }

  let { at, onChange, from = new Date(today().getTime() - 365 * DAY), to = today() }: Props = $props();

  /** The days of the line, the first to the last. */
  const days = $derived(Math.max(1, Math.round((to.getTime() - from.getTime()) / DAY)));
  /** Where the range stands: a day out of the line is held at its nearest end. */
  const stand = $derived(
    at === null ? days : Math.min(days, Math.max(0, Math.round((at.getTime() - from.getTime()) / DAY))),
  );
  /** The day in words — today, when it is the present. */
  const words = $derived(at === null ? t('timeline.today') : dayInWords(at.toISOString()));

  /** The day a step of the range names: the last is the present. */
  function day(step: number): Date | null {
    return step >= days ? null : new Date(from.getTime() + step * DAY);
  }
</script>

<div class="timeline">
  <label>
    <span class="sr-only">{t('timeline.label')}</span>
    <input
      type="range"
      min="0"
      max={days}
      step="1"
      value={String(stand)}
      oninput={(event) => onChange(day(Number(event.currentTarget.value)))}
    />
  </label>
  <p class="when">
    <span class="day" aria-live="polite">{words}</span>
    {#if at !== null}
      <button type="button" class="button-quiet" onclick={() => onChange(null)}>
        {t('timeline.back')}
      </button>
    {/if}
  </p>
</div>

<style>
  .timeline {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 16px 12px;
    border-top: 1px solid var(--line);
  }
  input[type='range'] {
    display: block;
    width: 100%;
    margin: 0;
    accent-color: var(--blue);
    cursor: pointer;
  }
  input[type='range']:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 4px;
  }
  .when {
    margin: 0;
    min-height: 36px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    color: var(--muted);
    font-size: 12.5px;
  }
</style>
